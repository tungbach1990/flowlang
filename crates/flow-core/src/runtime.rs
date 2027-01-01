//! Application Runtime V1 — lifecycle, cancellation, service, finalizer.
//!
//! Spec: `specs/runtime.md`. File này là **hợp đồng** giữa code compiler sinh ra và
//! runtime; đổi hành vi ở đây thì sửa spec trước.
//!
//! Nguyên tắc: script không quản lý thread/scheduler/readiness/shutdown. Generated
//! `main` chỉ gọi `init` → `begin_app` → (logic người dùng) → `ready` → `supervise`
//! → `finalize`, và mọi đường kết thúc đều đi qua `finalize`.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use crate::{FlowError, FlowResult};

/// Version của interface generated-code ↔ runtime. V1 yêu cầu exact match.
/// Bump khi đổi hình dạng code sinh ra gọi runtime (specs/runtime.md §9).
pub const RUNTIME_CONTRACT_VERSION: u32 = 14;

pub const EXIT_OK: i32 = 0;
pub const EXIT_FAILURE: i32 = 1;
pub const EXIT_FORCED: i32 = 2;

/// Budget cho toàn bộ startup, không phải mỗi service (specs/runtime.md §7).
pub const STARTUP_BUDGET: Duration = Duration::from_secs(10);

const WATCHDOG_TICK: Duration = Duration::from_millis(50);
const WATCHDOG_GRACE: Duration = Duration::from_millis(250);
const SUPERVISE_TICK: Duration = Duration::from_millis(200);
const DRAIN_TICK: Duration = Duration::from_millis(20);

// ---------------------------------------------------------------- lifecycle

/// Pha của chương trình. Chỉ tăng, không quay lại.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Phase {
    InitializingRuntime = 1,
    InitializingApp = 2,
    Initialized = 3,
    StartingServices = 4,
    Running = 5,
    Draining = 6,
    Stopped = 7,
}

impl Phase {
    fn from_u8(value: u8) -> Self {
        match value {
            2 => Phase::InitializingApp,
            3 => Phase::Initialized,
            4 => Phase::StartingServices,
            5 => Phase::Running,
            6 => Phase::Draining,
            7 => Phase::Stopped,
            _ => Phase::InitializingRuntime,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Phase::InitializingRuntime => "init_runtime",
            Phase::InitializingApp => "init_app",
            Phase::Initialized => "initialized",
            Phase::StartingServices => "starting_services",
            Phase::Running => "running",
            Phase::Draining => "draining",
            Phase::Stopped => "stopped",
        }
    }
}

/// Start gate: worker đã tạo nhưng chỉ nhận việc khi `Run`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Pending,
    Run,
    Cancelled,
}

impl Gate {
    fn from_u8(value: u8) -> Self {
        match value {
            1 => Gate::Run,
            2 => Gate::Cancelled,
            _ => Gate::Pending,
        }
    }
}

/// Loại service quyết định criticality mặc định.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceKind {
    Http,
    Scheduler,
    Gui,
    Monitoring,
    Other,
}

