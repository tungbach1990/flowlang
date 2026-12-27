//! Process riêng: `init_grants_literal` nhận capability/scope đã parse từ codegen.

use flow_core::grants::{allows, init_grants_literal};

#[test]
fn literal_grants_match_scope_and_boolean() {
    init_grants_literal(&[
        ("fs.read", &["/data/**", "examples/*.flow"]),
        ("fs.delete", &[]),
        ("process.spawn", &[]),
    ]);
    assert!(allows("fs.read", "/data/a/b.txt"));
    assert!(allows("fs.read", "examples/hello.flow"));
    assert!(!allows("fs.read", "examples/sub/hello.flow"));
    assert!(allows("fs.delete", "/tmp/x"));
    assert!(allows("process.spawn", "anything"));
    assert!(!allows("env.read", "HOME"));
}
