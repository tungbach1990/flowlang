//! Test hành vi tối thiểu của `fs` trên thư mục tạm.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use flow_std::fs as flow_fs;

fn temp_dir(name: &str) -> PathBuf {
    flow_core::grants::init_grants(
        "\"fs.read\" = [\"**\"]\n\"fs.write\" = [\"**\"]\n\"fs.delete\" = [\"**\"]",
    );
    let dir = std::env::temp_dir().join(format!("flow-std-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("tạo thư mục tạm");
    dir
}

#[test]
fn write_read_find_delete_roundtrip() {
    let dir = temp_dir("roundtrip");
    let file = dir.join("a.txt");
    let path = file.to_string_lossy().to_string();

    assert!(!flow_fs::exists(&path).unwrap());
    flow_fs::write_text(&path, "hello", false).unwrap();
    assert!(flow_fs::exists(&path).unwrap());
    assert_eq!(flow_fs::read_text(&path).unwrap(), "hello");

    // Không overwrite thì phải lỗi.
    assert!(flow_fs::write_text(&path, "khác", false).is_err());
    flow_fs::write_text(&path, "khác", true).unwrap();
    assert_eq!(flow_fs::read_text(&path).unwrap(), "khác");

    let found = flow_fs::find(&dir.to_string_lossy(), "*.txt", Duration::ZERO, 100).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");

    let dry = flow_fs::delete(std::slice::from_ref(&path), 1000, true).unwrap();
    assert_eq!(dry.count, 1);
    assert!(dry.dry_run);
    assert!(flow_fs::exists(&path).unwrap(), "dry_run không được xóa");

    let real = flow_fs::delete(std::slice::from_ref(&path), 1000, false).unwrap();
    assert_eq!(real.count, 1);
    assert!(!flow_fs::exists(&path).unwrap());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn find_respects_glob_and_limit() {
    let dir = temp_dir("glob");
    for name in ["a.log", "b.log", "c.txt"] {
        flow_fs::write_text(&dir.join(name).to_string_lossy(), "x", true).unwrap();
    }

    let logs = flow_fs::find(&dir.to_string_lossy(), "*.log", Duration::ZERO, 100).unwrap();
    assert_eq!(logs.len(), 2, "{logs:?}");

    let limited = flow_fs::find(&dir.to_string_lossy(), "*.log", Duration::ZERO, 1).unwrap();
    assert_eq!(limited.len(), 1, "{limited:?}");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn delete_over_limit_is_e3003() {
    let dir = temp_dir("limit");
    let a = dir.join("a.txt");
    let b = dir.join("b.txt");
    flow_fs::write_text(&a.to_string_lossy(), "x", true).unwrap();
    flow_fs::write_text(&b.to_string_lossy(), "x", true).unwrap();

    let err = flow_fs::delete(
        &[
            a.to_string_lossy().to_string(),
            b.to_string_lossy().to_string(),
        ],
        1,
        true,
    )
    .unwrap_err();
    assert_eq!(err.code, "E3003");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bytes_round_trip_without_utf8() {
    let dir = temp_dir("bytes");
    let path = dir.join("anh.bin");
    let path = path.to_str().expect("path");
    let data = [0u8, 0xFF, 0x89, 10, 13];
    flow_std::fs::write_bytes(path, &data, false).expect("ghi mới");
    assert_eq!(flow_std::fs::read_bytes(path).expect("đọc"), data);
    let refused = flow_std::fs::write_bytes(path, b"x", false).unwrap_err();
    assert_eq!(refused.code, "E4001");
    flow_std::fs::write_bytes(path, b"x", true).expect("ghi đè");
    assert_eq!(flow_std::fs::read_bytes(path).expect("đọc lại"), b"x");
    assert!(flow_std::fs::read_text(&format!("{path}.none")).is_err());
    assert_eq!(
        flow_std::fs::read_bytes(&format!("{path}.none"))
            .unwrap_err()
            .code,
        "E4007"
    );
}
