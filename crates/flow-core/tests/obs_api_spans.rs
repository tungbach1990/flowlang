//! `[observability] api_spans = false` (specs/observability.md §1.1), process riêng vì obs là global.

use flow_core::obs;
use flow_core::{FlowError, FlowResult};

#[test]
fn turning_api_spans_off_keeps_traces_logs_and_errors() {
    obs::api_spans(false);
    obs::init("obs-test");
    assert!(obs::begin_trace("job", "dem"));
    obs::note_current("events", "3");
    assert_eq!(obs::call_value("os.args", || 7), 7);
    let kept: FlowResult<()> = obs::call_result("fs.read_text", || {
        // Field của API không được rơi vào span cha.
        obs::note_api("rows", "1");
        Err(FlowError::new("E4001", "hỏng"))
    });
    assert_eq!(kept.as_ref().unwrap_err().code, "E4001");
    drop(obs::span("print"));
    obs::end_trace(&kept);
    obs::shutdown(std::time::Instant::now() + std::time::Duration::from_secs(2));

    let spans = obs::recent_spans(10);
    assert_eq!(spans.len(), 1, "chỉ còn span gốc");
    assert_eq!(spans[0].kind, "job");
    assert!(spans[0].status == obs::Status::Error);
    assert_eq!(spans[0].fields, [("events".to_string(), "3".to_string())]);
    let snapshot = obs::snapshot().expect("snapshot");
    assert!(snapshot.apis.is_empty());
    assert_eq!(snapshot.errors_total, 1);
}
