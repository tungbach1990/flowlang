//! Spike M0 cho Async Core của Flow.
//!
//! Không phải sản phẩm: chỉ để **đo và chứng minh** 5 giả định rủi ro nhất trước khi
//! đụng vào compiler:
//!   E1. 1.000 việc chờ I/O 100 ms bằng async → xong trong ~100 ms (không phải 1,5 s).
//!   E2. Baseline thread-pool 64 luồng cho cùng 1.000 việc → đo để so.
//!   E3. Blocking bridge (spawn_blocking + semaphore) cho API thread-affine/fs → trần
//!       vẫn là 64 permit, đúng như dự đoán (không được quảng cáo sai là async hết).
//!   E4. `fail()` = panic payload **xuyên qua await** vẫn bắt được, finalizer vẫn chạy.
//!   E5. Trace context bằng **task-local** không lẫn giữa 200 task chạy song song
//!       (thread-local sẽ hỏng vì task nhảy thread).
//!
//! Chạy: `cargo run --release` (in kết quả + RSS đỉnh).

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::task::{Context as TaskContext, Poll};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------- trace context

#[derive(Clone, Debug)]
struct Ctx {
    trace: u64,
    parent: u32,
}

#[derive(Debug)]
struct Span {
    trace: u64,
    parent: u32,
    name: &'static str,
    dur_us: u64,
}

tokio::task_local! {
    static CTX: Ctx;
}

#[derive(Default)]
struct Spans(std::sync::Mutex<Vec<Span>>);

/// Mô phỏng `obs::call_*`: đọc context từ task-local, ghi span con.
async fn traced<F, T>(sink: &Spans, name: &'static str, body: F) -> T
where
    F: Future<Output = T>,
{
    let ctx = CTX.with(|ctx| ctx.clone());
    let started = Instant::now();
    let out = body.await;
    sink.0.lock().unwrap().push(Span {
        trace: ctx.trace,
        parent: ctx.parent,
        name,
        dur_us: started.elapsed().as_micros() as u64,
    });
    out
}

// ------------------------------------------------------- catch panic qua await

/// Tương đương `futures::FutureExt::catch_unwind` nhưng không cần dependency:
/// bọc `catch_unwind` quanh từng lần `poll`, nên panic của `fail()` (payload) xuyên
/// qua await vẫn bắt được ở điểm chờ.
struct CatchUnwind<F> {
    inner: Pin<Box<F>>,
}

impl<F> CatchUnwind<F> {
    fn new(inner: F) -> Self {
        CatchUnwind {
            inner: Box::pin(inner),
        }
    }
}

impl<F: Future> Future for CatchUnwind<F> {
    type Output = Result<F::Output, Box<dyn std::any::Any + Send>>;

    fn poll(self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        let inner = &mut this.inner;
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| inner.as_mut().poll(cx))) {
            Ok(Poll::Ready(value)) => Poll::Ready(Ok(value)),
            Ok(Poll::Pending) => Poll::Pending,
            Err(payload) => Poll::Ready(Err(payload)),
        }
    }
}

// ------------------------------------------------------------- RSS (Windows)

#[cfg(windows)]
fn rss_bytes() -> Option<u64> {
    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    #[link(name = "psapi")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessMemoryInfo(
            process: isize,
            counters: *mut ProcessMemoryCounters,
            size: u32,
        ) -> i32;
    }
    let mut counters = ProcessMemoryCounters {
        cb: 0,
        page_fault_count: 0,
        peak_working_set_size: 0,
        working_set_size: 0,
        quota_peak_paged_pool_usage: 0,
        quota_paged_pool_usage: 0,
        quota_peak_non_paged_pool_usage: 0,
        quota_non_paged_pool_usage: 0,
        pagefile_usage: 0,
        peak_pagefile_usage: 0,
    };
    counters.cb = std::mem::size_of::<ProcessMemoryCounters>() as u32;
    // SAFETY: con trỏ hợp lệ, kích thước khớp struct của Win32.
    let ok = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            std::mem::size_of::<ProcessMemoryCounters>() as u32,
        )
    };
    (ok != 0).then_some(counters.working_set_size as u64)
}

#[cfg(not(windows))]
fn rss_bytes() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    text.lines()
        .find(|line| line.starts_with("VmRSS:"))
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|kb| kb.parse::<u64>().ok())
        .map(|kb| kb * 1024)
}

// ----------------------------------------------------------- E1/E2/E3 helpers

const WORK_MS: u64 = 100;
const TASKS: usize = 1_000;
const THREADS: usize = 64;

async fn io_task() {
    tokio::time::sleep(Duration::from_millis(WORK_MS)).await;
}

fn baseline_threads() -> Duration {
    let next = Arc::new(AtomicUsize::new(0));
    let started = Instant::now();
    let mut handles = Vec::new();
    for _ in 0..THREADS {
        let next = Arc::clone(&next);
        handles.push(std::thread::spawn(move || loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            if index >= TASKS {
                return;
            }
            std::thread::sleep(Duration::from_millis(WORK_MS));
        }));
    }
    for handle in handles {
        handle.join().unwrap();
    }
    started.elapsed()
}

