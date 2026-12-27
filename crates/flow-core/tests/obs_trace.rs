//! Trace/span cơ bản trong process riêng (obs là global).

use flow_core::obs;

#[test]
fn trace_root_and_api_span_are_recorded() {
    obs::init("obs-test");
    assert!(obs::begin_trace("run", "script"));
    let value = obs::call_value("os.args", Vec::<String>::new);
    assert!(value.is_empty());
    obs::call_unit("print", || {});
    obs::end_trace(&Ok(()));
    obs::shutdown(std::time::Instant::now() + std::time::Duration::from_secs(2));

    let spans = obs::recent_spans(10);
    let names: Vec<&str> = spans.iter().map(|span| span.name).collect();
    assert!(names.contains(&"os.args"), "spans = {names:?}");
    assert!(names.contains(&"print"), "spans = {names:?}");
    let root = spans
        .iter()
        .find(|span| span.kind == "run")
        .expect("phải có span root của trace");
    assert!(root.parent.is_none());
    assert!(root.status == obs::Status::Ok);

    let snapshot = obs::snapshot().expect("snapshot");
    assert!(snapshot.spans_total >= 3, "{snapshot:?}");
    assert_eq!(snapshot.errors_total, 0);
    assert!(snapshot.apis.contains_key("os.args"));
}
