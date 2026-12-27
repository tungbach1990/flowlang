//! `redis` — Redis/Valkey. Chữ ký khớp `registry/redis.toml`; thiết kế ở `specs/db.md` §9 và
//! `docs/astrareview.md` §5.5.
//!
//! - Kết nối **đặt tên**, runtime giữ như infra service (như `pg`). Mỗi tên một `redis::Connection`
//!   **đồng bộ** sau một mutex: lệnh của cùng một tên tuần tự (không multiplex), khác tên song song.
//! - Mỗi lệnh đặt timeout đọc/ghi riêng (`timeout`); quá hạn → E4002 và kết nối bị coi là hỏng
//!   (phản hồi muộn sẽ lệch hàng đợi), lời gọi kế tiếp nối lại **một** lần.
//! - TLS mặc định bắt buộc (`rediss://`, kiểm chứng chỉ theo hostname, gốc tin cậy webpki);
//!   `"disable"` chỉ cho loopback. Tham số `tls` quyết định scheme, **ghi đè** scheme trong URL.
//! - `set` **bắt buộc** `ttl` (≥ 1s); `set_forever` là tên dài có chủ ý.
//! - Thông điệp lỗi **không** chứa URL, mật khẩu, key hay value.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use flow_core::runtime::{self, DrainOutcome, Service, ServiceHealth, ServiceKind};
use flow_core::{FlowError, FlowResult};
use redis::{Client, Connection, ErrorKind, IntoConnectionInfo, RedisError};

const DEFAULT_PORT: u16 = 6379;

fn err(code: &str, op: &str, message: impl Into<String>, retryable: bool) -> FlowError {
    let mut e = FlowError::new(code, message);
    e.operation = op.to_string();
    e.retryable = retryable;
    e
}

/// Ánh xạ lỗi driver → mã Flow. Không in `Display` của lỗi (có thể chứa địa chỉ/URL).
fn map_error(op: &str, error: &RedisError) -> FlowError {
    if error.is_timeout() {
        return err("E4002", op, format!("{op}: quá hạn"), true);
    }
    if matches!(error.kind(), ErrorKind::AuthenticationFailed)
        || error.code() == Some("NOAUTH")
        || error.code() == Some("WRONGPASS")
        || error.code() == Some("NOPERM")
    {
        return err(
            "E4016",
            op,
            format!("{op}: sai xác thực hoặc không đủ quyền"),
            false,
        );
    }
    if error.is_connection_dropped() || error.is_io_error() || error.is_connection_refusal() {
        return err("E4003", op, format!("{op}: mất kết nối tới Redis"), true);
    }
    match error.kind() {
        ErrorKind::UnexpectedReturnType => err(
            "E4005",
            op,
            format!("{op}: giá trị không đúng kiểu (key này không phải string?)"),
            false,
        ),
        _ => err(
            "E4001",
            op,
            format!(
                "{op}: Redis báo lỗi ({})",
                error.code().unwrap_or("không rõ mã")
            ),
            false,
        ),
    }
}

// ------------------------------------------------------------------ kết nối

struct Conn {
    reconnects: AtomicU64,
    /// Số lệnh `redis.*` đang chạy (gồm cả lúc chờ mutex) — gauge `flow_db_inflight{backend="redis"}`.
    inflight: AtomicI64,
    /// Tổng thời gian **chờ** mutex của kết nối, tính bằng micro-giây (counter
    /// `flow_db_lock_wait_seconds_total` chia 1e6). Tách khỏi thời gian I/O để biết có nên chuyển sang
    /// kết nối multiplexed hay không (`docs/toiuu202612121.md` mục 7).
    lock_wait_us: AtomicU64,
    client: Client,
    connect_timeout: Duration,
    /// Suất cho kết nối **phụ** = `max_connections - 1`. `0` (mặc định) = chỉ kết nối chính, hành vi cũ.
    extra_slots: usize,
    /// Số kết nối phụ **đang được dùng** (kết nối phụ đang rảnh không tính).
    extra_in_use: AtomicUsize,
    /// Kết nối phụ đang rảnh, chờ dùng lại.
    idle: Mutex<Vec<Connection>>,
    state: Mutex<Live>,
}

struct Live {
    conn: Option<Connection>,
    /// Đã có lỗi I/O hoặc quá hạn trên kết nối này: không dùng lại.
    dead: bool,
}

