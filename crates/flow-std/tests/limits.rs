//! Test policy `[limits]` (E3003) lúc chạy. File riêng để `init_limits`
//! (global mỗi tiến trình) không ảnh hưởng test khác.

use flow_std::fs;

#[test]
fn delete_limits_are_e3003() {
    flow_core::grants::init_grants("\"fs.delete\" = [\"**\"]");
    flow_core::limits::init_limits("max_delete_entries = 2\ndry_run_required = true\n");

    // Vượt số mục tối đa → chặn cả khi dry_run = true.
    let paths: Vec<String> = vec!["/a".into(), "/b".into(), "/c".into()];
    let err = fs::delete(&paths, 10, true).unwrap_err();
    assert_eq!(err.code, "E3003");
    assert!(
        err.message.contains("max_delete_entries"),
        "{}",
        err.message
    );

    // dry_run_required = true nhưng gọi dry_run = false.
    let err = fs::delete(&["/a".to_string()], 10, false).unwrap_err();
    assert_eq!(err.code, "E3003");
    assert!(err.message.contains("dry_run_required"), "{}", err.message);

    // Trong giới hạn + dry_run → qua policy; file không tồn tại nên count = 0. Không dùng `/a`: máy GitHub
    // Windows có sẵn `D:\a`.
    let missing = std::env::temp_dir().join(format!("flow-limits-khong-co-{}", std::process::id()));
    assert!(!missing.exists());
    let report = fs::delete(&[missing.display().to_string()], 10, true).unwrap();
    assert_eq!(report.count, 0);
    assert!(report.dry_run);
}
