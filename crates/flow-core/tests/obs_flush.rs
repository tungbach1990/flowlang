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

    // Giữ exporter lại một cách tất định: nó ghi qua `stderr().lock()`, nên cầm khoá đó
    // thì sau khi lấy lô đầu nó phải chờ ở bước ghi, không quay lại lấy hàng đợi được.
    let hold = std::io::stderr().lock();
    obs::call_unit("print", || {});
    let taken = Instant::now() + Duration::from_secs(10);
    while obs::snapshot().expect("snapshot").exporter.queue_size > 0 {
        assert!(Instant::now() < taken, "exporter không lấy lô đầu");
        std::thread::yield_now();
    }

    for _ in 0..200 {
        obs::call_unit("print", || {});
    }
    obs::end_trace(&Ok(()));

    // Ring/metrics do observer cập nhật (specs/observability.md §5) nên lúc này span
    // còn nằm trong hàng đợi; shutdown phải ghi hết rồi mới trả về.
    let before = obs::snapshot().expect("snapshot");
    assert!(
        before.exporter.queue_size >= 200,
        "span phải đang chờ trong hàng đợi: {before:?}"
    );
    assert_eq!(
        before.exporter.written_total, 0,
        "exporter đang bị giữ, chưa được ghi: {before:?}"
    );
    drop(hold);

    let started = Instant::now();
    obs::shutdown(Instant::now() + Duration::from_secs(10));
    let elapsed = started.elapsed();

    let after = obs::snapshot().expect("snapshot");

    assert!(after.spans_total >= 202, "phải có span: {after:?}");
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
