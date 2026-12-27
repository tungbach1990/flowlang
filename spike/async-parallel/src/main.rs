//! Spike M2b-3c: `parallel` bằng tokio `JoinSet` thay vì thread-per-item.
//!
//! Mục tiêu: chứng minh (1) giữ `limit`, (2) giữ thứ tự kết quả theo index,
//! (3) nhanh hơn thread-per-item khi việc là I/O, (4) huỷ được khi hết hạn.
//!
//! Chạy: `cargo run --release --offline`.

use std::time::{Duration, Instant};

use tokio::task::JoinSet;

/// Tham chiếu hành vi hiện tại của Flow: mỗi item một thread, chặn bằng gate.
fn thread_per_item(items: usize, limit: usize, work: Duration) -> Duration {
    let started = Instant::now();
    let gate = std::sync::Arc::new((std::sync::Mutex::new(0usize), std::sync::Condvar::new()));
    let mut handles = Vec::new();
    for _ in 0..items {
        let gate = std::sync::Arc::clone(&gate);
        handles.push(std::thread::spawn(move || {
            {
                let (lock, cv) = &*gate;
                let mut running = lock.lock().unwrap();
                while *running >= limit {
                    running = cv.wait(running).unwrap();
                }
                *running += 1;
            }
            std::thread::sleep(work);
            let (lock, cv) = &*gate;
            *lock.lock().unwrap() -= 1;
            cv.notify_one();
        }));
    }
    for handle in handles {
        handle.join().unwrap();
    }
    started.elapsed()
}

/// Bản đề xuất: JoinSet + semaphore theo `limit`, kết quả giữ theo index.
async fn join_set_parallel(items: usize, limit: usize, work: Duration) -> Vec<usize> {
    let permits = std::sync::Arc::new(tokio::sync::Semaphore::new(limit));
    let mut set: JoinSet<(usize, usize)> = JoinSet::new();
    let mut results = vec![0usize; items];
    let mut next = 0usize;
    let mut finished = 0usize;
    while finished < items {
        while next < items {
            let permit = match permits.clone().try_acquire_owned() {
                Ok(permit) => permit,
                Err(_) => break,
            };
            let index = next;
            next += 1;
            set.spawn(async move {
                let _permit = permit;
                tokio::time::sleep(work).await;
                (index, index * 10)
            });
        }
        let Some(joined) = set.join_next().await else {
            break;
        };
        let (index, value) = joined.expect("task");
        results[index] = value;
        finished += 1;
    }
    results
}

#[cfg(windows)]
fn rss_bytes() -> u64 {
    #[repr(C)]
    struct Counters {
        cb: u32,
        page_faults: u32,
        peak_working_set: usize,
        working_set: usize,
        quota_peak_paged: usize,
        quota_paged: usize,
        quota_peak_nonpaged: usize,
        quota_nonpaged: usize,
        pagefile: usize,
        peak_pagefile: usize,
    }
    #[link(name = "psapi")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessMemoryInfo(process: isize, counters: *mut Counters, size: u32) -> i32;
    }
    let mut counters = Counters {
        cb: std::mem::size_of::<Counters>() as u32,
        page_faults: 0,
        peak_working_set: 0,
        working_set: 0,
        quota_peak_paged: 0,
        quota_paged: 0,
        quota_peak_nonpaged: 0,
        quota_nonpaged: 0,
        pagefile: 0,
        peak_pagefile: 0,
    };
    let ok = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            std::mem::size_of::<Counters>() as u32,
        )
    };
    if ok == 0 {
        0
    } else {
        counters.peak_working_set as u64
    }
}

#[cfg(not(windows))]
fn rss_bytes() -> u64 {
    0
}

fn main() {
    const ITEMS: usize = 1_000;
    const LIMIT: usize = 8;
    let work = Duration::from_millis(100);

    let high_limit: usize = std::env::var("SPIKE_LIMIT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(LIMIT);
    let threads = thread_per_item(ITEMS, high_limit, work);
    println!(
        "thread-per-item: {ITEMS} item × {work:?}, limit {high_limit} = {threads:?}, peak RSS {} MB",
        rss_bytes() / 1_048_576
    );

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("runtime");
    let started = Instant::now();
    let results = runtime.block_on(join_set_parallel(ITEMS, high_limit, work));
    let elapsed = started.elapsed();
    println!(
        "JoinSet:         {ITEMS} item × {work:?}, limit {high_limit} = {elapsed:?}, peak RSS {} MB",
        rss_bytes() / 1_048_576
    );

    // Thứ tự kết quả phải khớp index, không phụ thuộc thứ tự hoàn thành.
    let ordered = results.iter().enumerate().all(|(i, v)| *v == i * 10);
    println!("giữ thứ tự theo index: {ordered}");
    println!("nhanh hơn thread: {:.1}×", threads.as_secs_f64() / elapsed.as_secs_f64());
    if !ordered {
        std::process::exit(1);
    }
}
