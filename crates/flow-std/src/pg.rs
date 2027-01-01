//! `pg` — PostgreSQL. Chữ ký khớp `registry/pg.toml`; thiết kế ở `specs/db.md` và
//! `docs/astrareview.md` §5.
//!
//! - Kết nối **đặt tên**, do runtime giữ như infra service (không pool ở vòng đầu): một client
//!   `tokio-postgres` dùng chung cho mỗi tên, pipeline nhiều query đồng thời trên một kết nối.
//! - API **đồng bộ** với người gọi: future chạy trên runtime tokio chung của Flow và
//!   người gọi chờ qua kênh — nhờ vậy gọi được từ thread thường lẫn từ worker async mà không panic
//!   "runtime trong runtime".
//! - TLS mặc định bắt buộc (`tls = "require"`, kiểm chứng chỉ theo hostname); `"disable"` chỉ cho
//!   loopback. Không có chế độ "TLS nhưng không kiểm chứng chỉ".
//! - Thông điệp lỗi **không** chứa URL, mật khẩu hay giá trị tham số.

use std::collections::BTreeMap;
use std::future::Future;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use flow_core::runtime::{self, DrainOutcome, Service, ServiceHealth, ServiceKind};
use flow_core::{FlowError, FlowResult};
use futures_util::StreamExt;
use tokio_postgres::config::Host;
use tokio_postgres::config::SslMode;
use tokio_postgres::tls::{MakeTlsConnect, TlsConnect};
use tokio_postgres::types::{to_sql_checked, IsNull, Kind, ToSql, Type};
use tokio_postgres::{Client, Config, NoTls, Row, Socket, Statement};
use tokio_postgres_rustls::MakeRustlsConnect;

use crate::sql::{SqlCell, SqlRow, SqlValue};

const DEFAULT_PORT: u16 = 5432;

// ------------------------------------------------------------------ lỗi

fn err(code: &str, op: &str, message: impl Into<String>, retryable: bool) -> FlowError {
    let mut e = FlowError::new(code, message);
    e.operation = op.to_string();
    e.retryable = retryable;
    e
}

/// Ánh xạ lỗi driver → mã Flow (docs/astrareview.md §5.4). Không đưa URL/giá trị tham số vào message.
fn map_error(op: &str, error: &tokio_postgres::Error) -> FlowError {
    if let Some(db) = error.as_db_error() {
        let state = db.code().code();
        if state == "40001" || state == "40P01" {
            return err(
                "E4018",
                op,
                format!("{op}: xung đột serialize/deadlock (SQLSTATE {state})"),
                true,
            );
        }
        if state.starts_with("28") || state == "42501" {
            return err(
                "E4016",
                op,
                format!("{op}: sai xác thực hoặc không đủ quyền (SQLSTATE {state})"),
                false,
            );
        }
        if state.starts_with("23") {
            let name = db.constraint().unwrap_or("?");
            return err(
                "E4017",
                op,
                format!("{op}: vi phạm ràng buộc '{name}' (SQLSTATE {state})"),
                false,
            );
        }
        // Lớp 22 (data exception) hay kèm giá trị trong message server → chỉ báo SQLSTATE.
        if state.starts_with("22") {
            return err(
                "E4001",
                op,
                format!("{op}: dữ liệu không hợp lệ (SQLSTATE {state})"),
                false,
            );
        }
        return err(
            "E4001",
            op,
            format!("{op}: {} (SQLSTATE {state})", db.message()),
            false,
        );
    }
    if error.is_closed() {
        return err(
            "E4003",
            op,
            format!("{op}: kết nối tới PostgreSQL đã đóng"),
            true,
        );
    }
    err(
        "E4001",
        op,
        format!("{op}: lỗi driver ({})", error_kind(error)),
        false,
    )
}

/// Phân loại thô theo `kind` của `Debug`, **không** in `Display` của lỗi (có thể chứa chi tiết kết nối).
fn error_kind(error: &tokio_postgres::Error) -> &'static str {
    let text = format!("{error:?}");
    for (needle, label) in [
        ("kind: Connect", "không mở được kết nối"),
        ("kind: Tls", "tls"),
        ("kind: Io", "io"),
        ("kind: Parse", "parse"),
        ("kind: ToSql", "kiểu dữ liệu"),
        ("kind: FromSql", "kiểu dữ liệu"),
        ("kind: Config", "cấu hình"),
        ("kind: Authentication", "xác thực"),
        ("kind: Closed", "đã đóng"),
        ("kind: Timeout", "quá hạn"),
    ] {
        if text.contains(needle) {
            return label;
        }
    }
    "khác"
}

// ------------------------------------------------------------------ tham số

/// Bọc `SqlValue` để thích ứng với kiểu mà server suy ra cho `$n` (int2/int4/int8, float4/8, …).
#[derive(Debug)]
struct Param<'a>(&'a SqlValue);

fn convert_err(message: &str) -> Box<dyn std::error::Error + Sync + Send> {
    message.to_string().into()
}

impl ToSql for Param<'_> {
    fn to_sql(
        &self,
        ty: &Type,
        out: &mut tokio_postgres::types::private::BytesMut,
    ) -> Result<IsNull, Box<dyn std::error::Error + Sync + Send>> {
        match self.0 {
            SqlValue::Null => Ok(IsNull::Yes),
            SqlValue::Int(v) => match *ty {
                Type::INT2 => i16::try_from(*v)
                    .map_err(|_| convert_err("int ngoài khoảng int2"))?
                    .to_sql(ty, out),
                Type::INT4 => i32::try_from(*v)
                    .map_err(|_| convert_err("int ngoài khoảng int4"))?
                    .to_sql(ty, out),
                Type::INT8 => v.to_sql(ty, out),
                Type::FLOAT4 => (*v as f32).to_sql(ty, out),
                Type::FLOAT8 => (*v as f64).to_sql(ty, out),
                _ => Err(convert_err("tham số int không khớp kiểu cột")),
            },
            SqlValue::Float(v) => match *ty {
                Type::FLOAT4 => (*v as f32).to_sql(ty, out),
                Type::FLOAT8 => v.to_sql(ty, out),
                _ => Err(convert_err("tham số float không khớp kiểu cột")),
            },
            SqlValue::Text(v) => v.to_sql(ty, out),
            SqlValue::Bool(v) => v.to_sql(ty, out),
            SqlValue::Bytes(v) => v.to_sql(ty, out),
            SqlValue::IntList(v) => match ty.kind() {
                Kind::Array(inner) => match *inner {
                    Type::INT2 => v
                        .iter()
                        .map(|n| {
                            i16::try_from(*n).map_err(|_| convert_err("int ngoài khoảng int2"))
                        })
                        .collect::<Result<Vec<_>, _>>()?
                        .to_sql(ty, out),
                    Type::INT4 => v
                        .iter()
                        .map(|n| {
                            i32::try_from(*n).map_err(|_| convert_err("int ngoài khoảng int4"))
                        })
                        .collect::<Result<Vec<_>, _>>()?
                        .to_sql(ty, out),
                    Type::INT8 => v.to_sql(ty, out),
                    _ => Err(convert_err("tham số int_list cần cột mảng số nguyên")),
                },
                _ => Err(convert_err("tham số int_list cần cột mảng")),
            },
            SqlValue::TextList(v) => v.to_sql(ty, out),
        }
    }

    fn accepts(_ty: &Type) -> bool {
        true
    }

    to_sql_checked!();
}

// ------------------------------------------------------------------ hàng

fn cell_of(row: &Row, index: usize) -> SqlCell {
    let ty = row.columns()[index].type_();
    macro_rules! get {
        ($t:ty, $wrap:expr) => {
            match row.try_get::<_, Option<$t>>(index) {
                Ok(Some(v)) => $wrap(v),
                Ok(None) => SqlCell::Null,
                Err(_) => SqlCell::Unsupported(ty.name().to_string()),
            }
        };
    }
    match *ty {
        Type::BOOL => get!(bool, SqlCell::Bool),
        Type::INT2 => get!(i16, |v| SqlCell::Int(i64::from(v))),
        Type::INT4 => get!(i32, |v| SqlCell::Int(i64::from(v))),
        Type::INT8 => get!(i64, SqlCell::Int),
        Type::FLOAT4 => get!(f32, |v| SqlCell::Float(f64::from(v))),
        Type::FLOAT8 => get!(f64, SqlCell::Float),
        Type::TEXT | Type::VARCHAR | Type::BPCHAR | Type::NAME => get!(String, SqlCell::Text),
        Type::BYTEA => get!(Vec<u8>, SqlCell::Bytes),
        _ => SqlCell::Unsupported(ty.name().to_string()),
    }
}

fn row_of(row: &Row) -> SqlRow {
    SqlRow {
        columns: row
            .columns()
            .iter()
            .enumerate()
            .map(|(i, c)| (c.name().to_string(), cell_of(row, i)))
            .collect(),
    }
}

// ------------------------------------------------------------------ kết nối

#[derive(Clone)]
enum Connector {
    Plain,
    Tls(MakeRustlsConnect),
}

impl Connector {
    fn tls() -> FlowResult<Self> {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        // Provider `ring` mặc định chưa có nhóm trao đổi khoá hậu lượng tử (rustls đánh dấu deprecated);
        // Postgres không cần, nên chấp nhận để khỏi kéo thêm aws-lc-rs.
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|_| {
                err(
                    "E4003",
                    "pg.connect",
                    "pg.connect: không dựng được cấu hình TLS",
                    false,
                )
            })?
            .with_root_certificates(roots)
            .with_no_client_auth();
        Ok(Connector::Tls(MakeRustlsConnect::new(config)))
    }
}