impl ServiceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ServiceKind::Http => "http",
            ServiceKind::Scheduler => "scheduler",
            ServiceKind::Gui => "gui",
            ServiceKind::Monitoring => "monitoring",
            ServiceKind::Other => "other",
        }
    }

    /// Infrastructure service không giữ process sống và không gate readiness.
    pub fn is_infrastructure(self) -> bool {
        matches!(self, ServiceKind::Monitoring | ServiceKind::Other)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceHealth {
    Healthy,
    Degraded(String),
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrainOutcome {
    Done,
    TimedOut,
}

/// Contract nội bộ cho mọi service do runtime quản lý.
pub trait Service: Send + Sync {
    fn name(&self) -> &str;
    fn kind(&self) -> ServiceKind;
    /// Mặc định: HTTP/Scheduler/GUI là critical, monitoring thì không.
    fn critical(&self) -> bool {
        !self.kind().is_infrastructure()
    }
    /// Đã tạo worker và sẵn sàng; trả lỗi nghĩa là startup thất bại.
    fn start(&self) -> FlowResult<()>;
    fn health(&self) -> ServiceHealth {
        ServiceHealth::Healthy
    }
    fn request_stop(&self);
    fn drain(&self, deadline: Instant) -> DrainOutcome;
    /// Counter job cho metrics (chỉ scheduler trả `Some`).
    fn job_stats(&self) -> Option<Vec<(String, u64, u64, u64)>> {
        None
    }
}

// ------------------------------------------------------------------- state

struct State {
    program: String,
    start: Instant,
    phase: AtomicU8,
    cancelled: AtomicBool,
    registry_closed: AtomicBool,
    services: Mutex<Vec<Arc<dyn Service>>>,
    /// Dòng lifecycle của pha init, chờ biết chương trình có service hay không.
    held_events: Mutex<Vec<String>>,
    gate: Mutex<u8>,
    gate_cv: Condvar,
    ready_result: Mutex<Option<Result<(), FlowError>>>,
    ready_lock: Mutex<()>,
    shutdown_reason: Mutex<Option<String>>,
    wake: Mutex<bool>,
    wake_cv: Condvar,
    deadline_us: AtomicU64,
    heartbeat_us: AtomicU64,
    ready_ms: AtomicU64,
    drain_owner: AtomicBool,
    forced: AtomicBool,
    failed: AtomicBool,
    finalized: AtomicBool,
    /// `flow run --job`: chỉ chạy một job, không start service nào.
    one_shot: AtomicBool,
    /// Deadline drain của pha 6; mặc định lấy từ `[runtime] shutdown_timeout`.
    /// `Some` khi test/embedder gọi `set_shutdown_timeout`; `None` = đọc `[limits]`/`[runtime]`
    /// của manifest **lúc dùng** (không cache lúc tạo runtime, vì `limits::init_limits`
    /// chạy sau `runtime::init` trong code sinh ra).
    shutdown_timeout: Mutex<Option<Duration>>,
}

/// Handle của một runtime. Test tạo trực tiếp bằng [`Runtime::new`]; binary dùng
/// [`init`] để có instance toàn cục kèm watchdog/coordinator/signal handler.
pub struct Runtime {
    state: State,
}

impl Runtime {
    pub fn new(program: impl Into<String>) -> Self {
        Runtime {
            state: State {
                program: program.into(),
                start: Instant::now(),
                phase: AtomicU8::new(Phase::InitializingRuntime as u8),
                cancelled: AtomicBool::new(false),
                registry_closed: AtomicBool::new(false),
                services: Mutex::new(Vec::new()),
                held_events: Mutex::new(Vec::new()),
                gate: Mutex::new(Gate::Pending as u8),
                gate_cv: Condvar::new(),
                ready_result: Mutex::new(None),
                ready_lock: Mutex::new(()),
                shutdown_reason: Mutex::new(None),
                wake: Mutex::new(false),
                wake_cv: Condvar::new(),
                deadline_us: AtomicU64::new(0),
                heartbeat_us: AtomicU64::new(0),
                ready_ms: AtomicU64::new(0),
                drain_owner: AtomicBool::new(false),
                forced: AtomicBool::new(false),
                failed: AtomicBool::new(false),
                finalized: AtomicBool::new(false),
                one_shot: AtomicBool::new(false),
                shutdown_timeout: Mutex::new(None),
            },
        }
    }

    /// `flow run --job`: bỏ qua start service và supervise.
    pub fn set_one_shot(&self) {
        self.state.one_shot.store(true, Ordering::Release);
    }

    pub fn is_one_shot(&self) -> bool {
        self.state.one_shot.load(Ordering::Acquire)
    }

    /// Đổi deadline drain (test hoặc cấu hình động).
    pub fn set_shutdown_timeout(&self, timeout: Duration) {
        *lock(&self.state.shutdown_timeout) = Some(timeout);
    }

    pub fn shutdown_timeout(&self) -> Duration {
        match *lock(&self.state.shutdown_timeout) {
            Some(explicit) => explicit,
            None => crate::limits::shutdown_timeout(),
        }
    }

    pub fn program(&self) -> &str {
        &self.state.program
    }

    pub fn phase(&self) -> Phase {
        Phase::from_u8(self.state.phase.load(Ordering::Acquire))
    }

    fn set_phase(&self, phase: Phase) {
        let mut current = self.state.phase.load(Ordering::Acquire);
        while (Phase::from_u8(current)) < phase {
            match self.state.phase.compare_exchange(
                current,
                phase as u8,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return,
                Err(actual) => current = actual,
            }
        }
    }

    pub fn is_ready(&self) -> bool {
        self.phase() == Phase::Running
    }

    /// `true` sau khi `ready()` đã chốt danh sách service (đăng ký mới sẽ bị E4010).
    pub fn registry_closed(&self) -> bool {
        self.state.registry_closed.load(Ordering::Acquire)
    }

    pub fn was_forced(&self) -> bool {
        self.state.forced.load(Ordering::Acquire)
    }

    pub fn failed(&self) -> bool {
        self.state.failed.load(Ordering::Acquire)
    }

    pub fn ready_ms(&self) -> u64 {
        self.state.ready_ms.load(Ordering::Acquire)
    }

    pub fn cancelled(&self) -> bool {
        self.state.cancelled.load(Ordering::Acquire)
    }

    pub fn shutdown_reason(&self) -> Option<String> {
        lock(&self.state.shutdown_reason).clone()
    }

    fn now_us(&self) -> u64 {
        self.state.start.elapsed().as_micros().min(u64::MAX as u128) as u64
    }

    fn heartbeat(&self) {
        self.state
            .heartbeat_us
            .store(self.now_us(), Ordering::Release);
    }

    pub fn last_heartbeat_us(&self) -> u64 {
        self.state.heartbeat_us.load(Ordering::Acquire)
    }

    /// Deadline shutdown tuyệt đối; `None` khi chưa yêu cầu shutdown.
    pub fn shutdown_deadline(&self) -> Option<Instant> {
        let us = self.state.deadline_us.load(Ordering::Acquire);
        if us == 0 {
            None
        } else {
            self.state.start.checked_add(Duration::from_micros(us))
        }
    }

    // ------------------------------------------------------------- services

    /// Đăng ký application service. Sau lần `ready()` đầu tiên thì bị từ chối (E4010).
    pub fn register(&self, service: Arc<dyn Service>) -> FlowResult<()> {
        if self.state.registry_closed.load(Ordering::Acquire) {
            return Err(FlowError::new(
                "E4010",
                format!(
                    "không đăng ký được service '{}' sau khi đã ready()",
                    service.name()
                ),
            ));
        }
        let mut services = lock(&self.state.services);
        if services.iter().any(|s| s.name() == service.name()) {
            return Err(FlowError::new(
                "E4010",
                format!("service '{}' đã được đăng ký", service.name()),
            ));
        }
        services.push(service);
        drop(services);
        let held = std::mem::take(&mut *lock(&self.state.held_events));
        if !quiet_tool_exe() {
            for line in held {
                crate::obs::emit_line(&line);
            }
        }
        Ok(())
    }

    fn service_snapshot(&self) -> Vec<Arc<dyn Service>> {
        lock(&self.state.services).clone()
    }

    fn has_application_services(&self) -> bool {
        self.service_snapshot()
            .iter()
            .any(|service| !service.kind().is_infrastructure())
    }

    // ------------------------------------------------------------ start gate

    /// Worker chờ tới khi gate mở. Hết deadline mà chưa mở thì trả `Cancelled`.
    pub fn await_gate(&self, deadline: Instant) -> Gate {
        let mut state = lock(&self.state.gate);
        loop {
            let gate = Gate::from_u8(*state);
            if gate != Gate::Pending {
                return gate;
            }
            let now = Instant::now();
            if now >= deadline {
                return Gate::Cancelled;
            }
            let (next, _timeout) = self
                .state
                .gate_cv
                .wait_timeout(state, deadline.saturating_duration_since(now))
                .unwrap_or_else(|e| e.into_inner());
            state = next;
        }
    }

    fn open_gate(&self, gate: Gate) {
        *lock(&self.state.gate) = gate as u8;
        self.state.gate_cv.notify_all();
    }

    // ---------------------------------------------------------------- ready

    /// Chốt pha init và bắt đầu service. Idempotent, thread-safe.
    pub fn ready(&self) -> FlowResult<()> {
        self.ready_with_budget(STARTUP_BUDGET)
    }

    /// Như [`Runtime::ready`] nhưng đổi budget (dùng cho test).
    pub fn ready_with_budget(&self, budget: Duration) -> FlowResult<()> {
        if let Some(cached) = lock(&self.state.ready_result).clone() {
            return cached;
        }
        // `--job`: không start service nào, chỉ chốt pha.
        if self.is_one_shot() {
            self.set_phase(Phase::Running);
            self.open_gate(Gate::Run);
            *lock(&self.state.ready_result) = Some(Ok(()));
            return Ok(());
        }
        let _guard = lock(&self.state.ready_lock);
        if let Some(cached) = lock(&self.state.ready_result).clone() {
            return cached;
        }

        let deadline = Instant::now() + budget;
        self.set_phase(Phase::StartingServices);
        self.state.registry_closed.store(true, Ordering::Release);
        self.heartbeat();

        let services = self.service_snapshot();
        let mut started: Vec<Arc<dyn Service>> = Vec::new();
        let mut failure: Option<FlowError> = None;

        for service in &services {
            if self.cancelled() {
                failure = Some(FlowError::new(
                    "E4011",
                    format!("startup bị huỷ trước khi '{}' khởi động", service.name()),
                ));
                break;
            }
            if Instant::now() >= deadline {
                failure = Some(FlowError::new(
                    "E4011",
                    format!(
                        "startup vượt hạn {} ms trước khi '{}' khởi động",
                        budget.as_millis(),
                        service.name()
                    ),
                ));
                break;
            }
            match service.start() {
                Ok(()) => started.push(Arc::clone(service)),
                Err(error) => {
                    failure = Some(FlowError::new(
                        "E4011",
                        format!(
                            "service '{}' khởi động thất bại: {}",
                            service.name(),
                            error.message
                        ),
                    ));
                    break;
                }
            }
        }

        if failure.is_none() && Instant::now() >= deadline {
            failure = Some(FlowError::new(
                "E4011",
                format!("startup vượt hạn {} ms", budget.as_millis()),
            ));
        }

        match failure {
            None => {
                self.state
                    .ready_ms
                    .store(self.now_us() / 1_000, Ordering::Release);
                self.set_phase(Phase::Running);
                self.open_gate(Gate::Run);
                *lock(&self.state.ready_result) = Some(Ok(()));
                self.heartbeat();
                self.event(&format!(
                    r#""phase":"running","ready_ms":{}"#,
                    self.ready_ms()
                ));
                Ok(())
            }
            Some(error) => {
                self.open_gate(Gate::Cancelled);
                for service in &started {
                    service.request_stop();
                }
                self.request_shutdown("startup-failed");
                *lock(&self.state.ready_result) = Some(Err(error.clone()));
                Err(error)
            }
        }
    }

    // ------------------------------------------------------------ shutdown

    /// Yêu cầu shutdown. Chỉ set state + đánh thức; không block, không lấy lock
    /// của service. An toàn khi gọi từ signal handler.
    pub fn request_shutdown(&self, reason: &str) {
        {
            let mut slot = lock(&self.state.shutdown_reason);
            if slot.is_none() {
                *slot = Some(reason.to_string());
            }
        }
        self.state.cancelled.store(true, Ordering::Release);
        raise_attention();
        let timeout = self.shutdown_timeout();
        let deadline_us = self.now_us() + timeout.as_micros() as u64;
        let _ = self.state.deadline_us.compare_exchange(
            0,
            deadline_us,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
        self.set_phase(Phase::Draining);
        self.open_gate(Gate::Cancelled);
        {
            let mut wake = lock(&self.state.wake);
            *wake = true;
            self.state.wake_cv.notify_all();
        }
    }

    /// Drain một lần: stop, chờ tới deadline, đóng. Idempotent.
    fn drain(&self) -> DrainOutcome {
        if self.phase() >= Phase::Stopped {
            return if self.was_forced() {
                DrainOutcome::TimedOut
            } else {
                DrainOutcome::Done
            };
        }
        if self
            .state
            .drain_owner
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            // Thread khác đang drain; chờ nó đóng, không tranh lock của service.
            let wake_guard = lock(&self.state.wake);
            let mut wake_guard = wake_guard;
            while self.phase() < Phase::Stopped {
                let (next, _) = self
                    .state
                    .wake_cv
                    .wait_timeout(wake_guard, DRAIN_TICK)
                    .unwrap_or_else(|e| e.into_inner());
                wake_guard = next;
            }
            return if self.was_forced() {
                DrainOutcome::TimedOut
            } else {
                DrainOutcome::Done
            };
        }

        if self.phase() < Phase::Draining {
            self.request_shutdown("completed");
        }
        let deadline = self
            .shutdown_deadline()
            .unwrap_or_else(|| Instant::now() + self.shutdown_timeout());

        let services = self.service_snapshot();
        for service in &services {
            service.request_stop();
        }

        let mut done: Vec<bool> = vec![false; services.len()];
        let mut forced = false;
        loop {
            self.heartbeat();
            let mut all_done = true;
            for (index, service) in services.iter().enumerate() {
                if done[index] {
                    continue;
                }
                if Instant::now() >= deadline {
                    forced = true;
                    all_done = false;
                    break;
                }
                if service.drain(deadline) == DrainOutcome::Done {
                    done[index] = true;
                } else {
                    all_done = false;
                }
            }
            if all_done || forced {
                break;
            }
            std::thread::sleep(DRAIN_TICK);
        }

        if forced {
            self.state.forced.store(true, Ordering::Release);
        }
        self.set_phase(Phase::Stopped);
        {
            let mut wake = lock(&self.state.wake);
            *wake = true;
            self.state.wake_cv.notify_all();
        }
        if forced {
            DrainOutcome::TimedOut
        } else {
            DrainOutcome::Done
        }
    }

    /// Vòng supervise của main. Trả về khi ứng dụng đã dừng.
    ///
    /// Khi phát hiện shutdown (signal hoặc critical failure), chính supervise thực
    /// hiện drain — không phụ thuộc coordinator thread, để hành vi đúng cả khi
    /// coordinator không spawn được.
    pub fn supervise(&self) -> FlowResult<()> {
        if self.is_one_shot() || !self.has_application_services() {
            return Ok(());
        }
        let mut wake = lock(&self.state.wake);
        loop {
            self.heartbeat();
            // Cờ signal không tự hạ: đã yêu cầu dừng rồi thì đi tiếp xuống drain, không quay lại đây.
            if signal::requested() && !self.cancelled() {
                drop(wake);
                self.request_shutdown("signal");
                wake = lock(&self.state.wake);
                continue;
            }
            if self.phase() >= Phase::Stopped {
                return Ok(());
            }
            if !self.cancelled() && self.critical_failed() {
                drop(wake);
                self.state.failed.store(true, Ordering::Release);
                self.request_shutdown("critical-failure");
                wake = lock(&self.state.wake);
                continue;
            }
            if self.cancelled() {
                drop(wake);
                self.drain();
                return Ok(());
            }
            let (next, _) = self
                .state
                .wake_cv
                .wait_timeout(wake, SUPERVISE_TICK)
                .unwrap_or_else(|e| e.into_inner());
            wake = next;
        }
    }

    /// Snapshot service cho monitoring: (tên, kind, healthy).
    pub fn services(&self) -> Vec<(String, String, bool)> {
        self.service_snapshot()
            .iter()
            .map(|service| {
                let healthy = !matches!(service.health(), ServiceHealth::Failed(_));
                (
                    service.name().to_string(),
                    service.kind().as_str().to_string(),
                    healthy,
                )
            })
            .collect()
    }

    /// Counter job: (tên, runs, errors, missed).
    pub fn job_stats(&self) -> Vec<(String, u64, u64, u64)> {
        self.service_snapshot()
            .iter()
            .filter_map(|service| service.job_stats())
            .flatten()
            .collect()
    }

    fn critical_failed(&self) -> bool {
        self.service_snapshot().iter().any(|service| {
            service.critical() && matches!(service.health(), ServiceHealth::Failed(_))
        })
    }

    /// Đưa kết quả về một exit code duy nhất. Idempotent; gọi lần hai trả lại code cũ.
    pub fn finalize(&self, result: FlowResult<()>) -> i32 {
        if self.state.finalized.swap(true, Ordering::AcqRel) {
            return self.exit_code(result.is_err());
        }
        if let Err(error) = &result {
            // Lỗi top-level: mã + message ra stderr (specs/language.md §2).
            // Message đã mở đầu bằng đúng mã (chẩn đoán của compiler) thì không lặp lại mã.
            // ponytail: M4 chuyển sang exporter/collector.
            let message = error.message.strip_prefix(&format!("{}: ", error.code));
            match message {
                Some(rest) => crate::obs::emit_line(&format!("{}: {}", error.code, rest)),
                None => crate::obs::emit_line(&format!("{}: {}", error.code, error.message)),
            }
            self.request_shutdown("error");
        }
        let outcome = self.drain();
        let code = match (result.is_err() || self.failed(), outcome) {
            (true, _) => EXIT_FAILURE,
            (false, DrainOutcome::TimedOut) => EXIT_FORCED,
            (false, DrainOutcome::Done) => EXIT_OK,
        };
        // Đóng trace gốc rồi flush exporter trong thời gian còn lại (bounded).
        crate::obs::end_trace(&result);
        // Ngân sách pha 6 (mặc định 10 s) là van an toàn; đường thoát bình thường
        // trả về ngay khi exporter ghi xong, không chờ hết hạn.
        crate::obs::shutdown(Instant::now() + self.shutdown_timeout());
        self.event(&format!(
            r#""phase":"stopped","reason":{},"forced":{},"exit":{code}"#,
            crate::json_string(
                &self
                    .shutdown_reason()
                    .unwrap_or_else(|| "normal".to_string())
            ),
            self.was_forced()
        ));
        code
    }

    fn exit_code(&self, failed_result: bool) -> i32 {
        if failed_result || self.failed() {
            EXIT_FAILURE
        } else if self.was_forced() {
            EXIT_FORCED
        } else {
            EXIT_OK
        }
    }

    // -------------------------------------------------------------- logging

    // ponytail: M1 ghi thẳng stderr bằng một dòng JSON; M4 thay bằng collector +
    // exporter có queue. Không dùng eprintln! cho payload lớn.
    fn event_line(&self, body: &str) -> String {
        format!(
            "{{\"flow\":\"lifecycle\",\"program\":{},{body}}}",
            crate::json_string(&self.state.program)
        )
    }

    /// Dòng lifecycle. Chỉ chương trình có service mới in mặc định (specs/runtime.md §1);
    /// trước khi biết thì giữ lại, `register` sẽ in bù.
    fn event(&self, body: &str) {
        let line = self.event_line(body);
        if crate::obs::spans_export_enabled() {
            crate::obs::emit_line(&line);
            return;
        }
        if quiet_tool_exe() {
            return;
        }
        // Giữ `held_events` khi đọc `services`: `register` thêm service trước rồi mới lấy hàng chờ,
        // nên dòng cất ở đây luôn được in bù.
        let mut held = lock(&self.state.held_events);
        if lock(&self.state.services).is_empty() {
            if self.phase() < Phase::Running {
                held.push(line);
            }
            return;
        }
        drop(held);
        crate::obs::emit_line(&line);
    }

    /// Dòng luôn in, kể cả script: tiến trình bị dừng cưỡng bức (tool vẫn im lặng trừ khi FLOW_OBS).
    fn event_always(&self, body: &str) {
        if !crate::obs::spans_export_enabled() && quiet_tool_exe() {
            return;
        }
        crate::obs::emit_line(&self.event_line(body));
    }

    // ------------------------------------------------------------ background

    /// Khởi động watchdog + coordinator và cài signal handler. Chỉ gọi một lần.
    pub fn start(self: &Arc<Self>) {
        // Panic hook im lặng: `from_panic` là nơi duy nhất biến panic thành
        // `error` (một dòng, đã sanitize). Tránh in hai lần và tránh panic
        // payload của `fail()` lọt ra stderr thô.
        // Hook chỉ nhớ chỗ panic để [`fault_line`] tra ra dòng Flow.
        std::panic::set_hook(Box::new(remember_fault));
        spawn_watchdog(self);
        spawn_coordinator(self);
        install_signal_handler(self);
        // Observability bắt buộc: collector + writer thread + trace gốc của run.
        crate::obs::init(&self.state.program);
        crate::obs::begin_trace("run", "script");
        self.heartbeat();
        self.event(r#""phase":"init_runtime""#);
    }

    pub fn begin_app(&self) {
        self.set_phase(Phase::InitializingApp);
        self.heartbeat();
        self.event(r#""phase":"init_app""#);
    }

    pub fn mark_initialized(&self) {
        self.set_phase(Phase::Initialized);
    }
}

/// Tên binary công cụ (`flow` của gói phát hành, `flowc`, `flowc1`… `flowc3`) không ghi dòng lifecycle mặc định;
/// đặt `FLOW_OBS=stderr` để vẫn thấy. Giữ stderr của `flowc` sạch cho máy/người đọc output.
fn quiet_tool_exe() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let name = exe
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default();
    is_tool_exe_name(name)
}

fn is_tool_exe_name(name: &str) -> bool {
    name.starts_with("flowc") || name.eq_ignore_ascii_case("flow")
}

// ---------------------------------------------------------------- global

static RUNTIME: OnceLock<Arc<Runtime>> = OnceLock::new();

/// Runtime toàn cục; `None` khi chưa `init` (unit test hoặc thư viện nhúng).
pub fn current() -> Option<&'static Arc<Runtime>> {
    RUNTIME.get()
}

/// Pha 1: tạo runtime, watchdog, coordinator, signal handler. Idempotent.
pub fn init(program: &str) -> &'static Arc<Runtime> {
    let runtime = RUNTIME.get_or_init(|| {
        let runtime = Arc::new(Runtime::new(program));
        runtime.start();
        runtime
    });
    runtime
}

/// Pha 2: bắt đầu init application (trước statement top-level).
pub fn begin_app() {
    if let Some(runtime) = current() {
        runtime.begin_app();
    }
}

/// Pha 3–4: chốt init, mở service. Không có runtime → no-op thành công.
pub fn ready() -> FlowResult<()> {
    match current() {
        Some(runtime) => runtime.ready(),
        None => Ok(()),
    }
}

/// Pha 5: giữ process sống khi còn application service.
pub fn supervise() -> FlowResult<()> {
    match current() {
        Some(runtime) => runtime.supervise(),
        None => Ok(()),
    }
}

/// Pha 6 + exit code. Mọi đường kết thúc của generated `main` đi qua đây.
pub fn finalize(result: FlowResult<()>) -> i32 {
    match current() {
        Some(runtime) => runtime.finalize(result),
        None => {
            if result.is_err() {
                EXIT_FAILURE
            } else {
                EXIT_OK
            }
        }
    }
}

/// Pha hiện tại dạng chuỗi cho monitoring (không có runtime → "unavailable").
pub fn phase_name() -> &'static str {
    current().map_or("unavailable", |runtime| runtime.phase().as_str())
}

