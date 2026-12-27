//! Process riêng: `begin_trace` đồng thời phải cấp trace id khác nhau.

use std::collections::BTreeSet;
use std::sync::{Arc, Barrier};

#[test]
fn concurrent_begin_trace_ids_are_unique() {
    flow_core::obs::init("obs-trace-race");
    let threads = 64usize;
    let barrier = Arc::new(Barrier::new(threads));
    let mut handles = Vec::new();
    for _ in 0..threads {
        let barrier = Arc::clone(&barrier);
        handles.push(std::thread::spawn(move || {
            barrier.wait();
            assert!(flow_core::obs::begin_trace("request", "race"));
            let id = flow_core::obs::current_ctx().expect("trace ctx").id;
            flow_core::obs::end_trace(&Ok(()));
            id
        }));
    }
    let mut ids = BTreeSet::new();
    for handle in handles {
        let id = handle.join().expect("thread");
        assert!(ids.insert(id), "trace id trùng: {id}");
    }
    assert_eq!(ids.len(), threads);
    flow_core::obs::shutdown(std::time::Instant::now() + std::time::Duration::from_secs(2));
}
