//! Process riêng: chưa `init_grants` thì `allows` phải từ chối (fail-closed).

#[test]
fn uninitialized_grants_deny_all() {
    assert!(!flow_core::grants::allows("fs.read", "/any/file"));
    assert!(!flow_core::grants::allows("net.listen", "127.0.0.1:8080"));
    assert!(!flow_core::grants::allows("env.read", "HOME"));
}
