//! Observability bắt buộc (specs/observability.md).
//!
//! Hai tầng tách rời, đúng spec:
//! 1. **Collector** (luôn bật, không tắt): span + trace + aggregate trong RAM, có trần.
//! 2. **Exporter** (best-effort): hàng đợi hữu hạn, `try_send`, đầy thì **drop newest**
//!    và đếm; writer thread ghi stderr, lỗi/ngẽn → degraded, tự phục hồi.
//!
//! Không có cờ tắt, không sampling. Export không phải audit log.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::FlowResult;

// ------------------------------------------------------------------ bounds

pub const RING_SPANS: usize = 10_000;
pub const RING_BYTES: usize = 32 * 1024 * 1024;
pub const ACTIVE_SPANS: usize = 4_096;
pub const ACTIVE_BYTES: usize = 16 * 1024 * 1024;
pub const SPAN_MAX_BYTES: usize = 4 * 1024;
pub const MAX_FIELDS: usize = 8;
pub const FIELD_MAX_CHARS: usize = 256;
// Hàng đợi span chờ observer. Đủ lớn để burst (test 20k span trong một vòng lặp
// không bị rơi); vượt thì drop newest và đếm vào exporter_dropped_total (§5).
pub const QUEUE_EVENTS: usize = 65_536;
pub const QUEUE_EVENT_BYTES: usize = 4 * 1024;

/// Bucket latency (µs), biên trên. p50/p95 là **ước lượng theo bucket**.
pub const BUCKETS_US: [u64; 20] = [
    10, 25, 50, 100, 250, 500, 1_000, 2_500, 5_000, 10_000, 25_000, 50_000, 100_000, 250_000,
    500_000, 1_000_000, 2_500_000, 5_000_000, 10_000_000, 60_000_000,
];