/// Giữ gauge `inflight` tăng trong suốt một lệnh, kể cả khi lỗi/panic.
struct InFlight(Arc<Conn>);

impl InFlight {
    fn new(conn: Arc<Conn>) -> Self {
        conn.inflight.fetch_add(1, Ordering::AcqRel);
        InFlight(conn)
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        self.0.inflight.fetch_sub(1, Ordering::AcqRel);
    }
}

static CONNS: Mutex<BTreeMap<String, Arc<Conn>>> = Mutex::new(BTreeMap::new());
static REGISTERED: AtomicBool = AtomicBool::new(false);

fn conns() -> std::sync::MutexGuard<'static, BTreeMap<String, Arc<Conn>>> {
    CONNS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct RedisService;

impl Service for RedisService {
    fn name(&self) -> &str {
        "redis"
    }
    fn kind(&self) -> ServiceKind {
        ServiceKind::Other
    }
    fn start(&self) -> FlowResult<()> {
        Ok(())
    }
    fn health(&self) -> ServiceHealth {
        let dead: Vec<String> = conns()
            .iter()
            .filter(|(_, c)| c.state.try_lock().map(|l| l.dead).unwrap_or(false))
            .map(|(name, _)| name.clone())
            .collect();
        if dead.is_empty() {
            ServiceHealth::Healthy
        } else {
            ServiceHealth::Degraded(format!("kết nối redis đã hỏng: {}", dead.join(",")))
        }
    }
    fn request_stop(&self) {}
    fn drain(&self, _deadline: std::time::Instant) -> DrainOutcome {
        conns().clear();
        DrainOutcome::Done
    }
}

