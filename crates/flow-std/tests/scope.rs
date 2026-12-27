//! Test E3002 (scope lúc chạy). File test riêng để `init_grants` (global mỗi
//! tiến trình) không ảnh hưởng test khác.

use flow_std::fs as flow_fs;

#[test]
fn out_of_scope_path_is_e3002() {
    flow_core::grants::init_grants(
        "\"fs.read\" = [\"/data/**\"]\n\"fs.delete\" = []\n\"process.spawn\" = true\n",
    );

    // Ngoài scope → chặn trước khi chạm file.
    let err = flow_fs::read_text("/etc/passwd").unwrap_err();
    assert_eq!(err.code, "E3002");

    // Trong scope → qua được policy, lỗi (nếu có) là lỗi I/O chứ không phải E3002.
    let in_scope = flow_fs::read_text("/data/khong-ton-tai.txt").unwrap_err();
    assert_ne!(in_scope.code, "E3002");

    // Scoped list rỗng = không cấp gì.
    let denied =
        flow_fs::delete(std::slice::from_ref(&"/tmp/x".to_string()), 10, true).unwrap_err();
    assert_eq!(denied.code, "E3002");

    // Boolean capability không phụ thuộc path.
    assert!(flow_core::grants::allows("process.spawn", "whatever"));
}
