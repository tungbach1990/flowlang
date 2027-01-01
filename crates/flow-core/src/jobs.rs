//! Job scheduler chạy **trong runtime** (specs/runtime.md §10).
//!
//! Job được đăng ký trước statement top-level nhưng chỉ chạy sau khi runtime vào
//! pha `RUNNING` (sau `ready()`). Mỗi job một thread tuần tự nên không chồng lấn.
//! Mốc bị lỡ thì **skip**, không bù dồn, và có counter `missed`.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::runtime::{self, DrainOutcome, Service, ServiceHealth, ServiceKind};
use crate::{FlowError, FlowResult};

/// Trần worker job; M3 cộng thêm worker HTTP vào cùng budget.
pub const MAX_JOB_WORKERS: usize = 64;

/// Interval nhỏ nhất được chấp nhận, tránh vòng quay 0 ms.
const MIN_INTERVAL: Duration = Duration::from_millis(1);
/// Nhịp kiểm cancellation trong lúc chờ.
const WAIT_SLICE: Duration = Duration::from_millis(50);

#[derive(Debug, Clone)]
pub enum JobSchedule {
    Every(Duration),
    Cron(String),
}

#[derive(Debug, Clone)]
pub struct JobSpec {
    pub name: &'static str,
    pub schedule: JobSchedule,
    pub run: fn() -> FlowResult<()>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JobStats {
    pub runs: u64,
    pub errors: u64,
    pub missed: u64,
}

struct Shared {
    stop: AtomicBool,
    running: AtomicUsize,
    died: AtomicBool,
    stats: Mutex<BTreeMap<&'static str, JobStats>>,
}

impl Shared {
    /// Chỉ dựa vào stop token của chính scheduler: runtime gọi `request_stop()`
    /// khi drain. Không đọc cờ cancel toàn cục để scheduler test được độc lập.
    fn stopping(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    fn record(&self, name: &'static str, runs: u64, errors: u64, missed: u64) {
        let mut stats = self
            .stats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(entry) = stats.get_mut(name) {
            entry.runs = entry.runs.saturating_add(runs);
            entry.errors = entry.errors.saturating_add(errors);
            entry.missed = entry.missed.saturating_add(missed);
        }
    }
}

pub struct JobScheduler {
    shared: Arc<Shared>,
    specs: Vec<JobSpec>,
    threads: Mutex<Vec<std::thread::JoinHandle<()>>>,
}

impl JobScheduler {
    pub fn new(specs: Vec<JobSpec>) -> Self {
        let mut stats = BTreeMap::new();
        for spec in &specs {
            stats.insert(spec.name, JobStats::default());
        }
        JobScheduler {
            shared: Arc::new(Shared {
                stop: AtomicBool::new(false),
                running: AtomicUsize::new(0),
                died: AtomicBool::new(false),
                stats: Mutex::new(stats),
            }),
            specs,
            threads: Mutex::new(Vec::new()),
        }
    }

    pub fn stats(&self) -> BTreeMap<&'static str, JobStats> {
        self.shared
            .stats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    /// Đăng ký scheduler vào runtime toàn cục (không có runtime thì bỏ qua).
    pub fn register(specs: Vec<JobSpec>) -> FlowResult<()> {
        let Some(runtime) = runtime::current() else {
            return Ok(());
        };
        if specs.is_empty() {
            return Ok(());
        }
        runtime.register(Arc::new(JobScheduler::new(specs)))
    }
}

/// Đăng ký toàn bộ job trước statement top-level; chỉ chạy sau `ready()`. Code sinh ra gọi hàm này.
pub fn register(specs: Vec<JobSpec>) -> FlowResult<()> {
    JobScheduler::register(specs)
}

impl Service for JobScheduler {
    fn name(&self) -> &str {
        "scheduler"
    }

    fn kind(&self) -> ServiceKind {
        ServiceKind::Scheduler
    }