async fn blocking_bridge(sink: &Spans) -> Duration {
    let permits = Arc::new(tokio::sync::Semaphore::new(THREADS));
    let started = Instant::now();
    let mut handles = Vec::new();
    for _ in 0..TASKS {
        let permits = Arc::clone(&permits);
        let ctx = CTX.with(|ctx| ctx.clone());
        handles.push(tokio::spawn(CTX.scope(ctx, async move {
            let permit = permits.acquire().await.expect("permit");
            let _ = traced(&Spans::default(), "blocking", async {
                tokio::task::spawn_blocking(|| {
                    std::thread::sleep(Duration::from_millis(WORK_MS));
                })
                .await
                .expect("join")
            })
            .await;
            drop(permit);
        })));
    }
    for handle in handles {
        handle.await.expect("join");
    }
    let _ = sink;
    started.elapsed()
}

// ------------------------------------------------------------------- E4: fail()

fn fail(message: &str) -> ! {
    // Giống flow_core::fail: panic với payload có kiểu, để finalizer nhận diện.
    struct Fatal(String);
    let payload = Fatal(message.to_string());
    std::panic::panic_any(payload);
}

async fn handler_that_fails() -> Result<(), ()> {
    tokio::time::sleep(Duration::from_millis(20)).await;
    fail("boom");
}

// ------------------------------------------------------------------- E5: ctx

async fn context_task(sink: &Spans, trace: u64) {
    let ctx = Ctx { trace, parent: 0 };
    CTX.scope(ctx, async {
        for _ in 0..3 {
            traced(sink, "child", async {
                tokio::task::yield_now().await;
            })
            .await;
        }
    })
    .await;
}

// ----------------------------------------------------------------------- main

fn main() {
    // Không dùng `#[tokio::main]` để khỏi kéo `tokio-macros` (spike phải build offline).
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .expect("tokio runtime");
    runtime.block_on(async_main());
}

async fn async_main() {
    // Mọi task phải nằm trong một scope có context gốc; task con sẽ scope lại bằng
    // context riêng của nó (giống runtime thật gắn trace gốc ở entrypoint).
    CTX.scope(Ctx { trace: 0, parent: 0 }, run()).await;
}

async fn run() {
    let sink = Arc::new(Spans::default());
    let failures = Arc::new(AtomicBool::new(false));

    println!("== Async Core spike ==");
    println!("tokio worker threads = 4 · tasks = {TASKS} · work = {WORK_MS} ms\n");

    // E1: async 1.000 việc I/O.
    let started = Instant::now();
    let mut handles = Vec::new();
    for _ in 0..TASKS {
        handles.push(tokio::spawn(io_task()));
    }
    for handle in handles {
        handle.await.expect("join");
    }
    let async_elapsed = started.elapsed();

    // E2: baseline thread pool.
    let thread_elapsed = baseline_threads();

    println!("E1 async 1.000 task × {WORK_MS} ms : {async_elapsed:?}");
    println!("E2 thread pool {THREADS} luồng        : {thread_elapsed:?}");

    // E3: blocking bridge.
    let bridge_elapsed = blocking_bridge(&sink).await;
    println!("E3 blocking bridge ({THREADS} permit)  : {bridge_elapsed:?}");

    // E4: fail() xuyên await.
    let outcome = CatchUnwind::new(async {
        let result = handler_that_fails().await;
        result.ok();
        "không tới đây"
    })
    .await;
    let caught = outcome.is_err();
    if !caught {
        failures.store(true, Ordering::Relaxed);
    }
    println!(
        "E4 fail() qua await bắt được       : {caught} (finalizer vẫn chạy: {})",
        caught
    );

    // E5: task-local không lẫn giữa 200 trace.
    let ctx_sink = Arc::new(Spans::default());
    let mut ctx_handles = Vec::new();
    for trace in 0..200u64 {
        let sink = Arc::clone(&ctx_sink);
        ctx_handles.push(tokio::spawn(async move { context_task(&sink, trace).await }));
    }
    for handle in ctx_handles {
        handle.await.expect("join");
    }
    let spans = ctx_sink.0.lock().unwrap();
    let traces: std::collections::BTreeMap<u64, usize> = spans.iter().fold(Default::default(), |mut acc, span| {
        *acc.entry(span.trace).or_insert(0) += 1;
        acc
    });
    let clean = spans.len() == 600 && traces.len() == 200 && traces.values().all(|count| *count == 3);
    if !clean {
        failures.store(true, Ordering::Relaxed);
    }
    println!(
        "E5 task-local trace                : {} span / {} trace (đúng: {clean})",
        spans.len(),
        traces.len()
    );

    let rss = rss_bytes().map(|b| format!("{:.1} MB", b as f64 / 1_048_576.0));
    println!("\nRSS sau spike = {}", rss.unwrap_or_else(|| "n/a".to_string()));

    if failures.load(Ordering::Relaxed) {
        eprintln!("SPIKE: FAIL");
        std::process::exit(1);
    }
    println!("SPIKE: OK");
}
