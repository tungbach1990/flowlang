//! Benchmark collector (P1.7): đo chi phí một span với mutex toàn cục.
//!
//! Chạy: `cargo test -p flow-core --release --test obs_bench -- --nocapture`
//!
//! Đây là **check hồi quy**, không phải benchmark vi mô chuẩn: ngưỡng rộng để bắt
//! thoái hoá bậc lớn (ví dụ ghi stderr trong đường nóng). Số thật in ra để ghi
//! vào `docs/kpi.md`.

use std::time::Instant;

use flow_core::obs;

#[test]
fn span_cost_stays_bounded() {
    obs::init("obs-bench");
    const N: usize = 20_000;

    let started = Instant::now();
    for _ in 0..N {
        obs::call_unit("bench", || {});
    }
    let elapsed = started.elapsed();
    let per_span_us = elapsed.as_micros() as f64 / N as f64;

    // Ring + metrics do observer cập nhật (specs/observability.md §5): chờ nó xử lý
    // hết hàng đợi rồi mới kiểm, thay vì giả định cập nhật đồng bộ như trước.
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    let mut snapshot = obs::snapshot().expect("snapshot");
    while snapshot.spans_total < N as u64 && Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(2));
        snapshot = obs::snapshot().expect("snapshot");
    }
    println!(
        "collector: {N} span trong {elapsed:?} → {per_span_us:.2} µs/span; ring={} exporter_dropped={}",
        snapshot.spans_total, snapshot.exporter.dropped_total
    );

    if cfg!(debug_assertions) {
        // Debug build chậm hơn nhiều; vẫn phải ở mức mili-giây thấp.
        assert!(
            per_span_us < 200.0,
            "quá chậm (debug): {per_span_us:.2} µs/span"
        );
    } else {
        assert!(per_span_us < 10.0, "quá chậm: {per_span_us:.2} µs/span");
    }
    // Ring bounded: không phình theo số span đã ghi.
    assert!(snapshot.spans_total >= N as u64);
    // Burst 20k span phải nằm gọn trong hàng đợi: không rơi span nào.
    assert_eq!(snapshot.exporter.dropped_total, 0, "burst làm rơi span");
}