    fn start(&self) -> FlowResult<()> {
        if self.specs.len() > MAX_JOB_WORKERS {
            return Err(FlowError::new(
                "E4011",
                format!(
                    "{} job vượt trần {MAX_JOB_WORKERS} worker",
                    self.specs.len()
                ),
            ));
        }
        let mut threads = self
            .threads
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        for spec in &self.specs {
            let shared = Arc::clone(&self.shared);
            let name = spec.name;
            let schedule = spec.schedule.clone();
            let run = spec.run;
            let handle = std::thread::Builder::new()
                .name(format!("flow-job-{name}"))
                .spawn(move || {
                    // Panic trong job thread là critical: đánh dấu để supervise
                    // shutdown (specs/runtime.md §2), không để panic im lặng.
                    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        run_job(&shared, name, schedule, run);
                    }));
                    if let Err(payload) = outcome {
                        if crate::runtime::fatal_kind(payload.as_ref())
                            != Some(crate::runtime::FatalKind::Cancelled)
                        {
                            crate::runtime::log_panic(&format!("job {name}"), payload.as_ref());
                            shared.died.store(true, Ordering::Release);
                        }
                    }
                })
                .map_err(|error| {
                    // Dừng các thread job đã spawn trước đó vì scheduler sẽ không được drain.
                    self.shared.stop.store(true, Ordering::Release);
                    FlowError::new(
                        "E4011",
                        format!("không tạo được thread cho job '{name}': {error}"),
                    )
                })?;
            threads.push(handle);
        }
        Ok(())
    }

    fn health(&self) -> ServiceHealth {
        if self.shared.died.load(Ordering::Acquire) {
            ServiceHealth::Failed("job thread chết".to_string())
        } else {
            ServiceHealth::Healthy
        }
    }

    fn request_stop(&self) {
        self.shared.stop.store(true, Ordering::Release);
    }

    fn job_stats(&self) -> Option<Vec<(String, u64, u64, u64)>> {
        Some(
            self.stats()
                .into_iter()
                .map(|(name, stats)| (name.to_string(), stats.runs, stats.errors, stats.missed))
                .collect(),
        )
    }

    fn drain(&self, deadline: Instant) -> DrainOutcome {
        self.shared.stop.store(true, Ordering::Release);
        loop {
            if self.shared.running.load(Ordering::Acquire) == 0 {
                return DrainOutcome::Done;
            }
            if Instant::now() >= deadline {
                return DrainOutcome::TimedOut;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn run_job(
    shared: &Shared,
    name: &'static str,
    schedule: JobSchedule,
    run: fn() -> FlowResult<()>,
) {
    match schedule {
        JobSchedule::Every(interval) => run_every(shared, name, interval.max(MIN_INTERVAL), run),
        JobSchedule::Cron(expression) => run_cron(shared, name, &expression, run),
    }
}

/// Giữ `running` và span root nhất quán ngay cả khi `run()` unwind (panic hoặc `Cancelled`).
struct RunGuard<'a> {
    shared: &'a Shared,
    closed: bool,
}

impl<'a> RunGuard<'a> {
    fn new(shared: &'a Shared, name: &'static str) -> Self {
        shared.running.fetch_add(1, Ordering::AcqRel);
        crate::obs::begin_trace("job", name);
        RunGuard {
            shared,
            closed: false,
        }
    }

    fn finish(mut self, result: &FlowResult<()>) {
        crate::obs::end_trace(result);
        self.closed = true;
    }
}

impl Drop for RunGuard<'_> {
    fn drop(&mut self) {
        if !self.closed {
            crate::obs::end_trace(&Err(FlowError::new("E4001", "job panic")));
        }
        self.shared.running.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Chạy một lượt job: đếm `running`, bọc trace `job`, log lỗi. Trả `true` nếu job thành công.
fn run_once(shared: &Shared, name: &'static str, run: fn() -> FlowResult<()>) -> bool {
    let guard = RunGuard::new(shared, name);
    let result = run();
    guard.finish(&result);
    let ok = result.is_ok();
    if let Err(error) = result {
        crate::log_event(
            "error",
            &format!("job '{name}': {}", error.message),
            &std::collections::BTreeMap::new(),
        );
    }
    ok
}

/// Tính mốc kế tiếp và số lượt bị bỏ O(1), luôn giữ `next > now` để không bù dồn.
fn advance_schedule(prev: Instant, now: Instant, interval: Duration) -> (Instant, u64) {
    let mut next = prev + interval;
    if next > now {
        return (next, 0);
    }
    let behind = now.duration_since(next).as_nanos();
    let step = interval.as_nanos().max(1);
    let skips = behind / step + 1;
    let missed = skips.min(u128::from(u64::MAX)) as u64;
    next = skips
        .checked_mul(step)
        .and_then(|ns| u64::try_from(ns).ok())
        .and_then(|ns| next.checked_add(Duration::from_nanos(ns)))
        .unwrap_or(now + interval);
    (next, missed)
}

/// Lịch fixed-rate: mốc kế tiếp cộng dồn từ mốc trước, không dựa vào thời điểm
/// chạy xong. Mốc bị bỏ qua khi invocation trước còn chạy → đếm `missed`, không bù.
fn run_every(shared: &Shared, name: &'static str, interval: Duration, run: fn() -> FlowResult<()>) {
    let mut next = Instant::now() + interval;
    loop {
        if shared.stopping() {
            return;
        }
        // Chờ tới mốc, chia slice để nhận cancellation.
        loop {
            if shared.stopping() {
                return;
            }
            let now = Instant::now();
            if now >= next {
                break;
            }
            std::thread::sleep((next - now).min(WAIT_SLICE));
        }

        let ok = run_once(shared, name, run);

        // Mốc kế tiếp = mốc cũ + interval; nếu đã trôi qua thì đếm missed O(1), không bù dồn.
        let (advanced, missed) = advance_schedule(next, Instant::now(), interval);
        next = advanced;
        shared.record(name, 1, if ok { 0 } else { 1 }, missed);
    }
}

#[cfg(feature = "cron")]
fn run_cron(shared: &Shared, name: &'static str, expression: &str, run: fn() -> FlowResult<()>) {
    loop {
        if shared.stopping() {
            return;
        }
        let delay = match crate::schedule::cron_delay(expression) {
            Ok(delay) => delay,
            Err(error) => {
                crate::log_event(
                    "error",
                    &format!("job '{name}': cron không hợp lệ: {}", error.message),
                    &std::collections::BTreeMap::new(),
                );
                return;
            }
        };
        // Chờ mốc, chia slice để nhận cancellation.
        let wake_at = Instant::now() + delay;
        loop {
            if shared.stopping() {
                return;
            }
            let now = Instant::now();
            if now >= wake_at {
                break;
            }
            std::thread::sleep((wake_at - now).min(WAIT_SLICE));
        }

        let started = Instant::now();
        let ok = run_once(shared, name, run);

        // Cron: chỉ biết "lỡ" khi một lần chạy vượt quá khoảng tới mốc kế tiếp;
        // clock discontinuity không đếm chính xác được (specs/runtime.md §10.1).
        let overran = u64::from(started.elapsed() > delay);
        shared.record(name, 1, if ok { 0 } else { 1 }, overran);
    }
}

#[cfg(not(feature = "cron"))]
fn run_cron(shared: &Shared, name: &'static str, _expression: &str, _run: fn() -> FlowResult<()>) {
    let _ = shared;
    crate::log_event(
        "error",
        &format!("job '{name}': binary không bật feature `cron`"),
        &std::collections::BTreeMap::new(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    static RUNS: AtomicU64 = AtomicU64::new(0);
    static MISS: AtomicU64 = AtomicU64::new(0);

    fn count_run() -> FlowResult<()> {
        RUNS.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }

    fn slow_run() -> FlowResult<()> {
        RUNS.fetch_add(1, Ordering::AcqRel);
        std::thread::sleep(Duration::from_millis(60));
        Ok(())
    }

    fn reset() {
        RUNS.store(0, Ordering::Release);
        MISS.store(0, Ordering::Release);
    }

    #[test]
    fn every_runs_and_skips_missed_without_burst() {
        reset();
        let scheduler = JobScheduler::new(vec![JobSpec {
            name: "tick",
            schedule: JobSchedule::Every(Duration::from_millis(20)),
            run: slow_run,
        }]);
        let started = Instant::now();
        scheduler.start().expect("start");
        // Chờ theo tiến độ, không theo giờ cố định: máy CI đang tải có thể chậm hơn 220 ms/lần.
        while scheduler.stats()["tick"].runs < 3 && started.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(10));
        }
        scheduler.request_stop();
        let _ = scheduler.drain(Instant::now() + Duration::from_secs(5));
        let elapsed = started.elapsed();

        let stats = scheduler.stats();
        let tick = stats["tick"];
        assert!(tick.runs >= 2, "phải chạy vài lần, thấy {}", tick.runs);
        assert!(
            tick.missed > 0,
            "invocation 60ms trên interval 20ms phải sinh mốc bị lỡ"
        );
        // Không bù dồn: mỗi lần chạy tốn ít nhất 60 ms nên số lần không thể vượt thời gian đã trôi / 60 + biên.
        let most = elapsed.as_millis() as u64 / 60 + 1;
        assert!(
            tick.runs <= most,
            "không được burst: {} lần trong {elapsed:?}",
            tick.runs
        );
        assert_eq!(MISS.load(Ordering::Acquire), 0);
    }

    #[test]
    fn drain_waits_for_running_job() {
        reset();
        let scheduler = JobScheduler::new(vec![JobSpec {
            name: "tick",
            schedule: JobSchedule::Every(Duration::from_millis(10)),
            run: slow_run,
        }]);
        scheduler.start().expect("start");
        std::thread::sleep(Duration::from_millis(25));
        scheduler.request_stop();
        assert_eq!(
            scheduler.drain(Instant::now() + Duration::from_secs(2)),
            DrainOutcome::Done
        );
        assert_eq!(scheduler.shared.running.load(Ordering::Acquire), 0);
    }

    #[test]
    fn too_many_jobs_is_rejected() {
        let specs: Vec<JobSpec> = (0..=MAX_JOB_WORKERS)
            .map(|_| JobSpec {
                name: "x",
                schedule: JobSchedule::Every(Duration::from_millis(1000)),
                run: count_run,
            })
            .collect();
        let scheduler = JobScheduler::new(specs);
        let error = scheduler.start().unwrap_err();
        assert_eq!(error.code, "E4011");
    }

    fn panic_run() -> FlowResult<()> {
        panic!("job boom");
    }

    static CANCEL_SEEN: AtomicBool = AtomicBool::new(false);

    fn cancel_run() -> FlowResult<()> {
        CANCEL_SEEN.store(true, Ordering::Release);
        std::panic::panic_any(crate::runtime::FatalSignal {
            kind: crate::runtime::FatalKind::Cancelled,
            message: String::new(),
        });
    }

    #[test]
    fn panicking_job_marks_failed_and_drains_without_timeout() {
        let scheduler = JobScheduler::new(vec![JobSpec {
            name: "boom",
            schedule: JobSchedule::Every(Duration::from_millis(5)),
            run: panic_run,
        }]);
        scheduler.start().expect("start");
        let handles: Vec<_> = scheduler
            .threads
            .lock()
            .expect("threads")
            .drain(..)
            .collect();
        for handle in handles {
            handle.join().expect("join");
        }
        assert!(matches!(scheduler.health(), ServiceHealth::Failed(_)));
        assert_eq!(scheduler.shared.running.load(Ordering::Acquire), 0);
        assert_eq!(
            scheduler.drain(Instant::now() + Duration::from_millis(500)),
            DrainOutcome::Done
        );
    }

    #[test]
    fn cancelled_job_does_not_mark_died_and_drains_cleanly() {
        CANCEL_SEEN.store(false, Ordering::Release);
        let scheduler = JobScheduler::new(vec![JobSpec {
            name: "cancel",
            schedule: JobSchedule::Every(Duration::from_millis(5)),
            run: cancel_run,
        }]);
        scheduler.start().expect("start");
        let handles: Vec<_> = scheduler
            .threads
            .lock()
            .expect("threads")
            .drain(..)
            .collect();
        for handle in handles {
            handle.join().expect("join");
        }
        assert!(CANCEL_SEEN.load(Ordering::Acquire));
        assert_eq!(scheduler.health(), ServiceHealth::Healthy);
        assert!(!scheduler.shared.died.load(Ordering::Acquire));
        assert_eq!(scheduler.shared.running.load(Ordering::Acquire), 0);
        assert_eq!(
            scheduler.drain(Instant::now() + Duration::from_millis(500)),
            DrainOutcome::Done
        );
    }

    #[test]
    fn advance_schedule_skips_large_backlog_in_one_step() {
        let base = Instant::now();
        let interval = Duration::from_millis(1);

        let (next, missed) = advance_schedule(base, base + Duration::from_micros(500), interval);
        assert_eq!(missed, 0);
        assert_eq!(next, base + interval);

        let exact_now = base + interval;
        let (next, missed) = advance_schedule(base, exact_now, interval);
        assert_eq!(missed, 1);
        assert_eq!(next, base + Duration::from_millis(2));
        assert!(next > exact_now);

        let far_now = base + Duration::from_secs(20);
        let (next, missed) = advance_schedule(base, far_now, interval);
        assert_eq!(missed, 20_000);
        assert_eq!(next, base + Duration::from_millis(20_001));
        assert!(next > far_now);

        let mid_now = base + Duration::from_secs(20) + Duration::from_micros(500);
        let (next, missed) = advance_schedule(base, mid_now, interval);
        assert_eq!(missed, 20_000);
        assert_eq!(next, base + Duration::from_millis(20_001));
        assert!(next > mid_now);
    }
}
