//! Test cho nền tảng async (M1): block_on, sleep async, bắt panic xuyên await.
//!
//! Chỉ biên dịch khi bật feature `async` (compiler bật khi chương trình dùng API async).
#![cfg(feature = "async")]

use std::time::{Duration, Instant};

use flow_core::runtime;

#[test]
fn block_on_traps_value() {
    let value = runtime::block_on(async { 40 + 2 });
    assert_eq!(value, 42);
}

#[test]
fn async_sleep_does_not_serialize_tasks() {
    // Hai giấc 100 ms chạy song song phải xong trong ~100 ms, không phải 200 ms.
    let started = Instant::now();
    runtime::block_on(async {
        let a = tokio::spawn(runtime::sleep_interruptible_async(Duration::from_millis(
            100,
        )));
        let b = tokio::spawn(runtime::sleep_interruptible_async(Duration::from_millis(
            100,
        )));
        a.await.expect("a");
        b.await.expect("b");
    });
    let elapsed = started.elapsed();
    assert!(
        elapsed >= Duration::from_millis(90) && elapsed < Duration::from_millis(180),
        "phải chạy song song, đo được {elapsed:?}"
    );
}

#[test]
fn async_catch_unwind_catches_panic_after_await() {
    let outcome = runtime::block_on(runtime::catch_unwind_async(async {
        runtime::sleep_interruptible_async(Duration::from_millis(10)).await;
        panic!("boom sau await");
    }));
    assert!(outcome.is_err(), "panic sau .await phải bắt được");
}

#[test]
fn cancellable_passes_through_completion() {
    let value = runtime::block_on(runtime::cancellable(async {
        runtime::sleep_interruptible_async(Duration::from_millis(10)).await;
        7
    }));
    assert_eq!(value, 7);
}