/// Runtime đã ở pha `RUNNING` (mọi critical service xác nhận).
pub fn ready_state() -> bool {
    current().is_some_and(|runtime| runtime.is_ready())
}

/// Service cho monitoring: (tên, kind, healthy).
pub fn services_snapshot() -> Vec<(String, String, bool)> {
    current()
        .map(|runtime| runtime.services())
        .unwrap_or_default()
}

/// Counter job cho monitoring.
pub fn jobs_snapshot() -> Vec<(String, u64, u64, u64)> {
    current()
        .map(|runtime| runtime.job_stats())
        .unwrap_or_default()
}

/// Số ms kể từ heartbeat gần nhất; `-1` khi chưa có.
pub fn heartbeat_age_ms() -> i64 {
    current().map_or(-1, |runtime| {
        let now = runtime.state.start.elapsed().as_millis() as u64;
        (now.saturating_sub(runtime.last_heartbeat_us()) / 1_000) as i64
    })
}

/// Runtime đã phát hiện critical failure (dùng cho `/health`).
pub fn failed_state() -> bool {
    current().is_some_and(|runtime| runtime.failed())
}

pub fn request_shutdown(reason: &str) {
    if let Some(runtime) = current() {
        runtime.request_shutdown(reason);
    }
}

// ------------------------------------------------------------ cancellation

/// Loại tín hiệu điều khiển (không phải business error).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FatalKind {
    Cancelled,
    Fail,
}

/// Payload panic nội bộ cho `Cancelled`/`fail()`. Chỉ runtime được bắt.
#[derive(Debug)]
pub struct FatalSignal {
    pub kind: FatalKind,
    pub message: String,
}