async fn open_with<T>(
    config: &Config,
    tls: T,
    dead: Arc<AtomicBool>,
) -> Result<Client, tokio_postgres::Error>
where
    T: MakeTlsConnect<Socket> + Send + 'static,
    T::Stream: Send,
    T::TlsConnect: Send,
    <T::TlsConnect as TlsConnect<Socket>>::Future: Send,
{
    let (client, connection) = config.connect(tls).await?;
    tokio::spawn(async move {
        let _ = connection.await;
        dead.store(true, Ordering::Release);
    });
    Ok(client)
}

async fn open(
    config: &Config,
    connector: &Connector,
    dead: Arc<AtomicBool>,
) -> Result<Client, tokio_postgres::Error> {
    match connector {
        Connector::Plain => open_with(config, NoTls, dead).await,
        Connector::Tls(tls) => open_with(config, tls.clone(), dead).await,
    }
}

async fn cancel(client: &Client, connector: &Connector) {
    let token = client.cancel_token();
    // Cancel là best-effort: chặn 5 s để server/cancel request treo không giữ worker mãi.
    let _ = tokio::time::timeout(Duration::from_secs(5), async {
        match connector {
            Connector::Plain => token.cancel_query(NoTls).await,
            Connector::Tls(tls) => token.cancel_query(tls.clone()).await,
        }
    })
    .await;
}

/// Số đo kết nối (specs/observability.md §3.1): dữ liệu để quyết định có cần pool hay không.
#[derive(Default)]
struct Stats {
    inflight: AtomicI64,
    tx_open: AtomicI64,
    tx_waits: AtomicU64,
    tx_wait_timeouts: AtomicU64,
    tx_reused: AtomicU64,
    borrows: AtomicU64,
    grown: AtomicU64,
    grow_failures: AtomicU64,
    idle_closed: AtomicU64,
    reconnects: AtomicU64,
}

/// Giữ `inflight` tăng trong suốt một câu lệnh, kể cả khi lỗi/panic.
struct InFlight(Arc<Stats>);

impl InFlight {
    fn new(stats: &Arc<Stats>) -> Self {
        stats.inflight.fetch_add(1, Ordering::AcqRel);
        InFlight(stats.clone())
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        self.0.inflight.fetch_sub(1, Ordering::AcqRel);
    }
}

/// FNV-1a 64 bit của câu SQL (literal trong source nhờ luật E2020) — nhóm trace theo câu lệnh mà không
/// lộ dữ liệu. Chỉ nằm trong **span**, không làm label metric.
fn stmt_hash(sql: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in sql.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Từ khoá đầu của câu SQL (SELECT/INSERT/…), tối đa 12 chữ cái; không bao giờ chứa dữ liệu.
fn sql_op(sql: &str) -> String {
    sql.trim_start()
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .take(12)
        .collect::<String>()
        .to_ascii_uppercase()
}

fn note_statement(conn: &str, sql: &str) {
    flow_core::obs::note_api("conn", conn);
    flow_core::obs::note_api("op", sql_op(sql));
    flow_core::obs::note_api("stmt", stmt_hash(sql));
}

fn label(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Metric kết nối dạng Prometheus (nối vào `/metrics` của `obs_http`). Nhãn chỉ gồm tên kết nối.
pub fn metrics_text() -> String {
    let mut out = String::new();
    let all = conns();
    if all.is_empty() {
        return out;
    }
    out.push_str("# TYPE flow_db_inflight gauge\n# TYPE flow_db_transactions_open gauge\n");
    out.push_str("# TYPE flow_db_transaction_waits_total counter\n# TYPE flow_db_transaction_wait_timeouts_total counter\n");
    out.push_str("# TYPE flow_db_transaction_reuses_total counter\n# TYPE flow_db_query_borrows_total counter\n# TYPE flow_db_connections_grown_total counter\n# TYPE flow_db_connections_grow_failures_total counter\n# TYPE flow_db_idle_closed_total counter\n");
    for (name, conn) in all.iter() {
        out.push_str(&stats_text(name, &conn.stats));
    }
    out
}

/// Phần thân metric của **một** kết nối (tách ra để unit test được mà không cần server thật).
fn stats_text(name: &str, st: &Stats) -> String {
    let l = label(name);
    let mut out = String::new();
    out.push_str(&format!(
        "flow_db_inflight{{backend=\"postgres\",conn=\"{l}\"}} {}\n",
        st.inflight.load(Ordering::Acquire)
    ));
    out.push_str(&format!(
        "flow_db_transactions_open{{backend=\"postgres\",conn=\"{l}\"}} {}\n",
        st.tx_open.load(Ordering::Acquire)
    ));
    out.push_str(&format!(
        "flow_db_transaction_waits_total{{backend=\"postgres\",conn=\"{l}\"}} {}\n",
        st.tx_waits.load(Ordering::Acquire)
    ));
    out.push_str(&format!(
        "flow_db_transaction_wait_timeouts_total{{backend=\"postgres\",conn=\"{l}\"}} {}\n",
        st.tx_wait_timeouts.load(Ordering::Acquire)
    ));
    out.push_str(&format!(
        "flow_db_transaction_reuses_total{{backend=\"postgres\",conn=\"{l}\"}} {}\n",
        st.tx_reused.load(Ordering::Acquire)
    ));
    out.push_str(&format!(
        "flow_db_query_borrows_total{{backend=\"postgres\",conn=\"{l}\"}} {}\n",
        st.borrows.load(Ordering::Acquire)
    ));
    out.push_str(&format!(
        "flow_db_connections_grown_total{{backend=\"postgres\",conn=\"{l}\"}} {}\n",
        st.grown.load(Ordering::Acquire)
    ));
    out.push_str(&format!(
        "flow_db_connections_grow_failures_total{{backend=\"postgres\",conn=\"{l}\"}} {}\n",
        st.grow_failures.load(Ordering::Acquire)
    ));
    out.push_str(&format!(
        "flow_db_idle_closed_total{{backend=\"postgres\",conn=\"{l}\"}} {}\n",
        st.idle_closed.load(Ordering::Acquire)
    ));
    out.push_str(&format!(
        "flow_db_reconnects_total{{backend=\"postgres\",conn=\"{l}\"}} {}\n",
        st.reconnects.load(Ordering::Acquire)
    ));
    out
}

struct Conn {
    config: Config,
    connector: Connector,
    connect_timeout: Duration,
    /// Suất transaction đồng thời (`max_transactions`); mỗi transaction một kết nối riêng.
    slots: Arc<tokio::sync::Semaphore>,
    acquire_timeout: Duration,
    slots_max: usize,
    stats: Arc<Stats>,
    state: tokio::sync::Mutex<Live>,
    /// Kết nối riêng của transaction đã xong, sạch (`DISCARD ALL`), chờ dùng lại; tối đa `max_transactions`.
    idle: Mutex<Vec<IdleConn>>,
    /// Kết nối rảnh quá tuổi này thì bỏ. `Duration::ZERO` = không bao giờ bỏ theo tuổi (hành vi cũ).
    idle_timeout: Duration,
    /// Số lệnh `pg.query/execute` đang chạy trên client dùng chung (để biết khi nào nên mượn kết nối rảnh).
    shared_busy: AtomicI64,
    /// Shared client chỉ chạy một lệnh tại một thời điểm; tránh cancel muộn chạm sibling query.
    shared_gate: tokio::sync::Mutex<()>,
    /// Chỉ trong test: số lệnh đang ở trong `shared_gate` và mức cao nhất từng thấy (bất biến: ≤ 1).
    #[cfg(test)]
    shared_now: AtomicI64,
    #[cfg(test)]
    shared_peak: AtomicI64,
    /// Đang mở thêm một kết nối rảnh ở nền (chỉ một việc nở cùng lúc).
    growing: AtomicBool,
}

struct Live {
    client: Arc<Client>,
    dead: Arc<AtomicBool>,
    /// Statement đã `prepare` trên **client này** (mất khi nối lại). Key = câu SQL — là literal trong
    /// source nhờ luật E2020 nên số câu khác nhau bị chặn bởi source, không phụ thuộc dữ liệu.
    stmts: Arc<StmtCache>,
}

/// Số statement tối đa giữ cho một kết nối; đầy thì xoá hết (đơn giản, không LRU).
const STMT_CACHE_MAX: usize = 256;

#[derive(Default)]
struct StmtCache(Mutex<BTreeMap<String, Statement>>);

impl StmtCache {
    fn get(&self, sql: &str) -> Option<Statement> {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(sql)
            .cloned()
    }
    fn put(&self, sql: &str, stmt: Statement) {
        let mut map = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if map.len() >= STMT_CACHE_MAX {
            map.clear();
        }
        map.insert(sql.to_string(), stmt);
    }
    fn forget(&self, sql: &str) {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).remove(sql);
    }
}

/// Kết nối rảnh giữ lại sau một transaction để transaction sau khỏi mở TCP + xác thực lại.
struct IdleConn {
    client: Arc<Client>,
    dead: Arc<AtomicBool>,
    stmts: Arc<StmtCache>,
    /// Lúc vào hàng rảnh; quá `idle_timeout` thì bỏ (trả slot `max_connections` lại cho server).
    since: Instant,
}

impl Conn {
    /// Client đang sống; nếu kết nối đã chết thì nối lại **một** lần.
    async fn client(&self, op: &str) -> FlowResult<(Arc<Client>, Arc<AtomicBool>, Arc<StmtCache>)> {
        let mut live = self.state.lock().await;
        if live.dead.load(Ordering::Acquire) || live.client.is_closed() {
            // A timeout sent an asynchronous cancel. Prefer a clean idle connection so a late
            // cancel cannot reach the replacement client; the retired client is never reused.
            if let Some(idle) = pop_idle(self) {
                *live = Live {
                    client: idle.client,
                    dead: idle.dead,
                    stmts: idle.stmts,
                };
                self.stats.tx_reused.fetch_add(1, Ordering::Relaxed);
            } else {
                let dead = Arc::new(AtomicBool::new(false));
                let client = tokio::time::timeout(
                    self.connect_timeout,
                    open(&self.config, &self.connector, dead.clone()),
                )
                .await
                .map_err(|_| err("E4003", op, format!("{op}: kết nối lại quá hạn"), true))?
                .map_err(|e| {
                    err(
                        "E4003",
                        op,
                        format!("{op}: không kết nối lại được ({})", error_kind(&e)),
                        true,
                    )
                })?;
                *live = Live {
                    client: Arc::new(client),
                    dead,
                    stmts: Arc::new(StmtCache::default()),
                };
                self.stats.reconnects.fetch_add(1, Ordering::Relaxed);
            }
        }
        Ok((live.client.clone(), live.dead.clone(), live.stmts.clone()))
    }
}

static CONNS: Mutex<BTreeMap<String, Arc<Conn>>> = Mutex::new(BTreeMap::new());
static REGISTERED: AtomicBool = AtomicBool::new(false);

fn conns() -> std::sync::MutexGuard<'static, BTreeMap<String, Arc<Conn>>> {
    CONNS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn pg_runtime() -> tokio::runtime::Handle {
    flow_core::runtime::runtime_handle()
}

/// Chạy future trên runtime chung và chờ kết quả bằng kênh std.
fn run<T: Send + 'static>(
    op: &str,
    fut: impl Future<Output = FlowResult<T>> + Send + 'static,
) -> FlowResult<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    pg_runtime().spawn(async move {
        let _ = tx.send(fut.await);
    });
    rx.recv().map_err(|_| {
        err(
            "E4001",
            op,
            format!("{op}: tác vụ nền kết thúc đột ngột"),
            false,
        )
    })?
}

