//! Test CLI end-to-end bằng binary thật (`CARGO_BIN_EXE_flow`).

use std::path::{Path, PathBuf};
use std::process::Command;

/// `--version` phải nói rõ **bản nào**: người nhận một `flow.exe` rời (gói toolchain, zip)
/// không có cách nào khác để biết bản đó cũ hay mới — đã từng gặp gói cũ phát `unknown lint`.
#[test]
fn version_shows_commit_and_author() {
    let out = Command::new(flow())
        .arg("--version")
        .output()
        .expect("chạy được flow");
    assert!(out.status.success(), "exit {}", out.status);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains(env!("CARGO_PKG_VERSION")), "{text}");
    // Dạng: "flow 0.1.0 (12bb45a · Tên · 2026-12-06)"; commit có thể là `unknown` khi
    // build ngoài repo, nhưng ba trường và hai dấu ngăn cách thì luôn có.
    assert_eq!(text.matches('·').count(), 2, "{text}");
    assert!(text.contains('(') && text.contains(')'), "{text}");
}
fn flow() -> &'static str {
    env!("CARGO_BIN_EXE_flow")
}

/// Gốc repo lúc chạy (`cargo test` đặt `CARGO_MANIFEST_DIR`); `env!` chỉ là dự phòng vì target-dir
/// dùng chung giữa worktree làm giá trị lúc build trỏ nhầm worktree.
fn manifest_dir() -> PathBuf {
    std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")))
}

fn repo_root() -> PathBuf {
    manifest_dir().join("../..")
}

/// Dọn thư mục `flow-cli-*` cũ (>10 phút) trong %TEMP%.
///
/// Mỗi test build một project (~hàng trăm MB); không dọn thì đĩa đầy sau vài lần chạy
/// (đã gặp 2 lần: 175–621 thư mục, 0 GB free). Chỉ xoá thư mục cũ để không đụng test
/// đang chạy song song ở process khác.
fn cleanup_stale_temp() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with("flow-cli-") {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let Ok(modified) = metadata.modified() else {
            continue;
        };
        let Ok(age) = std::time::SystemTime::now().duration_since(modified) else {
            continue;
        };
        if age > std::time::Duration::from_secs(600) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn temp_file(name: &str, content: &str) -> PathBuf {
    cleanup_stale_temp();
    let dir = std::env::temp_dir().join(format!("flow-cli-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tạo thư mục tạm");
    let path = dir.join("main.flow");
    std::fs::write(&path, content).expect("ghi file");
    path
}

/// `flow` với `FLOW_TARGET_DIR` dùng chung cho mọi test: nếu mỗi thư mục tạm có
/// `target/` riêng thì mỗi test biên dịch lại `flow-core`/`flow-std`/tokio (~500 MB).
fn flow_command() -> Command {
    let mut command = Command::new(flow());
    command.env(
        "FLOW_TARGET_DIR",
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("flow-shared"),
    );
    command
}

fn run(args: &[&str]) -> std::process::Output {
    flow_command().args(args).output().expect("chạy được flow")
}

fn run_in(dir: &Path, args: &[&str]) -> std::process::Output {
    flow_command()
        .current_dir(dir)
        .args(args)
        .output()
        .expect("chạy được flow")
}

fn temp_dir(name: &str) -> PathBuf {
    cleanup_stale_temp();
    let dir = std::env::temp_dir().join(format!("flow-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tạo thư mục tạm");
    // `TEMP` của máy CI Windows là tên ngắn 8.3 (`RUNNER~1`); Flow coi `~` là đường dẫn bộ công cụ C không
    // đọc được nên dời cache. Test cần đường dẫn thật, bỏ tiền tố `\\?\` mà `canonicalize` thêm vào.
    let real = dir.canonicalize().expect("đường dẫn thật");
    match real.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(plain) => PathBuf::from(plain),
        None => real,
    }
}

fn path_str(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

#[test]
fn check_example_exits_zero() {
    let hello = repo_root().join("examples/hello.flow");
    let out = run(&["check", &path_str(&hello)]);
    assert!(out.status.success(), "{:?}", out);
}

#[test]
fn check_without_permission_is_e3001() {
    // Không có Flow.toml phía trên thư mục tạm ⇒ không cấp capability nào.
    let file = temp_file("noperm", "use fs\nlet t = fs.read_text(\"a\")?\nprint(t)\n");
    let out = run(&["check", &path_str(&file)]);
    assert!(!out.status.success(), "phải fail vì thiếu quyền");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E3001"), "stderr = {stderr}");
    assert!(stderr.contains("fs.read"), "stderr = {stderr}");
}

#[test]
fn deep_nesting_is_e1001_not_stack_overflow() {
    let file = temp_file(
        "deepnest",
        &format!(
            "let x = {}1{}\nprint(str(x))\n",
            "(".repeat(100_000),
            ")".repeat(100_000)
        ),
    );
    let out = run(&["check", &path_str(&file)]);
    assert!(!out.status.success(), "phải fail vì lồng quá sâu");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E1001"), "stderr = {stderr}");
}

#[test]
fn inspect_json_mentions_capabilities() {
    let files = repo_root().join("examples/files.flow");
    let out = run(&["inspect", "--json", &path_str(&files)]);
    assert!(out.status.success(), "{:?}", out);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("\"fs.delete\""), "stdout = {stdout}");
    assert!(stdout.contains("\"destructive\":true"), "stdout = {stdout}");
    // Schema PLAN §9: có file, args đã resolve, limits.
    assert!(stdout.contains("\"file\":"), "stdout = {stdout}");
    assert!(stdout.contains("\"args\":{"), "stdout = {stdout}");
    assert!(stdout.contains("\"limits\":{"), "stdout = {stdout}");
    assert!(
        stdout.contains("\"max_delete_entries\":\"1000\""),
        "stdout = {stdout}"
    );
}

#[test]
fn check_json_reports_errors() {
    let file = temp_file("badtype", "let n: int = \"x\"\n");
    let out = run(&["check", "--json", &path_str(&file)]);
    assert!(!out.status.success(), "phải fail vì sai kiểu");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("\"valid\":false"), "stdout = {stdout}");
    assert!(stdout.contains("E2003"), "stdout = {stdout}");
}

#[test]
fn check_skipped_let_does_not_cascade_e2001() {
    let file = temp_file("skip-let", "let x: int = \"bad\"\nprint(str(x + 1))\n");
    let out = run(&["check", "--json", &path_str(&file)]);
    assert!(!out.status.success(), "phải fail vì sai kiểu");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("E2003"), "stdout = {stdout}");
    assert!(
        !stdout.contains("E2001"),
        "không được báo thêm tên chưa khai báo giả: stdout = {stdout}"
    );
}