thread_local! {
    static SHIELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Thread đang được che khỏi cancellation: handler giữ trạng thái (`ws_hub`) phải chạy nốt phần lưu khi tắt,
/// nó tự dừng khi nhận sự kiện `stop`. Watchdog vẫn áp deadline (specs/runtime.md §4).
pub fn shield_thread(on: bool) {
    SHIELD.with(|shield| shield.set(on));
}

/// Cờ của [`shield_thread`]; thread con của `parallel` nhận lại từ thread cha.
pub fn shielded() -> bool {
    SHIELD.with(std::cell::Cell::get)
}

/// Runtime đã yêu cầu dừng? `false` khi chưa `init` (unit test/thư viện nhúng) hoặc thread đang được che.
pub fn cancelled() -> bool {
    if shielded() {
        return false;
    }
    current().is_some_and(|runtime| runtime.cancelled())
}

/// Trần stack mặc định cho thread runtime không tự tạo (main thread Windows 1 MiB, thread std/tokio 2 MiB).
const DEFAULT_STACK_BUDGET: usize = 768 * 1024;
/// Chừa lại dưới đáy stack để panic/unwind và in lỗi chạy được.
const STACK_MARGIN: usize = 1024 * 1024;

/// Mốc đo stack của một thread. Hai số nằm chung một chỗ để [`enter`] chỉ tìm vùng thread-local một lần.
struct StackMark {
    /// Địa chỉ cao nhất (nông nhất) từng thấy ở checkpoint trên thread này; 0 = chưa đo.
    top: std::cell::Cell<usize>,
    budget: std::cell::Cell<usize>,
}

thread_local! {
    static STACK: StackMark = const {
        StackMark {
            top: std::cell::Cell::new(0),
            budget: std::cell::Cell::new(DEFAULT_STACK_BUDGET),
        }
    };
}

/// Có việc cho checkpoint xét (đã yêu cầu dừng, hoặc đang chạy property test). Bật rồi thì giữ nguyên tới hết
/// process: lúc đó mọi checkpoint đi đường đầy đủ, chậm hơn nhưng không bỏ sót.
static ATTENTION: AtomicBool = AtomicBool::new(false);

pub(crate) fn raise_attention() {
    ATTENTION.store(true, Ordering::Release);
}

/// Đặt trần stack (byte) cho thread hiện tại; thread tự tạo với `stack_size(n)` gọi
/// `set_stack_budget(n - STACK_MARGIN)`.
pub fn set_stack_budget(bytes: usize) {
    STACK.with(|stack| stack.budget.set(bytes));
}

/// Trần stack của thread hiện tại (property test đặt trần giả rồi trả lại).
pub(crate) fn stack_budget() -> usize {
    STACK.with(|stack| stack.budget.get())
}

/// Địa chỉ khung stack của nơi gọi. Đọc thẳng thanh ghi: lấy địa chỉ một biến cục bộ buộc mỗi lời gọi hàm
/// Flow ghi biến đó ra stack, tốn hơn cả phép so trong [`enter`] (số đo: `docs/perf.md`, ca `calls`).
#[cfg(target_arch = "x86_64")]
#[inline(always)]
fn frame_address() -> usize {
    let here: usize;
    // SAFETY: chỉ chép `rsp` vào thanh ghi khác; không đụng bộ nhớ, stack hay cờ.
    unsafe {
        std::arch::asm!("mov {}, rsp", out(reg) here, options(nomem, nostack, preserves_flags));
    }
    here
}

#[cfg(not(target_arch = "x86_64"))]
#[inline(always)]
fn frame_address() -> usize {
    let marker = 0u8;
    std::hint::black_box(&marker) as *const u8 as usize
}

#[inline(never)]
fn stack_marker() -> usize {
    let marker = 0u8;
    std::hint::black_box(&marker) as *const u8 as usize
}

/// Ghi khung hiện tại làm đỉnh stack: mọi checkpoint ở khung sâu hơn chắc chắn có `used > 0`, nên trần
/// giả 0 của property test luôn được xét (thiếu bước này, vòng lặp ở khung nông nhất chạy mãi).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn mark_stack_top() {
    let here = stack_marker();
    STACK.with(|stack| stack.top.set(stack.top.get().max(here)));
}

/// Stack đã dùng và trần, khi đã vượt trần.
#[derive(Clone, Copy)]
struct Exhausted {
    used: usize,
    budget: usize,
}

/// Stack đã dùng (tính tới địa chỉ `here`) so với trần; vượt thì panic `E4005` (runtime đổi thành lỗi có mã,
/// không chết process).
fn check_stack(here: usize) {
    if let Some(over) = stack_over(here) {
        stack_exhausted(over);
    }
}

fn stack_over(here: usize) -> Option<Exhausted> {
    let (used, budget) = STACK.with(|stack| {
        let top = stack.top.get();
        if here > top {
            stack.top.set(here);
        }
        (top.saturating_sub(here), stack.budget.get())
    });
    if used > budget {
        // Property test đặt trần giả bằng 0 để đi vào đây ở mỗi checkpoint và tự kiểm hạn giờ; nhờ vậy
        // chương trình thường không tốn thêm phép so nào (docs/formal.md §4).
        let budget = crate::property::checkpoint_budget(budget)?;
        if used > budget {
            return Some(Exhausted { used, budget });
        }
    }
    None
}

#[cold]
#[inline(never)]
#[track_caller]
fn stack_exhausted(over: Exhausted) -> ! {
    let Exhausted { used, budget } = over;
    // Đặt lại đỉnh để lần đo sau (sau khi unwind) không báo nhầm.
    STACK.with(|stack| stack.top.set(0));
    panic!(
        "E4005: đệ quy quá sâu (stack đã dùng {} KiB, trần {} KiB) — đổi đệ quy thành vòng lặp",
        used / 1024,
        budget / 1024
    );
}

/// Checkpoint hợp tác đầy đủ: đo stack rồi xét yêu cầu dừng. Code sinh ra dùng [`tick`] và [`enter`], hai bản
/// chỉ rẽ vào đây khi có việc.
///
/// Đã cancel thì thoát về finalizer: unwind profile dùng panic payload nội bộ; `panic=abort` park thread gọi rồi
/// để coordinator drain (giới hạn ở `specs/runtime.md` §6.1).
pub fn checkpoint() {
    check_stack(stack_marker());
    if cancelled() {
        cancel_now();
    }
}

/// Checkpoint ở đầu mỗi vòng lặp: một lần đọc cờ dùng chung. Vòng lặp không làm stack sâu thêm nên không đo.
#[inline(always)]
pub fn tick() {
    // Relaxed đủ dùng: thấy cờ muộn thì vòng sau thấy; thứ tự với `cancelled` do `checkpoint` lo.
    if ATTENTION.load(Ordering::Relaxed) {
        full_checkpoint();
    }
}

/// Checkpoint ở đầu thân hàm (cả job và nhánh `parallel`): đo stack bằng một phép so, rồi [`tick`].
///
/// Phép trừ tràn thành số rất lớn khi khung này nông hơn đỉnh đã ghi (hoặc chưa ghi): rẽ vào `measure_stack` để
/// ghi đỉnh mới, nên kết quả giống hệt đo đầy đủ.
#[inline(always)]
pub fn enter() {
    let here = frame_address();
    if STACK.with(|stack| stack.top.get().wrapping_sub(here) > stack.budget.get()) {
        measure_stack(here);
    }
    tick();
}

/// Bản sao mốc stack nằm trong crate sinh ra, làm cùng việc với [`enter`]. Trên Windows, đọc thread-local của
/// crate khác là một lời gọi hàm; đặt bản sao ngay trong chương trình thì chỉ còn một lần đọc bộ nhớ.
///
/// Số gốc vẫn ở `STACK`: vượt bản sao thì [`StackCache::refill`] đo đầy đủ rồi chép lại. Property test đổi trần
/// giữa chừng vẫn đúng vì lúc đó `ATTENTION` bật, [`tick`] đi đường đầy đủ.
pub struct StackCache {
    top: std::cell::Cell<usize>,
    budget: std::cell::Cell<usize>,
}

impl StackCache {
    /// Chưa đo: lần `enter` đầu tiên luôn rẽ vào `refill`.
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self {
            top: std::cell::Cell::new(0),
            budget: std::cell::Cell::new(0),
        }
    }

    /// `true`: đã vượt trần, nơi gọi phải gọi [`stack_fault`]. Không panic ngay ở đây vì hàm này chạy trong
    /// closure của `LocalKey::with`, ở đó vị trí panic không còn là hàm Flow đang vào.
    #[inline(always)]
    pub fn enter(&self) -> bool {
        let here = frame_address();
        let over = self.top.get().wrapping_sub(here) > self.budget.get() && self.refill(here);
        tick();
        over
    }

    #[cold]
    #[inline(never)]
    fn refill(&self, here: usize) -> bool {
        // `stack_exhausted` xoá đỉnh gốc. Trả lại đỉnh đã biết trước khi đo, nếu không khung đang ở sâu này
        // thành đỉnh mới và lần đệ quy quá sâu thứ hai tràn stack thật.
        STACK.with(|stack| stack.top.set(stack.top.get().max(self.top.get())));
        let over = stack_over(here);
        STACK.with(|stack| {
            self.top.set(stack.top.get());
            self.budget.set(stack.budget.get());
        });
        OVER.with(|slot| slot.set(over));
        over.is_some()
    }
}

thread_local! {
    /// Số đo của lần vượt trần mà [`StackCache::enter`] vừa báo.
    static OVER: std::cell::Cell<Option<Exhausted>> = const { std::cell::Cell::new(None) };
}

/// Panic `E4005` cho lần vượt trần mà [`StackCache::enter`] vừa báo; vị trí là nơi gọi, tức hàm Flow đang vào.
#[cold]
#[inline(never)]
#[track_caller]
pub fn stack_fault() {
    if let Some(over) = OVER.with(std::cell::Cell::take) {
        stack_exhausted(over);
    }
}

// ---------------------------------------------------------------- dòng Flow của một panic

/// Bảng dòng của một phần code sinh ra: `(file!(), line!(), bảng)`. `line!()` là dòng đặt bảng, ngay sau phần đó,
/// nên bảng không phụ thuộc phần này nằm ở file nào hay bắt đầu từ dòng mấy.
///
/// Bảng là các cặp `dòng_rust,dòng_flow` cách nhau bằng dấu cách. Cặp đầu: số dòng tính ngược từ `line!()` và dòng
/// Flow; mỗi cặp sau: chênh so với cặp trước. Dòng Rust thuộc cặp gần nhất phía trên nó.
pub type LineMap = (&'static str, u32, &'static str);

thread_local! {
    /// Nơi panic gần nhất trên thread này: file và dòng trong mã Rust.
    static FAULT: std::cell::RefCell<Option<(String, u32)>> = const { std::cell::RefCell::new(None) };
}

fn remember_fault(info: &std::panic::PanicHookInfo<'_>) {
    let place = info.location().map(|at| (at.file().to_string(), at.line()));
    // Thread đang tắt thì thread-local có thể đã huỷ: khi đó không còn ai hỏi dòng nữa.
    let _ = FAULT.try_with(|slot| {
        if let Ok(mut slot) = slot.try_borrow_mut() {
            *slot = place;
        }
    });
}

/// Dòng Flow của panic vừa bắt trên thread này, hỏi được một lần. `None`: panic không phát ra từ code sinh ra
/// (ví dụ từ trong một API), khi đó dùng dòng của câu lệnh đã ghi trước lời gọi.
pub fn fault_line(maps: &[LineMap]) -> Option<u32> {
    let (file, line) = FAULT.with(|slot| slot.borrow_mut().take())?;
    maps.iter()
        .filter(|map| map.0 == file && line < map.1)
        // Nhiều phần trong một file: phần chứa `line` là phần có dòng kết thúc gần nhất phía dưới.
        .min_by_key(|map| map.1)
        .and_then(|map| line_in(map, line))
}

