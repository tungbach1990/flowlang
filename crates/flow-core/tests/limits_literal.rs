//! Process riêng: `init_limits_literal` nhận key/value đã parse từ codegen.

use flow_core::limits::{dry_run_required, init_limits_literal, max_delete_entries};

#[test]
fn literal_limits_match_parsed_values() {
    init_limits_literal(&[
        ("max_delete_entries", "2"),
        ("dry_run_required", "true"),
        ("shutdown_timeout", "\"5s\""),
        ("max_concurrency", "8"),
    ]);
    assert_eq!(max_delete_entries(), Some(2));
    assert!(dry_run_required());
}