fn register_service() -> FlowResult<()> {
    if let Some(current) = runtime::current() {
        if current.registry_closed() {
            return Err(err(
                "E4010",
                "redis.connect",
                "redis.connect: không mở kết nối mới sau khi đã ready()",
                false,
            ));
        }
    }
    if REGISTERED.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    if let Some(current) = runtime::current() {
        if let Err(e) = current.register(Arc::new(RedisService)) {
            REGISTERED.store(false, Ordering::Release);
            let mut out = e;
            out.operation = "redis.connect".to_string();
            return Err(out);
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ URL / capability

/// `host:port` như viết trong URL (điền 6379), IPv6 trong ngoặc vuông; phần sau `@` của authority.
fn parse_authority(url: &str) -> Option<(String, String, u16)> {
    if url
        .chars()
        .any(|c| c == '#' || c.is_whitespace() || c == '\\')
    {
        return None;
    }
    let (_, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    let (host, port) = if let Some(stripped) = host_port.strip_prefix('[') {
        let (h, tail) = stripped.split_once(']')?;
        let port = tail.strip_prefix(':');
        (h.to_string(), port)
    } else {
        match host_port.rsplit_once(':') {
            Some((h, p)) => (h.to_string(), Some(p)),
            None => (host_port.to_string(), None),
        }
    };
    if host.is_empty() {
        return None;
    }
    let port = match port {
        Some(p) => p.parse::<u16>().ok()?,
        None => DEFAULT_PORT,
    };
    let scope = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    Some((scope, host, port))
}

fn is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false)
}

/// Dựng URL với scheme theo `tls` (ghi đè scheme người dùng viết).
fn with_scheme(url: &str, tls: bool) -> Option<String> {
    let (_, rest) = url.split_once("://")?;
    Some(format!("{}://{rest}", if tls { "rediss" } else { "redis" }))
}

fn open(client: &Client, connect_timeout: Duration, op: &str) -> FlowResult<Connection> {
    client
        .get_connection_with_timeout(connect_timeout)
        .map_err(|e| {
            if e.is_timeout() {
                err("E4002", op, format!("{op}: quá hạn kết nối"), true)
            } else if matches!(e.kind(), ErrorKind::AuthenticationFailed)
                || e.code() == Some("WRONGPASS")
                || e.code() == Some("NOAUTH")
            {
                err("E4016", op, format!("{op}: sai xác thực"), false)
            } else {
                err(
                    "E4003",
                    op,
                    format!("{op}: không kết nối được tới Redis"),
                    true,
                )
            }
        })
}

/// Metric kết nối dạng Prometheus (nối vào `/metrics`); nhãn chỉ gồm tên kết nối.
pub fn metrics_text() -> String {
    let all = conns();
    if all.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    out.push_str("# TYPE flow_db_inflight gauge\n# TYPE flow_db_lock_wait_seconds_total counter\n");
    for (name, conn) in all.iter() {
        out.push_str(&conn_text(name, conn));
    }
    out
}

/// Thân metric của **một** kết nối (tách ra để unit test được mà không cần server thật).
fn conn_text(name: &str, conn: &Conn) -> String {
    let label: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut out = String::new();
    out.push_str(&format!(
        "flow_db_inflight{{backend=\"redis\",conn=\"{label}\"}} {}\n",
        conn.inflight.load(Ordering::Acquire)
    ));
    let secs = conn.lock_wait_us.load(Ordering::Acquire) as f64 / 1_000_000.0;
    out.push_str(&format!(
        "flow_db_lock_wait_seconds_total{{backend=\"redis\",conn=\"{label}\"}} {secs}\n"
    ));
    out.push_str(&format!(
        "flow_db_reconnects_total{{backend=\"redis\",conn=\"{label}\"}} {}\n",
        conn.reconnects.load(Ordering::Acquire)
    ));
    out
}

// ------------------------------------------------------------------ API

/// `redis.connect(url, name, tls, connect_timeout, max_connections)`.
#[allow(clippy::too_many_arguments)] // chữ ký khớp registry/redis.toml
pub fn connect(
    url: &str,
    name: &str,
    tls: &str,
    connect_timeout: Duration,
    max_connections: i64,
) -> FlowResult<()> {
    const OP: &str = "redis.connect";
    let Some((scope, host, _)) = parse_authority(url) else {
        return Err(err(
            "E4005",
            OP,
            "redis.connect: URL kết nối không hợp lệ",
            false,
        ));
    };
    if !flow_core::grants::allows("db.redis", &scope) {
        return Err(err(
            "E3002",
            OP,
            format!("db.redis: '{scope}' chưa được cấp trong Flow.toml"),
            false,
        ));
    }
    let use_tls = match tls {
        "require" => true,
        "disable" => {
            if !is_loopback(&host) {
                return Err(err(
                    "E4005",
                    OP,
                    format!(
                        "redis.connect: tls = \"disable\" chỉ cho loopback, '{scope}' thì không"
                    ),
                    false,
                ));
            }
            false
        }
        _ => {
            return Err(err(
                "E4005",
                OP,
                "redis.connect: tls phải là \"require\" hoặc \"disable\"",
                false,
            ));
        }
    };
    let Some(normalized) = with_scheme(url, use_tls) else {
        return Err(err(
            "E4005",
            OP,
            "redis.connect: URL kết nối không hợp lệ",
            false,
        ));
    };
    let info = normalized.as_str().into_connection_info().map_err(|_| {
        err(
            "E4005",
            OP,
            "redis.connect: URL kết nối không hợp lệ",
            false,
        )
    })?;
    if conns().contains_key(name) {
        return Err(err(
            "E4010",
            OP,
            format!("redis.connect: kết nối '{name}' đã tồn tại"),
            false,
        ));
    }
    register_service()?;
    let client = Client::open(info).map_err(|_| {
        err(
            "E4005",
            OP,
            "redis.connect: cấu hình kết nối không hợp lệ",
            false,
        )
    })?;
    let conn = open(&client, connect_timeout, OP)?;
    let extra_slots = usize::try_from(max_connections.clamp(1, 64)).unwrap_or(1) - 1;
    conns().insert(
        name.to_string(),
        Arc::new(Conn {
            reconnects: AtomicU64::new(0),
            inflight: AtomicI64::new(0),
            lock_wait_us: AtomicU64::new(0),
            client,
            connect_timeout,
            extra_slots,
            extra_in_use: AtomicUsize::new(0),
            idle: Mutex::new(Vec::new()),
            state: Mutex::new(Live {
                conn: Some(conn),
                dead: false,
            }),
        }),
    );
    Ok(())
}

fn lookup(op: &str, name: &str) -> FlowResult<Arc<Conn>> {
    conns().get(name).cloned().ok_or_else(|| {
        err(
            "E4007",
            op,
            format!("{op}: chưa có kết nối '{name}' (gọi redis.connect trước)"),
            false,
        )
    })
}

/// Chạy một lệnh trên kết nối `name` với timeout `timeout`; kết nối chết thì nối lại **một** lần
/// trước khi gửi (không gửi lại lệnh đã gửi: không biết server đã thực hiện chưa).
fn with_conn<T>(
    op: &'static str,
    name: &str,
    timeout: Duration,
    f: impl FnOnce(&mut Connection) -> Result<T, RedisError>,
) -> FlowResult<T> {
    if flow_core::runtime::cancelled() {
        return Err(err("E4006", op, format!("{op}: bị hủy"), false));
    }
    let target = lookup(op, name)?;
    // Chỉ tên kết nối và tên lệnh vào span; không bao giờ có key hay value.
    flow_core::obs::note_current("conn", name);
    flow_core::obs::note_current("op", op.trim_start_matches("redis."));
    // Gauge `inflight` bọc **cả** thời gian chờ mutex (đó chính là phần đang muốn đo), và tự giảm khi lỗi.
    let _flight = InFlight::new(target.clone());
    // Đường nhanh khi có kết nối phụ: không chạm mutex của kết nối chính, nên các lệnh song song thật sự
    // chồng nhau (đo được 3,4× ở `docs/perf.md`). `max_connections = 1` (mặc định) bỏ qua toàn bộ nhánh này
    // ⇒ hành vi y như trước.
    if target.extra_slots > 0 {
        if let Some(_slot) = ExtraSlot::take(&target) {
            if let Some(mut conn) = pop_extra(&target) {
                let (result, dead) = run_on(op, &mut conn, timeout, f);
                if !dead {
                    push_extra(&target, conn);
                }
                return result;
            }
            // Chưa có kết nối phụ rảnh: mở một cái (giữ suất trong lúc dùng). Không mở được thì rơi về kết
            // nối chính — lệnh vẫn phải chạy.
            if let Ok(mut conn) = open(&target.client, target.connect_timeout, op) {
                let (result, dead) = run_on(op, &mut conn, timeout, f);
                if !dead {
                    push_extra(&target, conn);
                }
                return result;
            }
        }
        // Hết suất kết nối phụ: dùng kết nối chính (xếp hàng như trước), không chờ suất.
    }
    let wait_started = Instant::now();
    let mut live = target
        .state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    target.lock_wait_us.fetch_add(
        u64::try_from(wait_started.elapsed().as_micros()).unwrap_or(u64::MAX),
        Ordering::Relaxed,
    );
    if live.dead || live.conn.is_none() {
        let fresh = open(&target.client, target.connect_timeout, op)?;
        *live = Live {
            conn: Some(fresh),
            dead: false,
        };
        target.reconnects.fetch_add(1, Ordering::Relaxed);
    }
    let Some(conn) = live.conn.as_mut() else {
        return Err(err("E4003", op, format!("{op}: không có kết nối"), true));
    };
    // Timeout không đặt được = kết nối đã hỏng.
    if conn.set_read_timeout(Some(timeout)).is_err()
        || conn.set_write_timeout(Some(timeout)).is_err()
    {
        live.dead = true;
        return Err(err("E4003", op, format!("{op}: kết nối đã hỏng"), true));
    }
    match f(conn) {
        Ok(value) => Ok(value),
        Err(e) => {
            if e.is_timeout() || e.is_io_error() || e.is_connection_dropped() {
                live.dead = true;
            }
            Err(map_error(op, &e))
        }
    }
}

/// Một suất kết nối phụ đang được giữ; trả suất khi xong (kể cả lỗi/panic).
struct ExtraSlot(Arc<Conn>);

impl ExtraSlot {
    /// `None` khi đã dùng hết `max_connections - 1` suất ⇒ lời gọi dùng kết nối chính (xếp hàng như trước).
    fn take(target: &Arc<Conn>) -> Option<Self> {
        loop {
            let used = target.extra_in_use.load(Ordering::Acquire);
            if used >= target.extra_slots {
                return None;
            }
            if target
                .extra_in_use
                .compare_exchange(used, used + 1, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                return Some(ExtraSlot(target.clone()));
            }
        }
    }
}

impl Drop for ExtraSlot {
    fn drop(&mut self) {
        self.0.extra_in_use.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Lấy một kết nối phụ đang rảnh; bỏ qua kết nối đã chết.
fn pop_extra(target: &Conn) -> Option<Connection> {
    let mut idle = target.idle.lock().unwrap_or_else(|p| p.into_inner());
    idle.pop()
}
fn push_extra(target: &Conn, conn: Connection) {
    let mut idle = target.idle.lock().unwrap_or_else(|p| p.into_inner());
    if idle.len() < target.extra_slots {
        idle.push(conn);
    }
}

/// Chạy `f` trên một kết nối phụ, đặt timeout trước. Trả `(kết quả, phải bỏ kết nối)` — lỗi trả về từ server
/// (WRONGTYPE, …) **không** làm hỏng kết nối, chỉ lỗi I/O/quá hạn mới phải bỏ.
fn run_on<T>(
    op: &'static str,
    conn: &mut Connection,
    timeout: Duration,
    f: impl FnOnce(&mut Connection) -> Result<T, RedisError>,
) -> (FlowResult<T>, bool) {
    if conn.set_read_timeout(Some(timeout)).is_err()
        || conn.set_write_timeout(Some(timeout)).is_err()
    {
        return (
            Err(err("E4003", op, format!("{op}: kết nối đã hỏng"), true)),
            true,
        );
    }
    match f(conn) {
        Ok(value) => (Ok(value), false),
        Err(e) => {
            let dead = e.is_timeout() || e.is_io_error() || e.is_connection_dropped();
            (Err(map_error(op, &e)), dead)
        }
    }
}

fn ttl_ms(op: &str, ttl: Duration) -> FlowResult<u64> {
    if ttl < Duration::from_secs(1) {
        return Err(err(
            "E4005",
            op,
            format!("{op}: ttl phải ≥ 1s (dùng set_forever nếu cố ý không hết hạn)"),
            false,
        ));
    }
    Ok(u64::try_from(ttl.as_millis()).unwrap_or(u64::MAX))
}

/// `redis.get(key, conn, timeout)` → `none` nếu không có key.
pub fn get(key: &str, conn: &str, timeout: Duration) -> FlowResult<Option<String>> {
    with_conn("redis.get", conn, timeout, |c| {
        redis::cmd("GET").arg(key).query::<Option<String>>(c)
    })
}

/// `redis.set(key, value, ttl, conn, timeout)`.
pub fn set(key: &str, value: &str, ttl: Duration, conn: &str, timeout: Duration) -> FlowResult<()> {
    let ms = ttl_ms("redis.set", ttl)?;
    with_conn("redis.set", conn, timeout, |c| {
        redis::cmd("SET")
            .arg(key)
            .arg(value)
            .arg("PX")
            .arg(ms)
            .query::<()>(c)
    })
}

/// `redis.set_forever(key, value, conn, timeout)` — không hết hạn.
pub fn set_forever(key: &str, value: &str, conn: &str, timeout: Duration) -> FlowResult<()> {
    with_conn("redis.set_forever", conn, timeout, |c| {
        redis::cmd("SET").arg(key).arg(value).query::<()>(c)
    })
}

/// `redis.delete(key, conn, timeout)` → có xoá được key không.
pub fn delete(key: &str, conn: &str, timeout: Duration) -> FlowResult<bool> {
    with_conn("redis.delete", conn, timeout, |c| {
        redis::cmd("DEL").arg(key).query::<i64>(c).map(|n| n > 0)
    })
}

/// `redis.incr(key, by, ttl, conn, timeout)` — tăng nguyên tử; đặt TTL **chỉ khi key chưa có TTL**
/// (`EXPIRE ... NX`, cần Redis ≥ 7.0) nên cửa sổ rate-limit không bị kéo dài mỗi lần gọi.
pub fn incr(key: &str, by: i64, ttl: Duration, conn: &str, timeout: Duration) -> FlowResult<i64> {
    let ms = ttl_ms("redis.incr", ttl)?;
    with_conn("redis.incr", conn, timeout, |c| {
        let (value, _): (i64, i64) = redis::pipe()
            .atomic()
            .cmd("INCRBY")
            .arg(key)
            .arg(by)
            .cmd("PEXPIRE")
            .arg(key)
            .arg(ms)
            .arg("NX")
            .query(c)?;
        Ok(value)
    })
}

/// `redis.get_bytes(key, conn, timeout)`.
pub fn get_bytes(key: &str, conn: &str, timeout: Duration) -> FlowResult<Option<Vec<u8>>> {
    with_conn("redis.get_bytes", conn, timeout, |c| {
        redis::cmd("GET").arg(key).query::<Option<Vec<u8>>>(c)
    })
}

/// `redis.set_bytes(key, value, ttl, conn, timeout)`.
pub fn set_bytes(
    key: &str,
    value: &[u8],
    ttl: Duration,
    conn: &str,
    timeout: Duration,
) -> FlowResult<()> {
    let ms = ttl_ms("redis.set_bytes", ttl)?;
    with_conn("redis.set_bytes", conn, timeout, |c| {
        redis::cmd("SET")
            .arg(key)
            .arg(value)
            .arg("PX")
            .arg(ms)
            .query::<()>(c)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_from_url_uses_text_and_default_port() {
        let (scope, host, port) =
            parse_authority("redis://:secret@cache.internal/0").unwrap_or_else(|| panic!("parse"));
        assert_eq!(scope, "cache.internal:6379");
        assert_eq!(host, "cache.internal");
        assert_eq!(port, 6379);
        let (scope, _, _) =
            parse_authority("rediss://u:p@cache.internal:6380").unwrap_or_else(|| panic!("parse"));
        assert_eq!(scope, "cache.internal:6380");
    }

    #[test]
    fn scope_never_contains_credentials() {
        let (scope, _, _) = parse_authority("redis://default:hunter2@cache.internal:6379/1")
            .unwrap_or_else(|| panic!("parse"));
        assert!(!scope.contains("hunter2") && !scope.contains("default"));
    }

    #[test]
    fn ipv6_is_bracketed() {
        let (scope, host, _) =
            parse_authority("redis://[::1]:6379").unwrap_or_else(|| panic!("parse"));
        assert_eq!(scope, "[::1]:6379");
        assert!(is_loopback(&host));
        let (scope, _, port) = parse_authority("redis://[::1]").unwrap_or_else(|| panic!("parse"));
        assert_eq!((scope.as_str(), port), ("[::1]:6379", 6379));
    }

    #[test]
    fn bad_urls_are_rejected() {
        assert!(parse_authority("cache.internal:6379").is_none());
        assert!(parse_authority("redis://").is_none());
        assert!(parse_authority("redis://h:notaport").is_none());
    }

    #[test]
    fn authority_rejects_fragment() {
        assert!(parse_authority("redis://attacker#@cache.internal").is_none());
        assert!(parse_authority("redis://cache.internal:6379/0#x").is_none());
    }

    #[test]
    fn tls_param_overrides_scheme() {
        assert_eq!(
            with_scheme("redis://h:1/0", true).as_deref(),
            Some("rediss://h:1/0")
        );
        assert_eq!(
            with_scheme("rediss://h:1", false).as_deref(),
            Some("redis://h:1")
        );
    }

    #[test]
    fn ttl_below_one_second_is_rejected() {
        let e = ttl_ms("redis.set", Duration::from_millis(999)).expect_err("quá ngắn");
        assert_eq!(e.code, "E4005");
        assert_eq!(ttl_ms("redis.set", Duration::from_secs(2)).ok(), Some(2000));
    }

    /// Metric công khai của backend redis: đúng tên, đúng nhãn, nhãn `conn` được sanitize
    /// (`specs/observability.md` §3). `lock_wait_us` đổi sang giây khi xuất.
    #[test]
    fn metric_schema_is_stable() {
        let conn = Conn {
            reconnects: AtomicU64::new(3),
            inflight: AtomicI64::new(2),
            lock_wait_us: AtomicU64::new(1_500_000),
            client: Client::open("redis://127.0.0.1:1/0").expect("URL hợp lệ"),
            connect_timeout: Duration::from_secs(1),
            extra_slots: 0,
            extra_in_use: AtomicUsize::new(0),
            idle: Mutex::new(Vec::new()),
            state: Mutex::new(Live {
                conn: None,
                dead: false,
            }),
        };
        let text = conn_text("a\"b\nc", &conn);
        assert!(
            text.contains("flow_db_inflight{backend=\"redis\",conn=\"a_b_c\"} 2"),
            "{text}"
        );
        assert!(
            text.contains("flow_db_lock_wait_seconds_total{backend=\"redis\",conn=\"a_b_c\"} 1.5"),
            "{text}"
        );
        assert!(
            text.contains("flow_db_reconnects_total{backend=\"redis\",conn=\"a_b_c\"} 3"),
            "{text}"
        );
        assert!(
            !text.contains("a\"b"),
            "nhãn conn phải được sanitize: {text}"
        );
    }

    /// Bench **opt-in** (mục 7 bước 1 của `docs/toiuu202612121.md`): đo tranh chấp mutex của backend redis để
    /// quyết định có đáng chuyển sang `MultiplexedConnection` hay không.
    ///
    /// ```text
    /// FLOW_TEST_REDIS_URL=redis://127.0.0.1:6379 cargo test -p flow-std --features db-redis --release \
    ///   --lib redis::tests::bench_lock_contention -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "bench cần Redis thật (FLOW_TEST_REDIS_URL)"]
    fn bench_lock_contention() {
        const OP: &str = "redis.get";
        const LANES: usize = 16;
        const PER_LANE: usize = 200;
        let Ok(url) = std::env::var("FLOW_TEST_REDIS_URL") else {
            panic!("đặt FLOW_TEST_REDIS_URL");
        };
        connect(&url, "bench", "disable", Duration::from_secs(5), 1)
            .unwrap_or_else(|e| panic!("connect: {}", e.message));
        set_forever("bench:k", "v", "bench", Duration::from_secs(5))
            .unwrap_or_else(|e| panic!("set: {}", e.message));
        let total = LANES * PER_LANE;

        let read_lock = || {
            lookup(OP, "bench")
                .map(|c| c.lock_wait_us.load(Ordering::Acquire))
                .unwrap_or(0)
        };
        let before = read_lock();
        let seq_started = Instant::now();
        for _ in 0..total {
            let v = get("bench:k", "bench", Duration::from_secs(5))
                .unwrap_or_else(|e| panic!("{}", e.message));
            std::hint::black_box(v);
        }
        let seq = seq_started.elapsed();
        let seq_lock = read_lock() - before;

        let before = read_lock();
        let par_started = Instant::now();
        std::thread::scope(|scope| {
            for _ in 0..LANES {
                scope.spawn(|| {
                    for _ in 0..PER_LANE {
                        let v = get("bench:k", "bench", Duration::from_secs(5))
                            .unwrap_or_else(|e| panic!("{}", e.message));
                        std::hint::black_box(v);
                    }
                });
            }
        });
        let par = par_started.elapsed();
        let par_lock = read_lock() - before;

        let per = |d: Duration| d.as_secs_f64() * 1e6 / total as f64;
        // `lock_us` cộng dồn **qua mọi luồng** nên có thể lớn hơn thời gian thực. Chia cho số lệnh để ra
        // thời gian chờ trung bình của một lệnh, rồi so với độ dài một lệnh trên một luồng.
        let wait_per_op = |lock_us: u64| lock_us as f64 / total as f64;
        let share = |lock_us: u64, per_thread_op_us: f64| {
            if per_thread_op_us <= 0.0 {
                0.0
            } else {
                wait_per_op(lock_us) / per_thread_op_us * 100.0
            }
        };
        let seq_op = seq.as_secs_f64() * 1e6 / total as f64;
        let par_op = par.as_secs_f64() * 1e6 / PER_LANE as f64;
        println!("redis {total} lệnh 'get' (tuần tự 1 luồng vs {LANES} luồng song song):");
        println!(
            "  tuần tự : {:.2} µs/lệnh, chờ mutex {:.1} µs ({:.0}%)",
            seq_op,
            wait_per_op(seq_lock),
            share(seq_lock, seq_op)
        );
        println!(
            "  {LANES} luồng: {:.2} µs/lệnh (gộp), một lệnh {:.0} µs, chờ mutex {:.1} µs ({:.0}%)",
            per(par),
            par_op,
            wait_per_op(par_lock),
            share(par_lock, par_op)
        );
        println!(
            "  tăng tốc song song: {:.2}× (1,00× = thuần tuần tự, tức mutex là nút nghẽn)",
            seq.as_secs_f64() / par.as_secs_f64()
        );
    }

    /// Bench **opt-in** để chọn phương án cho mục 7 bước 2 (`docs/toiuu202612121.md`): trần của việc dùng
    /// **nhiều kết nối đồng bộ** (không thêm dependency) so với hiện tại (một kết nối + mutex).
    ///
    /// Mỗi luồng mở một `redis::Connection` riêng rồi chạy cùng số lệnh. Con số này là **cận trên** của
    /// phương án `max_connections` — không phải bản thân phương án đó (chưa có code).
    ///
    /// ```text
    /// FLOW_TEST_REDIS_URL=redis://127.0.0.1:6379 cargo test -p flow-std --features db-redis --release \
    ///   --lib redis::tests::bench_multi_connection_ceiling -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "bench cần Redis thật (FLOW_TEST_REDIS_URL)"]
    fn bench_multi_connection_ceiling() {
        const LANES: usize = 16;
        const PER_LANE: usize = 200;
        let Ok(url) = std::env::var("FLOW_TEST_REDIS_URL") else {
            panic!("đặt FLOW_TEST_REDIS_URL");
        };
        let total = LANES * PER_LANE;

        // Mốc hiện tại: một kết nối + mutex (đường thật của `redis.get`).
        connect(&url, "bench", "disable", Duration::from_secs(5), 1)
            .unwrap_or_else(|e| panic!("connect: {}", e.message));
        set_forever("bench:k", "v", "bench", Duration::from_secs(5))
            .unwrap_or_else(|e| panic!("set: {}", e.message));
        let cur_started = Instant::now();
        std::thread::scope(|scope| {
            for _ in 0..LANES {
                scope.spawn(|| {
                    for _ in 0..PER_LANE {
                        let v = get("bench:k", "bench", Duration::from_secs(5))
                            .unwrap_or_else(|e| panic!("{}", e.message));
                        std::hint::black_box(v);
                    }
                });
            }
        });
        let current = cur_started.elapsed();

        // Cận trên: mỗi luồng một kết nối riêng.
        let many_started = Instant::now();
        std::thread::scope(|scope| {
            for _ in 0..LANES {
                let url = url.clone();
                scope.spawn(move || {
                    let client = Client::open(url.as_str()).unwrap_or_else(|e| panic!("{e}"));
                    let mut conn = client.get_connection().unwrap_or_else(|e| panic!("{e}"));
                    for _ in 0..PER_LANE {
                        let v: String = redis::cmd("GET")
                            .arg("bench:k")
                            .query(&mut conn)
                            .unwrap_or_else(|e| panic!("{e}"));
                        std::hint::black_box(v);
                    }
                });
            }
        });
        let many = many_started.elapsed();

        let per = |d: Duration| d.as_secs_f64() * 1e6 / total as f64;
        println!("redis {total} lệnh 'get' với {LANES} luồng:");
        println!(
            "  hiện tại (1 kết nối + mutex): {:.2} µs/lệnh (gộp)",
            per(current)
        );

        // Đường thật sau khi có `max_connections`: cùng workload, qua `redis.get`.
        connect(
            &url,
            "bench-pool",
            "disable",
            Duration::from_secs(5),
            i64::try_from(LANES).unwrap_or(16),
        )
        .unwrap_or_else(|e| panic!("connect pool: {}", e.message));
        set_forever("bench:k", "v", "bench-pool", Duration::from_secs(5))
            .unwrap_or_else(|e| panic!("set: {}", e.message));
        let pool_started = Instant::now();
        std::thread::scope(|scope| {
            for _ in 0..LANES {
                scope.spawn(|| {
                    for _ in 0..PER_LANE {
                        let v = get("bench:k", "bench-pool", Duration::from_secs(5))
                            .unwrap_or_else(|e| panic!("{}", e.message));
                        std::hint::black_box(v);
                    }
                });
            }
        });
        let pooled = pool_started.elapsed();
        println!(
            "  max_connections={LANES} (đã làm)  : {:.2} µs/lệnh (gộp)",
            per(pooled)
        );
        println!(
            "  {LANES} kết nối riêng (trần)     : {:.2} µs/lệnh (gộp)",
            per(many)
        );
        println!(
            "  lợi ích thật của max_connections: {:.2}× (trần {:.2}×)",
            current.as_secs_f64() / pooled.as_secs_f64(),
            current.as_secs_f64() / many.as_secs_f64()
        );
    }
}