fn line_in(map: &LineMap, line: u32) -> Option<u32> {
    let mut pairs = map.2.split(' ').filter_map(|pair| {
        let (rust, flow) = pair.split_once(',')?;
        Some((rust.parse::<i64>().ok()?, flow.parse::<i64>().ok()?))
    });
    let (back, mut flow) = pairs.next()?;
    let mut rust = i64::from(map.1) - back;
    let wanted = i64::from(line);
    if wanted < rust {
        return None;
    }
    for (down, step) in pairs {
        if rust + down > wanted {
            break;
        }
        rust += down;
        flow += step;
    }
    u32::try_from(flow).ok().filter(|flow| *flow > 0)
}

#[cold]
#[inline(never)]
fn full_checkpoint() {
    checkpoint();
}

#[cold]
#[inline(never)]
fn measure_stack(here: usize) {
    check_stack(here);
}

fn cancel_now() -> ! {
    if cfg!(panic = "abort") {
        park_then_exit(EXIT_OK);
    }
    std::panic::panic_any(FatalSignal {
        kind: FatalKind::Cancelled,
        message: String::new(),
    })
}

// ---------------------------------------------------------------- async (M1)

/// Chạy một future trên runtime tokio (multi-thread, 2 worker).
///
/// Dùng cho entrypoint của chương trình Flow có async ẩn: người dùng không thấy
/// `async`/`await`, compiler sinh `block_on(async { ... })`.
///
/// **Đã thử thread-local `current_thread`** (2026-12-14): nhanh hơn ~26 µs/request với HTTP
/// loopback, nhưng chương trình gọi `process.run` **treo khi thoát** — chương trình in xong kết
/// quả rồi không bao giờ kết thúc (`flowc build` cũng vậy, vì nó gọi `process.run` cho cargo).
/// Vì vậy quay lại runtime dùng chung; muốn thử lại thì phải tìm ra chỗ treo trước.
#[cfg(feature = "async")]
// Tạo tokio runtime thất bại (hết tài nguyên) là lỗi khởi động không cứu được: hàm trả
// `&'static Runtime` nên không có đường trả `Result`. Panic kèm thông điệp rõ ràng.
#[allow(clippy::expect_used)]
fn async_runtime() -> &'static tokio::runtime::Runtime {
    // Một runtime cho cả process: entrypoint, mỗi nhánh `parallel`, mỗi job async đều
    // dùng chung. Tạo runtime mới cho từng lời gọi `block_on` vừa tốn thread vừa làm
    // parallel chậm dưới tải (đo được ở test `parallel_runs_items_concurrently`).
    static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    RUNTIME.get_or_init(|| {
        let workers = std::thread::available_parallelism()
            .map(|value| value.get())
            .unwrap_or(2)
            .clamp(2, 8);
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(workers)
            .thread_name("flow-runtime")
            .enable_all()
            .build()
            .expect("flow: không tạo được tokio runtime")
    })
}

/// Handle tới runtime chung của Flow (entrypoint, API server, pg, exporter dùng chung).
#[cfg(feature = "async")]
pub fn runtime_handle() -> tokio::runtime::Handle {
    async_runtime().handle().clone()
}

/// Kích thước stack thread chạy thân chương trình (sync và async như nhau).
pub const ENTRY_STACK: usize = 32 * 1024 * 1024;

/// Chạy `f` trên thread stack `ENTRY_STACK` và đặt trần stack tương ứng.
#[allow(clippy::expect_used)]
pub fn run_large_stack<F, R>(f: F) -> R
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    // Không tạo được thread entrypoint = không chạy được chương trình; `spawn` trả closure đã
    // move nên không thể "thử lại" — panic là hành vi đúng (như Rust mặc định).
    let handle = std::thread::Builder::new()
        .name("flow-entry".to_string())
        .stack_size(ENTRY_STACK)
        .spawn(move || {
            set_stack_budget(ENTRY_STACK - STACK_MARGIN);
            f()
        })
        .expect("flow: không tạo được thread entrypoint");
    match handle.join() {
        Ok(value) => value,
        Err(payload) => std::panic::resume_unwind(payload),
    }
}

/// Như [`block_on`] nhưng chạy trên thread riêng có stack lớn (32 MB).
///
/// Entrypoint dùng bản này: chương trình đệ quy sâu (parser/checker) chạy async sinh chuỗi
/// `.await` sâu, stack mặc định 1 MB trên Windows không đủ.
#[cfg(feature = "async")]
pub fn block_on_large_stack<F>(future: F) -> F::Output
where
    F: std::future::Future + Send + 'static,
    F::Output: Send + 'static,
{
    run_large_stack(move || block_on(future))
}

/// Chạy future trên runtime dùng chung.
///
/// Không gọi từ bên trong một future đang chạy trên runtime này (tokio sẽ panic);
/// codegen chỉ gọi ở entrypoint và ở thread riêng của `parallel`/job.
#[cfg(feature = "async")]
pub fn block_on<F: std::future::Future>(future: F) -> F::Output {
    async_runtime().block_on(future)
}

/// Chạy việc blocking trên pool của tokio, có permit để không nở thread vô hạn.
#[cfg(feature = "async")]
pub async fn blocking_call<T, F>(task: F) -> FlowResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> FlowResult<T> + Send + 'static,
{
    static PERMITS: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    let permits = PERMITS.get_or_init(|| {
        // max_concurrency() = -1 khi chưa cấu hình; chặn trần để không tạo semaphore khổng lồ.
        let configured = crate::limits::max_concurrency();
        let count = if configured < 1 {
            16
        } else {
            configured as usize
        };
        tokio::sync::Semaphore::new(count.min(1024))
    });
    let permit = permits
        .acquire()
        .await
        .map_err(|_| FlowError::new("E4001", "blocking_call: semaphore đã đóng"))?;
    let joined = tokio::task::spawn_blocking(task).await;
    drop(permit);
    match joined {
        Ok(result) => result,
        Err(error) => Err(FlowError::new(
            "E4001",
            format!("blocking_call: task lỗi: {error}"),
        )),
    }
}

/// Bọc một future để **huỷ được ở await**: cứ 50 ms kiểm `cancelled()`, nếu có thì
/// `checkpoint()` (panic huỷ) — unwind xuyên `.await` tới `catch_unwind_async`.
///
/// Không dùng `tokio::select!` để tránh feature `macros` (không có trong vendor offline).
#[cfg(feature = "async")]
pub async fn cancellable<F>(future: F) -> F::Output
where
    F: std::future::Future,
{
    const POLL: std::time::Duration = std::time::Duration::from_millis(50);
    let mut inner = Box::pin(future);
    loop {
        let mut ticker = Box::pin(tokio::time::sleep(POLL));
        let outcome =
            std::future::poll_fn(|cx| match std::future::Future::poll(inner.as_mut(), cx) {
                std::task::Poll::Ready(value) => std::task::Poll::Ready(Some(value)),
                std::task::Poll::Pending => match std::future::Future::poll(ticker.as_mut(), cx) {
                    std::task::Poll::Ready(()) => std::task::Poll::Ready(None),
                    std::task::Poll::Pending => std::task::Poll::Pending,
                },
            })
            .await;
        match outcome {
            Some(value) => return value,
            None => {
                if cancelled() {
                    checkpoint();
                }
            }
        }
    }
}

/// `sleep` bất đồng bộ: nhường worker trong lúc chờ, nhưng vẫn phản ứng với cancel.
///
/// Khác bản sync ở chỗ không chiếm thread; vẫn kiểm `cancelled()` mỗi slice để Ctrl-C
/// không phải chờ hết giấc ngủ.
#[cfg(feature = "async")]
pub async fn sleep_interruptible_async(duration: std::time::Duration) {
    let deadline = Instant::now() + duration;
    loop {
        if cancelled() {
            checkpoint();
        }
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        let slice = (deadline - now).min(WAIT_SLICE);
        tokio::time::sleep(slice).await;
    }
}

/// Bắt panic (kể cả `fail()` dạng panic payload) **xuyên qua `.await`**.
///
/// `std::panic::catch_unwind` không dùng được cho future; combinator này bọc
/// `catch_unwind` quanh từng lần `poll`, đúng như spike M0 đã chứng minh.
#[cfg(feature = "async")]
pub async fn catch_unwind_async<F>(future: F) -> Result<F::Output, Box<dyn std::any::Any + Send>>
where
    F: std::future::Future,
{
    struct CatchUnwind<F> {
        inner: std::pin::Pin<Box<F>>,
    }

    impl<F: std::future::Future> std::future::Future for CatchUnwind<F> {
        type Output = Result<F::Output, Box<dyn std::any::Any + Send>>;

        fn poll(
            self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Self::Output> {
            let this = self.get_mut();
            let inner = &mut this.inner;
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| inner.as_mut().poll(cx)))
            {
                Ok(std::task::Poll::Ready(value)) => std::task::Poll::Ready(Ok(value)),
                Ok(std::task::Poll::Pending) => std::task::Poll::Pending,
                Err(payload) => std::task::Poll::Ready(Err(payload)),
            }
        }
    }

    CatchUnwind {
        inner: Box::pin(future),
    }
    .await
}

pub fn sleep_interruptible(duration: std::time::Duration) {
    let deadline = Instant::now() + duration;
    loop {
        if cancelled() {
            checkpoint();
        }
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        std::thread::sleep((deadline - now).min(WAIT_SLICE));
    }
}

const WAIT_SLICE: Duration = Duration::from_millis(50);

/// `fail()`: fatal, không return, không để statement sau đó chạy.
pub fn fatal_fail(message: String) -> ! {
    if crate::property::active() {
        // Trong property test, `fail()` chỉ làm hỏng ca đang chạy, không dừng cả chương trình.
        std::panic::panic_any(FatalSignal {
            kind: FatalKind::Fail,
            message,
        })
    }
    if let Some(runtime) = current() {
        runtime.event(&format!(
            r#""phase":"fatal","reason":"fail","message":{}"#,
            crate::json_string(&message)
        ));
        runtime.state.failed.store(true, Ordering::Release);
    }
    request_shutdown("fail");
    if cfg!(panic = "abort") {
        park_then_exit(EXIT_FAILURE);
    }
    std::panic::panic_any(FatalSignal {
        kind: FatalKind::Fail,
        message,
    })
}

/// Biến panic payload thành `error` của Flow. Đây là nơi duy nhất làm việc đó.
pub fn from_panic(payload: Box<dyn std::any::Any + Send>) -> FlowResult<()> {
    if let Some(fatal) = payload.downcast_ref::<FatalSignal>() {
        return match fatal.kind {
            // Cancel là kết thúc sạch: finalize drain rồi exit 0.
            FatalKind::Cancelled => Ok(()),
            FatalKind::Fail => Err(FlowError::new(
                leading_code(&fatal.message),
                fatal.message.clone(),
            )),
        };
    }
    if let Some(runtime) = current() {
        runtime.state.failed.store(true, Ordering::Release);
    }
    Err(panic_error(payload.as_ref()))
}