// ------------------------------------------------------------------- types

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    Error,
    Aborted,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Error => "error",
            Status::Aborted => "aborted",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Span {
    pub trace: u64,
    pub seq: u32,
    pub parent: Option<u32>,
    pub kind: &'static str,
    pub name: &'static str,
    pub thread: u64,
    pub start_ms: i64,
    /// Offset bắt đầu **so với gốc trace**, tính bằng micro giây (mốc `span.start.us`
    /// của Elastic APM / Kibana) — cần cho waterfall thay vì chỉ ms.
    pub start_us: u64,
    pub dur_us: u64,
    /// CPU time của thread trong span (user+kernel), micro giây. `dur_us - cpu_us` là phần
    /// bị chặn (đĩa/mạng/khoá) chứ không phải tính toán.
    pub cpu_us: u64,
    /// Byte cấp phát trong span (churn) và số lần cấp phát — số đo RAM thật của thread.
    pub alloc_bytes: u64,
    pub alloc_count: u64,
    pub status: Status,
    pub code: Option<String>,
    pub fields: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct ApiStats {
    pub calls: u64,
    pub errors: u64,
    pub errors_by_code: BTreeMap<String, u64>,
    pub sum_us: u64,
    pub max_us: u64,
    pub buckets: [u64; BUCKETS_US.len()],
    /// Số lần gọi hoàn tất trong 60 giây gần nhất, chia ô 1 giây.
    pub per_second: [u32; 60],
    pub second_slot: u8,
    value: u32,
}

impl Default for ApiStats {
    fn default() -> Self {
        ApiStats {
            calls: 0,
            errors: 0,
            errors_by_code: BTreeMap::new(),
            sum_us: 0,
            max_us: 0,
            buckets: [0; BUCKETS_US.len()],
            per_second: [0; 60],
            second_slot: 0,
            value: 0,
        }
    }
}

impl ApiStats {
    pub fn p50_us(&self) -> Option<u64> {
        self.quantile(50)
    }

    pub fn p95_us(&self) -> Option<u64> {
        self.quantile(95)
    }

    fn quantile(&self, percent: u64) -> Option<u64> {
        if self.calls == 0 {
            return None;
        }
        let target = (self.calls * percent).div_ceil(100);
        let mut seen = 0u64;
        for (index, bound) in BUCKETS_US.iter().enumerate() {
            seen += self.buckets[index];
            if seen >= target {
                return Some(*bound);
            }
        }
        // Không bucket nào khớp (chỉ khi mảng rỗng — không xảy ra với const hiện tại):
        // trả bucket xa nhất thay vì panic.
        BUCKETS_US.last().copied()
    }

    pub fn rate_60s(&self) -> f64 {
        let total: u32 = self.per_second.iter().sum();
        f64::from(total) / 60.0
    }

    pub fn rate_1s(&self) -> u32 {
        self.value
    }

    fn tick(&mut self, second_slot: u8) {
        while self.second_slot != second_slot {
            self.second_slot = (self.second_slot + 1) % 60;
            self.per_second[self.second_slot as usize] = 0;
        }
        self.per_second[self.second_slot as usize] =
            self.per_second[self.second_slot as usize].saturating_add(1);
        self.value = self.per_second[self.second_slot as usize];
    }

    /// Cộng một span `api` vào thống kê: số gọi, tổng/max thời gian, bucket, lỗi theo mã.
    fn record(&mut self, span: &Span, slot: u8) {
        self.calls = self.calls.saturating_add(1);
        self.sum_us = self.sum_us.saturating_add(span.dur_us);
        self.max_us = self.max_us.max(span.dur_us);
        let bucket = BUCKETS_US
            .iter()
            .position(|bound| span.dur_us <= *bound)
            .unwrap_or(BUCKETS_US.len() - 1);
        self.buckets[bucket] = self.buckets[bucket].saturating_add(1);
        self.tick(slot);
        if span.status == Status::Error {
            self.errors = self.errors.saturating_add(1);
            if let Some(code) = &span.code {
                *self.errors_by_code.entry(code.clone()).or_insert(0) += 1;
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ExporterStats {
    pub queue_size: usize,
    pub capacity: usize,
    pub written_total: u64,
    pub dropped_total: u64,
    pub errors_total: u64,
    pub degraded: bool,
    pub last_success_ms: i64,
    pub last_error_ms: i64,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub program: String,
    pub started_ms: i64,
    pub spans_total: u64,
    pub spans_dropped: u64,
    pub spans_evicted: u64,
    pub active_spans: usize,
    pub active_overflow: u64,
    pub traces_total: u64,
    pub errors_total: u64,
    pub errors_by_code: BTreeMap<String, u64>,
    pub apis: BTreeMap<String, ApiStats>,
    pub exporter: ExporterStats,
}

// ------------------------------------------------------------------- state

struct State {
    program: String,
    start: Instant,
    spans: VecDeque<Span>,
    span_bytes: usize,
    spans_total: u64,
    spans_dropped: u64,
    spans_evicted: u64,

    traces_total: u64,
    errors_total: u64,
    errors_by_code: BTreeMap<String, u64>,
    apis: BTreeMap<&'static str, ApiStats>,
    queue: VecDeque<Queued>,
    queue_bytes: usize,
    written: u64,
    dropped_export: u64,
    write_errors: u64,
    degraded: bool,
    last_success_us: u64,
    last_error_us: u64,
    last_drop_us: u64,
    writer_error: String,
    /// Bật/tắt **xuất span ra stderr**. Metrics + ring luôn chạy; chỉ dòng span bị bỏ.
    /// Mặc định tắt vì vòng lặp nóng (game, server) sinh ~10^5 span/giây — in ra là
    /// 150 MB/s, làm phình console/pipe. Bật bằng `FLOW_OBS=stderr` (hoặc `flow run --trace`).
    export_spans: bool,
}

struct Global {
    state: Mutex<State>,
    wake: Condvar,
    /// Span đang mở; trần `ACTIVE_SPANS`, vượt thì vẫn đếm aggregate và tăng
    /// overflow (specs/observability.md §2).
    active_now: AtomicUsize,
    active_overflow: AtomicU64,
    /// Số dòng writer đã pop nhưng chưa ghi xong. `shutdown` phải chờ cả số này,
    /// nếu không `process::exit` sẽ giết writer giữa lúc ghi và mất dòng cuối.
    writing: AtomicU64,
}

static OBS: OnceLock<Global> = OnceLock::new();
static TRACE_IDS: AtomicU64 = AtomicU64::new(1);
static NEXT_THREAD_ID: AtomicU64 = AtomicU64::new(1);

fn global() -> Option<&'static Global> {
    OBS.get()
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

fn now_us(global: &Global, state: &State) -> u64 {
    let _ = global;
    state.start.elapsed().as_micros().min(u128::from(u64::MAX)) as u64
}

fn epoch_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

fn thread_id() -> u64 {
    thread_local! {
        static ID: u64 = NEXT_THREAD_ID.fetch_add(1, Ordering::Relaxed);
    }
    ID.with(|id| *id)
}

// ------------------------------------------------------------- trace context

/// Ngữ cảnh trace để truyền sang thread con (`parallel`).
#[derive(Clone)]
pub struct TraceCtx {
    pub id: u64,
    seq: Arc<AtomicU32>,
    parent: Option<u32>,
    /// Mốc bắt đầu trace, để thread con tính `start_us` đúng.
    started: Instant,
}

struct Active {
    trace: u64,
    seq: Arc<AtomicU32>,
    stack: Vec<u32>,
    started: Instant,
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
    static ROOT: RefCell<Option<Open>> = const { RefCell::new(None) };
}

// Trace theo **task** khi chạy trên tokio (transport async): một request là một task,
// có thể đổi thread sau mỗi `.await`, nên thread-local không còn đúng. Ngoài scope
// (đường sync cũ, thread con của `parallel`) vẫn dùng thread-local.
#[cfg(feature = "async")]
tokio::task_local! {
    static TASK_ACTIVE: RefCell<Option<Active>>;
    static TASK_ROOT: RefCell<Option<Open>>;
}

fn with_active<R>(f: impl FnOnce(&mut Option<Active>) -> R) -> R {
    #[cfg(feature = "async")]
    if TASK_ACTIVE.try_with(|_| ()).is_ok() {
        return TASK_ACTIVE.with(|slot| f(&mut slot.borrow_mut()));
    }
    ACTIVE.with(|slot| f(&mut slot.borrow_mut()))
}

fn with_root<R>(f: impl FnOnce(&mut Option<Open>) -> R) -> R {
    #[cfg(feature = "async")]
    if TASK_ROOT.try_with(|_| ()).is_ok() {
        return TASK_ROOT.with(|slot| f(&mut slot.borrow_mut()));
    }
    ROOT.with(|slot| f(&mut slot.borrow_mut()))
}

/// Bắt đầu trace trên thread hiện tại (`run`, `request`, `job`, `gui`).
pub fn begin_trace(kind: &'static str, name: &'static str) -> bool {
    if global().is_none() {
        return false;
    }
    let id = TRACE_IDS.fetch_add(1, Ordering::Relaxed) + 1;
    let seq = Arc::new(AtomicU32::new(0));
    with_active(|active| {
        *active = Some(Active {
            trace: id,
            seq: Arc::clone(&seq),
            stack: Vec::new(),
            started: Instant::now(),
        });
    });
    let open = begin(kind, name);
    with_root(|root| *root = open);
    true
}

/// Kết thúc trace: đóng span root đang mở.
pub fn end_trace(result: &FlowResult<()>) {
    let open = with_root(|root| root.take());
    if let Some(open) = open {
        match result {
            Ok(()) => finish(open, Status::Ok, None),
            Err(error) => finish(open, Status::Error, Some(error.code.clone())),
        }
    }
    with_active(|active| *active = None);
}

/// Ngữ cảnh hiện tại (để thread con nối đúng trace cha).
pub fn current_ctx() -> Option<TraceCtx> {
    with_active(|active| {
        active.as_ref().map(|current| TraceCtx {
            id: current.trace,
            seq: Arc::clone(&current.seq),
            parent: current.stack.last().copied(),
            started: current.started,
        })
    })
}

/// Áp ngữ cảnh vào thread hiện tại (gọi trong thân thread con).
pub fn adopt(ctx: &TraceCtx) {
    if global().is_none() {
        return;
    }
    with_active(|active| {
        *active = Some(Active {
            trace: ctx.id,
            seq: Arc::clone(&ctx.seq),
            stack: ctx.parent.into_iter().collect(),
            started: ctx.started,
        });
    });
}

struct Open {
    trace: u64,
    seq: u32,
    parent: Option<u32>,
    kind: &'static str,
    name: &'static str,
    start: Instant,
    start_ms: i64,
    start_us: u64,
    cpu_start_us: Option<u64>,
    alloc_start: (u64, u64),
    fields: Vec<(String, String)>,
}

/// `[observability] api_spans = false`: không đo từng lời gọi API (specs/observability.md §1.1).
static API_SPANS: AtomicBool = AtomicBool::new(true);

/// Chỉ đo CPU time của thread khi có nơi đọc (dashboard `[observability]` hoặc
/// xuất span ra stderr) — bỏ 2 syscall mỗi span trên đường mặc định (`specs/observability.md` §2).
static CPU_DETAIL: AtomicBool = AtomicBool::new(false);

/// Bật đo `cpu_us` cho các span mở sau thời điểm này (`obs_http::start` và `obs::init`
/// khi `FLOW_OBS=stderr` gọi).
pub fn enable_cpu_detail() {
    CPU_DETAIL.store(true, Ordering::Relaxed);
}

/// Bật/tắt span của từng lời gọi API; codegen gọi đúng một lần, trước `init`. `FLOW_OBS=stderr` bật lại.
pub fn api_spans(on: bool) {
    API_SPANS.store(on || spans_export_enabled(), Ordering::Relaxed);
}

fn begin_api(name: &'static str) -> Option<Open> {
    if !API_SPANS.load(Ordering::Relaxed) {
        return None;
    }
    begin("api", name)
}

/// Như [`note_current`] cho thân API: span của API đang tắt thì bỏ, không ghi nhầm vào span cha.
pub fn note_api(key: &str, value: impl AsRef<str>) {
    if API_SPANS.load(Ordering::Relaxed) {
        note_current(key, value);
    }
}

fn begin(kind: &'static str, name: &'static str) -> Option<Open> {
    let global = global()?;
    let now_active = global.active_now.fetch_add(1, Ordering::AcqRel) + 1;
    if now_active > ACTIVE_SPANS {
        global.active_overflow.fetch_add(1, Ordering::Relaxed);
    }
    let now = Instant::now();
    let (trace, seq, parent, start_us) = with_active(|slot| {
        let current = slot.get_or_insert_with(|| Active {
            trace: TRACE_IDS.fetch_add(1, Ordering::Relaxed),
            seq: Arc::new(AtomicU32::new(0)),
            stack: Vec::new(),
            started: now,
        });
        let seq = current.seq.fetch_add(1, Ordering::AcqRel);
        let parent = current.stack.last().copied();
        current.stack.push(seq);
        let start_us = now
            .saturating_duration_since(current.started)
            .as_micros()
            .min(u128::from(u64::MAX)) as u64;
        (current.trace, seq, parent, start_us)
    });
    with_notes(|notes| notes.push(Vec::new()));
    let start_ms = if parent.is_none() { epoch_ms() } else { 0 };
    let cpu_start_us = if CPU_DETAIL.load(Ordering::Relaxed) {
        crate::cpu::thread_cpu_us()
    } else {
        None
    };
    Some(Open {
        trace,
        seq,
        parent,
        kind,
        name,
        start: now,
        start_ms,
        start_us,
        cpu_start_us,
        alloc_start: crate::alloc::snapshot(),
        fields: Vec::new(),
    })
}

/// Gắn input đã redact vào span đang mở (codegen mở span quanh lời gọi API).
pub fn note_current(key: &str, value: impl AsRef<str>) {
    let text = value.as_ref();
    let mut trimmed: String = text.chars().take(FIELD_MAX_CHARS).collect();
    if text.chars().count() > FIELD_MAX_CHARS {
        trimmed.push('…');
    }
    with_notes(|stack| {
        let Some(current) = stack.last_mut() else {
            return;
        };
        if current.len() < MAX_FIELDS {
            current.push((key.to_string(), trimmed));
        }
    });
}

thread_local! {
    /// Buffer note theo từng span đang mở (LIFO). `note_current` ghi vào span trong
    /// cùng, không phải "span kế tiếp hoàn tất" — nếu không field của request sẽ
    /// dính sang span API đầu tiên chạy bên trong handler.
    static NOTES: RefCell<Vec<Vec<(String, String)>>> = const { RefCell::new(Vec::new()) };
}

// Bản task-local của NOTES cho request async.
#[cfg(feature = "async")]
tokio::task_local! {
    static TASK_NOTES: RefCell<Vec<Vec<(String, String)>>>;
}

fn with_notes<R>(f: impl FnOnce(&mut Vec<Vec<(String, String)>>) -> R) -> R {
    #[cfg(feature = "async")]
    if TASK_NOTES.try_with(|_| ()).is_ok() {
        return TASK_NOTES.with(|slot| f(&mut slot.borrow_mut()));
    }
    NOTES.with(|slot| f(&mut slot.borrow_mut()))
}

/// Chạy một request trong scope task-local: trace/notes đi theo task khi `.await`
/// đổi thread. Transport async gọi hàm này cho mỗi request.
#[cfg(feature = "async")]
pub async fn scope_request<F>(future: F) -> F::Output
where
    F: std::future::Future,
{
    TASK_ACTIVE
        .scope(
            RefCell::new(None),
            TASK_ROOT.scope(
                RefCell::new(None),
                TASK_NOTES.scope(RefCell::new(Vec::new()), future),
            ),
        )
        .await
}

/// Lấy note đã gom từ lần gọi API hiện tại rồi xoá (tránh rò sang span sau).
fn take_notes(open: &mut Open) {
    with_notes(|stack| {
        let Some(mut mine) = stack.pop() else {
            return;
        };
        if open.fields.len() + mine.len() > MAX_FIELDS {
            mine.truncate(MAX_FIELDS.saturating_sub(open.fields.len()));
        }
        open.fields.append(&mut mine);
    });
}

fn finish(mut open: Open, status: Status, code: Option<String>) {
    let Some(global) = global() else {
        return;
    };
    global.active_now.fetch_sub(1, Ordering::AcqRel);
    // Xoá span khỏi stack; nếu finish lệch thứ tự thì bỏ qua an toàn.
    with_active(|active| {
        if let Some(current) = active.as_mut() {
            if current.stack.last().copied() == Some(open.seq) {
                current.stack.pop();
            }
        }
    });
    take_notes(&mut open);
    let dur_us = open.start.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
    let (alloc_end_bytes, alloc_end_count) = crate::alloc::snapshot();
    let span = Span {
        trace: open.trace,
        seq: open.seq,
        parent: open.parent,
        kind: open.kind,
        name: open.name,
        thread: thread_id(),
        start_ms: open.start_ms,
        start_us: open.start_us,
        cpu_us: open
            .cpu_start_us
            .and_then(|start| crate::cpu::thread_cpu_us().map(|end| end.saturating_sub(start)))
            .unwrap_or(0),
        alloc_bytes: alloc_end_bytes.saturating_sub(open.alloc_start.0),
        alloc_count: alloc_end_count.saturating_sub(open.alloc_start.1),
        dur_us,
        status,
        code,
        fields: open.fields,
    };
    record(global, span);
}

/// Span đã đóng, chờ observer dựng dòng + ghi. `bytes` là **ước lượng** kích
/// thước dòng, tính không cấp phát — dùng cho giới hạn hàng đợi và ring.
struct QueuedSpan {
    span: Span,
    bytes: usize,
}

/// Một mục trong hàng đợi của observer: hoặc span (phải dựng dòng + cộng dồn), hoặc
/// dòng **đã render sẵn** (`log.*`, lifecycle, lỗi top-level).
///
/// Vì sao dòng đã render cũng đi qua hàng đợi: nếu main thread tự `eprintln!` thì khi
/// stderr là pipe không ai đọc, **main thread chặn vĩnh viễn** (đo được: quá 50 s không
/// thoát) và `eprintln!` còn panic khi handle không hợp lệ (ứng dụng GUI không console).
/// Chỉ thread observer được chạm stderr.
enum Queued {
    Span(QueuedSpan),
    Line(String),
}

/// Ước lượng độ dài dòng JSON của span, không cấp phát. Chỉ dùng để áp giới hạn
/// bộ nhớ (spec §5); không cần chính xác tuyệt đối.
fn estimate_bytes(span: &Span) -> usize {
    let mut bytes = 160 + span.name.len() + span.kind.len();
    if let Some(code) = &span.code {
        bytes += code.len() + 12;
    }
    for (key, value) in &span.fields {
        bytes += key.len() + value.len() + 6;
    }
    bytes
}

/// Đưa span vào hàng đợi. Thread nghiệp vụ **không** dựng dòng, không cộng dồn,
/// không syscall, không chờ I/O — toàn bộ việc đó ở thread observer.
fn record(global: &'static Global, span: Span) {
    let bytes = estimate_bytes(&span);
    let mut state = lock(&global.state);
    // Drop newest khi event quá lớn hoặc hàng đợi đầy: không block business thread.
    if bytes > QUEUE_EVENT_BYTES || state.queue.len() >= QUEUE_EVENTS {
        state.dropped_export = state.dropped_export.saturating_add(1);
        state.last_drop_us = now_us(global, &state);
        state.degraded = true;
        return;
    }
    let was_empty = state.queue.is_empty();
    state.queue_bytes = state.queue_bytes.saturating_add(bytes);
    state
        .queue
        .push_back(Queued::Span(QueuedSpan { span, bytes }));
    drop(state);
    // Chỉ đánh thức khi hàng đợi vừa từ rỗng sang có: observer đã kiểm hàng đợi
    // dưới khoá trước khi chờ nên không mất wakeup.
    if was_empty {
        global.wake.notify_one();
    }
}

/// Đưa một dòng **đã render** (`log.*`, lifecycle, lỗi top-level) vào hàng đợi để
/// thread observer ghi. Không chặn, không panic — đầy thì drop newest và đếm.
///
/// Fallback khi observability chưa init (ví dụ gọi `log.*` trước `runtime::init`, hoặc
/// trên wasm): ghi best-effort bằng `write_all`, **bỏ qua lỗi** (không `eprintln!`).
pub fn emit_line(line: &str) {
    let Some(global) = global() else {
        best_effort_stderr(line);
        return;
    };
    let bytes = line.len() + 1;
    let mut state = lock(&global.state);
    if bytes > QUEUE_EVENT_BYTES || state.queue.len() >= QUEUE_EVENTS {
        state.dropped_export = state.dropped_export.saturating_add(1);
        state.last_drop_us = now_us(global, &state);
        state.degraded = true;
        return;
    }
    let was_empty = state.queue.is_empty();
    state.queue_bytes = state.queue_bytes.saturating_add(bytes);
    state.queue.push_back(Queued::Line(line.to_string()));
    drop(state);
    if was_empty {
        global.wake.notify_one();
    }
}

/// Ghi thẳng stderr khi chưa có observer: dùng `write_all` và **bỏ qua** lỗi.
fn best_effort_stderr(line: &str) {
    use std::io::Write;
    let mut handle = std::io::stderr().lock();
    let _ = handle.write_all(line.as_bytes());
    let _ = handle.write_all(b"\n");
}
/// Cộng dồn thống kê + đẩy vào ring. Chạy ở thread observer.
fn aggregate(state: &mut State, span: Span, size: usize, slot: u8) {
    if span.kind == "api" {
        state.apis.entry(span.name).or_default().record(&span, slot);
    }
    if span.status == Status::Error {
        state.errors_total = state.errors_total.saturating_add(1);
        if let Some(code) = &span.code {
            *state.errors_by_code.entry(code.clone()).or_insert(0) += 1;
        }
    }
    if span.kind != "api" && span.parent.is_none() {
        state.traces_total = state.traces_total.saturating_add(1);
    }

    // Ring (bounded theo số span và byte ước lượng).
    if size > SPAN_MAX_BYTES {
        state.spans_dropped = state.spans_dropped.saturating_add(1);
        return;
    }
    state.spans.push_back(span);
    state.span_bytes = state.span_bytes.saturating_add(size);
    state.spans_total = state.spans_total.saturating_add(1);
    while state.spans.len() > RING_SPANS || state.span_bytes > RING_BYTES {
        let Some(old) = state.spans.pop_front() else {
            break;
        };
        state.span_bytes = state.span_bytes.saturating_sub(estimate_bytes(&old));
        state.spans_evicted = state.spans_evicted.saturating_add(1);
    }
}

fn render_span_line(span: &Span) -> String {
    // `write!` ghi thẳng vào buffer, bỏ ~12 cấp phát `to_string()` mỗi span.
    // Đầu ra giữ nguyên từng byte — test `span_line_matches_exact_json` khoá điều đó.
    use std::fmt::Write as _;
    let mut out = String::with_capacity(160);
    let _ = write!(
        out,
        "{{\"flow\":\"span\",\"trace\":{},\"seq\":{},\"parent\":",
        span.trace, span.seq
    );
    match span.parent {
        Some(parent) => {
            let _ = write!(out, "{parent}");
        }
        None => out.push_str("null"),
    }
    let _ = write!(
        out,
        ",\"kind\":\"{}\",\"name\":{},\"thread\":{},\"start_us\":{},\"cpu_us\":{},\"alloc_bytes\":{},\"alloc_count\":{},\"dur_us\":{},\"status\":\"{}\"",
        span.kind,
        crate::json_string(span.name),
        span.thread,
        span.start_us,
        span.cpu_us,
        span.alloc_bytes,
        span.alloc_count,
        span.dur_us,
        span.status.as_str()
    );
    if let Some(code) = &span.code {
        let _ = write!(out, ",\"code\":{}", crate::json_string(code));
    }
    out.push_str(",\"fields\":{");
    let mut first = true;
    for (key, value) in &span.fields {
        if !first {
            out.push(',');
        }
        first = false;
        let _ = write!(
            out,
            "{}:{}",
            crate::json_string(key),
            crate::json_string(value)
        );
    }
    out.push_str("}}");
    out
}

// --------------------------------------------------------------- public API

/// Span quanh một lời gọi API trả `result`. Codegen dùng hàm này cho mọi module
/// API nên không API nào có thể "quên" instrumentation.
pub fn call_result<T>(name: &'static str, body: impl FnOnce() -> FlowResult<T>) -> FlowResult<T> {
    let Some(open) = begin_api(name) else {
        return body();
    };
    let result = body();
    match &result {
        Ok(_) => finish(open, Status::Ok, None),
        Err(error) => finish(open, Status::Error, Some(error.code.clone())),
    }
    result
}

/// Như [`call_result`] cho API **async**: span mở trước khi await, đóng sau khi xong.
///
/// Dùng `block_on` ở entrypoint/nhánh thread nên future chạy trên thread hiện tại ⇒
/// thread-local context vẫn đúng (không dùng `tokio::spawn` cho code người dùng).
#[cfg(feature = "async")]
pub async fn call_result_async<T, F>(name: &'static str, future: F) -> FlowResult<T>
where
    F: std::future::Future<Output = FlowResult<T>>,
{
    let Some(open) = begin_api(name) else {
        return future.await;
    };
    let result = future.await;
    match &result {
        Ok(_) => finish(open, Status::Ok, None),
        Err(error) => finish(open, Status::Error, Some(error.code.clone())),
    }
    result
}

/// Như [`call_result`] cho API trả giá trị thường (`json.stringify`, `os.args`...).
pub fn call_value<T>(name: &'static str, body: impl FnOnce() -> T) -> T {
    let Some(open) = begin_api(name) else {
        return body();
    };
    let value = body();
    finish(open, Status::Ok, None);
    value
}

/// Span cho API không trả result (`print`, `log.*`) mà codegen vẫn cần bọc.
pub fn call_unit(name: &'static str, body: impl FnOnce()) {
    let Some(open) = begin_api(name) else {
        body();
        return;
    };
    body();
    finish(open, Status::Ok, None);
}

/// Guard cho span mở bằng tay (`print`). Nếu không `end` (return/panic) thì
/// `Drop` ghi `aborted` — không mất dấu span.
pub struct Guard {
    open: Option<Open>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(open) = self.open.take() {
            finish(open, Status::Aborted, None);
        }
    }
}

/// Mở span ở dạng guard (dùng cho statement, để `?` vẫn ở scope hàm gọi).
pub fn span(name: &'static str) -> Guard {
    Guard {
        open: begin_api(name),
    }
}

/// Span cho **chặng nội bộ** của transport (đọc request, parse, gọi handler, ghi
/// response). `name` phải thuộc allowlist trong `specs/observability.md §2.2`; đây
/// không phải API registry nên không đi qua conformance của registry.
pub fn phase(name: &'static str) -> Guard {
    Guard {
        open: begin("phase", name),
    }
}

/// Đóng span guard với trạng thái ok.
pub fn end(mut guard: Guard) {
    if let Some(open) = guard.open.take() {
        finish(open, Status::Ok, None);
    }
}

/// Ghi nhận `flow run` hỏng giữa chừng: span aborted thay vì mất dấu.
pub fn mark_aborted() {
    let Some(open) = begin("api", "aborted") else {
        return;
    };
    finish(open, Status::Aborted, None);
}

// ---------------------------------------------------------------- exporter

/// Có xuất dòng span ra stderr không (`FLOW_OBS=stderr|1|on|true`).
///
/// Collector (metrics + ring) **luôn** chạy; cờ này chỉ quyết định có render + ghi dòng span
/// hay không. Lý do mặc định tắt: đo được 9,4 GB stderr trong 60 giây với vòng lặp gọi API
/// dày (≈156 MB/s) — console/pipe phình ngay, còn RAM của chương trình thì không.
pub(crate) fn spans_export_enabled() -> bool {
    match std::env::var("FLOW_OBS") {
        Ok(value) => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "stderr" | "1" | "on" | "true" | "yes"
        ),
        Err(_) => false,
    }
}
/// Khởi động collector + writer thread. Idempotent.
pub fn init(program: &str) {
    let export_spans = spans_export_enabled();
    if export_spans {
        enable_cpu_detail();
    }
    let global: &'static Global = OBS.get_or_init(|| Global {
        state: Mutex::new(State {
            program: program.to_string(),
            start: Instant::now(),
            spans: VecDeque::new(),
            span_bytes: 0,
            spans_total: 0,
            spans_dropped: 0,
            spans_evicted: 0,

            traces_total: 0,
            errors_total: 0,
            errors_by_code: BTreeMap::new(),
            apis: BTreeMap::new(),
            queue: VecDeque::new(),
            queue_bytes: 0,
            written: 0,
            dropped_export: 0,
            write_errors: 0,
            degraded: false,
            last_success_us: 0,
            last_error_us: 0,
            last_drop_us: 0,
            writer_error: String::new(),
            export_spans,
        }),
        wake: Condvar::new(),
        active_now: AtomicUsize::new(0),
        active_overflow: AtomicU64::new(0),
        writing: AtomicU64::new(0),
    });
    if !WRITER_STARTED.swap(true, Ordering::AcqRel) {
        global_writer(global);
    }
}

static WRITER_STARTED: AtomicBool = AtomicBool::new(false);

fn drain_batch(queue: &mut VecDeque<Queued>, queue_bytes: &mut usize) -> (Vec<Queued>, usize) {
    let queue_len = queue.len();
    let batch: Vec<Queued> = queue.drain(..).collect();
    *queue_bytes = 0;
    (batch, queue_len)
}

fn prepare_batch(batch: Vec<Queued>, export_spans: bool) -> (Vec<u8>, Vec<QueuedSpan>) {
    let mut out: Vec<u8> = if export_spans {
        Vec::with_capacity(batch.len() * 192)
    } else {
        Vec::new()
    };
    let mut spans: Vec<QueuedSpan> = Vec::new();
    for item in batch {
        match item {
            // Dòng đã render sẵn: ghi nguyên, không cộng dồn.
            Queued::Line(text) => {
                out.extend_from_slice(text.as_bytes());
                out.push(b'\n');
            }
            Queued::Span(queued) => {
                // Metrics/ring vẫn cần span; chỉ dòng text là tuỳ cờ export.
                if export_spans {
                    out.extend_from_slice(render_span_line(&queued.span).as_bytes());
                    out.push(b'\n');
                }
                spans.push(queued);
            }
        }
    }
    (out, spans)
}

fn can_recover(degraded: bool, queue_len: usize, now_us: u64, last_drop_us: u64) -> bool {
    degraded && queue_len * 2 < QUEUE_EVENTS && now_us.saturating_sub(last_drop_us) > 5_000_000
}

fn global_writer(global: &'static Global) {
    let spawned = std::thread::Builder::new()
        .name("flow-observer".to_string())
        .spawn(move || {
            use std::io::Write;
            let stderr = std::io::stderr();
            loop {
                let mut state = lock(&global.state);
                while state.queue.is_empty() {
                    // Chỉ dừng khi hàng đợi thật sự rỗng; nếu kiểm OBS_STOP sau
                    // `wait` mà trước khi xét lại queue thì dòng cuối bị bỏ.
                    if OBS_STOP.load(Ordering::Acquire) {
                        return;
                    }
                    let (next, _timeout) = global
                        .wake
                        .wait_timeout(state, Duration::from_millis(200))
                        .unwrap_or_else(|poison| poison.into_inner());
                    state = next;
                }
                // Lấy **cả lô** dưới một lần khoá: thread nghiệp vụ không phải chờ
                // trong lúc dựng dòng/ghi. Đọc `queue_len` trước khi `drain` để recovery
                // phản ánh đúng backlog thực tế (specs/observability.md §5).
                let inner = &mut *state;
                let (batch, queue_len) = drain_batch(&mut inner.queue, &mut inner.queue_bytes);
                // Snapshot các counter cần cho recovery trước khi nhả lock.
                let now = now_us(global, &state);
                let export_spans = state.export_spans;
                // Đánh dấu "đang ghi" TRƯỚC khi nhả khoá: từ đây tới lúc cộng dồn
                // xong, `shutdown` không được thấy idle (nếu không sẽ bỏ lô đang xử lý).
                global.writing.fetch_add(1, Ordering::AcqRel);
                drop(state);

                // Dựng dòng cho cả lô rồi ghi MỘT lần: 6000 span trước đây là 6000
                // syscall write (đo được ~1,5 us/dòng). Khi không có gì để ghi thì
                // không cấp phát `out` và bỏ qua khoá stderr.
                let (out, spans) = prepare_batch(batch, export_spans);
                let written = if out.is_empty() {
                    Ok(())
                } else {
                    let mut handle = stderr.lock();
                    handle.write_all(&out)
                };
                match written {
                    Ok(()) => {
                        let mut state = lock(&global.state);
                        state.written = state.written.saturating_add(spans.len() as u64);
                        state.last_success_us = now;
                        // Recovery: backlog < 50%, write thành công, không drop mới 5s.
                        if can_recover(state.degraded, queue_len, now, state.last_drop_us) {
                            state.degraded = false;
                            state.writer_error.clear();
                        }
                    }
                    Err(error) => {
                        let mut state = lock(&global.state);
                        state.write_errors = state.write_errors.saturating_add(1);
                        state.last_error_us = now;
                        state.degraded = true;
                        state.writer_error = error.to_string();
                    }
                }
                // Cộng dồn + ring ở observer, sau khi đã ghi (không giữ khoá lúc ghi).
                {
                    let mut state = lock(&global.state);
                    let slot = (now / 1_000_000 % 60) as u8;
                    for queued in spans {
                        aggregate(&mut state, queued.span, queued.bytes, slot);
                    }
                }
                // Thứ tự quan trọng: cập nhật counter TRƯỚC khi báo "không còn ghi dở",
                // nếu không `shutdown` có thể thấy idle lúc `written_total` chưa tăng.
                global.writing.fetch_sub(1, Ordering::AcqRel);
                global.wake.notify_all();
            }
        });
    if spawned.is_err() {
        // Không có writer: collector vẫn chạy; trạng thái quan sát được qua
        // `exporter()` (degraded + errors).
        let mut state = lock(&global.state);
        state.degraded = true;
        state.write_errors = state.write_errors.saturating_add(1);
        state.writer_error = "không tạo được observer thread".to_string();
    }
}

static OBS_STOP: AtomicBool = AtomicBool::new(false);

/// Dừng writer và chờ flush trong thời gian còn lại (finalize gọi).
/// Chờ exporter ghi hết rồi mới cho process thoát.
///
/// Không poll: writer đánh thức qua cùng condvar ngay khi ghi xong, nên thời gian
/// thoát là "đủ để ghi nốt" chứ không phải bội số của một nhịp ngủ. `deadline` chỉ
/// là van an toàn cho trường hợp stderr bị chặn vô hạn (pipe/agent không đọc), không
/// phải cơ chế chờ bình thường — nên đặt rộng cũng không làm chậm đường thoát.
pub fn shutdown(deadline: Instant) {
    OBS_STOP.store(true, Ordering::Release);
    let Some(global) = global() else {
        return;
    };
    global.wake.notify_all();
    let mut state = lock(&global.state);
    loop {
        let idle = state.queue.is_empty() && global.writing.load(Ordering::Acquire) == 0;
        if idle || Instant::now() >= deadline {
            return;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        let (next, _) = global
            .wake
            .wait_timeout(state, remaining)
            .unwrap_or_else(|poison| poison.into_inner());
        state = next;
    }
}

/// Snapshot typed cho monitoring (M5 render JSON/Prometheus từ đây).
pub fn snapshot() -> Option<Snapshot> {
    let global = global()?;
    let state = lock(&global.state);
    let now = now_us(global, &state);
    Some(Snapshot {
        program: state.program.clone(),
        started_ms: epoch_ms() - (now / 1_000) as i64,
        spans_total: state.spans_total,
        spans_dropped: state.spans_dropped,
        spans_evicted: state.spans_evicted,
        active_spans: global.active_now.load(Ordering::Acquire),
        active_overflow: global.active_overflow.load(Ordering::Acquire),
        traces_total: state.traces_total,
        errors_total: state.errors_total,
        errors_by_code: state.errors_by_code.clone(),
        apis: state
            .apis
            .iter()
            .map(|(name, stats)| ((*name).to_string(), stats.clone()))
            .collect(),
        exporter: ExporterStats {
            queue_size: state.queue.len(),
            capacity: QUEUE_EVENTS,
            written_total: state.written,
            dropped_total: state.dropped_export,
            errors_total: state.write_errors,
            degraded: state.degraded,
            last_success_ms: ms_since(now, state.last_success_us),
            last_error_ms: ms_since(now, state.last_error_us),
        },
    })
}

fn ms_since(now_us: u64, then_us: u64) -> i64 {
    if then_us == 0 {
        -1
    } else {
        ((now_us.saturating_sub(then_us)) / 1_000) as i64
    }
}

/// Span gần nhất theo thứ tự hoàn tất, mới nhất ở cuối.
pub fn recent_spans(limit: usize) -> Vec<Span> {
    let Some(global) = global() else {
        return Vec::new();
    };
    let state = lock(&global.state);
    let skip = state.spans.len().saturating_sub(limit);
    state.spans.iter().skip(skip).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emit_line_never_panics_without_observer() {
        // `log.*`/lifecycle gọi hàm này cả trước `runtime::init` lẫn trên wasm: phải là
        // best-effort, không panic, không chặn (stderr có thể là handle hỏng của app GUI).
        emit_line("{\"level\":\"info\",\"message\":\"probe\"}");
        emit_line("");
    }
    #[test]
    fn quantile_uses_buckets_and_is_none_without_calls() {
        let mut stats = ApiStats::default();
        assert_eq!(stats.p50_us(), None);
        stats.calls = 100;
        stats.buckets[3] = 50; // <= 100µs
        stats.buckets[10] = 50; // <= 25ms
        assert_eq!(stats.p50_us(), Some(BUCKETS_US[3]));
        assert_eq!(stats.p95_us(), Some(BUCKETS_US[10]));
    }

    #[test]
    fn rate_window_counts_last_second() {
        let mut stats = ApiStats {
            calls: 3,
            ..ApiStats::default()
        };
        stats.tick(5);
        assert_eq!(stats.rate_1s(), 1);
        stats.tick(5);
        assert_eq!(stats.rate_1s(), 2);
        // Nhảy sang giây khác: ô mới bắt đầu lại.
        stats.tick(6);
        assert_eq!(stats.rate_1s(), 1);
    }

    #[test]
    fn span_line_is_valid_json_shape_and_redacts_by_construction() {
        let span = Span {
            trace: 1,
            seq: 2,
            parent: None,
            kind: "api",
            name: "fs.read_text",
            thread: 3,
            start_ms: 0,
            start_us: 0,
            cpu_us: 0,
            alloc_bytes: 0,
            alloc_count: 0,
            dur_us: 12,
            status: Status::Error,
            code: Some("E4007".to_string()),
            fields: vec![("bytes".to_string(), "12".to_string())],
        };
        let line = render_span_line(&span);
        assert!(line.starts_with("{\"flow\":\"span\",\"trace\":1,\"seq\":2,\"parent\":null"));
        assert!(line.contains("\"status\":\"error\""));
        assert!(line.contains("\"code\":\"E4007\""));
        assert_eq!(
            line,
            "{\"flow\":\"span\",\"trace\":1,\"seq\":2,\"parent\":null,\"kind\":\"api\",\"name\":\"fs.read_text\",\"thread\":3,\"start_us\":0,\"cpu_us\":0,\"alloc_bytes\":0,\"alloc_count\":0,\"dur_us\":12,\"status\":\"error\",\"code\":\"E4007\",\"fields\":{\"bytes\":\"12\"}}"
        );
    }

    #[test]
    fn note_truncates_caps_and_stays_with_its_span() {
        with_notes(|notes| notes.clear());
        with_notes(|notes| notes.push(Vec::new()));
        for index in 0..12 {
            note_current(&format!("k{index}"), "v");
        }
        let long: String = "x".repeat(FIELD_MAX_CHARS + 10);
        note_current("long", &long);
        with_notes(|stack| {
            let mine = stack.last().expect("buffer của span");
            assert!(mine.len() <= MAX_FIELDS);
            assert!(mine
                .iter()
                .all(|(_, value)| value.chars().count() <= FIELD_MAX_CHARS + 1));
        });
        // Span con có buffer riêng: note của span cha không lọt sang.
        with_notes(|notes| notes.push(Vec::new()));
        note_current("child", "1");
        with_notes(|stack| {
            assert_eq!(stack.len(), 2);
            assert_eq!(stack[1].len(), 1);
            assert!(stack[0].iter().all(|(key, _)| key != "child"));
        });
        with_notes(|notes| notes.clear());
    }

    /// Transport async đổi thread sau mỗi `.await`; trace phải đi theo task, không
    /// theo thread (nếu không hai request chạy chồng sẽ trộn span).
    #[cfg(feature = "async")]
    #[test]
    fn trace_scope_isolated_between_async_tasks() {
        init("test-scope");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        runtime.block_on(async {
            assert!(current_ctx().is_none(), "ngoài scope không có trace");
            let first = tokio::spawn(scope_request(async {
                begin_trace("request", "a");
                let id = current_ctx().expect("trace trong scope").id;
                tokio::task::yield_now().await;
                assert_eq!(
                    current_ctx().expect("vẫn trong scope").id,
                    id,
                    "đổi thread không được đổi trace"
                );
                end_trace(&Ok(()));
                id
            }));
            let second = tokio::spawn(scope_request(async {
                begin_trace("request", "b");
                let id = current_ctx().expect("trace trong scope").id;
                tokio::task::yield_now().await;
                end_trace(&Ok(()));
                id
            }));
            let a = first.await.expect("task a");
            let b = second.await.expect("task b");
            assert_ne!(a, b, "hai task phải có trace riêng");
            assert!(current_ctx().is_none(), "sau scope không rò trace");
        });
    }

    #[test]
    fn cpu_detail_off_by_default_and_measures_when_enabled() {
        init("test-cpu");
        let prev = CPU_DETAIL.load(Ordering::Relaxed);
        CPU_DETAIL.store(false, Ordering::Relaxed);
        let off = begin("api", "cpu.off").expect("span khi tắt cpu_detail");
        assert!(
            off.cpu_start_us.is_none(),
            "tắt cpu_detail thì không gọi thread_cpu_us"
        );
        finish(off, Status::Ok, None);

        enable_cpu_detail();
        assert!(CPU_DETAIL.load(Ordering::Relaxed));
        let on = begin("api", "cpu.on").expect("span khi bật cpu_detail");
        if crate::cpu::thread_cpu_us().is_some() {
            assert!(
                on.cpu_start_us.is_some(),
                "bật cpu_detail phải lấy mốc CPU của thread"
            );
        }
        finish(on, Status::Ok, None);
        CPU_DETAIL.store(prev, Ordering::Relaxed);
    }

    #[test]
    fn root_span_has_start_ms_and_child_span_is_zero() {
        init("test-start-ms");
        assert!(begin_trace("request", "root"));
        with_root(|slot| {
            let root = slot.as_ref().expect("root span");
            assert!(root.parent.is_none());
            assert!(root.start_ms > 0, "span gốc phải có start_ms");
        });
        let child = begin("api", "child.op").expect("child span");
        assert!(child.parent.is_some());
        assert_eq!(child.start_ms, 0, "span con không gọi epoch_ms");
        finish(child, Status::Ok, None);
        end_trace(&Ok(()));
        assert!(current_ctx().is_none());
    }

    #[test]
    fn drain_batch_reports_len_before_drain_and_recovery_respects_half_queue() {
        let mut queue = VecDeque::new();
        queue.push_back(Queued::Line("a".to_string()));
        queue.push_back(Queued::Line("b".to_string()));
        queue.push_back(Queued::Line("c".to_string()));
        let mut queue_bytes = 6;
        let (batch, queue_len) = drain_batch(&mut queue, &mut queue_bytes);
        assert_eq!(queue_len, 3);
        assert_eq!(batch.len(), 3);
        assert!(queue.is_empty());
        assert_eq!(queue_bytes, 0);

        assert!(
            !can_recover(true, QUEUE_EVENTS / 2, 10_000_000, 0),
            "backlog >= 50% không được tự thoát degraded"
        );
        assert!(can_recover(true, QUEUE_EVENTS / 2 - 1, 10_000_000, 0));
        assert!(!can_recover(true, 1, 5_000_000, 0));
        assert!(!can_recover(false, 0, 10_000_000, 0));
    }

    #[test]
    fn prepare_batch_skips_out_allocation_when_nothing_to_write() {
        let sample = || Span {
            trace: 1,
            seq: 1,
            parent: None,
            kind: "api",
            name: "fs.read_text",
            thread: 1,
            start_ms: 0,
            start_us: 0,
            cpu_us: 0,
            alloc_bytes: 0,
            alloc_count: 0,
            dur_us: 5,
            status: Status::Ok,
            code: None,
            fields: Vec::new(),
        };
        let (out, spans) = prepare_batch(
            vec![Queued::Span(QueuedSpan {
                span: sample(),
                bytes: 160,
            })],
            false,
        );
        assert!(out.is_empty());
        assert_eq!(out.capacity(), 0, "không cấp phát out khi không có gì ghi");
        assert_eq!(spans.len(), 1);

        let (out_export, spans_export) = prepare_batch(
            vec![Queued::Span(QueuedSpan {
                span: sample(),
                bytes: 160,
            })],
            true,
        );
        assert!(!out_export.is_empty());
        assert_eq!(spans_export.len(), 1);

        let (out_line, spans_line) = prepare_batch(vec![Queued::Line("hello".to_string())], false);
        assert_eq!(out_line, b"hello\n");
        assert!(spans_line.is_empty());
    }
}
