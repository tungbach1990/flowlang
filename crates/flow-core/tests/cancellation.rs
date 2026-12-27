//! Cancellation hợp tác: cần runtime toàn cục nên phải chạy trong process riêng
//! (unit test khác không được thấy cờ cancel toàn cục).

use std::time::{Duration, Instant};

use flow_core::runtime;

#[test]
fn cancel_stops_loops_sleep_and_maps_to_clean_exit() {
    runtime::init("cancellation-test");

    // Chưa cancel: checkpoint là no-op và sleep ngủ đủ.
    assert!(!runtime::cancelled());
    runtime::checkpoint();
    let started = Instant::now();
    runtime::sleep_interruptible(Duration::from_millis(40));
    assert!(
        started.elapsed() >= Duration::from_millis(35),
        "sleep phải ngủ đủ khi chưa cancel"
    );

    runtime::request_shutdown("test");
    assert!(runtime::cancelled());

    // checkpoint cắt vòng lặp bằng fatal signal nội bộ.
    let loop_outcome = std::panic::catch_unwind(|| {
        for _ in 0..1_000_000 {
            runtime::checkpoint();
            std::hint::black_box(());
        }
    });
    assert!(loop_outcome.is_err(), "checkpoint phải cắt vòng lặp");

    // sleep dài bị cắt ngay thay vì đợi hết.
    let started = Instant::now();
    let sleep_outcome = std::panic::catch_unwind(|| {
        runtime::sleep_interruptible(Duration::from_secs(30));
    });
    assert!(sleep_outcome.is_err(), "sleep phải bị cắt");
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "cancel phải phản hồi nhanh, thấy {:?}",
        started.elapsed()
    );

    // Fatal signal của cancel không phải business error: `from_panic` trả Ok.
    let payload = loop_outcome.unwrap_err();
    assert!(
        runtime::from_panic(payload).is_ok(),
        "cancel phải kết thúc sạch"
    );
}