/// Panic ở biên request/job: ghi **một** dòng log `error` rồi trả `error` tương ứng, để nơi gọi đáp 500 hay
/// đánh dấu service hỏng. Không có dòng này thì contract sai trong handler chỉ hiện thành 500 trơn.
/// `fail()` và huỷ không ghi ở đây: runtime đã có đường báo riêng.
pub fn log_panic(place: &str, payload: &(dyn std::any::Any + Send)) -> FlowError {
    if let Some(fatal) = payload.downcast_ref::<FatalSignal>() {
        return FlowError::new(leading_code(&fatal.message), fatal.message.clone());
    }
    let error = panic_error(payload);
    // Lỗi này đã báo xong ở đây; lần hỏi dòng sau là của panic khác.
    FAULT.with(|slot| slot.borrow_mut().take());
    let mut fields = std::collections::BTreeMap::new();
    fields.insert("code".to_string(), error.code.clone());
    fields.insert("operation".to_string(), place.to_string());
    crate::log_event("error", &error.message, &fields);
    error
}

/// Mã và thông điệp của một panic không phải [`FatalSignal`].
fn panic_error(payload: &(dyn std::any::Any + Send)) -> FlowError {
    let message = payload
        .downcast_ref::<&str>()
        .map(|text| (*text).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic không rõ nguồn".to_string());
    // `overflow-checks` của project sinh ra biến tràn số/chia 0 thành panic; spec gọi
    // chúng là lỗi runtime E4005 (specs/types.md §1), không phải E4001.
    // Panic có mã ổn định dẫn đầu (ví dụ stack cạn `E4005: …`) giữ mã đó; message thường
    // vẫn là E4001.
    let (code, message) = match arithmetic_fault(&message) {
        Some((code, fault_message)) => (code.to_string(), fault_message),
        None => (leading_code(&message).to_string(), message),
    };
    FlowError::new(&code, message)
}

/// Mã lỗi dẫn đầu message (`"E2003: …"` → `"E2003"`), không thì `E4001`.
///
/// `fail(message)` vẫn là fatal signal, nhưng khi message đã bắt đầu bằng mã ổn định
/// (`specs/errors.md`) thì giữ mã đó — nhờ vậy `flowc check` in `E2003: file:line:col: …`
/// thay vì bọc mọi lỗi compile trong `E4001`.
fn leading_code(message: &str) -> &str {
    let bytes = message.as_bytes();
    let looks_like_code = bytes.len() >= 6
        && bytes[0] == b'E'
        && bytes[1..5].iter().all(u8::is_ascii_digit)
        && bytes[5] == b':';
    if looks_like_code {
        &message[..5]
    } else {
        "E4001"
    }
}

/// Nhận diện panic của phép tính số học (thông điệp chuẩn của Rust) → E4005.
fn arithmetic_fault(message: &str) -> Option<(&'static str, String)> {
    if message.contains("divide by zero") || message.contains("divisor of zero") {
        Some(("E4005", "chia cho 0".to_string()))
    } else if message.contains("with overflow") {
        Some(("E4005", "tràn số".to_string()))
    } else {
        None
    }
}

/// Chờ tới khi drain xong (hoặc hết deadline) rồi thoát process. Dùng cho
/// `panic=abort`: stack của thread gọi **không** được unwind — giới hạn đã đặc tả.
fn park_then_exit(fallback: i32) -> ! {
    if let Some(runtime) = current() {
        let deadline = runtime
            .shutdown_deadline()
            .unwrap_or_else(|| Instant::now() + runtime.shutdown_timeout());
        let mut wake = lock(&runtime.state.wake);
        while runtime.phase() < Phase::Stopped && Instant::now() < deadline {
            let (next, _) = runtime
                .state
                .wake_cv
                .wait_timeout(wake, DRAIN_TICK)
                .unwrap_or_else(|poison| poison.into_inner());
            wake = next;
        }
        drop(wake);
        let code = if runtime.failed() {
            EXIT_FAILURE
        } else if runtime.was_forced() {
            EXIT_FORCED
        } else {
            fallback
        };
        std::process::exit(code);
    }
    std::process::exit(fallback)
}

/// `flow run --job`: chạy một job rồi thoát, không start service nào.
pub fn one_shot() {
    if let Some(runtime) = current() {
        runtime.set_one_shot();
    }
}

/// Đăng ký service với runtime. Không có runtime (unit test/integration test dùng
/// trực tiếp flow-std) thì start ngay, tương đương "đã ready".
pub fn register_service(service: Arc<dyn Service>) -> FlowResult<()> {
    match current() {
        Some(runtime) => runtime.register(service),
        None => service.start(),
    }
}

/// Loại fatal signal trong panic payload, nếu có. Dùng ở boundary worker để
/// không biến `Cancelled` thành "service chết".
pub fn fatal_kind(payload: &(dyn std::any::Any + Send)) -> Option<FatalKind> {
    payload
        .downcast_ref::<FatalSignal>()
        .map(|fatal| fatal.kind)
}

// ------------------------------------------------------------- background

fn spawn_watchdog(runtime: &Arc<Runtime>) {
    let runtime = Arc::clone(runtime);
    let spawned = std::thread::Builder::new()
        .name("flow-watchdog".to_string())
        .spawn(move || loop {
            std::thread::sleep(WATCHDOG_TICK);
            // Chỉ đọc atomics: không lấy lock nào, để deadline vẫn hiệu lực khi
            // cleanup hoặc một thread người dùng đang giữ lock (specs/runtime.md §8).
            runtime.heartbeat();
            let deadline = runtime.state.deadline_us.load(Ordering::Acquire);
            if deadline != 0 {
                let grace = WATCHDOG_GRACE.as_micros() as u64;
                if runtime.now_us() > deadline.saturating_add(grace) {
                    runtime.event_always(r#""phase":"forced","reason":"deadline""#);
                    std::process::exit(EXIT_FORCED);
                }
            }
            if runtime.phase() == Phase::Stopped {
                return;
            }
        });
    if let Err(error) = spawned {
        // Không có watchdog thì deadline vẫn được finalize/drain tôn trọng, nhưng
        // ghi rõ để không im lặng (AGENTS luật 6).
        crate::obs::emit_line(&format!(
            r#"{{"flow":"lifecycle","phase":"degraded","reason":"watchdog_spawn_failed","error":"{}"}}"#,
            error
        ));
    }
}

fn spawn_coordinator(runtime: &Arc<Runtime>) {
    let runtime = Arc::clone(runtime);
    let spawned = std::thread::Builder::new()
        .name("flow-coordinator".to_string())
        .spawn(move || {
            loop {
                // Signal handler chỉ set cờ; đổi thành shutdown request ở đây để
                // không lấy lock trong async-signal context.
                if signal::requested() {
                    runtime.request_shutdown("signal");
                }
                if runtime.cancelled() {
                    break;
                }
                if runtime.phase() >= Phase::Stopped {
                    return;
                }
                let wake = lock(&runtime.state.wake);
                let (next, _) = runtime
                    .state
                    .wake_cv
                    .wait_timeout(wake, SUPERVISE_TICK)
                    .unwrap_or_else(|e| e.into_inner());
                drop(next);
            }
            // Drain kể cả khi main chưa vào supervise (specs/runtime.md §4).
            runtime.drain();
        });
    if let Err(error) = spawned {
        crate::obs::emit_line(&format!(
            r#"{{"flow":"lifecycle","phase":"degraded","reason":"coordinator_spawn_failed","error":"{}"}}"#,
            error
        ));
    }
}

fn install_signal_handler(_runtime: &Arc<Runtime>) {
    // Handler chỉ set một `AtomicBool` (async-signal-safe); coordinator poll cờ này
    // mỗi tick rồi mới gọi `request_shutdown` — không lấy lock trong handler.
    if let Err(reason) = signal::install() {
        crate::obs::emit_line(&format!(
            r#"{{"flow":"lifecycle","phase":"degraded","reason":"signal_handler_failed","error":"{}"}}"#,
            reason
        ));
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

// ----------------------------------------------------------------- signal

/// Tín hiệu dừng từ OS.
///
/// Handler chỉ set một `AtomicBool` (async-signal-safe). Việc đổi cờ thành
/// shutdown request do coordinator/supervise làm ở thread thường, nên không có
/// lock nào bị lấy trong signal context. Tín hiệu lần hai kết thúc tiến trình ngay (exit 2).
///
/// ponytail: FFI tối thiểu, không dependency. Mục tiêu đã duyệt là dùng thư viện
/// signal đa nền tảng (`ctrlc`); M1 chưa fetch được crate đó nên giữ đường này,
/// thay bằng crate ở milestone sau mà không đổi interface (`install`/`requested`).
pub mod signal {
    use std::sync::atomic::{AtomicBool, Ordering};

    static STOP_REQUESTED: AtomicBool = AtomicBool::new(false);

    pub fn requested() -> bool {
        STOP_REQUESTED.load(Ordering::Acquire)
    }

    /// `true` nếu đây là tín hiệu lần hai trở đi.
    fn mark_stop() -> bool {
        STOP_REQUESTED.swap(true, Ordering::AcqRel)
    }

    #[cfg(unix)]
    pub fn install() -> Result<(), String> {
        // SAFETY: `signal(2)` chỉ cài handler; handler không lấy lock và không cấp
        // phát bộ nhớ. SIGINT/SIGTERM là hằng số POSIX ổn định (2 và 15).
        unsafe extern "C" {
            fn signal(signum: i32, handler: usize) -> usize;
            fn _exit(code: i32) -> !;
        }
        extern "C" fn on_signal(_signum: i32) {
            if mark_stop() {
                // SAFETY: `_exit` là async-signal-safe, không chạy atexit nên không chờ lock nào.
                unsafe { _exit(super::EXIT_FORCED) };
            }
        }
        const SIGINT: i32 = 2;
        const SIGTERM: i32 = 15;
        let handler = on_signal as *const () as usize;
        // SAFETY: handler có chữ ký `extern "C" fn(i32)` đúng như `signal(2)` yêu cầu.
        unsafe {
            signal(SIGINT, handler);
            signal(SIGTERM, handler);
        }
        Ok(())
    }

    #[cfg(windows)]
    pub fn install() -> Result<(), String> {
        // SAFETY: SetConsoleCtrlHandler nằm trong kernel32 (luôn được link). Handler
        // chỉ set atomic nên an toàn trong console control context.
        unsafe extern "system" {
            fn SetConsoleCtrlHandler(
                handler: Option<extern "system" fn(u32) -> i32>,
                add: i32,
            ) -> i32;
            fn GetCurrentProcess() -> isize;
            fn TerminateProcess(process: isize, code: u32) -> i32;
        }
        /// Windows giết tiến trình 5 s sau khi gửi sự kiện đóng cửa sổ, hoặc ngay khi handler trả về.
        const CLOSE_WAIT: std::time::Duration = std::time::Duration::from_millis(4_800);
        extern "system" fn on_ctrl(kind: u32) -> i32 {
            let again = mark_stop();
            // CTRL_CLOSE/LOGOFF/SHUTDOWN: giữ thread này để runtime kịp drain; drain xong thì tiến trình tự thoát.
            if kind == 2 || kind == 5 || kind == 6 {
                std::thread::sleep(CLOSE_WAIT);
                return 0;
            }
            if again {
                // SAFETY: kết thúc chính tiến trình này, không chờ lock của thread đang drain.
                unsafe { TerminateProcess(GetCurrentProcess(), super::EXIT_FORCED as u32) };
            }
            // CTRL_C/CTRL_BREAK: nhận xử lý, runtime drain rồi thoát.
            1
        }
        // SAFETY: đăng ký handler của tiến trình với kernel32.
        let ok = unsafe { SetConsoleCtrlHandler(Some(on_ctrl), 1) };
        if ok == 0 {
            return Err("SetConsoleCtrlHandler trả 0".to_string());
        }
        Ok(())
    }

    #[cfg(not(any(unix, windows)))]
    pub fn install() -> Result<(), String> {
        Err("nền tảng chưa hỗ trợ signal".to_string())
    }
}

/// Kết thúc chương trình với mã thoát.
///
/// Tách khỏi `std::process::exit` để nền wasm (không có tiến trình) dùng được cùng codegen.
pub fn finish(code: i32) -> ! {
    std::process::exit(code)
}
// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    /// `fail("E2003: …")` giữ mã dẫn đầu; message thường vẫn là E4001.
    #[test]
    fn leading_code_keeps_diagnostic_code() {
        assert_eq!(leading_code("E2003: g7.flow:3:5: sai kiểu"), "E2003");
        assert_eq!(leading_code("E4001"), "E4001");
        assert_eq!(leading_code("lỗi thường"), "E4001");
        assert_eq!(leading_code("E20"), "E4001");
        assert_eq!(leading_code("X2003: lạ"), "E4001");
    }

    struct Fake {
        name: String,
        kind: ServiceKind,
        start_fails: bool,
        stop_calls: AtomicUsize,
        drain_blocked: bool,
    }

    impl Fake {
        fn new(name: &str, kind: ServiceKind) -> Arc<Self> {
            Arc::new(Fake {
                name: name.to_string(),
                kind,
                start_fails: false,
                stop_calls: AtomicUsize::new(0),
                drain_blocked: false,
            })
        }

        fn failing(name: &str) -> Arc<Self> {
            Arc::new(Fake {
                name: name.to_string(),
                kind: ServiceKind::Http,
                start_fails: true,
                stop_calls: AtomicUsize::new(0),
                drain_blocked: false,
            })
        }

        fn blocked_drain(name: &str) -> Arc<Self> {
            Arc::new(Fake {
                name: name.to_string(),
                kind: ServiceKind::Scheduler,
                start_fails: false,
                stop_calls: AtomicUsize::new(0),
                drain_blocked: true,
            })
        }
    }

    impl Service for Fake {
        fn name(&self) -> &str {
            &self.name
        }
        fn kind(&self) -> ServiceKind {
            self.kind
        }
        fn start(&self) -> FlowResult<()> {
            if self.start_fails {
                Err(FlowError::new("E4001", "boom"))
            } else {
                Ok(())
            }
        }
        fn request_stop(&self) {
            self.stop_calls.fetch_add(1, Ordering::AcqRel);
        }
        fn drain(&self, deadline: Instant) -> DrainOutcome {
            if self.drain_blocked {
                return if Instant::now() >= deadline {
                    DrainOutcome::TimedOut
                } else {
                    std::thread::sleep(Duration::from_millis(5));
                    DrainOutcome::TimedOut
                };
            }
            DrainOutcome::Done
        }
    }

    #[test]
    fn quiet_tool_exe_name_matches_compiler_names() {
        assert!(is_tool_exe_name("flowc"));
        assert!(is_tool_exe_name("flowc3"));
        assert!(!is_tool_exe_name("app"));
        assert!(is_tool_exe_name("flow"));
        assert!(!is_tool_exe_name("flower"));
        assert!(!is_tool_exe_name("main_wasm"));
    }

    #[test]
    fn phases_only_move_forward() {
        let runtime = Runtime::new("t");
        assert_eq!(runtime.phase(), Phase::InitializingRuntime);
        runtime.set_phase(Phase::Running);
        runtime.set_phase(Phase::InitializingApp);
        assert_eq!(runtime.phase(), Phase::Running);
        runtime.set_phase(Phase::Stopped);
        assert_eq!(runtime.phase(), Phase::Stopped);
    }

    #[test]
    fn ready_is_idempotent_and_cached() {
        let runtime = Runtime::new("t");
        let service = Fake::new("http", ServiceKind::Http);
        runtime.register(service.clone()).expect("register");
        assert!(!runtime.is_ready());

        runtime.ready().expect("ready");
        assert!(runtime.is_ready());
        assert_eq!(runtime.phase(), Phase::Running);
        let ready_ms = runtime.ready_ms();
        assert_eq!(runtime.ready_ms(), ready_ms, "ready lần hai không đổi số");

        runtime
            .ready()
            .expect("ready lần hai phải no-op thành công");
        assert_eq!(runtime.phase(), Phase::Running);
    }

    #[test]
    fn gate_opens_only_when_all_critical_services_started() {
        let runtime = Runtime::new("t");
        runtime
            .register(Fake::new("http", ServiceKind::Http))
            .expect("register");
        let gate = runtime.await_gate(Instant::now() + Duration::from_millis(1));
        assert_eq!(gate, Gate::Cancelled, "gate còn Pending thì phải timeout");
        runtime.ready().expect("ready");
        assert_eq!(
            runtime.await_gate(Instant::now() + Duration::from_millis(1)),
            Gate::Run
        );
    }

    #[test]
    fn startup_failure_rolls_back_and_caches_error() {
        let runtime = Runtime::new("t");
        let good = Fake::new("http", ServiceKind::Http);
        runtime.register(good.clone()).expect("register");
        runtime
            .register(Fake::failing("scheduler"))
            .expect("register");

        let first = runtime.ready();
        assert!(first.is_err());
        let error = first.unwrap_err();
        assert_eq!(error.code, "E4011");
        assert_eq!(runtime.phase(), Phase::Draining);
        assert!(runtime.cancelled());
        assert_eq!(
            good.stop_calls.load(Ordering::Acquire),
            1,
            "service đã start phải được request_stop khi rollback"
        );
        assert_eq!(
            runtime.await_gate(Instant::now() + Duration::from_millis(1)),
            Gate::Cancelled
        );

        let second = runtime.ready();
        assert!(second.is_err(), "gọi lại phải trả cùng lỗi, không retry");
        assert_eq!(second.unwrap_err().code, "E4011");
    }

    #[test]
    fn late_registration_is_rejected() {
        let runtime = Runtime::new("t");
        runtime.ready().expect("ready");
        let error = runtime
            .register(Fake::new("late", ServiceKind::Http))
            .unwrap_err();
        assert_eq!(error.code, "E4010");
    }

    #[test]
    fn registry_closed_reports_after_ready() {
        let runtime = Runtime::new("t");
        assert!(!runtime.registry_closed());
        runtime.ready().expect("ready");
        assert!(runtime.registry_closed());
    }

    #[test]
    fn duplicate_service_name_is_rejected() {
        let runtime = Runtime::new("t");
        runtime
            .register(Fake::new("http", ServiceKind::Http))
            .expect("register");
        let error = runtime
            .register(Fake::new("http", ServiceKind::Http))
            .unwrap_err();
        assert_eq!(error.code, "E4010");
    }

    #[test]
    fn script_without_application_service_does_not_supervise() {
        let runtime = Runtime::new("t");
        runtime
            .register(Fake::new("monitor", ServiceKind::Monitoring))
            .expect("register");
        runtime.ready().expect("ready");
        assert!(
            runtime.supervise().is_ok(),
            "chỉ có infra thì không giữ process"
        );
        assert_eq!(runtime.phase(), Phase::Running);
    }

    #[test]
    fn init_lifecycle_events_are_held_until_service_registers() {
        let runtime = Runtime::new("t");
        runtime.event(r#""phase":"init_runtime""#);
        assert_eq!(lock(&runtime.state.held_events).len(), 1);
        runtime
            .register(Fake::new("http", ServiceKind::Http))
            .expect("register");
        assert!(lock(&runtime.state.held_events).is_empty());
    }

    #[test]
    fn running_without_service_does_not_hold_events() {
        let runtime = Runtime::new("t");
        runtime.ready().expect("ready");
        assert_eq!(runtime.phase(), Phase::Running);
        runtime.event(r#""phase":"running""#);
        assert!(lock(&runtime.state.held_events).is_empty());
    }

    #[test]
    fn request_shutdown_sets_deadline_and_draining() {
        let runtime = Runtime::new("t");
        runtime.ready().expect("ready");
        runtime.request_shutdown("signal");
        assert!(runtime.cancelled());
        assert_eq!(runtime.phase(), Phase::Draining);
        assert_eq!(runtime.shutdown_reason().as_deref(), Some("signal"));
        let deadline = runtime.shutdown_deadline().expect("deadline");
        assert!(deadline > Instant::now());
    }

    #[test]
    fn finalize_maps_exit_codes() {
        let runtime = Runtime::new("t");
        runtime.ready().expect("ready");
        assert_eq!(runtime.finalize(Ok(())), EXIT_OK);
        assert_eq!(runtime.phase(), Phase::Stopped);
        assert_eq!(runtime.finalize(Ok(())), EXIT_OK, "idempotent");

        let failed = Runtime::new("t");
        assert_eq!(
            failed.finalize(Err(FlowError::new("E4001", "boom"))),
            EXIT_FAILURE
        );
    }

    #[test]
    fn shutdown_timeout_reads_limits_lazily() {
        // Không cache lúc tạo runtime: `init_limits` trong code sinh ra chạy SAU
        // `runtime::init`, nên giá trị manifest phải có hiệu lực mà không cần tạo lại.
        let runtime = Runtime::new("t");
        assert_eq!(
            runtime.shutdown_timeout(),
            crate::limits::shutdown_timeout()
        );
        runtime.set_shutdown_timeout(Duration::from_millis(80));
        assert_eq!(runtime.shutdown_timeout(), Duration::from_millis(80));
    }
    #[test]
    fn drain_timeout_is_forced() {
        let runtime = Runtime::new("t");
        runtime.set_shutdown_timeout(Duration::from_millis(80));
        runtime
            .register(Fake::blocked_drain("scheduler"))
            .expect("register");
        runtime.ready().expect("ready");
        runtime.request_shutdown("signal");
        let code = runtime.finalize(Ok(()));
        assert_eq!(code, EXIT_FORCED);
        assert!(runtime.was_forced());
        assert_eq!(runtime.phase(), Phase::Stopped);
    }

    #[test]
    fn cancellation_during_startup_cancels_gate() {
        let runtime = Arc::new(Runtime::new("t"));
        runtime
            .register(Fake::new("http", ServiceKind::Http))
            .expect("register");
        // Huỷ TRƯỚC khi gọi `ready()`: trước đây test gọi ready() ở thread khác rồi huỷ ngay
        // sau, nên trên máy chậm (container Alpine) ready() kịp xong trước khi thấy cờ huỷ
        // ⇒ test chập chờn. Thứ tự cố định vẫn kiểm đúng "startup thấy huỷ thì fail".
        runtime.request_shutdown("signal");
        let other = Arc::clone(&runtime);
        let handle = std::thread::spawn(move || other.ready());
        assert!(handle.join().expect("join").is_err());
        assert_eq!(
            runtime.await_gate(Instant::now() + Duration::from_millis(1)),
            Gate::Cancelled
        );
    }

    #[test]
    fn critical_failure_stops_supervise() {
        struct Sick;
        impl Service for Sick {
            fn name(&self) -> &str {
                "http"
            }
            fn kind(&self) -> ServiceKind {
                ServiceKind::Http
            }
            fn start(&self) -> FlowResult<()> {
                Ok(())
            }
            fn health(&self) -> ServiceHealth {
                ServiceHealth::Failed("worker chết".to_string())
            }
            fn request_stop(&self) {}
            fn drain(&self, _deadline: Instant) -> DrainOutcome {
                DrainOutcome::Done
            }
        }

        let runtime = Arc::new(Runtime::new("t"));
        runtime.register(Arc::new(Sick)).expect("register");
        runtime.ready().expect("ready");
        let other = Arc::clone(&runtime);
        let handle = std::thread::spawn(move || other.supervise());
        // supervise phải tự phát hiện critical failure và dừng.
        for _ in 0..200 {
            if runtime.phase() >= Phase::Stopped {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(handle.join().expect("join").is_ok());
        assert!(runtime.failed());
        assert_eq!(runtime.finalize(Ok(())), EXIT_FAILURE);
    }

    #[test]
    fn checkpoint_does_not_stop_when_not_cancelled() {
        // Chưa có runtime toàn cục ⇒ cancelled() = false, checkpoint là no-op.
        checkpoint();
        assert!(!cancelled());
    }

    #[test]
    fn deep_recursion_is_e4005_not_stack_overflow() {
        let handle = std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn(|| {
                set_stack_budget(2 * 1024 * 1024);
                // Cố ý đệ quy không đáy: checkpoint phải chặn trước khi tràn stack.
                #[allow(unconditional_recursion)]
                fn dive(n: u64) -> u64 {
                    enter();
                    let pad = [n; 64];
                    std::hint::black_box(&pad);
                    dive(n + 1) + pad[0]
                }
                let result = std::panic::catch_unwind(|| dive(0));
                let payload = match result {
                    Err(payload) => payload,
                    Ok(value) => panic!("đệ quy không bị chặn, trả {value}"),
                };
                let message = payload
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_string()))
                    .unwrap_or_default();
                assert!(
                    message.starts_with("E4005"),
                    "payload phải mang mã E4005, nhận {message:?}"
                );
                // Sau unwind, đo lại từ đỉnh mới nên checkpoint không báo nhầm.
                enter();
                checkpoint();
            })
            .expect("spawn thread đệ quy");
        handle.join().expect("thread đệ quy không được panic");
    }

    #[test]
    fn shallow_calls_do_not_trip() {
        for _ in 0..10 {
            checkpoint();
            enter();
        }
    }

    #[test]
    fn enter_raises_the_top_when_called_from_a_shallower_frame() {
        #[inline(never)]
        fn deep(levels: u32) {
            let pad = [levels; 256];
            std::hint::black_box(&pad);
            if levels == 0 {
                enter();
            } else {
                deep(levels - 1);
            }
            std::hint::black_box(&pad);
        }
        std::thread::spawn(|| {
            deep(20);
            let first = STACK.with(|stack| stack.top.get());
            enter();
            let second = STACK.with(|stack| stack.top.get());
            assert!(first > 0 && second > first, "{first} rồi {second}");
        })
        .join()
        .expect("thread đo stack");
    }

    #[test]
    fn stack_cache_catches_every_deep_recursion_on_one_thread() {
        #[inline(never)]
        fn recurse(cache: &StackCache, levels: u32) -> u32 {
            let pad = [levels; 256];
            std::hint::black_box(&pad);
            if cache.enter() {
                stack_fault();
            }
            let below = if levels == 0 {
                0
            } else {
                recurse(cache, levels - 1)
            };
            below + std::hint::black_box(&pad)[0] % 2
        }
        std::thread::Builder::new()
            .stack_size(4 * 1024 * 1024)
            .spawn(|| {
                set_stack_budget(1024 * 1024);
                let cache = StackCache::new();
                // Lần hai phải dừng ở cùng độ sâu: `stack_exhausted` đã xoá đỉnh gốc sau lần đầu.
                for round in 0..3 {
                    recurse(&cache, 50);
                    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        recurse(&cache, 1_000_000)
                    }));
                    assert!(stopped.is_err(), "lượt {round} không dừng");
                }
            })
            .expect("tạo thread")
            .join()
            .expect("thread đệ quy không được panic");
    }

    #[test]
    fn fault_line_finds_the_part_and_the_nearest_statement_above() {
        // Phần thứ nhất: bảng ở dòng 20, câu lệnh ở 10, 12, 15; phần thứ hai: bảng ở 40, câu lệnh ở 30.
        let maps: &[LineMap] = &[
            ("main.rs", 20, "10,5 2,1 3,-2"),
            ("main.rs", 40, "10,90"),
            ("m_a.rs", 9, ""),
        ];
        let ask = |file: &str, line: u32| {
            FAULT.with(|slot| *slot.borrow_mut() = Some((file.to_string(), line)));
            fault_line(maps)
        };
        assert_eq!(ask("main.rs", 9), None, "trước câu lệnh đầu tiên");
        assert_eq!(ask("main.rs", 10), Some(5));
        assert_eq!(ask("main.rs", 11), Some(5));
        assert_eq!(ask("main.rs", 12), Some(6));
        assert_eq!(ask("main.rs", 19), Some(4));
        assert_eq!(ask("main.rs", 25), None, "khoảng giữa hai phần");
        assert_eq!(ask("main.rs", 33), Some(90));
        assert_eq!(ask("main.rs", 41), None, "sau mọi bảng");
        assert_eq!(ask("m_a.rs", 3), None, "bảng rỗng");
        assert_eq!(ask("other.rs", 12), None);
        assert_eq!(fault_line(maps), None, "hỏi một lần là hết");
    }

    #[test]
    fn from_panic_maps_cancelled_to_clean_exit() {
        let payload: Box<dyn std::any::Any + Send> = Box::new(FatalSignal {
            kind: FatalKind::Cancelled,
            message: String::new(),
        });
        assert!(from_panic(payload).is_ok(), "cancel là kết thúc sạch");
    }

    #[test]
    fn from_panic_maps_fail_to_error() {
        let payload: Box<dyn std::any::Any + Send> = Box::new(FatalSignal {
            kind: FatalKind::Fail,
            message: "boom".to_string(),
        });
        let error = from_panic(payload).unwrap_err();
        assert_eq!(error.code, "E4001");
        assert!(error.message.contains("boom"));
    }

    #[test]
    fn log_panic_keeps_contract_code() {
        let payload =
            std::panic::catch_unwind(|| panic!("E4020: vi phạm requires của f (dòng 2): n > 0"))
                .unwrap_err();
        let error = log_panic("test", payload.as_ref());
        assert_eq!(error.code, "E4020");
        assert!(error.message.contains("n > 0"));
    }

    #[test]
    fn from_panic_maps_foreign_panic_to_error() {
        let payload: Box<dyn std::any::Any + Send> = Box::new("chỉ số ngoài mảng");
        let error = from_panic(payload).unwrap_err();
        assert_eq!(error.code, "E4001");
        assert!(error.message.contains("chỉ số ngoài mảng"));
    }

    #[test]
    fn from_panic_maps_arithmetic_faults_to_e4005() {
        for message in [
            "attempt to add with overflow",
            "attempt to multiply with overflow",
            "attempt to divide with overflow",
            "attempt to divide by zero",
            "attempt to calculate the remainder with a divisor of zero",
        ] {
            let payload: Box<dyn std::any::Any + Send> = Box::new(message);
            let error = from_panic(payload).unwrap_err();
            assert_eq!(error.code, "E4005", "{message}");
        }
    }

    #[test]
    fn from_panic_keeps_stack_e4005_code() {
        let payload: Box<dyn std::any::Any + Send> = Box::new("E4005: đệ quy quá sâu");
        let error = from_panic(payload).unwrap_err();
        assert_eq!(error.code, "E4005");
        assert!(error.message.starts_with("E4005:"));
    }
}
