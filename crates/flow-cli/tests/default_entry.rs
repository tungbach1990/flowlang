//! Test các lệnh CLI không cần tên file (việc T1, `docs/learngo.md`).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn manifest_dir() -> PathBuf {
    std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")))
}

fn find_flowc() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "flowc3.exe"
    } else {
        "flowc3"
    };
    let flowc = manifest_dir().join("../../target/selfhost-cli").join(name);
    if !flowc.is_file() {
        eprintln!("bỏ qua: chưa có target/selfhost-cli/flowc3");
        return None;
    }
    Some(flowc.canonicalize().expect("đường dẫn flowc"))
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("flow-default-entry-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("tạo thư mục tạm");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run_flowc(flowc: &Path, dir: &Path, args: &[&str]) -> Output {
    Command::new(flowc)
        .args(args)
        .current_dir(dir)
        .env(
            "FLOW_TARGET_DIR",
            PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("flow-shared"),
        )
        .output()
        .expect("chạy được flowc")
}

fn write_project(dir: &Path, main_source: &str) {
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"demo\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(dir.join("src/main.flow"), main_source).expect("ghi src/main.flow");
}

#[test]
fn check_without_file_uses_project_manifest_from_root_and_subdir() {
    let Some(flowc) = find_flowc() else {
        return;
    };
    let dir = TempDir::new("check-project");
    write_project(dir.path(), "print(\"x\")\n");

    let from_root = run_flowc(&flowc, dir.path(), &["check"]);
    assert!(
        from_root.status.success(),
        "check từ gốc: stderr={}",
        String::from_utf8_lossy(&from_root.stderr)
    );
    let stdout = String::from_utf8_lossy(&from_root.stdout);
    assert!(stdout.contains("src/main.flow: ok"), "stdout={stdout}");

    let from_src = run_flowc(&flowc, &dir.path().join("src"), &["check"]);
    assert!(
        from_src.status.success(),
        "check từ src/: stderr={}",
        String::from_utf8_lossy(&from_src.stderr)
    );
}

#[test]
fn run_without_file_passes_args_after_double_dash() {
    let Some(flowc) = find_flowc() else {
        return;
    };
    let dir = TempDir::new("run-args");
    write_project(dir.path(), "use os\nprint(str(len(os.args())))\n");

    let out = run_flowc(&flowc, dir.path(), &["run", "--", "a", "b"]);
    assert!(
        out.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.trim(), "2", "stdout={stdout:?}");
}

#[test]
fn check_without_file_falls_back_to_main_flow() {
    let Some(flowc) = find_flowc() else {
        return;
    };
    let dir = TempDir::new("check-main");
    std::fs::write(dir.path().join("main.flow"), "print(\"x\")\n").expect("ghi main.flow");

    let out = run_flowc(&flowc, dir.path(), &["check"]);
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("main.flow: ok"), "stdout={stdout}");
}

#[test]
fn check_without_file_in_empty_dir_is_e4001() {
    let Some(flowc) = find_flowc() else {
        return;
    };
    let dir = TempDir::new("check-empty");

    let out = run_flowc(&flowc, dir.path(), &["check"]);
    assert!(!out.status.success(), "thư mục trống phải thất bại");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E4001"), "stderr={stderr}");
    assert!(stderr.contains("flow init"), "stderr={stderr}");
}

#[test]
fn fmt_without_file_checks_and_formats_project() {
    let Some(flowc) = find_flowc() else {
        return;
    };
    let dir = TempDir::new("fmt-all");
    write_project(dir.path(), "print(\"x\")\n");
    std::fs::create_dir_all(dir.path().join("tests")).expect("tạo tests");
    let messy = dir.path().join("tests/messy.flow");
    std::fs::write(&messy, "fn f() {\n  print(\"x\")\n}\n").expect("ghi messy.flow");

    let before = run_flowc(&flowc, dir.path(), &["fmt", "--check"]);
    assert!(
        !before.status.success(),
        "fmt --check phải thất bại khi có file lệch thụt lề"
    );

    let formatted = run_flowc(&flowc, dir.path(), &["fmt"]);
    assert!(
        formatted.status.success(),
        "fmt: stderr={}",
        String::from_utf8_lossy(&formatted.stderr)
    );
    let content = std::fs::read_to_string(&messy).expect("đọc messy.flow");
    assert!(content.contains("    print(\"x\")"), "content={content}");

    let after = run_flowc(&flowc, dir.path(), &["fmt", "--check"]);
    assert!(
        after.status.success(),
        "fmt --check sau khi format phải sạch: stderr={}",
        String::from_utf8_lossy(&after.stderr)
    );
}
