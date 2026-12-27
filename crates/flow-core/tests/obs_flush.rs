//! Flush cuối: shutdown chỉ trả về khi exporter đã ghi hết (không mất dòng cuối),
//! và không treo. Process riêng vì obs là global.

use std::time::{Duration, Instant};

use flow_core::obs;

#[test]
fn shutdown_returns_after_all_spans_are_written() {
    // Test này kiểm **đường ghi**: xuất span là tuỳ chọn (specs/observability.md §1),
    // nên phải bật trước khi init.
    std::env::set_var("FLOW_OBS", "stderr");
    obs::init("flush-test");
    assert!(obs::begin_trace("run", "script"));
    for _ in 0..200 {
        obs::call_unit("print", || {});
    }
    obs::end_trace(&Ok(()));

    // Ring/metrics do observer cập nhật (specs/observability.md §5) nên lúc này span
    // còn nằm trong hàng đợi; shutdown phải ghi hết rồi mới trả về.
    let before = obs::snapshot().expect("snapshot");
    assert!(
        before.exporter.queue_size > 0,
        "span phải đang chờ trong hàng đợi: {before:?}"
    );

    let started = Instant::now();
    obs::shutdown(Instant::now() + Duration::from_secs(10));
    let elapsed = started.elapsed();

    let after = obs::snapshot().expect("snapshot");

    assert!(after.spans_total >= 201, "phải có span: {after:?}");
    assert_eq!(
        after.exporter.queue_size, 0,
        "queue phải rỗng sau shutdown: {after:?}"
    );
    assert_eq!(
        after.exporter.written_total, after.spans_total,
        "mọi span phải được ghi, không mất dòng cuối"
    );
    // Đường thoát bình thường không phụ thuộc nhịp poll cũ (10 ms).
    assert!(
        elapsed < Duration::from_millis(50),
        "shutdown quá chậm: {elapsed:?}"
    );
}