// ------------------------------------------------------------------ service

struct PgService;

impl Service for PgService {
    fn name(&self) -> &str {
        "pg"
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
            .filter(|(_, c)| {
                c.state
                    .try_lock()
                    .map(|l| l.dead.load(Ordering::Acquire) || l.client.is_closed())
                    .unwrap_or(false)
            })
            .map(|(name, _)| name.clone())
            .collect();
        if dead.is_empty() {
            ServiceHealth::Healthy
        } else {
            ServiceHealth::Degraded(format!("kết nối pg đã đóng: {}", dead.join(",")))
        }
    }
    fn request_stop(&self) {}
    fn drain(&self, _deadline: std::time::Instant) -> DrainOutcome {
        // Bỏ tham chiếu để client/kết nối tự đóng; chạy **sau** khi HTTP/job đã drain.
        conns().clear();
        DrainOutcome::Done
    }
}

fn register_service() -> FlowResult<()> {
    if let Some(current) = runtime::current() {
        if current.registry_closed() {
            return Err(err(
                "E4010",
                "pg.connect",
                "pg.connect: không mở kết nối mới sau khi đã ready()",
                false,
            ));
        }
    }
    if REGISTERED.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    if let Some(current) = runtime::current() {
        if let Err(e) = current.register(Arc::new(PgService)) {
            REGISTERED.store(false, Ordering::Release);
            let mut out = e;
            out.operation = "pg.connect".to_string();
            return Err(out);
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ URL / capability / TLS

/// `host:port` **như viết trong URL** (điền port mặc định), IPv6 trong ngoặc vuông.
pub(crate) fn scope_value(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

pub(crate) fn is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false)
}

fn parse_target(url: &str) -> FlowResult<(Config, String, bool)> {
    let config: Config = url.parse().map_err(|_| {
        err(
            "E4005",
            "pg.connect",
            "pg.connect: URL kết nối không hợp lệ",
            false,
        )
    })?;
    let host =
        match config.get_hosts() {
            [Host::Tcp(host)] => host.clone(),
            _ => return Err(err(
                "E4005",
                "pg.connect",
                "pg.connect: URL phải có đúng một host TCP (không socket unix, không nhiều host)",
                false,
            )),
        };
    let port = config.get_ports().first().copied().unwrap_or(DEFAULT_PORT);
    let loopback = is_loopback(&host);
    Ok((config, scope_value(&host, port), loopback))
}

// ------------------------------------------------------------------ API

/// `pg.connect(url, name, tls, max_transactions, connect_timeout, acquire_timeout, idle_timeout)`.
#[allow(clippy::too_many_arguments)] // chữ ký khớp registry/pg.toml
pub fn connect(
    url: &str,
    name: &str,
    tls: &str,
    max_transactions: i64,
    connect_timeout: Duration,
    acquire_timeout: Duration,
    idle_timeout: Duration,
) -> FlowResult<()> {
    let (mut config, scope, loopback) = parse_target(url)?;
    if !flow_core::grants::allows("db.postgres", &scope) {
        return Err(err(
            "E3002",
            "pg.connect",
            format!("db.postgres: '{scope}' chưa được cấp trong Flow.toml"),
            false,
        ));
    }
    let connector = match tls {
        "require" => Connector::tls()?,
        "disable" => {
            if !loopback {
                return Err(err(
                    "E4005",
                    "pg.connect",
                    format!("pg.connect: tls = \"disable\" chỉ cho loopback, '{scope}' thì không"),
                    false,
                ));
            }
            Connector::Plain
        }
        _ => {
            return Err(err(
                "E4005",
                "pg.connect",
                "pg.connect: tls phải là \"require\" hoặc \"disable\"",
                false,
            ));
        }
    };
    // Ghi đè `sslmode` trong URL: mặc định của driver là `prefer` (rơi về plaintext nếu server không
    // có TLS) — đúng thứ `tls = "require"` phải chặn. Tham số `tls` là nguồn duy nhất.
    config.ssl_mode(if tls == "require" {
        SslMode::Require
    } else {
        SslMode::Disable
    });
    if conns().contains_key(name) {
        return Err(err(
            "E4010",
            "pg.connect",
            format!("pg.connect: kết nối '{name}' đã tồn tại"),
            false,
        ));
    }
    register_service()?;
    let dead = Arc::new(AtomicBool::new(false));
    let (cfg2, conn2, dead2) = (config.clone(), connector.clone(), dead.clone());
    let client = run("pg.connect", async move {
        tokio::time::timeout(connect_timeout, open(&cfg2, &conn2, dead2))
            .await
            .map_err(|_| err("E4002", "pg.connect", "pg.connect: quá hạn kết nối", true))?
            .map_err(|e| match e.as_db_error() {
                Some(_) => map_error("pg.connect", &e),
                None => err(
                    "E4003",
                    "pg.connect",
                    format!("pg.connect: không kết nối được ({})", error_kind(&e)),
                    true,
                ),
            })
    })?;
    let slots_max = usize::try_from(max_transactions.clamp(1, 64)).unwrap_or(4);
    let conn = Arc::new(Conn {
        config,
        connector,
        connect_timeout,
        slots: Arc::new(tokio::sync::Semaphore::new(slots_max)),
        slots_max,
        acquire_timeout,
        stats: Arc::new(Stats::default()),
        state: tokio::sync::Mutex::new(Live {
            client: Arc::new(client),
            dead,
            stmts: Arc::new(StmtCache::default()),
        }),
        idle: Mutex::new(Vec::new()),
        idle_timeout,
        shared_busy: AtomicI64::new(0),
        shared_gate: tokio::sync::Mutex::new(()),
        #[cfg(test)]
        shared_now: AtomicI64::new(0),
        #[cfg(test)]
        shared_peak: AtomicI64::new(0),
        growing: AtomicBool::new(false),
    });
    spawn_idle_cleaner(&conn);
    conns().insert(name.to_string(), conn);
    Ok(())
}

fn lookup(op: &str, name: &str) -> FlowResult<Arc<Conn>> {
    conns().get(name).cloned().ok_or_else(|| {
        err(
            "E4007",
            op,
            format!("{op}: chưa có kết nối '{name}' (gọi pg.connect trước)"),
            false,
        )
    })
}

fn param_refs(params: &[SqlValue]) -> Vec<Param<'_>> {
    params.iter().map(Param).collect()
}

/// Chạy một câu truy vấn trên `client`, có timeout (quá hạn → cancel phía server + E4002) và giới hạn hàng.
/// Statement đã prepare cho `sql` (lấy từ cache, hoặc prepare rồi cất). Prepare tính vào `timeout`.
async fn prepared(
    op: &'static str,
    client: &Client,
    dead: &AtomicBool,
    connector: &Connector,
    cache: &StmtCache,
    sql: &str,
    timeout: Duration,
) -> FlowResult<Statement> {
    if let Some(stmt) = cache.get(sql) {
        return Ok(stmt);
    }
    let stmt = match tokio::time::timeout(timeout, client.prepare(sql)).await {
        Ok(result) => result.map_err(|e| map_error(op, &e))?,
        Err(_) => {
            cancel(client, connector).await;
            dead.store(true, Ordering::Release);
            return Err(timeout_err(op, timeout));
        }
    };
    cache.put(sql, stmt.clone());
    Ok(stmt)
}

/// Lỗi có phải "plan đã cache không còn hợp lệ" (SQLSTATE 0A000 sau ALTER TABLE…) — câu lệnh **chưa**
/// chạy, nên prepare lại và thử đúng một lần là an toàn.
fn stale_plan(error: &FlowError) -> bool {
    error.message.contains("SQLSTATE 0A000")
}

/// Chạy `pg.query` trên client + cache: dùng statement cache, lỗi thì bỏ statement khỏi cache.
#[allow(clippy::too_many_arguments)] // chỉ là đường nội bộ: client + cache + 5 tham số của pg.query
async fn cached_query(
    op: &'static str,
    client: &Client,
    dead: &AtomicBool,
    connector: &Connector,
    cache: &StmtCache,
    sql: &str,
    params: &[SqlValue],
    timeout: Duration,
    max: usize,
) -> FlowResult<Vec<SqlRow>> {
    let stmt = prepared(op, client, dead, connector, cache, sql, timeout).await?;
    match query_on(op, client, dead, connector, &stmt, params, timeout, max).await {
        Err(e) if stale_plan(&e) => {
            cache.forget(sql);
            let stmt = prepared(op, client, dead, connector, cache, sql, timeout).await?;
            query_on(op, client, dead, connector, &stmt, params, timeout, max).await
        }
        Err(e) => {
            cache.forget(sql);
            Err(e)
        }
        ok => ok,
    }
}

#[allow(clippy::too_many_arguments)] // đường nội bộ: client + dead + connector + cache + SQL + params + timeout
async fn cached_execute(
    op: &'static str,
    client: &Client,
    dead: &AtomicBool,
    connector: &Connector,
    cache: &StmtCache,
    sql: &str,
    params: &[SqlValue],
    timeout: Duration,
) -> FlowResult<i64> {
    let stmt = prepared(op, client, dead, connector, cache, sql, timeout).await?;
    match execute_on(op, client, dead, connector, &stmt, params, timeout).await {
        Err(e) if stale_plan(&e) => {
            cache.forget(sql);
            let stmt = prepared(op, client, dead, connector, cache, sql, timeout).await?;
            execute_on(op, client, dead, connector, &stmt, params, timeout).await
        }
        Err(e) => {
            cache.forget(sql);
            Err(e)
        }
        ok => ok,
    }
}

#[allow(clippy::too_many_arguments)] // client + dead + connector + statement + params + timeout + max
async fn query_on(
    op: &'static str,
    client: &Client,
    dead: &AtomicBool,
    connector: &Connector,
    sql: &Statement,
    params: &[SqlValue],
    timeout: Duration,
    max: usize,
) -> FlowResult<Vec<SqlRow>> {
    let work = async {
        let wrapped = param_refs(params);
        let refs: Vec<&(dyn ToSql + Sync)> =
            wrapped.iter().map(|p| p as &(dyn ToSql + Sync)).collect();
        let stream = client
            .query_raw(sql, refs.iter().copied())
            .await
            .map_err(|e| map_error(op, &e))?;
        let mut stream = std::pin::pin!(stream);
        let mut rows: Vec<SqlRow> = Vec::new();
        while let Some(item) = stream.next().await {
            let row = item.map_err(|e| map_error(op, &e))?;
            if rows.len() >= max {
                return Err(err(
                    "E4019",
                    op,
                    format!("{op}: kết quả vượt max_rows ({max}); thêm LIMIT/điều kiện hoặc tăng max_rows"),
                    false,
                ));
            }
            rows.push(row_of(&row));
        }
        Ok(rows)
    };
    match tokio::time::timeout(timeout, work).await {
        Ok(result) => result,
        Err(_) => {
            cancel(client, connector).await;
            dead.store(true, Ordering::Release);
            Err(timeout_err(op, timeout))
        }
    }
}

async fn execute_on(
    op: &'static str,
    client: &Client,
    dead: &AtomicBool,
    connector: &Connector,
    sql: &Statement,
    params: &[SqlValue],
    timeout: Duration,
) -> FlowResult<i64> {
    let work = async {
        let wrapped = param_refs(params);
        let refs: Vec<&(dyn ToSql + Sync)> =
            wrapped.iter().map(|p| p as &(dyn ToSql + Sync)).collect();
        let n = client
            .execute_raw(sql, refs.iter().copied())
            .await
            .map_err(|e| map_error(op, &e))?;
        Ok(i64::try_from(n).unwrap_or(i64::MAX))
    };
    match tokio::time::timeout(timeout, work).await {
        Ok(result) => result,
        Err(_) => {
            cancel(client, connector).await;
            dead.store(true, Ordering::Release);
            Err(timeout_err(op, timeout))
        }
    }
}

fn timeout_err(op: &str, timeout: Duration) -> FlowError {
    err(
        "E4002",
        op,
        format!(
            "{op}: quá {}ms, đã gửi cancel tới server",
            timeout.as_millis()
        ),
        true,
    )
}

/// Lệnh không để lại trạng thái phiên (SET, temp table, PREPARE, LISTEN…) ⇒ kết nối mượn trả lại được.
/// Câu đọc/ghi thường vẫn có thể đổi phiên qua hàm (`set_config(..., false)`, khoá advisory cấp phiên)
/// hoặc nối nhiều lệnh bằng `;` — các trường hợp đó coi là có trạng thái (#29, docs/pony.md S6).
fn stateless_op(sql: &str) -> bool {
    if !matches!(
        sql_op(sql).as_str(),
        "SELECT" | "INSERT" | "UPDATE" | "DELETE" | "WITH" | "VALUES" | "TABLE"
    ) {
        return false;
    }
    let lower = sql.to_ascii_lowercase();
    let body = lower.trim_end().trim_end_matches(';');
    if body.contains(';') {
        return false;
    }
    const SESSION_FNS: [&str; 3] = ["set_config", "advisory_lock", "dblink_connect"];
    !SESSION_FNS.iter().any(|name| body.contains(name))
}

/// Một kết nối rảnh còn dùng được khi **chưa** bị quarantine (timeout đã gửi cancel), chưa bị server đóng,
/// và chưa nằm trong hàng rảnh quá `idle_timeout`.
fn idle_usable_state(
    retired: bool,
    closed: bool,
    idle_for: Duration,
    idle_timeout: Duration,
) -> bool {
    if retired || closed {
        return false;
    }
    idle_timeout.is_zero() || idle_for < idle_timeout
}

fn idle_usable(conn: &IdleConn, idle_timeout: Duration, now: Instant) -> bool {
    idle_usable_state(
        conn.dead.load(Ordering::Acquire),
        conn.client.is_closed(),
        now.saturating_duration_since(conn.since),
        idle_timeout,
    )
}

fn pop_idle(target: &Conn) -> Option<IdleConn> {
    let now = Instant::now();
    let mut idle = target.idle.lock().unwrap_or_else(|p| p.into_inner());
    while let Some(conn) = idle.pop() {
        if idle_usable(&conn, target.idle_timeout, now) {
            return Some(conn);
        }
    }
    None
}

fn push_idle(target: &Conn, conn: IdleConn) {
    let mut idle = target.idle.lock().unwrap_or_else(|p| p.into_inner());
    if idle.len() < target.slots_max {
        idle.push(conn);
    }
}

/// Bỏ các kết nối rảnh đã quá `idle_timeout`; trả số kết nối bị bỏ. Chạy cả khi chương trình không còn gọi
/// `pg.*`, nhờ vậy slot `max_connections` phía server được trả lại sau burst.
fn sweep_idle(target: &Conn) -> u64 {
    let now = Instant::now();
    let mut idle = target.idle.lock().unwrap_or_else(|p| p.into_inner());
    let before = idle.len();
    let ttl = target.idle_timeout;
    idle.retain(|c| idle_usable(c, ttl, now));
    u64::try_from(before - idle.len()).unwrap_or(0)
}

/// Tác vụ dọn nền cho một `Conn`. `Weak<Conn>` để task tự kết thúc khi kết nối bị gỡ khỏi `CONNS`.
fn spawn_idle_cleaner(conn: &Arc<Conn>) {
    // `0s` = không bao giờ đóng theo tuổi ⇒ không tạo task: `idle_timeout / 2` sẽ là 0 và quay vòng nóng
    // trên runtime `flow-pg` (cùng worker với truy vấn thật).
    if conn.idle_timeout.is_zero() {
        return;
    }
    // Chia đôi để kết nối không sống quá `idle_timeout` lâu hơn một nhịp quét; sàn 50 ms tránh nhịp dày
    // bất thường khi người dùng đặt timeout rất nhỏ.
    let tick = (conn.idle_timeout / 2).max(Duration::from_millis(50));
    let weak = Arc::downgrade(conn);
    pg_runtime().spawn(async move {
        loop {
            tokio::time::sleep(tick).await;
            let Some(target) = weak.upgrade() else {
                break;
            };
            let closed = sweep_idle(&target);
            if closed > 0 {
                target
                    .stats
                    .idle_closed
                    .fetch_add(closed, Ordering::Relaxed);
            }
            drop(target);
        }
    });
}

/// Mở thêm **một** kết nối rảnh ở nền khi client dùng chung đang bận (tranh chấp đo được: client dùng
/// chung chạy tuần tự trên server). Chỉ nở khi còn suất `max_transactions`; lỗi mở kết nối được đếm ở
/// `flow_db_connections_grow_failures_total` (không nuốt im lặng — luật 6 của AGENTS.md) vì lệnh hiện tại
/// vẫn chạy đúng trên client dùng chung.
fn grow(target: &Arc<Conn>) {
    if target.growing.swap(true, Ordering::AcqRel) {
        return;
    }
    let t = target.clone();
    tokio::spawn(async move {
        if let Ok(permit) = t.slots.clone().try_acquire_owned() {
            let room = t.idle.lock().unwrap_or_else(|p| p.into_inner()).len() < t.slots_max;
            if room {
                let dead = Arc::new(AtomicBool::new(false));
                let opened = tokio::time::timeout(
                    t.connect_timeout,
                    open(&t.config, &t.connector, dead.clone()),
                )
                .await;
                match opened {
                    Ok(Ok(client)) => {
                        t.stats.grown.fetch_add(1, Ordering::Relaxed);
                        push_idle(
                            &t,
                            IdleConn {
                                client: Arc::new(client),
                                dead,
                                stmts: Arc::new(StmtCache::default()),
                                since: Instant::now(),
                            },
                        );
                    }
                    // Nền mở kết nối thất bại (quá hạn, server từ chối, hết slot server): đếm để vận
                    // hành thấy được, không im lặng. Lệnh hiện tại vẫn chạy trên client dùng chung.
                    _ => {
                        t.stats.grow_failures.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
            drop(permit);
        }
        t.growing.store(false, Ordering::Release);
    });
}

struct SharedBusy(Arc<Conn>);

impl Drop for SharedBusy {
    fn drop(&mut self) {
        self.0.shared_busy.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Chạy `work` cho `pg.query`/`pg.execute`: client dùng chung khi nó rảnh; khi nó đang bận thì mượn
/// một kết nối rảnh (giữ suất `max_transactions` trong lúc chạy) để lệnh chậm không xếp hàng sau nhau.
/// Shared client được serialize: timeout gửi cancel sẽ quarantine đúng client đó, không để cancel muộn
/// hủy sibling query; các lời gọi song song vẫn dùng idle connections khi còn suất.
async fn on_query_conn<T, F, Fut>(
    op: &'static str,
    target: Arc<Conn>,
    sql: &str,
    work: F,
) -> FlowResult<T>
where
    F: FnOnce(Arc<Client>, Arc<AtomicBool>, Arc<StmtCache>) -> Fut,
    Fut: Future<Output = FlowResult<T>>,
{
    if target.shared_busy.load(Ordering::Acquire) > 0 {
        if let Ok(permit) = target.slots.clone().try_acquire_owned() {
            if let Some(mut idle) = pop_idle(&target) {
                target.stats.borrows.fetch_add(1, Ordering::Relaxed);
                let result = work(idle.client.clone(), idle.dead.clone(), idle.stmts.clone()).await;
                // Quá hạn đã gửi cancel bất đồng bộ; lệnh có trạng thái phiên — đều không trả lại.
                let clean = match &result {
                    Ok(_) => true,
                    Err(e) => e.code != "E4002" && e.code != "E4003",
                };
                if clean
                    && stateless_op(sql)
                    && !idle.dead.load(Ordering::Acquire)
                    && !idle.client.is_closed()
                {
                    idle.since = Instant::now();
                    push_idle(&target, idle);
                }
                drop(permit);
                return result;
            }
            drop(permit);
            grow(&target);
        }
    }
    target.shared_busy.fetch_add(1, Ordering::AcqRel);
    let _busy = SharedBusy(target.clone());
    let _gate = target.shared_gate.lock().await;
    // Chỉ trong test: đo số lệnh **đồng thời** trên client dùng chung để chứng minh bất biến "nhiều nhất 1".
    #[cfg(test)]
    let _probe = GateProbe::new(&target);
    let (client, dead, stmts) = target.client(op).await?;
    work(client, dead, stmts).await
}

/// Đo số lệnh đang chạy **bên trong gate** của client dùng chung. Bất biến của mục 1
/// (`docs/toiuu202612121.md`): luôn ≤ 1, vì cancel muộn chỉ nguy hiểm khi có lệnh khác cùng chạy trên
/// cùng kết nối. Chỉ tồn tại khi `cfg(test)`.
#[cfg(test)]
struct GateProbe(Arc<Conn>);

#[cfg(test)]
impl GateProbe {
    fn new(conn: &Arc<Conn>) -> Self {
        let now = conn.shared_now.fetch_add(1, Ordering::AcqRel) + 1;
        conn.shared_peak.fetch_max(now, Ordering::AcqRel);
        GateProbe(conn.clone())
    }
}

#[cfg(test)]
impl Drop for GateProbe {
    fn drop(&mut self) {
        self.0.shared_now.fetch_sub(1, Ordering::AcqRel);
    }
}

/// `pg.query(sql, params, conn, timeout, max_rows)`.
pub fn query(
    sql: &str,
    params: &[SqlValue],
    conn: &str,
    timeout: Duration,
    max_rows: i64,
) -> FlowResult<Vec<SqlRow>> {
    const OP: &str = "pg.query";
    let target = lookup(OP, conn)?;
    note_statement(conn, sql);
    let _flight = InFlight::new(&target.stats);
    let sql = sql.to_string();
    let params = params.to_vec();
    let max = usize::try_from(max_rows).unwrap_or(10_000);
    let rows = run(OP, async move {
        let connector = target.connector.clone();
        on_query_conn(OP, target, &sql.clone(), |client, dead, stmts| async move {
            cached_query(
                OP, &client, &dead, &connector, &stmts, &sql, &params, timeout, max,
            )
            .await
        })
        .await
    })?;
    flow_core::obs::note_api("rows", rows.len().to_string());
    Ok(rows)
}

/// `pg.execute(sql, params, conn, timeout)` → số hàng bị ảnh hưởng.
pub fn execute(sql: &str, params: &[SqlValue], conn: &str, timeout: Duration) -> FlowResult<i64> {
    const OP: &str = "pg.execute";
    let target = lookup(OP, conn)?;
    note_statement(conn, sql);
    let _flight = InFlight::new(&target.stats);
    let sql = sql.to_string();
    let params = params.to_vec();
    let n = run(OP, async move {
        let connector = target.connector.clone();
        on_query_conn(OP, target, &sql.clone(), |client, dead, stmts| async move {
            cached_execute(
                OP, &client, &dead, &connector, &stmts, &sql, &params, timeout,
            )
            .await
        })
        .await
    })?;
    flow_core::obs::note_api("rows", n.to_string());
    Ok(n)
}

// ------------------------------------------------------------------ transaction

/// Tay cầm transaction đưa cho handler. Chỉ checker giữ nó không thoát khỏi handler; ở runtime,
/// sau khi transaction kết thúc `closed` bật nên dùng muộn trả E4005 thay vì chạy ngoài transaction.
#[derive(Clone)]
pub struct PgTx {
    inner: Arc<TxInner>,
}

struct TxInner {
    client: Arc<Client>,
    dead: Arc<AtomicBool>,
    stmts: Arc<StmtCache>,
    connector: Connector,
    closed: AtomicBool,
    /// Đã gửi cancel request (quá `timeout`): cancel tới server bất đồng bộ nên có thể "rơi" vào câu
    /// lệnh của transaction **sau** nếu kết nối được dùng lại ⇒ kết nối này không vào hàng rảnh.
    tainted: AtomicBool,
    /// Một lệnh `tx_*` đã lỗi: Postgres coi transaction là hỏng (25P02) và `COMMIT` sẽ âm thầm thành
    /// `ROLLBACK`. Handler có bắt lỗi rồi trả `ok` thì `pg.transaction` vẫn phải báo lỗi.
    failed: AtomicBool,
    conn: String,
    stats: Arc<Stats>,
}

impl std::fmt::Debug for PgTx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PgTx")
    }
}

impl PgTx {
    fn live(&self, op: &str) -> FlowResult<()> {
        if self.inner.closed.load(Ordering::Acquire) {
            return Err(err(
                "E4005",
                op,
                format!("{op}: transaction đã kết thúc"),
                false,
            ));
        }
        if flow_core::runtime::cancelled() {
            return Err(err(
                "E4006",
                op,
                format!("{op}: bị hủy giữa transaction"),
                false,
            ));
        }
        Ok(())
    }
}

fn isolation_sql(isolation: &str) -> FlowResult<&'static str> {
    match isolation {
        "read_committed" => Ok("BEGIN ISOLATION LEVEL READ COMMITTED"),
        "repeatable_read" => Ok("BEGIN ISOLATION LEVEL REPEATABLE READ"),
        "serializable" => Ok("BEGIN ISOLATION LEVEL SERIALIZABLE"),
        _ => Err(err(
            "E4005",
            "pg.transaction",
            "pg.transaction: isolation phải là \"read_committed\", \"repeatable_read\" hoặc \"serializable\"",
            false,
        )),
    }
}

/// `pg.transaction(state, handler, conn, isolation)`: handler trả `Ok` → COMMIT, `Err` → ROLLBACK.
/// Handler panic hoặc bị hủy → kết nối riêng bị bỏ, server tự ROLLBACK.
pub fn transaction<T>(
    state: T,
    handler: impl FnOnce(T, PgTx) -> FlowResult<T>,
    conn: &str,
    isolation: &str,
) -> FlowResult<T> {
    const OP: &str = "pg.transaction";
    let begin = isolation_sql(isolation)?;
    let target = lookup(OP, conn)?;
    if flow_core::runtime::cancelled() {
        return Err(err(
            "E4006",
            OP,
            "pg.transaction: bị hủy trước khi bắt đầu",
            false,
        ));
    }
    let t2 = target.clone();
    flow_core::obs::note_api("conn", conn);
    flow_core::obs::note_api("op", "TRANSACTION");
    flow_core::obs::note_api("isolation", isolation);
    let (permit, client, dead, stmts) = run(OP, async move {
        if t2.slots.available_permits() == 0 {
            t2.stats.tx_waits.fetch_add(1, Ordering::Relaxed);
        }
        let permit = tokio::time::timeout(t2.acquire_timeout, t2.slots.clone().acquire_owned())
            .await
            .map_err(|_| {
                t2.stats.tx_wait_timeouts.fetch_add(1, Ordering::Relaxed);
                err(
                    "E4015",
                    OP,
                    format!(
                        "{OP}: hết suất transaction sau {}ms (max_transactions)",
                        t2.acquire_timeout.as_millis()
                    ),
                    true,
                )
            })?
            .map_err(|_| err("E4003", OP, "pg.transaction: kết nối đã đóng", false))?;
        // Ưu tiên kết nối rảnh (đã DISCARD ALL); kết nối rảnh chết thì bỏ, lấy cái khác hoặc mở mới.
        loop {
            let reused = pop_idle(&t2);
            let Some(idle) = reused else {
                break;
            };
            if idle.dead.load(Ordering::Acquire) || idle.client.is_closed() {
                continue;
            }
            if idle.client.batch_execute(begin).await.is_ok() {
                t2.stats.tx_reused.fetch_add(1, Ordering::Relaxed);
                return Ok((permit, idle.client, idle.dead, idle.stmts));
            }
        }
        let dead = Arc::new(AtomicBool::new(false));
        let client = tokio::time::timeout(
            t2.connect_timeout,
            open(&t2.config, &t2.connector, dead.clone()),
        )
        .await
        .map_err(|_| {
            err(
                "E4003",
                OP,
                "pg.transaction: mở kết nối riêng quá hạn",
                true,
            )
        })?
        .map_err(|e| {
            err(
                "E4003",
                OP,
                format!(
                    "pg.transaction: không mở được kết nối riêng ({})",
                    error_kind(&e)
                ),
                true,
            )
        })?;
        client
            .batch_execute(begin)
            .await
            .map_err(|e| map_error(OP, &e))?;
        Ok((
            permit,
            Arc::new(client),
            dead,
            Arc::new(StmtCache::default()),
        ))
    })?;
    let tx = PgTx {
        inner: Arc::new(TxInner {
            client,
            dead,
            stmts,
            connector: target.connector.clone(),
            closed: AtomicBool::new(false),
            tainted: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            conn: conn.to_string(),
            stats: target.stats.clone(),
        }),
    };
    target.stats.tx_open.fetch_add(1, Ordering::AcqRel);
    // Dù handler panic, `closed` vẫn bật, gauge giảm và kết nối riêng bị bỏ khi `tx` rơi (server rollback).
    struct Closer(Arc<TxInner>);
    impl Drop for Closer {
        fn drop(&mut self) {
            self.0.closed.store(true, Ordering::Release);
            self.0.stats.tx_open.fetch_sub(1, Ordering::AcqRel);
        }
    }
    let _closer = Closer(tx.inner.clone());
    let outcome = handler(state, tx.clone());
    let failed = tx.inner.failed.load(Ordering::Acquire);
    let finish = if outcome.is_ok() && !failed && !flow_core::runtime::cancelled() {
        "COMMIT"
    } else {
        "ROLLBACK"
    };
    let inner = tx.inner.clone();
    drop(tx);
    let pool = target.clone();
    let committed = run(OP, async move {
        let _permit = permit;
        let done =
            match tokio::time::timeout(pool.connect_timeout, inner.client.batch_execute(finish))
                .await
            {
                Ok(result) => result.map_err(|e| map_error(OP, &e)),
                Err(_) => Err(timeout_err(OP, pool.connect_timeout)),
            };
        // Chỉ trả kết nối về hàng rảnh khi kết thúc sạch: COMMIT/ROLLBACK thành công, chưa huỷ, và
        // `DISCARD ALL` xoá được trạng thái phiên (SET, temp table, prepared statement) người dùng để lại.
        if done.is_ok()
            && !flow_core::runtime::cancelled()
            && !inner.tainted.load(Ordering::Acquire)
            && !inner.dead.load(Ordering::Acquire)
            && !inner.client.is_closed()
            && matches!(
                tokio::time::timeout(
                    pool.connect_timeout,
                    inner.client.batch_execute("DISCARD ALL"),
                )
                .await,
                Ok(Ok(()))
            )
        {
            let mut idle = pool.idle.lock().unwrap_or_else(|p| p.into_inner());
            if idle.len() < pool.slots_max {
                idle.push(IdleConn {
                    client: inner.client.clone(),
                    dead: inner.dead.clone(),
                    // DISCARD ALL đã xoá statement phía server ⇒ cache client cũng phải mới.
                    stmts: Arc::new(StmtCache::default()),
                    since: Instant::now(),
                });
            }
        }
        done
    });
    match outcome {
        Err(e) => Err(e),
        Ok(_) if failed => Err(err(
            "E4001",
            OP,
            "pg.transaction: một lệnh trong transaction đã lỗi nên transaction hỏng (Postgres 25P02); đã ROLLBACK dù handler trả ok",
            false,
        )),
        Ok(_) if finish == "ROLLBACK" => Err(err(
            "E4006",
            OP,
            "pg.transaction: bị hủy, đã ROLLBACK",
            false,
        )),
        Ok(value) => committed.map(|()| value),
    }
}

fn mark_taint(inner: &TxInner, error: &FlowError) {
    inner.failed.store(true, Ordering::Release);
    if error.code == "E4002" {
        inner.tainted.store(true, Ordering::Release);
    }
}

/// `pg.tx_query(tx, sql, params, timeout, max_rows)` — chỉ gọi trong handler của `pg.transaction`.
pub fn tx_query(
    tx: &PgTx,
    sql: &str,
    params: &[SqlValue],
    timeout: Duration,
    max_rows: i64,
) -> FlowResult<Vec<SqlRow>> {
    const OP: &str = "pg.tx_query";
    tx.live(OP)?;
    let inner = tx.inner.clone();
    note_statement(&inner.conn, sql);
    let _flight = InFlight::new(&inner.stats);
    let sql = sql.to_string();
    let params = params.to_vec();
    let max = usize::try_from(max_rows).unwrap_or(10_000);
    let taint = inner.clone();
    let rows = run(OP, async move {
        cached_query(
            OP,
            &inner.client,
            &inner.tainted,
            &inner.connector,
            &inner.stmts,
            &sql,
            &params,
            timeout,
            max,
        )
        .await
    })
    .inspect_err(|e| mark_taint(&taint, e))?;
    flow_core::obs::note_api("rows", rows.len().to_string());
    Ok(rows)
}

/// `pg.tx_execute(tx, sql, params, timeout)` → số hàng bị ảnh hưởng.
pub fn tx_execute(tx: &PgTx, sql: &str, params: &[SqlValue], timeout: Duration) -> FlowResult<i64> {
    const OP: &str = "pg.tx_execute";
    tx.live(OP)?;
    let inner = tx.inner.clone();
    note_statement(&inner.conn, sql);
    let _flight = InFlight::new(&inner.stats);
    let sql = sql.to_string();
    let params = params.to_vec();
    let taint = inner.clone();
    let n = run(OP, async move {
        cached_execute(
            OP,
            &inner.client,
            &inner.tainted,
            &inner.connector,
            &inner.stmts,
            &sql,
            &params,
            timeout,
        )
        .await
    })
    .inspect_err(|e| mark_taint(&taint, e))?;
    flow_core::obs::note_api("rows", n.to_string());
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_uses_url_text_and_default_port() {
        let (_, scope, loopback) =
            parse_target("postgres://u:p@db.internal/app").unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(scope, "db.internal:5432");
        assert!(!loopback);
        let (_, scope, _) =
            parse_target("postgres://u:p@db.internal:6543/app").unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(scope, "db.internal:6543");
    }

    #[test]
    fn credentials_are_not_part_of_scope() {
        let (_, scope, _) = parse_target("postgres://admin:hunter2@db.internal/app")
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(!scope.contains("hunter2") && !scope.contains("admin"));
    }

    #[test]
    fn ipv6_is_bracketed_and_loopback_detected() {
        assert_eq!(scope_value("::1", 5432), "[::1]:5432");
        assert!(is_loopback("::1"));
        assert!(is_loopback("127.0.0.1"));
        assert!(is_loopback("127.5.5.5"));
        assert!(is_loopback("localhost"));
        assert!(is_loopback("LOCALHOST"));
        assert!(!is_loopback("db.internal"));
        assert!(!is_loopback("10.0.0.1"));
    }

    #[test]
    fn localhost_and_127_are_distinct_scope_strings() {
        let (_, a, _) =
            parse_target("postgres://u@localhost/x").unwrap_or_else(|e| panic!("{e:?}"));
        let (_, b, _) =
            parse_target("postgres://u@127.0.0.1/x").unwrap_or_else(|e| panic!("{e:?}"));
        assert_ne!(a, b);
    }

    #[test]
    fn invalid_url_error_does_not_echo_it() {
        let e = parse_target("not a url hunter2 ://")
            .err()
            .map(|e| e.message)
            .unwrap_or_default();
        assert!(!e.contains("hunter2"));
    }

    /// Bench **opt-in** (mục 6 của `docs/toiuu202612121.md`): tách chi phí lớp `pg` thành ba mức để biết
    /// phần nào thuộc `run()` (spawn + kênh) chứ không phải round-trip Postgres.
    ///
    /// ```text
    /// FLOW_TEST_PG_URL=postgresql://... cargo test -p flow-std --features db-postgres --release \
    ///   --lib pg::tests::bench_layer_overhead -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "bench cần server PostgreSQL thật (FLOW_TEST_PG_URL)"]
    fn bench_layer_overhead() {
        const OP: &str = "bench";
        const SQL: &str = "select 1 as one";
        let Ok(url) = std::env::var("FLOW_TEST_PG_URL") else {
            panic!("đặt FLOW_TEST_PG_URL");
        };
        let url_text = url.clone();
        let tls = std::env::var("FLOW_TEST_PG_TLS").unwrap_or_else(|_| "disable".to_string());
        if tls != "disable" {
            panic!("bench chỉ chạy với FLOW_TEST_PG_TLS=disable (loopback)");
        }
        connect(
            &url,
            "bench",
            "disable",
            4,
            Duration::from_secs(5),
            Duration::from_secs(5),
            Duration::ZERO,
        )
        .unwrap_or_else(|e| panic!("connect: {}", e.message));
        let cfg: Config = url_text.parse().unwrap_or_else(|e| panic!("url: {e}"));

        // (a) tokio-postgres trực tiếp: sàn của mọi thứ bên dưới.
        let direct = |n: usize| {
            pg_runtime().block_on(async {
                let (client, connection) =
                    cfg.connect(NoTls).await.unwrap_or_else(|e| panic!("{e}"));
                let conn_task = tokio::spawn(connection);
                let stmt = client.prepare(SQL).await.unwrap_or_else(|e| panic!("{e}"));
                let started = Instant::now();
                for _ in 0..n {
                    let rows = client
                        .query(&stmt, &[])
                        .await
                        .unwrap_or_else(|e| panic!("{e}"));
                    std::hint::black_box(rows.len());
                }
                let took = started.elapsed();
                conn_task.abort();
                took
            })
        };
        // (b) cùng runtime `flow-pg` + cùng cache statement, **không** qua `run()` (không spawn+kênh).
        let inner = |n: usize| {
            pg_runtime().block_on(async {
                let target = lookup(OP, "bench").unwrap_or_else(|e| panic!("{}", e.message));
                let connector = target.connector.clone();
                let started = Instant::now();
                for _ in 0..n {
                    let (client, dead, stmts) = target
                        .client(OP)
                        .await
                        .unwrap_or_else(|e| panic!("{}", e.message));
                    let rows = cached_query(
                        OP,
                        &client,
                        &dead,
                        &connector,
                        &stmts,
                        SQL,
                        &[],
                        Duration::from_secs(5),
                        10,
                    )
                    .await
                    .unwrap_or_else(|e| panic!("{}", e.message));
                    std::hint::black_box(rows.len());
                }
                started.elapsed()
            })
        };
        // (c) public `pg.query` — thêm `run()` + span + ghi chú obs.
        let public = |n: usize| {
            let started = Instant::now();
            for _ in 0..n {
                let rows = query(SQL, &[], "bench", Duration::from_secs(5), 10)
                    .unwrap_or_else(|e| panic!("{}", e.message));
                std::hint::black_box(rows.len());
            }
            started.elapsed()
        };

        const N: usize = 2000;
        const RUNS: usize = 3;
        let mut a = Vec::new();
        let mut b = Vec::new();
        let mut c = Vec::new();
        for _ in 0..RUNS {
            // Xen kẽ để tránh trôi nhiệt/CPU giữa các biến thể.
            a.push(direct(N));
            b.push(inner(N));
            c.push(public(N));
        }
        let median = |v: &mut Vec<Duration>| {
            v.sort_unstable();
            v[v.len() / 2]
        };
        let (a, b, c) = (median(&mut a), median(&mut b), median(&mut c));
        let per = |d: Duration| d.as_secs_f64() * 1e6 / N as f64;
        println!(
            "bench {N} lần '{SQL}' — direct {:.2} µs/lần, flow-pg+cache {:.2} µs/lần, public pg.query {:.2} µs/lần",
            per(a),
            per(b),
            per(c)
        );
        println!(
            "chênh: cache/convert +{:.2} µs ({:+.0}%), run()+span +{:.2} µs ({:+.0}%)",
            per(b) - per(a),
            (per(b) / per(a) - 1.0) * 100.0,
            per(c) - per(b),
            (per(c) / per(b) - 1.0) * 100.0
        );
    }

    /// Hồi quy **opt-in** cho mục 1 của `docs/toiuu202612121.md`: cancel đến muộn không được hủy lệnh của
    /// người khác. Kịch bản có ba lệnh **đồng thời** thật:
    ///
    /// - A: `select pg_sleep(0.3)` với `timeout` 50 ms ⇒ E4002, gửi cancel tới server.
    /// - B: một lệnh bình thường chạy **trong lúc** A đang chờ (xếp sau gate của client dùng chung).
    /// - C: lệnh chạy **sau** khi A đã timeout.
    ///
    /// Kỳ vọng: A = E4002; B và C thành công, **không** lệnh nào nhận `57014` (query_canceled). Trước khi có
    /// quarantine + gate, cancel của A có thể rơi vào lệnh khác trên cùng kết nối.
    ///
    /// ```text
    /// FLOW_TEST_PG_URL=postgresql://… cargo test -p flow-std --features db-postgres \
    ///   --lib pg::tests::late_cancel_does_not_hit_sibling -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "cần server PostgreSQL thật (FLOW_TEST_PG_URL)"]
    fn late_cancel_does_not_hit_sibling() {
        const OP: &str = "late_cancel";
        let Ok(url) = std::env::var("FLOW_TEST_PG_URL") else {
            panic!("đặt FLOW_TEST_PG_URL");
        };
        connect(
            &url,
            "cancel",
            "disable",
            2,
            Duration::from_secs(5),
            Duration::from_secs(5),
            Duration::ZERO,
        )
        .unwrap_or_else(|e| panic!("connect: {}", e.message));

        // A và B chạy cùng lúc; C chỉ chạy sau khi A đã trả lỗi.
        let (a, b) = std::thread::scope(|scope| {
            let slow = scope.spawn(|| {
                query(
                    "select pg_sleep(0.3)",
                    &[],
                    "cancel",
                    Duration::from_millis(50),
                    10,
                )
            });
            // B chen vào trong lúc A còn đang chờ (A ngủ 300 ms, timeout 50 ms).
            std::thread::sleep(Duration::from_millis(10));
            let sibling = query("select 1 as one", &[], "cancel", Duration::from_secs(5), 10);
            (
                slow.join().unwrap_or_else(|_| panic!("thread A panic")),
                sibling,
            )
        });

        let a_err = a.expect_err("A phải quá hạn");
        assert_eq!(a_err.code, "E4002", "A: {}", a_err.message);
        let b_rows = b.unwrap_or_else(|e| panic!("B bị hủy nhầm: {} {}", e.code, e.message));
        assert_eq!(b_rows.len(), 1, "B phải trả đúng một hàng");

        let c = query("select 1 as one", &[], "cancel", Duration::from_secs(5), 10)
            .unwrap_or_else(|e| panic!("C hỏng sau timeout của A: {} {}", e.code, e.message));
        assert_eq!(c.len(), 1, "C phải trả đúng một hàng");

        // Lặp 20 lần để bắt được race nếu có (cancel rơi vào lệnh kế tiếp).
        for round in 0..20 {
            let _ = query(
                "select pg_sleep(0.05)",
                &[],
                "cancel",
                Duration::from_millis(5),
                10,
            );
            let after = query("select 1 as one", &[], "cancel", Duration::from_secs(5), 10)
                .unwrap_or_else(|e| {
                    panic!(
                        "vòng {round}: lệnh sau timeout bị hủy: {} {}",
                        e.code, e.message
                    )
                });
            assert_eq!(after.len(), 1, "vòng {round}");
        }
        println!("late_cancel: A=E4002, B và C đúng, 20 vòng lặp không hủy nhầm (OP={OP})");
    }

    /// Hồi quy **opt-in, tất định** cho mục 1 của `docs/toiuu202612121.md`: client dùng chung không bao giờ
    /// có hai lệnh chạy đồng thời. Đây mới là bất biến làm cancel muộn **không thể** hủy sibling — khác với
    /// việc tái hiện race (trên loopback cancel tới quá nhanh nên không tái hiện được).
    ///
    /// ```text
    /// FLOW_TEST_PG_URL=postgresql://… cargo test -p flow-std --features db-postgres \
    ///   --lib pg::tests::shared_client_runs_at_most_one_command -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "cần server PostgreSQL thật (FLOW_TEST_PG_URL)"]
    fn shared_client_runs_at_most_one_command() {
        let Ok(url) = std::env::var("FLOW_TEST_PG_URL") else {
            panic!("đặt FLOW_TEST_PG_URL");
        };
        connect(
            &url,
            "peak",
            "disable",
            1,
            Duration::from_secs(5),
            Duration::from_secs(5),
            Duration::ZERO,
        )
        .unwrap_or_else(|e| panic!("connect: {}", e.message));
        // `max_transactions: 1` để mượn kết nối cũng không làm sai phép đo (chỉ có 1 suất, và nó bận).
        lookup("peak", "peak")
            .map(|c| c.shared_peak.store(0, Ordering::Release))
            .unwrap_or_else(|e| panic!("{}", e.message));

        // 8 luồng cùng đập vào một kết nối: nếu gate hở, `shared_peak` sẽ > 1.
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..25 {
                        let rows = query(
                            "select pg_sleep(0.002)",
                            &[],
                            "peak",
                            Duration::from_secs(5),
                            10,
                        )
                        .unwrap_or_else(|e| panic!("{}: {}", e.code, e.message));
                        std::hint::black_box(rows.len());
                    }
                });
            }
        });

        let conn = lookup("peak", "peak").unwrap_or_else(|e| panic!("{}", e.message));
        let peak = conn.shared_peak.load(Ordering::Acquire);
        let now = conn.shared_now.load(Ordering::Acquire);
        println!("shared_peak={peak} shared_now={now}");
        assert_eq!(now, 0, "còn lệnh chưa ra khỏi gate sau khi mọi luồng xong");
        assert_eq!(
            peak, 1,
            "client dùng chung phải chạy nhiều nhất 1 lệnh; thấy {peak} ⇒ cancel muộn có thể hủy sibling"
        );
    }

    #[test]
    fn disable_tls_rejected_for_remote_host() {
        crate::init_test_grants();
        let e = connect(
            "postgres://u:hunter2@db.internal/x",
            "t1",
            "disable",
            4,
            Duration::from_secs(1),
            Duration::from_secs(1),
            Duration::ZERO,
        )
        .unwrap_err();
        assert_eq!(e.code, "E4005");
        assert!(!e.message.contains("hunter2"));
    }

    #[test]
    fn unknown_tls_mode_and_unknown_conn() {
        crate::init_test_grants();
        let e = connect(
            "postgres://u@localhost/x",
            "t2",
            "maybe",
            4,
            Duration::from_secs(1),
            Duration::from_secs(1),
            Duration::ZERO,
        )
        .unwrap_err();
        assert_eq!(e.code, "E4005");
        let e = query("select 1", &[], "nope", Duration::from_secs(1), 10).unwrap_err();
        assert_eq!(e.code, "E4007");
    }

    #[test]
    fn unreachable_host_is_e4003_without_url() {
        crate::init_test_grants();
        let e = connect(
            "postgres://u:hunter2@127.0.0.1:1/x",
            "t3",
            "disable",
            4,
            Duration::from_secs(2),
            Duration::from_secs(1),
            Duration::ZERO,
        )
        .unwrap_err();
        assert!(e.code == "E4003" || e.code == "E4002", "{}", e.code);
        assert!(!e.message.contains("hunter2"));
    }

    #[test]
    fn span_fields_carry_no_data() {
        assert_eq!(sql_op("  select * from t where a = 'x'"), "SELECT");
        assert_eq!(sql_op("INSERT into t values ($1)"), "INSERT");
        assert_eq!(sql_op("(select 1)"), "");
        assert_eq!(stmt_hash("select 1"), stmt_hash("select 1"));
        assert_ne!(stmt_hash("select 1"), stmt_hash("select 2"));
        assert_eq!(stmt_hash("select 1").len(), 16);
    }

    #[test]
    fn metric_label_is_sanitized() {
        assert_eq!(label("report-db.1"), "report-db.1");
        assert_eq!(label("a\"b\nc{d}"), "a_b_c_d_");
    }

    /// Mọi metric công khai của backend postgres phải có trong output, đúng tên/kiểu/nhãn (specs/observability.md).
    #[test]
    fn metric_schema_is_stable() {
        let st = Stats::default();
        st.grow_failures.fetch_add(7, Ordering::Relaxed);
        let text = stats_text("db\"x", &st);
        for name in [
            "flow_db_inflight",
            "flow_db_transactions_open",
            "flow_db_transaction_waits_total",
            "flow_db_transaction_wait_timeouts_total",
            "flow_db_transaction_reuses_total",
            "flow_db_query_borrows_total",
            "flow_db_connections_grown_total",
            "flow_db_connections_grow_failures_total",
            "flow_db_idle_closed_total",
            "flow_db_reconnects_total",
        ] {
            let line = format!("{name}{{backend=\"postgres\",conn=\"db_x\"}} ");
            assert!(text.contains(&line), "thiếu {line}\n{text}");
        }
        assert!(
            text.contains(
                "flow_db_connections_grow_failures_total{backend=\"postgres\",conn=\"db_x\"} 7"
            ),
            "grow_failures phải xuất đúng giá trị"
        );
        assert!(
            !text.contains("db\"x"),
            "nhãn conn phải được sanitize, không lọt ký tự thô: {text}"
        );
    }

    /// Kết nối đã bị quarantine (dead) hoặc quá tuổi rảnh không bao giờ được lấy ra dùng lại.
    #[test]
    fn retired_or_expired_connection_is_not_usable() {
        let ttl = Duration::from_secs(5);
        let young = Duration::from_secs(1);
        let old = Duration::from_secs(6);
        assert!(idle_usable_state(false, false, young, ttl));
        assert!(
            !idle_usable_state(true, false, young, ttl),
            "đã quarantine thì không dùng lại"
        );
        assert!(
            !idle_usable_state(false, true, young, ttl),
            "server đã đóng thì không dùng lại"
        );
        assert!(
            !idle_usable_state(false, false, old, ttl),
            "quá idle_timeout thì không dùng lại"
        );
        // `0s` = tắt đóng theo tuổi: kết nối cũ vẫn dùng được (hành vi trước 2026-12-13).
        assert!(idle_usable_state(false, false, old, Duration::ZERO));
        // Biên: đúng bằng ttl thì coi là hết hạn.
        assert!(!idle_usable_state(false, false, ttl, ttl));
    }

    /// Hồi quy **opt-in**: `IdleConn` được nâng lên `Live` phải giữ nguyên `dead` từ `open(...)`
    /// và `PgService::health()` / `Conn::client()` phải phát hiện khi server đóng kết nối.
    ///
    /// ```text
    /// FLOW_TEST_PG_URL=postgresql://… cargo test -p flow-std --features db-postgres \
    ///   --lib pg::tests::promoted_idle_conn_detects_server_close -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "cần server PostgreSQL thật (FLOW_TEST_PG_URL)"]
    fn promoted_idle_conn_detects_server_close() {
        let Ok(url) = std::env::var("FLOW_TEST_PG_URL") else {
            panic!("đặt FLOW_TEST_PG_URL");
        };
        let name = "promoted_dead";
        connect(
            &url,
            name,
            "disable",
            2,
            Duration::from_secs(5),
            Duration::from_secs(5),
            Duration::ZERO,
        )
        .unwrap_or_else(|e| panic!("connect: {}", e.message));

        transaction(
            (),
            |(), tx| {
                let rows = tx_query(&tx, "select 1 as one", &[], Duration::from_secs(5), 10)?;
                assert_eq!(rows.len(), 1);
                Ok(())
            },
            name,
            "read_committed",
        )
        .unwrap_or_else(|e| panic!("transaction: {} {}", e.code, e.message));

        let err = query(
            "select pg_sleep(0.2)",
            &[],
            name,
            Duration::from_millis(20),
            10,
        )
        .expect_err("phải quá hạn");
        assert_eq!(err.code, "E4002", "{}", err.message);

        let rows = query("select 1 as one", &[], name, Duration::from_secs(5), 10)
            .unwrap_or_else(|e| panic!("nâng idle: {} {}", e.code, e.message));
        assert_eq!(rows.len(), 1);

        let _ = query(
            "select pg_terminate_backend(pg_backend_pid())",
            &[],
            name,
            Duration::from_secs(5),
            10,
        );

        let mut degraded = false;
        for _ in 0..40 {
            if matches!(
                PgService.health(),
                ServiceHealth::Degraded(ref msg) if msg.contains(name)
            ) {
                degraded = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(
            degraded,
            "PgService::health() phải báo Degraded sau pg_terminate_backend"
        );

        let rows = query("select 1 as one", &[], name, Duration::from_secs(5), 10)
            .unwrap_or_else(|e| panic!("tự nối lại thất bại: {} {}", e.code, e.message));
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn only_stateless_statements_return_borrowed_connections() {
        for sql in [
            "select 1",
            "select 1;",
            " WITH x as (select 1) select * from x",
            "insert into t values ($1)",
            "update t set a = 1",
            "delete from t",
            "values (1)",
        ] {
            assert!(stateless_op(sql), "{sql}");
        }
        for sql in [
            "set search_path = x",
            "create temp table t (a int)",
            "prepare p as select 1",
            "listen ch",
            "reset all",
            "(select 1)",
            "select set_config('search_path', 'x', false)",
            "SELECT pg_advisory_lock(1)",
            "select pg_try_advisory_lock(7)",
            "select 1; set search_path = x",
        ] {
            assert!(!stateless_op(sql), "{sql}");
        }
    }
}