#[test]
fn check_rejects_duplicate_type_across_files() {
    let dir = temp_dir("dup-type-files");
    std::fs::create_dir_all(dir.join("src/a")).expect("tạo src/a");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"dup\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(
        dir.join("src/a/b.flow"),
        "record X {\n    v: int,\n}\n\nfn make() -> X {\n    return X { v: 1 }\n}\n",
    )
    .expect("ghi module");
    std::fs::write(
        dir.join("src/main.flow"),
        "use a.b\n\nrecord X {\n    v: int,\n}\n\nprint(\"ok\")\n",
    )
    .expect("ghi main.flow");

    let out = run_in(&dir, &["check", "src/main.flow"]);
    assert_eq!(out.status.code(), Some(1), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E2006"), "stderr={stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_rejects_module_top_level_statement() {
    let dir = temp_dir("module-stmt");
    std::fs::create_dir_all(dir.join("src/a")).expect("tạo src/a");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"modstmt\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(
        dir.join("src/a/b.flow"),
        "fn hello() -> int {\n    return 1\n}\n\nprint(\"module\")\n",
    )
    .expect("ghi module");
    std::fs::write(
        dir.join("src/main.flow"),
        "use a.b\n\nprint(str(b.hello()))\n",
    )
    .expect("ghi main.flow");

    let out = run_in(&dir, &["check", "src/main.flow"]);
    assert_eq!(out.status.code(), Some(1), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E2015"), "stderr={stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_rejects_mangled_function_collision() {
    let dir = temp_dir("fn-mangle-clash");
    std::fs::create_dir_all(dir.join("src/a")).expect("tạo src/a");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"fnclash\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(
        dir.join("src/a/b.flow"),
        "fn f() -> int {\n    return 1\n}\n",
    )
    .expect("ghi module");
    std::fs::write(
        dir.join("src/main.flow"),
        "use a.b\n\nfn b__f() -> int {\n    return 2\n}\n\nprint(str(b__f()))\n",
    )
    .expect("ghi main.flow");

    let out = run_in(&dir, &["check", "src/main.flow"]);
    assert_eq!(out.status.code(), Some(1), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E2006"), "stderr={stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_rejects_type_cycle_across_files() {
    let dir = temp_dir("type-cycle-files");
    std::fs::create_dir_all(dir.join("src/a")).expect("tạo src/a");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"cyc\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(dir.join("src/a/b.flow"), "record B {\n    a: A,\n}\n").expect("ghi module");
    std::fs::write(
        dir.join("src/main.flow"),
        "use a.b\n\nrecord A {\n    b: B,\n}\n\nprint(\"ok\")\n",
    )
    .expect("ghi main.flow");

    let out = run_in(&dir, &["check", "src/main.flow"]);
    assert_eq!(out.status.code(), Some(1), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E2015"), "stderr={stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn build_dirs_are_distinct_for_same_stem() {
    let dir = temp_dir("same-stem-build");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"samestem\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n",
    )
    .expect("ghi Flow.toml");
    for (sub, marker) in [("a", "AAA"), ("b", "BBB")] {
        std::fs::create_dir_all(dir.join("src").join(sub)).expect("tạo thư mục con");
        std::fs::write(
            dir.join("src").join(sub).join("main.flow"),
            format!("print(\"{marker}\")\n"),
        )
        .expect("ghi main.flow");
    }
    for (sub, out) in [("a", "a.exe"), ("b", "b.exe")] {
        let src = format!("src/{sub}/main.flow");
        let built = run_in(&dir, &["build", &src, "--out", out]);
        assert!(
            built.status.success(),
            "build {sub} fail: {}",
            String::from_utf8_lossy(&built.stderr)
        );
    }
    let mut saw_a = false;
    let mut saw_b = false;
    if let Ok(entries) = std::fs::read_dir(dir.join("target").join("flow-build")) {
        for entry in entries.flatten() {
            if let Ok(text) = std::fs::read_to_string(entry.path().join("src/main.rs")) {
                if text.contains("AAA") {
                    saw_a = true;
                }
                if text.contains("BBB") {
                    saw_b = true;
                }
            }
        }
    }
    assert!(
        saw_a && saw_b,
        "hai entry cùng stem main phải có thư mục build riêng"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn inspect_fail_on_destructive_gates_ci() {
    let files = repo_root().join("examples/files.flow");
    let out = run(&["inspect", "--fail-on-destructive", &path_str(&files)]);
    assert_eq!(out.status.code(), Some(1), "{:?}", out);

    let hello = repo_root().join("examples/hello.flow");
    let ok = run(&["inspect", "--fail-on-destructive", &path_str(&hello)]);
    assert!(ok.status.success(), "{:?}", ok);
}

#[test]
fn generated_project_copies_runtime_lock() {
    let dir = temp_dir("runtime-lock");
    std::fs::write(dir.join("main.flow"), "print(\"x\")\n").expect("ghi nguồn");
    let out = run_in(&dir, &["build", "main.flow", "--out", "app.exe"]);
    assert!(
        out.status.success(),
        "build fail: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let builds = dir.join("target").join("flow-build");
    let mut lock = None;
    if let Ok(entries) = std::fs::read_dir(&builds) {
        for entry in entries.flatten() {
            let path = entry.path().join("Cargo.lock");
            if path.is_file() {
                lock = std::fs::read_to_string(path).ok();
                if lock.is_some() {
                    break;
                }
            }
        }
    }
    let lock = lock.expect("project sinh ra phải có Cargo.lock (chép từ crates/runtime.lock)");
    assert!(
        lock.contains("name = \"flow-core\"") && lock.contains("name = \"flow-std\""),
        "Cargo.lock thiếu runtime crate: {lock}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn runtime_lock_refreshes_on_manifest_or_lock_change_and_keeps_mtime() {
    let dir = temp_dir("runtime-lock-refresh");
    std::fs::write(dir.join("main.flow"), "print(\"a\")\n").expect("ghi nguồn");
    let first = run_in(&dir, &["build", "main.flow", "--out", "app.exe"]);
    assert!(
        first.status.success(),
        "build lần 1 fail: {}",
        String::from_utf8_lossy(&first.stderr)
    );

    let builds = dir.join("target").join("flow-build");
    let project_dir = std::fs::read_dir(&builds)
        .expect("đọc target/flow-build")
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.join("Cargo.lock").is_file())
        .expect("phải có thư mục project chứa Cargo.lock");
    let lock_path = project_dir.join("Cargo.lock");
    let stamp_path = project_dir.join(".runtime.lock");
    assert!(stamp_path.is_file(), "phải ghi dấu .runtime.lock");

    // 1. Rebuild không đổi Cargo.toml / runtime.lock: giữ nguyên mtime của Cargo.lock.
    let mtime_before = std::fs::metadata(&lock_path)
        .expect("metadata Cargo.lock")
        .modified()
        .expect("mtime Cargo.lock");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let same = run_in(
        &dir,
        &["build", "main.flow", "--offline", "--out", "app.exe"],
    );
    assert!(
        same.status.success(),
        "rebuild không đổi fail: {}",
        String::from_utf8_lossy(&same.stderr)
    );
    let mtime_same = std::fs::metadata(&lock_path)
        .expect("metadata Cargo.lock")
        .modified()
        .expect("mtime Cargo.lock");
    assert_eq!(
        mtime_before, mtime_same,
        "không đổi Cargo.toml hay runtime.lock thì không được ghi lại Cargo.lock"
    );

    // 2. Thêm `sleep(1ms)` làm Cargo.toml đổi (bật feature `async`): phải làm mới Cargo.lock
    // từ runtime.lock để build `--offline` thành công với cache đã ấm.
    std::fs::write(dir.join("main.flow"), "sleep(1ms)\nprint(\"b\")\n").expect("sửa nguồn");
    let with_async = run_in(
        &dir,
        &["build", "main.flow", "--offline", "--out", "app.exe"],
    );
    assert!(
        with_async.status.success(),
        "build --offline sau khi thêm async phải làm mới Cargo.lock: {}",
        String::from_utf8_lossy(&with_async.stderr)
    );
    let lock_with_async = std::fs::read_to_string(&lock_path).expect("đọc Cargo.lock");
    assert!(
        lock_with_async.contains("name = \"tokio\""),
        "Cargo.lock sau khi thêm async phải có tokio"
    );

    // 3. Đổi dấu `.runtime.lock` (giả lập runtime.lock mới hơn): phải làm mới Cargo.lock dù Cargo.toml không đổi.
    let mtime_before_stamp = std::fs::metadata(&lock_path)
        .expect("metadata Cargo.lock")
        .modified()
        .expect("mtime Cargo.lock");
    std::fs::write(&stamp_path, "# stale runtime.lock\n").expect("ghi dấu cũ");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let refreshed = run_in(
        &dir,
        &["build", "main.flow", "--offline", "--out", "app.exe"],
    );
    assert!(
        refreshed.status.success(),
        "rebuild sau khi đổi runtime.lock fail: {}",
        String::from_utf8_lossy(&refreshed.stderr)
    );
    let mtime_after_stamp = std::fs::metadata(&lock_path)
        .expect("metadata Cargo.lock")
        .modified()
        .expect("mtime Cargo.lock");
    assert_ne!(
        mtime_before_stamp, mtime_after_stamp,
        "khi runtime.lock đổi thì Cargo.lock phải được ghi lại"
    );
    let runtime_lock =
        std::fs::read_to_string(repo_root().join("crates/runtime.lock")).expect("đọc runtime.lock");
    let updated_stamp = std::fs::read_to_string(&stamp_path).expect("đọc .runtime.lock");
    assert_eq!(
        updated_stamp, runtime_lock,
        ".runtime.lock phải được cập nhật khớp crates/runtime.lock"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// Khoá toàn bộ đường ống: check -> codegen -> cargo -> binary chạy đúng.
/// Test này chậm (gọi cargo thật), nên chỉ build một ví dụ nhỏ nhất.
#[test]
fn build_and_run_hello_end_to_end() {
    let hello = repo_root().join("examples/hello.flow");
    let out_dir = std::env::temp_dir().join(format!("flow-cli-build-{}", std::process::id()));
    std::fs::create_dir_all(&out_dir).expect("tạo thư mục");
    let binary = out_dir.join(if cfg!(windows) { "hello.exe" } else { "hello" });

    let out = run(&["build", &path_str(&hello), "--out", &path_str(&binary)]);
    assert!(
        out.status.success(),
        "build fail: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(binary.is_file(), "không thấy binary {}", binary.display());

    let ran = Command::new(&binary).output().expect("chạy binary");
    assert!(ran.status.success(), "{:?}", ran);
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), "Hello, Flow");
}

#[test]
fn emit_ir_is_deterministic() {
    let hello = repo_root().join("examples/hello.flow");
    let first = run(&["emit", "--ir", &path_str(&hello)]);
    let second = run(&["emit", "--ir", &path_str(&hello)]);
    assert!(
        first.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&first.stderr)
    );
    let text = String::from_utf8_lossy(&first.stdout);
    assert!(text.contains("let name = \"Flow\""), "{text}");
    assert!(text.contains("call print("), "{text}");
    assert_eq!(first.stdout, second.stdout, "IR phải deterministic");
}

#[test]
fn api_list_and_show_come_from_registry() {
    let list = run(&["api", "list"]);
    assert!(list.status.success(), "{:?}", list);
    let stdout = String::from_utf8_lossy(&list.stdout);
    assert!(stdout.contains("\nhttp\n"), "{stdout}");
    assert!(
        stdout.contains("get_at(value: JsonValue, path: string)"),
        "{stdout}"
    );

    let show = run(&["api", "show", "json.get_at"]);
    assert!(show.status.success(), "{:?}", show);
    let stdout = String::from_utf8_lossy(&show.stdout);
    assert!(stdout.contains("option<JsonValue>"), "{stdout}");
    assert!(stdout.contains("E4005"), "{stdout}");

    let missing = run(&["api", "show", "khong.ton-tai"]);
    assert_eq!(missing.status.code(), Some(2), "{:?}", missing);
    let stderr = String::from_utf8_lossy(&missing.stderr);
    assert!(stderr.contains("không có trong registry"), "{stderr}");
}

#[test]
fn init_creates_project_and_refuses_overwrite() {
    let dir = temp_dir("init");
    let created = run_in(&dir, &["init", "--name", "demo"]);
    assert!(
        created.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&created.stderr)
    );
    assert!(dir.join("Flow.toml").is_file());
    assert!(dir.join("src/main.flow").is_file());
    let manifest = std::fs::read_to_string(dir.join("Flow.toml")).expect("đọc Flow.toml");
    assert!(manifest.contains("name = \"demo\""), "{manifest}");
    assert!(manifest.contains("src = \"src\""), "{manifest}");

    let again = run_in(&dir, &["init"]);
    assert_eq!(again.status.code(), Some(2), "{:?}", again);
    let stderr = String::from_utf8_lossy(&again.stderr);
    assert!(stderr.contains("không ghi đè"), "{stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_command_compares_stdout_and_exit_code() {
    let dir = temp_dir("flow-test");
    std::fs::create_dir_all(dir.join("tests")).expect("tạo tests");
    std::fs::write(dir.join("tests/hello.flow"), "print(\"hi\")\n").expect("ghi test");
    std::fs::write(dir.join("tests/hello.out"), "hi\n").expect("ghi .out");

    let pass = run_in(&dir, &["test"]);
    assert!(
        pass.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&pass.stdout),
        String::from_utf8_lossy(&pass.stderr)
    );
    assert!(
        String::from_utf8_lossy(&pass.stdout).contains("1 test: 1 pass"),
        "{}",
        String::from_utf8_lossy(&pass.stdout)
    );

    std::fs::write(dir.join("tests/hello.out"), "khac\n").expect("ghi .out sai");
    let fail = run_in(&dir, &["test"]);
    assert_eq!(fail.status.code(), Some(1), "{:?}", fail);

    let _ = std::fs::remove_dir_all(&dir);
}

/// `flow test` sinh property test từ `requires`/`ensures` (docs/formal.md §4): đúng thì pass, sai thì in lời gọi
/// đã thu nhỏ, hàm không thuần thì báo bỏ qua, và hai lần chạy cho cùng kết quả.
#[test]
fn test_command_checks_contracts() {
    let dir = temp_dir("flow-test-contract");
    let source = r#"use fs

fn cong(a: int, b: int) -> int
    requires a >= 0 && a < 1000 && b >= 0 && b < 1000
    ensures result >= a && result >= b
{
    return a + b
}

fn tru_kho(ton: int, ban: int) -> int
    requires ton >= 0 && ban >= 0
    ensures result >= 0
{
    return ton - ban
}

fn gap_doi(x: int) -> int
    ensures result >= x || x < 0
{
    return x * 2
}

fn luu(ten: string) -> result<unit, error>
    requires len(ten) > 0
{
    fs.write_text("a.txt", ten, overwrite: true)?
    return ok(())
}

print(cong(1, 2))
"#;
    std::fs::write(dir.join("main.flow"), source).expect("ghi main.flow");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"kho\"\nversion = \"0.1.0\"\nsrc = \".\"\n\n[permissions]\n\"fs.write\" = [\"a.txt\"]\n",
    )
    .expect("ghi Flow.toml");

    let first = run_in(&dir, &["test"]);
    let stdout = String::from_utf8_lossy(&first.stdout).to_string();
    let stderr = String::from_utf8_lossy(&first.stderr);
    assert_eq!(first.status.code(), Some(1), "{stdout}\n{stderr}");
    for want in [
        "ok contract cong — 200 ca",
        "FAIL contract tru_kho — E4020: vi phạm ensures của tru_kho (dòng 12): result >= 0",
        "     tru_kho(ton: 0, ban: 1)",
        "FAIL contract gap_doi — E4005: tràn số (dòng 20)",
        "BỎ QUA contract luu — gọi API không thuần fs.write_text",
        "contract: 4 hàm, 1 pass, 2 fail, 1 bỏ qua (seed 1)",
    ] {
        assert!(stdout.contains(want), "thiếu {want:?} trong:\n{stdout}");
    }
    assert!(
        !dir.join("a.txt").exists(),
        "property test không được ghi file"
    );

    let again = run_in(&dir, &["test"]);
    assert_eq!(stdout, String::from_utf8_lossy(&again.stdout));

    let bad = run_in(&dir, &["test", "--cases", "0"]);
    assert!(!bad.status.success(), "{bad:?}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// Contract sai trong handler HTTP hay job phải để lại lý do ở stderr: client chỉ thấy 500 và mã, còn job chết
/// thì cả app dừng (docs/formal.md §3).
#[test]
fn contract_failure_in_handler_and_job_is_logged() {
    use std::io::{Read, Write};
    use std::time::{Duration, Instant};

    let free_port = || {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind tạm");
        listener.local_addr().expect("local_addr").port()
    };
    let (route_port, serve_port) = (free_port(), free_port());
    let dir = temp_dir("contract-log");
    let guard = "fn can_duong(n: int) -> int\n    requires n > 0\n{\n    return n\n}\n\n";
    let server = format!(
        r#"use http

{guard}service app {{
    address "127.0.0.1:{route_port}"
}}

@app.get("/n/{{n}}")
fn xem(n: int) -> result<string, error> {{
    return ok(str(can_duong(n)))
}}

fn thuong(req: HttpRequest) -> result<HttpResponse, error> {{
    return http.response(status: 200, body: str(can_duong(0)))
}}

http.serve(address: "127.0.0.1:{serve_port}", handler: thuong)
"#
    );
    let job = format!("{guard}job dem every 50ms {{\n    print(can_duong(0))\n}}\n");
    std::fs::write(
        dir.join("Flow.toml"),
        format!(
            "[project]\nname = \"log\"\nversion = \"0.1.0\"\nsrc = \".\"\n\n[permissions]\n\"net.listen\" = [\"127.0.0.1:{route_port}\", \"127.0.0.1:{serve_port}\"]\n"
        ),
    )
    .expect("ghi Flow.toml");
    let build = |name: &str, source: &str| -> PathBuf {
        std::fs::write(dir.join(format!("{name}.flow")), source).expect("ghi source");
        let binary = dir.join(format!("{name}.exe"));
        let out = run_in(
            &dir,
            &[
                "build",
                &format!("{name}.flow"),
                "--out",
                &path_str(&binary),
            ],
        );
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        binary
    };
    let spawn = |binary: &Path| {
        Command::new(binary)
            .current_dir(&dir)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("chạy binary")
    };
    let get = |port: u16, path: &str| -> String {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut stream = loop {
            match std::net::TcpStream::connect(("127.0.0.1", port)) {
                Ok(stream) => break stream,
                Err(e) => assert!(Instant::now() < deadline, "cổng {port}: {e}"),
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
        )
        .expect("gửi request");
        let mut response = String::new();
        stream.read_to_string(&mut response).expect("đọc response");
        response
    };

    let mut child = spawn(&build("server", &server));
    let bad = get(route_port, "/n/0");
    let good = get(route_port, "/n/7");
    let plain = get(serve_port, "/");
    child.kill().expect("dừng server");
    let out = child.wait_with_output().expect("đọc stderr");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(bad.starts_with("HTTP/1.1 500"), "{bad}");
    assert!(bad.contains("E4020") && !bad.contains("n > 0"), "{bad}");
    assert!(good.ends_with("\r\n\r\n7"), "app phải sống tiếp: {good}");
    assert!(
        plain.starts_with("HTTP/1.1 500") && plain.contains("E4020"),
        "{plain}"
    );
    let logged = "E4020: vi phạm requires của can_duong (dòng 4): n > 0";
    assert_eq!(stderr.matches(logged).count(), 2, "{stderr}");

    let mut child = spawn(&build(
        "job",
        &job.replace("fn can_duong", "\n\nfn can_duong"),
    ));
    let deadline = Instant::now() + Duration::from_secs(20);
    let status = loop {
        if let Some(status) = child.try_wait().expect("try_wait") {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("job hỏng contract mà app không dừng");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let out = child.wait_with_output().expect("đọc stderr");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!status.success(), "{stderr}");
    assert!(stderr.contains(logged), "{stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn vendor_creates_directory_and_prints_config() {
    let dir = temp_dir("vendor");
    let out = run_in(&repo_root(), &["vendor", "--out", &path_str(&dir)]);
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("[source.crates-io]"), "{stdout}");
    assert!(
        std::fs::read_dir(&dir).expect("đọc vendor dir").count() > 0,
        "vendor dir rỗng"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn limits_are_embedded_and_enforced() {
    let dir = temp_dir("limits");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"policy\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n\"fs.delete\" = [\"/tmp/**\"]\n\n[limits]\nmax_delete_entries = 1\ndry_run_required = true\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(
        dir.join("src/main.flow"),
        "use fs\nlet r = fs.delete(\"/tmp/flow-policy\", dry_run: false)?\nprint(str(r.count))\n",
    )
    .expect("ghi main.flow");
    let binary = dir.join(if cfg!(windows) {
        "policy.exe"
    } else {
        "policy"
    });

    let built = run_in(
        &dir,
        &["build", "src/main.flow", "--out", &path_str(&binary)],
    );
    assert!(
        built.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );

    // dry_run_required = true: binary phải dừng bằng E3003.
    let ran = Command::new(&binary).output().expect("chạy binary");
    assert_eq!(ran.status.code(), Some(1), "{:?}", ran.status);
    let stderr = String::from_utf8_lossy(&ran.stderr);
    assert!(stderr.contains("E3003"), "stderr={stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn multiline_permissions_with_comments_are_accepted() {
    let dir = temp_dir("multi-perm");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"multi-perm\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n\"fs.read\" = [\n  \"examples/**\", # comment\n  \"docs/**\",\n]\n\"env.read\" = true # comment\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(dir.join("src/main.flow"), "print(\"x\")\n").expect("ghi main.flow");
    let out = run_in(&dir, &["check", "src/main.flow"]);
    assert!(
        out.status.success(),
        "check: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_limits_are_e5004() {
    let dir = temp_dir("limits-bad");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"bad\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[limits]\nmax_delete_entries = \"nhieu\"\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(dir.join("src/main.flow"), "print(\"x\")\n").expect("ghi main.flow");

    let out = run_in(&dir, &["check", "src/main.flow"]);
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E5004"), "stderr={stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// `[runtime] keepalive_idle`/`shutdown_timeout` phải được nhúng vào binary (trước đây
/// CLI bỏ qua mọi key `[runtime]` trừ `max_concurrency`).
#[test]
fn runtime_durations_are_embedded() {
    let dir = temp_dir("runtime-durations");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"durations\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[runtime]\nkeepalive_idle = \"45s\"\nshutdown_timeout = \"5s\"\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(dir.join("src/main.flow"), "print(\"x\")\n").expect("ghi main.flow");

    let built = run_in(&dir, &["build", "src/main.flow", "--out", "app.exe"]);
    assert!(
        built.status.success(),
        "build: {}",
        String::from_utf8_lossy(&built.stderr)
    );

    let mut found = false;
    if let Ok(entries) = std::fs::read_dir(dir.join("target").join("flow-build")) {
        for entry in entries.flatten() {
            if let Ok(text) = std::fs::read_to_string(entry.path().join("src/main.rs")) {
                if text.contains("init_limits_literal")
                    && text.contains("(\"keepalive_idle\", \"\\\"45s\\\"\")")
                    && text.contains("(\"shutdown_timeout\", \"\\\"5s\\\"\")")
                {
                    found = true;
                }
            }
        }
    }
    assert!(
        found,
        "limits nhúng phải có keepalive_idle và shutdown_timeout"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_runtime_duration_is_e5004() {
    let dir = temp_dir("runtime-duration-bad");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"bad-duration\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[runtime]\nkeepalive_idle = 45\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(dir.join("src/main.flow"), "print(\"x\")\n").expect("ghi main.flow");

    let out = run_in(&dir, &["check", "src/main.flow"]);
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E5004"), "stderr={stderr}");
    assert!(stderr.contains("keepalive_idle"), "stderr={stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unknown_capability_is_e5004() {
    let dir = temp_dir("perm-bad");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"bad-perm\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n\"fs.readd\" = [\"x/**\"]\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(dir.join("src/main.flow"), "print(\"x\")\n").expect("ghi main.flow");

    let out = run_in(&dir, &["check", "src/main.flow"]);
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E5004"), "stderr={stderr}");
    assert!(stderr.contains("fs.readd"), "stderr={stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unknown_limits_key_is_e5004() {
    let dir = temp_dir("limits-bad-key");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"bad-limits\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[limits]\nmax_delete_entires = 5\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(dir.join("src/main.flow"), "print(\"x\")\n").expect("ghi main.flow");

    let out = run_in(&dir, &["check", "src/main.flow"]);
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E5004"), "stderr={stderr}");
    assert!(stderr.contains("max_delete_entires"), "stderr={stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn empty_scoped_capability_is_e3001() {
    let dir = temp_dir("perm-empty-scope");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"empty-scope\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n\"fs.read\" = []\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(
        dir.join("src/main.flow"),
        "use fs\nlet t = fs.read_text(\"a.txt\")?\nprint(t)\n",
    )
    .expect("ghi main.flow");

    let out = run_in(&dir, &["check", "src/main.flow"]);
    assert!(
        !out.status.success(),
        "phải fail vì `[]` là chưa cấp: {:?}",
        out
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E3001"), "stderr={stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn scoped_capability_true_is_e5004() {
    let dir = temp_dir("perm-scoped-true");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"bad-perm\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n\"fs.read\" = true\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(dir.join("src/main.flow"), "print(\"x\")\n").expect("ghi main.flow");

    let out = run_in(&dir, &["check", "src/main.flow"]);
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E5004"), "stderr={stderr}");
    assert!(stderr.contains("fs.read"), "stderr={stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// desktop chỉ build/chạy trên Windows; CI Linux bỏ qua test này.
#[cfg(windows)]
#[test]
fn desktop_windows_runs_end_to_end() {
    let dir = temp_dir("desktop");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"desk\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n\"window.manage\" = true\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(
        dir.join("src/main.flow"),
        "use desktop\nlet list = desktop.windows()?\nprint(str(len(list)))\n",
    )
    .expect("ghi main.flow");
    let binary = dir.join("desk.exe");

    let built = run_in(
        &dir,
        &["build", "src/main.flow", "--out", &path_str(&binary)],
    );
    assert!(
        built.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );

    // Chỉ liệt kê cửa sổ — không chạm input — nên an toàn để chạy tự động.
    let ran = Command::new(&binary).output().expect("chạy binary");
    assert!(ran.status.success(), "{:?}", ran);
    let count: i64 = String::from_utf8_lossy(&ran.stdout)
        .trim()
        .parse()
        .expect("stdout phải là số cửa sổ");
    assert!(count >= 0, "count = {count}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// `parallel` chạy thật: 4 item × 600ms, limit 2 → phải xong quanh 1200ms chứ
/// không phải 2400ms như khi chạy tuần tự. Ngưỡng rộng để không flaky khi
/// `cargo test` chạy nhiều test song song trên máy bận.
#[test]
fn parallel_runs_items_concurrently() {
    let dir = temp_dir("parallel");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    let out_path = dir.join("out.txt");
    let seq_out_path = dir.join("out_seq.txt");
    let seq_out_flow = seq_out_path.to_string_lossy().replace('\\', "/");
    let out_flow = out_path.to_string_lossy().replace('\\', "/");
    std::fs::write(
        dir.join("Flow.toml"),
        format!(
            "[project]\nname = \"par\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n\"fs.write\" = [\"{out_flow}\", \"{seq_out_flow}\"]\n\n[runtime]\nmax_concurrency = 4\n"
        ),
    )
    .expect("ghi Flow.toml");
    std::fs::write(
        dir.join("src/main.flow"),
        format!(
            "use fs\nlet out = \"{out_flow}\"\nlet items = [1, 2, 3]\nparallel n in items limit 3 {{\n    sleep(500ms)\n    fs.append_text(out, str(n) + \"\\n\")?\n}}\nprint(\"done\")\n"
        ),
    )
    .expect("ghi main.flow");
    // Chương trình y hệt nhưng `limit 1` — dùng làm **mốc so sánh** thay vì ngưỡng tuyệt đối
    // (máy bận vẫn có tỉ lệ song song/tuần tự ổn định, ngưỡng ms tuyệt đối thì flaky).
    std::fs::write(
        dir.join("src/seq.flow"),
        format!(
            "use fs\nlet out = \"{seq_out_flow}\"\nlet items = [1, 2, 3]\nparallel n in items limit 1 {{\n    sleep(500ms)\n    fs.append_text(out, str(n) + \"\\n\")?\n}}\nprint(\"done\")\n"
        ),
    )
    .expect("ghi seq.flow");
    let seq_binary = dir.join(if cfg!(windows) { "seq.exe" } else { "seq" });
    let binary = dir.join(if cfg!(windows) { "par.exe" } else { "par" });

    let built = run_in(
        &dir,
        &["build", "src/main.flow", "--out", &path_str(&binary)],
    );
    assert!(
        built.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );

    let start = std::time::Instant::now();
    let ran = Command::new(&binary).output().expect("chạy binary");
    let elapsed = start.elapsed();
    assert!(ran.status.success(), "{:?}", ran);
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout).trim(),
        "done",
        "stdout={}",
        String::from_utf8_lossy(&ran.stdout)
    );

    let written = std::fs::read_to_string(&out_path).expect("đọc out.txt");
    assert_eq!(
        written.lines().count(),
        3,
        "phải chạy đủ 3 item: {written:?}"
    );
    // 3 item × 500 ms: limit 3 ⇒ ~500 ms, limit 1 ⇒ ~1500 ms. So **tỉ lệ** với chính máy
    // đang chạy thay vì ngưỡng ms tuyệt đối — dưới tải nặng cả hai cùng chậm, tỉ lệ vẫn đúng.
    let seq_built = run_in(
        &dir,
        &["build", "src/seq.flow", "--out", &path_str(&seq_binary)],
    );
    assert!(seq_built.status.success(), "{:?}", seq_built);
    let seq_start = std::time::Instant::now();
    let seq_ran = Command::new(&seq_binary).output().expect("chạy seq");
    let seq_elapsed = seq_start.elapsed();
    assert!(seq_ran.status.success(), "{:?}", seq_ran);
    assert!(
        elapsed.as_millis() * 4 < seq_elapsed.as_millis() * 3,
        "parallel phải nhanh hơn tuần tự ít nhất 25%: parallel={elapsed:?} tuần tự={seq_elapsed:?}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// Lỗi `?` trong một item phải hủy batch và propagate ra ngoài.
#[test]
fn parallel_propagates_item_error() {
    let dir = temp_dir("parallel-err");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    let out_flow = dir.join("out.txt").to_string_lossy().replace('\\', "/");
    let missing_flow = dir.join("missing.txt").to_string_lossy().replace('\\', "/");
    std::fs::write(
        dir.join("Flow.toml"),
        format!(
            "[project]\nname = \"parerr\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n\"fs.read\" = [\"{missing_flow}\"]\n\"fs.write\" = [\"{out_flow}\"]\n"
        ),
    )
    .expect("ghi Flow.toml");
    std::fs::write(
        dir.join("src/main.flow"),
        format!(
            "use fs\nlet out = \"{out_flow}\"\nlet missing = \"{missing_flow}\"\nlet items = [1, 2, 3]\nparallel n in items limit 2 {{\n    if n == 3 {{\n        let text = fs.read_text(missing)?\n    }} else {{\n        fs.append_text(out, str(n) + \"\\n\")?\n    }}\n}}\nprint(\"không tới đây\")\n"
        ),
    )
    .expect("ghi main.flow");
    let binary = dir.join(if cfg!(windows) {
        "parerr.exe"
    } else {
        "parerr"
    });

    let built = run_in(
        &dir,
        &["build", "src/main.flow", "--out", &path_str(&binary)],
    );
    assert!(built.status.success(), "build fail: {:?}", built);

    let ran = Command::new(&binary).output().expect("chạy binary");
    assert_eq!(ran.status.code(), Some(1), "{:?}", ran);
    let stderr = String::from_utf8_lossy(&ran.stderr);
    assert!(stderr.contains("E4007"), "stderr={stderr}");
    assert!(
        !String::from_utf8_lossy(&ran.stdout).contains("không tới đây"),
        "phải dừng trước print cuối"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// `flow run --job <name>`: chạy đúng một job, không chạy main.
#[test]
fn run_job_flag_executes_once_without_main() {
    let dir = temp_dir("job-run");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    let out_path = dir.join("job-out.txt");
    let out_flow = out_path.to_string_lossy().replace('\\', "/");
    std::fs::write(
        dir.join("Flow.toml"),
        format!(
            "[project]\nname = \"jobs\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n\"fs.write\" = [\"{out_flow}\"]\n"
        ),
    )
    .expect("ghi Flow.toml");
    std::fs::write(
        dir.join("src/main.flow"),
        format!(
            "use fs\njob tick every 60s {{\n    fs.append_text(\"{out_flow}\", \"tick\\n\")?\n}}\nprint(\"main đã chạy\")\n"
        ),
    )
    .expect("ghi main.flow");

    let ran = run_in(&dir, &["run", "src/main.flow", "--job", "tick"]);
    assert!(
        ran.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    assert!(
        !String::from_utf8_lossy(&ran.stdout).contains("main đã chạy"),
        "job run phải bỏ qua main: {}",
        String::from_utf8_lossy(&ran.stdout)
    );
    let written = std::fs::read_to_string(&out_path).expect("job phải ghi file");
    assert_eq!(
        written.lines().count(),
        1,
        "job phải chạy đúng một lần: {written:?}"
    );

    // Job không tồn tại → binary báo lỗi, exit 1.
    let missing = run_in(&dir, &["run", "src/main.flow", "--job", "khong-co"]);
    assert_eq!(missing.status.code(), Some(1), "{:?}", missing);
    assert!(
        String::from_utf8_lossy(&missing.stderr).contains("không tồn tại"),
        "stderr={}",
        String::from_utf8_lossy(&missing.stderr)
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// `clone`/`now`/duration literal: build + chạy thật (2 API cuối của registry core).
#[test]
fn core_clone_now_duration_run() {
    let dir = temp_dir("core-now");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(
        dir.join("src/main.flow"),
        "let d = 5s\nlet xs = [1, 2, 3]\nlet ys = clone(xs)\nprint(str(d) + \" \" + str(len(ys)) + \" \" + str(now()))\n",
    )
    .expect("ghi main.flow");

    let ran = run_in(&dir, &["run", "src/main.flow"]);
    assert!(
        ran.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    let stdout = String::from_utf8_lossy(&ran.stdout);
    // Kết quả chương trình ở dòng cuối của stdout.
    let line = stdout.lines().last().unwrap_or("").trim().to_string();
    let parts: Vec<&str> = line.split(' ').collect();
    assert_eq!(parts.len(), 3, "stdout={stdout:?}");
    assert_eq!(parts[0], "5s", "duration phải in dạng Debug: {line}");
    assert_eq!(parts[1], "3", "clone phải giữ list: {line}");
    let timestamp: i64 = parts[2].parse().expect("now() phải là số mili giây");
    assert!(timestamp > 1_600_000_000_000, "now() = {timestamp}");

    let _ = std::fs::remove_dir_all(&dir);
}
/// `flow fmt`: chuẩn hoá thụt lề, giữ comment, `--check` làm gate CI.
#[test]
fn fmt_formats_and_checks_with_comments() {
    let dir = temp_dir("fmt");
    let file = dir.join("messy.flow");
    std::fs::write(
        &file,
        "fn f() { // {\n  print(\"x\") // } không đóng gì\n}\n",
    )
    .expect("ghi file");

    let check = run(&["fmt", "--check", &path_str(&file)]);
    assert_eq!(check.status.code(), Some(1), "{:?}", check);

    let formatted = run(&["fmt", &path_str(&file)]);
    assert!(
        formatted.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&formatted.stderr)
    );
    let text = std::fs::read_to_string(&file).expect("đọc file");
    assert!(text.contains("    print(\"x\")"), "{text}");
    assert!(text.contains("// {"), "comment phải giữ: {text}");
    assert!(
        text.contains("// } không đóng gì"),
        "comment phải giữ: {text}"
    );

    let again = run(&["fmt", "--check", &path_str(&file)]);
    assert!(
        again.status.success(),
        "sau format phải sạch: {}",
        String::from_utf8_lossy(&again.stderr)
    );

    let _ = std::fs::remove_dir_all(&dir);
}
/// `flow fmt` thụt dòng contract một cấp, dòng nối tiếp hai cấp, không đụng code sau thân hàm.
#[test]
fn fmt_indents_contract_lines() {
    let dir = temp_dir("fmt-contract");
    let file = dir.join("a.flow");
    std::fs::write(
        &file,
        "fn f(x: int) -> int\nrequires x > 0\n// vì sao\nrequires x < 10 &&\nx != 5\n  ensures result > 0\n{\nreturn x\n}\nfn g(x: int) -> int\nrequires x > 0 {\nreturn x\n}\nprint(f(1) + g(1))\n",
    )
    .expect("ghi file");
    let out = run(&["fmt", &path_str(&file)]);
    assert!(out.status.success(), "{out:?}");
    let text = std::fs::read_to_string(&file).expect("đọc file");
    assert_eq!(
        text,
        "fn f(x: int) -> int\n    requires x > 0\n    // vì sao\n    requires x < 10 &&\n        x != 5\n    ensures result > 0\n{\n    return x\n}\nfn g(x: int) -> int\n    requires x > 0 {\n    return x\n}\nprint(f(1) + g(1))\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
/// Phủ nốt các API core chưa có test hành vi trực tiếp + `log.warn` + `fail`.
#[test]
fn core_builtins_log_warn_and_fail_behavior() {
    let dir = temp_dir("core-builtins");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");

    std::fs::write(
        dir.join("src/main.flow"),
        "use log\nprint(str(min(3, 5)) + \" \" + str(max(7, 5)) + \" \" + str(abs(-4)) + \" \" + str(round(2.4)))\nprint(str(len(\"abc\")) + \" \" + str(str.contains(\"abc\", \"b\")))\nlet cs = str.chars(\"hé\")\nprint(str(len(cs)) + \" \" + cs[0] + cs[1])\nif let c = str.char_at(\"abc\", 2) {\n    print(c)\n}\nlog.warn(\"warn\", fields: {\"k\": \"v\"})\n",
    )
    .expect("ghi main.flow");
    let binary = dir.join(if cfg!(windows) { "core.exe" } else { "core" });
    let built = run_in(
        &dir,
        &["build", "src/main.flow", "--out", &path_str(&binary)],
    );
    assert!(
        built.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );

    let ran = Command::new(&binary).output().expect("chạy binary");
    assert!(ran.status.success(), "{:?}", ran);
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout).replace("\r\n", "\n"),
        "3 7 4 2\n3 true\n2 hé\nc\n"
    );
    let stderr = String::from_utf8_lossy(&ran.stderr);
    assert!(stderr.contains("\"level\":\"warn\""), "stderr={stderr}");
    assert!(stderr.contains("\"message\":\"warn\""), "stderr={stderr}");
    assert!(stderr.contains("\"k\":\"v\""), "stderr={stderr}");

    // `fail` dừng chương trình: exit 1, in E4001 + message, không chạy tiếp.
    std::fs::write(
        dir.join("src/fail.flow"),
        "print(\"trước\")\nfail(\"boom\")\nprint(\"sau\")\n",
    )
    .expect("ghi fail.flow");
    let fail_bin = dir.join(if cfg!(windows) { "fail.exe" } else { "fail" });
    let built = run_in(
        &dir,
        &["build", "src/fail.flow", "--out", &path_str(&fail_bin)],
    );
    assert!(
        built.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(&fail_bin).output().expect("chạy binary fail");
    assert_eq!(ran.status.code(), Some(1), "{:?}", ran);
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), "trước");
    let stderr = String::from_utf8_lossy(&ran.stderr);
    assert!(stderr.contains("E4001"), "stderr={stderr}");
    assert!(stderr.contains("boom"), "stderr={stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn serve_without_net_listen_is_e3001() {
    let dir = temp_dir("serve-perm");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"api\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(
        dir.join("src/main.flow"),
        "use http\nfn hi(req: HttpRequest) -> result<HttpResponse, error> {\n    return http.response(status: 200, body: \"ok\")\n}\nhttp.serve(address: \"127.0.0.1:8099\", handler: hi)?\n",
    )
    .expect("ghi main.flow");

    let out = run_in(&dir, &["check", "src/main.flow"]);
    assert_eq!(out.status.code(), Some(1), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E3001"), "stderr={stderr}");
    assert!(stderr.contains("net.listen"), "stderr={stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn serve_handler_must_have_matching_signature() {
    let dir = temp_dir("serve-sig");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"api\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n\"net.listen\" = [\"127.0.0.1:8099\"]\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(
        dir.join("src/main.flow"),
        "use http\nfn sai(req: string) -> result<HttpResponse, error> {\n    return http.response(status: 200, body: req)\n}\nhttp.serve(address: \"127.0.0.1:8099\", handler: sai)?\n",
    )
    .expect("ghi main.flow");

    let out = run_in(&dir, &["check", "src/main.flow"]);
    assert_eq!(out.status.code(), Some(1), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E2003"), "stderr={stderr}");
    assert!(stderr.contains("HttpRequest"), "stderr={stderr}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn spans_are_mandatory_and_redacted() {
    let dir = temp_dir("obs-spans");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"obs\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[permissions]\n\"env.read\" = true\n",
    )
    .expect("ghi Flow.toml");
    // Canary: giá trị env không bao giờ được xuất hiện trong span/export.
    std::fs::write(
        dir.join("src/main.flow"),
        "use os\nlet secret = os.env.get(\"FLOW_SECRET_CANARY\")?\nprint(\"len = \" + str(len(secret)))\n",
    )
    .expect("ghi main.flow");

    let binary = dir.join(if cfg!(windows) { "obs.exe" } else { "obs" });
    let built = run_in(
        &dir,
        &["build", "src/main.flow", "--out", &path_str(&binary)],
    );
    assert!(built.status.success(), "build fail: {:?}", built);

    // Xuất span là tuỳ chọn (mặc định tắt, xem specs/observability.md §1).
    let ran = Command::new(&binary)
        .env("FLOW_OBS", "stderr")
        .env("FLOW_SECRET_CANARY", "s3cr3t-canary-value")
        .output()
        .expect("chạy binary");
    assert_eq!(ran.status.code(), Some(0), "{:?}", ran);
    let stdout = String::from_utf8_lossy(&ran.stdout);
    assert_eq!(stdout.trim(), "len = 19");
    let stderr = String::from_utf8_lossy(&ran.stderr);
    assert!(stderr.contains("\"kind\":\"run\""), "stderr={stderr}");
    assert!(
        stderr.contains("\"name\":\"os.env.get\""),
        "phải có span cho API: stderr={stderr}"
    );
    assert!(
        !stderr.contains("s3cr3t-canary-value"),
        "credential lọt vào span: stderr={stderr}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn script_stderr_has_only_logs_by_default() {
    let dir = temp_dir("obs-default-off");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"obs\"\nversion = \"0.1.0\"\nsrc = \"src\"\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(
        dir.join("src/main.flow"),
        "use log\nlog.info(\"chào\")\nprint(\"xong\")\n",
    )
    .expect("ghi main.flow");

    let binary = dir.join(if cfg!(windows) { "obs2.exe" } else { "obs2" });
    let built = run_in(
        &dir,
        &["build", "src/main.flow", "--out", &path_str(&binary)],
    );
    assert!(built.status.success(), "build fail: {:?}", built);

    let ran = Command::new(&binary).output().expect("chạy binary");
    assert_eq!(ran.status.code(), Some(0), "{:?}", ran);
    let stderr = String::from_utf8_lossy(&ran.stderr);
    // Mặc định: script không có service nên không có span lẫn lifecycle...
    assert!(
        !stderr.contains("\"kind\":\"api\""),
        "span không được in mặc định: stderr={stderr}"
    );
    assert!(
        !stderr.contains("\"flow\":\"lifecycle\""),
        "script không có service không được in lifecycle mặc định: stderr={stderr}"
    );
    // ...nhưng `log.*` vẫn phải có.
    assert!(stderr.contains("\"level\":\"info\""), "stderr={stderr}");

    // Bật FLOW_OBS=stderr thì vẫn in đủ dòng lifecycle.
    let traced = Command::new(&binary)
        .env("FLOW_OBS", "stderr")
        .output()
        .expect("chạy binary với FLOW_OBS=stderr");
    assert_eq!(traced.status.code(), Some(0), "{:?}", traced);
    let traced_stderr = String::from_utf8_lossy(&traced.stderr);
    assert!(
        traced_stderr.contains("\"flow\":\"lifecycle\""),
        "FLOW_OBS=stderr phải in lifecycle: stderr={traced_stderr}"
    );
    assert!(
        traced_stderr.contains("\"phase\":\"running\""),
        "FLOW_OBS=stderr phải in phase running: stderr={traced_stderr}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
fn obs_project(name: &str, manifest: &str, source: &str) -> PathBuf {
    let dir = temp_dir(name);
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(dir.join("Flow.toml"), manifest).expect("ghi Flow.toml");
    std::fs::write(dir.join("src/main.flow"), source).expect("ghi main.flow");
    dir
}

#[test]
fn observability_requires_net_listen() {
    let dir = obs_project(
        "obs-perm",
        "[project]\nname = \"o\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[observability]\nhttp = true\naddress = \"127.0.0.1:9871\"\n",
        "print(\"x\")\n",
    );
    let out = run_in(&dir, &["check", "src/main.flow"]);
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E3001"), "stderr={stderr}");
    assert!(stderr.contains("net.listen"), "stderr={stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn observability_rejects_non_loopback_and_unknown_key() {
    let dir = obs_project(
        "obs-addr",
        "[project]\nname = \"o\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[observability]\nhttp = true\naddress = \"0.0.0.0:9871\"\n\n[permissions]\n\"net.listen\" = [\"0.0.0.0:9871\"]\n",
        "print(\"x\")\n",
    );
    let out = run_in(&dir, &["check", "src/main.flow"]);
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("E5004"),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);

    let dir = obs_project(
        "obs-key",
        "[project]\nname = \"o\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[observability]\nhttp = false\ntelemetry = 1\n",
        "print(\"x\")\n",
    );
    let out = run_in(&dir, &["check", "src/main.flow"]);
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    assert!(String::from_utf8_lossy(&out.stderr).contains("key lạ"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn observability_enables_obs_feature_at_build() {
    let dir = obs_project(
        "obs-build",
        "[project]\nname = \"obsbuild\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[observability]\nhttp = true\naddress = \"127.0.0.1:9872\"\n\n[permissions]\n\"net.listen\" = [\"127.0.0.1:9872\"]\n",
        "job tick every 60s {\n    print(\"tick\")\n}\nprint(\"ok\")\n",
    );
    let built = run_in(&dir, &["build", "src/main.flow"]);
    assert!(built.status.success(), "build fail: {:?}", built);
    let mut found = false;
    if let Ok(entries) = std::fs::read_dir(dir.join("target").join("flow-build")) {
        for entry in entries.flatten() {
            let manifest = entry.path().join("Cargo.toml");
            if let Ok(text) = std::fs::read_to_string(&manifest) {
                if text.contains("\"obs\"") && text.contains("\"alloc-stats\"") {
                    found = true;
                }
            }
        }
    }
    assert!(
        found,
        "Cargo.toml sinh ra phải bật feature obs + alloc-stats"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn async_sleep_program_builds_runs_and_enables_async_feature() {
    let dir = temp_dir("async-sleep");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"async-sleep\"\nversion = \"0.1.0\"\nsrc = \".\"\n",
    )
    .expect("manifest");
    std::fs::write(
        dir.join("main.flow"),
        "fn nap() {\n    sleep(25ms)\n}\nprint(\"start\")\nnap()\nprint(\"done\")\n",
    )
    .expect("source");

    let out = run_in(&dir, &["build", "main.flow", "--out", "app.exe"]);
    assert!(
        out.status.success(),
        "build async phải thành công: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Project sinh ra phải bật feature `async` cho flow-core.
    let builds = dir.join("target").join("flow-build");
    let mut found_async = false;
    if let Ok(entries) = std::fs::read_dir(&builds) {
        for entry in entries.flatten() {
            let manifest = entry.path().join("Cargo.toml");
            if let Ok(text) = std::fs::read_to_string(&manifest) {
                if text.contains("\"async\"") {
                    found_async = true;
                }
            }
        }
    }
    assert!(
        found_async,
        "Cargo.toml sinh ra phải có features = [\"async\"]"
    );

    let started = std::time::Instant::now();
    let ran = Command::new(dir.join("app.exe"))
        .output()
        .expect("chạy binary");
    let elapsed = started.elapsed();
    assert!(ran.status.success(), "chạy: {:?}", ran);
    let stdout = String::from_utf8_lossy(&ran.stdout);
    assert!(stdout.contains("done"), "stdout: {stdout}");
    assert!(
        elapsed >= std::time::Duration::from_millis(20),
        "sleep(25ms) phải thực sự chờ, đo được {elapsed:?}"
    );
}

#[test]
fn async_inside_job_builds_and_check_passes() {
    // Job async được hỗ trợ qua wrapper `block_on` (scheduler là thread riêng).
    let file = temp_file(
        "async-job",
        "job t every 1s {\n    sleep(10ms)\n}\nprint(\"ok\")\n",
    );
    let out = run(&["check", &path_str(&file)]);
    assert!(
        out.status.success(),
        "job async phải check được: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Ghi ra thư mục tạm của test: `--out app-job.exe` tương đối sẽ rơi vào
    // `crates/flow-cli/` (đã từng để lại binary trong cây source).
    let out_path = file.parent().expect("thư mục tạm").join("app-job.exe");
    let build = run(&["build", &path_str(&file), "--out", &path_str(&out_path)]);
    assert!(
        build.status.success(),
        "build job async: {}",
        String::from_utf8_lossy(&build.stderr)
    );
}

/// Hai source khác nhau cùng tên `main.flow` dùng chung một target dir: mỗi bản phải
/// giữ binary riêng, không ghi đè lên nhau.
#[test]
fn same_stem_sources_do_not_share_a_binary() {
    let dir_a = temp_dir("same-stem-a");
    let dir_b = temp_dir("same-stem-b");
    for (dir, body) in [(&dir_a, "A"), (&dir_b, "B")] {
        std::fs::write(dir.join("main.flow"), format!("print(\"{body}\")\n")).expect("source");
    }
    for dir in [&dir_a, &dir_b] {
        let build = run_in(dir, &["build", "main.flow", "--out", "app.exe"]);
        assert!(
            build.status.success(),
            "build {}: {}",
            dir.display(),
            String::from_utf8_lossy(&build.stderr)
        );
    }
    for (dir, want) in [(&dir_a, "A"), (&dir_b, "B")] {
        let ran = Command::new(dir.join("app.exe"))
            .output()
            .expect("chạy binary");
        let stdout = String::from_utf8_lossy(&ran.stdout);
        assert!(
            stdout.contains(want),
            "binary của {} phải in {want}, thấy: {stdout}",
            dir.display()
        );
    }
}

#[test]
fn recursive_async_function_uses_box_pin_and_runs() {
    let dir = temp_dir("async-recursive");
    std::fs::write(
        dir.join("main.flow"),
        "fn countdown(n: int) {\n    if n <= 0 {\n        return\n    }\n    sleep(1ms)\n    countdown(n - 1)\n}\nprint(\"start\")\ncountdown(2)\nprint(\"done\")\n",
    )
    .expect("source");
    let out = run_in(&dir, &["build", "main.flow", "--out", "app.exe"]);
    assert!(
        out.status.success(),
        "build: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let builds = dir.join("target").join("flow-build");
    let mut boxed = false;
    if let Ok(entries) = std::fs::read_dir(&builds) {
        for entry in entries.flatten() {
            if let Ok(text) = std::fs::read_to_string(entry.path().join("src/main.rs")) {
                if text.contains("Box::pin(countdown(") {
                    boxed = true;
                }
            }
        }
    }
    assert!(boxed, "hàm async đệ quy phải sinh Box::pin");

    let ran = Command::new(dir.join("app.exe"))
        .output()
        .expect("chạy binary");
    let stdout = String::from_utf8_lossy(&ran.stdout);
    assert!(stdout.contains("done"), "stdout: {stdout}");
}

/// `--offline` chỉ dùng được khi cache cargo đã ấm (sau một lần build). Máy sạch chưa có
/// index nên cargo không phân giải được phụ thuộc — đó là lý do các test build ở trên
/// không ép `--offline`.
#[test]
fn offline_build_works_after_cache_is_warm() {
    let dir = temp_dir("offline-warm");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"offline-warm\"\nversion = \"0.1.0\"\nsrc = \".\"\n",
    )
    .expect("manifest");
    std::fs::write(dir.join("main.flow"), "print(\"ok\")\n").expect("source");

    // Lần 1: online (làm ấm cache + sinh Cargo.lock cho project).
    let first = run_in(&dir, &["build", "main.flow", "--out", "app.exe"]);
    assert!(
        first.status.success(),
        "build online phải thành công: {}",
        String::from_utf8_lossy(&first.stderr)
    );

    // Lần 2: offline — cache đã ấm nên phải qua.
    let second = run_in(
        &dir,
        &["build", "main.flow", "--offline", "--out", "app2.exe"],
    );
    assert!(
        second.status.success(),
        "build offline sau khi cache ấm phải thành công: {}",
        String::from_utf8_lossy(&second.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `flow init --service` phải tạo project chạy được: có quyền fs, unit systemd, workflow,
/// và `flow check` qua ngay (mẫu mà người dùng copy phải đúng, không phải sửa tay).
#[test]
fn init_service_creates_a_working_project() {
    let dir = temp_dir("init-service");
    let out = run_in(&dir, &["init", "--service", "--name", "svc"]);
    assert!(
        out.status.success(),
        "init --service: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    for path in [
        "Flow.toml",
        "src/main.flow",
        "deploy/svc.service",
        ".github/workflows/deploy.yml",
        "README.md",
    ] {
        assert!(dir.join(path).is_file(), "thiếu {path}");
    }
    let manifest = std::fs::read_to_string(dir.join("Flow.toml")).expect("manifest");
    assert!(
        manifest.contains("\"fs.write\""),
        "phải cấp quyền fs.write:\n{manifest}"
    );

    let checked = run_in(&dir, &["check", "src/main.flow"]);
    assert!(
        checked.status.success(),
        "project sinh ra phải check được: {}",
        String::from_utf8_lossy(&checked.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn setup_warms_runtime_then_build_is_warm() {
    // `flow setup` sinh một chương trình tối thiểu và build nó để runtime nằm sẵn trong
    // target dùng chung. Kiểm hai điều: lệnh chạy được, và build ngay sau đó vẫn ra binary
    // chạy đúng (tức đường "warm" không làm hỏng gì).
    let out = run(&["setup"]);
    assert!(out.status.success(), "setup: {:?}", out);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("runtime đã build sẵn"), "stdout = {stdout}");

    let dir = temp_dir("setup-warm");
    let file = dir.join("probe.flow");
    std::fs::write(&file, "print(\"warm\")\n").expect("ghi file");
    let binary = dir.join(format!("probe{}", if cfg!(windows) { ".exe" } else { "" }));
    let built = run_in(
        &dir,
        &["build", &path_str(&file), "--out", &path_str(&binary)],
    );
    assert!(built.status.success(), "build: {:?}", built);
    let ran = Command::new(&binary).output().expect("chạy binary");
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), "warm");
}

#[test]
fn build_uses_flowc_when_available() {
    // P1.4: khi có `flowc` (compiler self-host) thì `flow build` phải phát Rust **qua nó**.
    // Chỉ kiểm khi `flowc3` đã được build; môi trường không có thì bỏ qua (gate vẫn xanh).
    let flowc = manifest_dir()
        .join("..")
        .join("..")
        .join("target")
        .join("selfhost-cli")
        .join("flowc3.exe");
    let flowc = if flowc.is_file() {
        flowc
    } else {
        let unix = flowc.with_file_name("flowc3");
        if unix.is_file() {
            return check_via_flowc(&unix);
        }
        eprintln!("bỏ qua: chưa có target/selfhost-cli/flowc3 — chạy `flow-tools selfhost-cli`");
        return;
    };
    check_via_flowc(&flowc);
}

fn check_via_flowc(flowc: &Path) {
    let dir = temp_dir("via-flowc");
    let file = dir.join("probe.flow");
    std::fs::write(&file, "print(\"qua flowc\")\n").expect("ghi file");
    let binary = dir.join(format!("probe{}", if cfg!(windows) { ".exe" } else { "" }));
    let out = flow_command()
        .env("FLOWC", flowc)
        .args(["build", &path_str(&file), "--out", &path_str(&binary)])
        .output()
        .expect("chạy được flow");
    assert!(
        out.status.success(),
        "build qua flowc: {:?}",
        String::from_utf8_lossy(&out.stderr)
    );
    let run = Command::new(&binary).output().expect("chạy binary");
    assert!(run.status.success(), "binary lỗi: {:?}", run);
    assert!(
        String::from_utf8_lossy(&run.stdout).contains("qua flowc"),
        "stdout = {:?}",
        String::from_utf8_lossy(&run.stdout)
    );
}

/// Job `cron` trong Flow phải bật feature `cron` của flow-core trong manifest do `flowc` sinh.
#[test]
fn flowc_cron_job_enables_cron_feature() {
    let flowc = repo_root()
        .join("target")
        .join("selfhost-cli")
        .join(if cfg!(windows) {
            "flowc3.exe"
        } else {
            "flowc3"
        });
    if !flowc.is_file() {
        eprintln!("bỏ qua: chưa có target/selfhost-cli/flowc3");
        return;
    }
    let dir = temp_dir("flowc-cron");
    std::fs::write(
        dir.join("main.flow"),
        "job nightly cron \"0 2 * * *\" {\n    print(\"tick\")\n}\nprint(\"ok\")\n",
    )
    .expect("ghi main.flow");
    let out = Command::new(&flowc)
        .current_dir(&dir)
        .env("FLOW_HOME", repo_root())
        .env(
            "FLOW_TARGET_DIR",
            PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("flow-shared"),
        )
        .args(["build", "main.flow", "--out", "app.exe"])
        .output()
        .expect("chạy flowc");
    assert!(
        out.status.success(),
        "flowc build cron: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut found = false;
    let mut stack = vec![dir.join("target").join("flow-build")];
    while let Some(path) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&path) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.file_name().and_then(|n| n.to_str()) == Some("Cargo.toml") {
                if let Ok(text) = std::fs::read_to_string(&p) {
                    if text.contains("flow-core") && text.contains("\"cron\"") {
                        found = true;
                    }
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        found,
        "manifest do flowc sinh phải bật flow-core feature cron"
    );
}

/// `flow build src/main.flow` (đường dẫn **tương đối**, đúng như tài liệu dạy) phải giữ
/// `[runtime]`/`[limits]` trong Rust sinh ra. Chạy `flowc` **trực tiếp** với đường dẫn tương đối
/// thì hiện vẫn mất (bug còn lại, xem docs/claudereview.md lượt 86–87) — nhưng đường người dùng
/// (`flow build`) đã đúng, và test này khoá điều đó.
#[test]
fn relative_path_keeps_limits() {
    let dir = temp_dir("relative-limits");
    std::fs::create_dir_all(dir.join("src")).expect("tạo src");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"rel-limits\"\nversion = \"0.1.0\"\nsrc = \"src\"\n\n[runtime]\nkeepalive_idle = \"45s\"\n",
    )
    .expect("ghi Flow.toml");
    std::fs::write(dir.join("src/main.flow"), "print(\"x\")\n").expect("ghi main.flow");
    let out = run_in(&dir, &["build", "src/main.flow", "--out", "app.exe"]);
    assert!(
        out.status.success(),
        "build: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut found = false;
    if let Ok(entries) = std::fs::read_dir(dir.join("target").join("flow-build")) {
        for entry in entries.flatten() {
            if let Ok(text) = std::fs::read_to_string(entry.path().join("src/main.rs")) {
                if text.contains("keepalive_idle") {
                    found = true;
                }
            }
        }
    }
    assert!(
        found,
        "build bằng đường dẫn tương đối phải giữ [runtime] trong Rust sinh ra"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Máy không có Rust và đang offline: báo `E5001` nói cách xử lý, không tải và không tạo gì trong cache
/// (specs/toolchain.md §3). Đường tải thật do `flow-tools package` chạy thử.
#[test]
fn offline_build_without_toolchain_is_e5001() {
    let name = if cfg!(windows) {
        "flowc3.exe"
    } else {
        "flowc3"
    };
    let flowc = manifest_dir().join("../../target/selfhost-cli").join(name);
    if !flowc.is_file() {
        eprintln!("bỏ qua: chưa có target/selfhost-cli/flowc3");
        return;
    }
    let dir = temp_dir("no-toolchain");
    let cache = dir.join("cache");
    std::fs::create_dir_all(&cache).expect("tạo cache");
    std::fs::write(dir.join("probe.flow"), "print(\"x\")\n").expect("ghi file");
    let out = Command::new(flowc.canonicalize().expect("đường dẫn flowc"))
        .args(["run", "probe.flow"])
        .current_dir(&dir)
        .env("PATH", "")
        .env("LOCALAPPDATA", &cache)
        .env("XDG_CACHE_HOME", &cache)
        .env("FLOW_OFFLINE", "1")
        .env_remove("FLOW_TOOLCHAIN")
        .env_remove("FLOW_TARGET_DIR")
        .output()
        .expect("chạy được flowc");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(stderr.contains("E5001"), "stderr = {stderr}");
    // Nền chưa có bộ dịch ghim sẵn (macOS, arm64) thì báo ngay điều đó, chưa tới bước xét mạng.
    let has_toolchain = cfg!(windows) || cfg!(all(target_os = "linux", target_arch = "x86_64"));
    let expected = if has_toolchain {
        "offline"
    } else {
        "chưa có bộ dịch mã máy cho nền"
    };
    assert!(stderr.contains(expected), "stderr = {stderr}");
    assert!(
        !cache.join("flow").join("toolchain").exists(),
        "offline không được đụng tới cache toolchain"
    );
}

/// Bộ công cụ C không đọc được đường dẫn có dấu cách hay chữ có dấu (`dlltool` gọi `as` không bọc nháy),
/// nên cache phải dời sang chỗ ghi trong `cache-dir.txt` (specs/toolchain.md §1).
#[cfg(windows)]
#[test]
fn cache_moves_when_c_tools_cannot_read_its_path() {
    let flowc = manifest_dir().join("../../target/selfhost-cli/flowc3.exe");
    if !flowc.is_file() {
        eprintln!("bỏ qua: chưa có target/selfhost-cli/flowc3");
        return;
    }
    let dir = temp_dir("cache-move");
    let moved = dir.join("moved");
    std::fs::create_dir_all(&moved).expect("tạo chỗ thay thế");
    for (user, moves) in [("nguyen", false), ("Nguyen An", true), ("Nguyễn", true)] {
        let local = dir.join(user);
        let own = local.join("flow");
        std::fs::create_dir_all(&own).expect("tạo cache");
        std::fs::write(own.join("cache-dir.txt"), moved.display().to_string()).expect("ghi file");
        let out = Command::new(&flowc)
            .args(["cache", "size"])
            .env("LOCALAPPDATA", &local)
            .env_remove("FLOW_TARGET_DIR")
            .output()
            .expect("chạy được flowc");
        let stdout = String::from_utf8_lossy(&out.stdout).replace('\\', "/");
        let expected = if moves { &moved } else { &own };
        let expected = expected.join("toolchain").display().to_string();
        assert!(
            stdout.contains(&expected.replace('\\', "/")),
            "{user}: stdout = {stdout}, stderr = {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// Cùng một file gọi bằng đường dẫn tương đối rồi tuyệt đối là hai project trong cùng cache. Tên file
/// chạy từng trùng nhau nên lần build sau trả lại bản của lần trước.
#[test]
fn absolute_and_relative_builds_do_not_share_a_binary() {
    let name = if cfg!(windows) {
        "flowc3.exe"
    } else {
        "flowc3"
    };
    let flowc = manifest_dir().join("../../target/selfhost-cli").join(name);
    if !flowc.is_file() {
        eprintln!("bỏ qua: chưa có target/selfhost-cli/flowc3");
        return;
    }
    let flowc = flowc.canonicalize().expect("đường dẫn flowc");
    // Hai đường dẫn có cùng phần đuôi, chỉ khác phần đầu.
    let dir = temp_dir("abs-rel-build-cung-phan-duoi");
    std::fs::write(dir.join("probe.flow"), "print(\"x\")\n").expect("ghi file");
    let build = |file: &str| {
        let out = Command::new(&flowc)
            .args(["build", file])
            .current_dir(&dir)
            .env(
                "FLOW_TARGET_DIR",
                PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("flow-shared"),
            )
            .output()
            .expect("chạy được flowc");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let relative = build("probe.flow");
    let absolute = build(&path_str(&dir.join("probe.flow")));
    assert_ne!(relative, absolute, "hai project dùng chung một file chạy");
}

/// Chương trình lớn: mỗi module một file, nên sửa một module không làm đổi file của module khác (`docs/perf.md`).
#[test]
fn large_program_keeps_other_modules_untouched_after_an_edit() {
    let dir = temp_dir("split-modules");
    std::fs::write(
        dir.join("Flow.toml"),
        "[project]\nname = \"split\"\nversion = \"0.1.0\"\nsrc = \"src\"\n",
    )
    .expect("ghi Flow.toml");
    // `Ab` và `ab` là hai module, nhưng trên Windows `m_Ab.rs` và `m_ab.rs` là một file.
    let module = |name: &str, extra: &str| {
        let mut text = format!("fn {name}_top() -> int {{\n{extra}    return {name}_0(1)\n}}\n");
        for i in 0..700 {
            text.push_str(&format!(
                "\nfn {name}_{i}(x: int) -> int {{\n    if x > {i} {{\n        return x - {i}\n    }}\n    return x + {i}\n}}\n"
            ));
        }
        text
    };
    for sub in ["one", "two"] {
        std::fs::create_dir_all(dir.join("src").join(sub)).expect("tạo thư mục");
    }
    std::fs::write(dir.join("src/one/Ab.flow"), module("p", "")).expect("ghi module");
    std::fs::write(dir.join("src/two/ab.flow"), module("q", "")).expect("ghi module");
    std::fs::write(
        dir.join("src/main.flow"),
        "use one.Ab\nuse two.ab\n\nprint(Ab.p_top() + ab.q_top())\n",
    )
    .expect("ghi main");

    let build = || {
        let out = run_in(&dir, &["build", "src/main.flow", "--out", "app.exe"]);
        assert!(
            out.status.success(),
            "build: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let ran = Command::new(dir.join("app.exe")).output().expect("chạy");
        let builds = dir.join("target").join("flow-build");
        let mut files = std::collections::BTreeMap::new();
        for project in std::fs::read_dir(&builds).expect("flow-build").flatten() {
            let Ok(sources) = std::fs::read_dir(project.path().join("src")) else {
                continue;
            };
            for file in sources.flatten() {
                files.insert(
                    file.file_name().to_string_lossy().into_owned(),
                    std::fs::read_to_string(file.path()).expect("đọc Rust"),
                );
            }
        }
        let shown = String::from_utf8_lossy(&ran.stdout).trim().to_string();
        (shown, files)
    };

    let (shown, before) = build();
    assert_eq!(shown, "2");
    assert_eq!(
        before.keys().map(String::as_str).collect::<Vec<_>>(),
        ["m_Ab.rs", "m_ab_2.rs", "main.rs"]
    );
    assert!(before["main.rs"].contains("include!(\"m_Ab.rs\");\ninclude!(\"m_ab_2.rs\");\n"));

    std::fs::write(
        dir.join("src/one/Ab.flow"),
        module(
            "p",
            "    let more = 40\n    if more > 1 {\n        return more\n    }\n",
        ),
    )
    .expect("sửa module");
    let (shown, after) = build();
    assert_eq!(shown, "41");
    assert_ne!(before["m_Ab.rs"], after["m_Ab.rs"]);
    assert_eq!(before["m_ab_2.rs"], after["m_ab_2.rs"]);
    assert_eq!(before["main.rs"], after["main.rs"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// App đang giới hạn quyền package thì `flow add` in đúng dòng cần chép, cho cả package bắc cầu.
#[test]
fn add_prints_package_permission_lines() {
    let name = if cfg!(windows) {
        "flowc3.exe"
    } else {
        "flowc3"
    };
    let flowc = manifest_dir().join("../../target/selfhost-cli").join(name);
    if !flowc.is_file() {
        eprintln!("bỏ qua: chưa có target/selfhost-cli/flowc3");
        return;
    }
    let flowc = flowc.canonicalize().expect("đường dẫn flowc");
    let dir = temp_dir("add-package-permissions");
    let write = |path: &str, text: &str| {
        let full = dir.join(path);
        std::fs::create_dir_all(full.parent().expect("thư mục cha")).expect("tạo thư mục");
        std::fs::write(full, text).expect("ghi file");
    };
    write(
        "app/Flow.toml",
        "[project]\nname = \"app\"\nversion = \"0.1.0\"\n\n[permissions]\n\"fs.read\" = [\"**\"]\n\n[package_permissions]\nwrap = [\"env.read\"]\n",
    );
    write("app/main.flow", "print(1)\n");
    write(
        "wrap/Flow.toml",
        "[package]\nname = \"wrap\"\nversion = \"0.1.0\"\n\n[dependencies]\nreader = \"../reader\"\n",
    );
    write(
        "wrap/src/lib.flow",
        "use fs\nuse reader.lib\n\npub fn both(path: string) -> result<bool, error> {\n    return ok(fs.exists(path)? && lib.size(path)? > 0)\n}\n",
    );
    write(
        "reader/Flow.toml",
        "[package]\nname = \"reader\"\nversion = \"0.1.0\"\n",
    );
    write(
        "reader/src/lib.flow",
        "use fs\n\npub fn size(path: string) -> result<int, error> {\n    return ok(len(fs.read_text(path)?))\n}\n",
    );
    let out = Command::new(&flowc)
        .args(["add", "../wrap"])
        .current_dir(dir.join("app"))
        .output()
        .expect("chạy được flowc");
    let shown = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "{shown}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let hints: Vec<&str> = shown
        .lines()
        .filter_map(|line| line.split_once("[package_permissions] nếu đồng ý: "))
        .map(|(_, hint)| hint)
        .collect();
    assert_eq!(
        hints,
        [
            "reader = [\"fs.read\"]",
            "wrap = [\"env.read\", \"fs.read\"]"
        ]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `Flow.toml` lỗi thì `check` phải dừng trước khi ghi `Flow.lock`: ghi đè là mất commit đã ghim.
#[test]
fn broken_manifest_keeps_flow_lock() {
    let name = if cfg!(windows) {
        "flowc3.exe"
    } else {
        "flowc3"
    };
    let flowc = manifest_dir().join("../../target/selfhost-cli").join(name);
    if !flowc.is_file() {
        eprintln!("bỏ qua: chưa có target/selfhost-cli/flowc3");
        return;
    }
    let flowc = flowc.canonicalize().expect("đường dẫn flowc");
    let dir = temp_dir("broken-manifest-lock");
    let lock = "retry github.com/example/retry@v1.0.0 0123456789012345678901234567890123456789\n";
    std::fs::write(dir.join("main.flow"), "print(\"ok\")\n").expect("ghi main.flow");
    for (broken, want) in [
        (
            "[permissions]\n\"fs.readd\" = [\"**\"]\n",
            "capability lạ 'fs.readd'",
        ),
        ("[permision]\n", "bảng lạ [permision]"),
    ] {
        std::fs::write(dir.join("Flow.lock"), lock).expect("ghi Flow.lock");
        std::fs::write(
            dir.join("Flow.toml"),
            format!("[project]\nname = \"app\"\nversion = \"0.1.0\"\nsrc = \".\"\n\n[dependencies]\nretry = \"github.com/example/retry@v1.0.0\"\n\n{broken}"),
        )
        .expect("ghi Flow.toml");
        let out = Command::new(&flowc)
            .args(["check", "main.flow"])
            .env("FLOW_OFFLINE", "1")
            .current_dir(&dir)
            .output()
            .expect("chạy được flowc");
        let shown = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(!out.status.success(), "{shown}");
        assert!(shown.contains(want), "{shown}");
        let kept = std::fs::read_to_string(dir.join("Flow.lock")).expect("đọc Flow.lock");
        assert_eq!(kept, lock, "Flow.lock bị ghi đè: {shown}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
