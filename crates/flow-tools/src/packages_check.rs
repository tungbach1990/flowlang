//! Gate `check-packages` — package Flow thuần trong `packages/` (specs/packages.md §6).
//!
//! Mỗi `packages/<tên>/` phải:
//! 1. có `Flow.toml` với `[package]` (name = tên thư mục), `README.md`, và ít nhất một `src/*.flow`;
//! 2. có `tests/*.flow` kèm `.out`/`.err`, và `flow test` **với cwd = thư mục package** xanh;
//! 3. không có `[permissions]` (đã được manifest parser chặn, E5004 — gate chỉ kiểm lại bằng text).
//!
//! Ngoài ra kiểm:
//! - **tất định**: build `demos/orders-api` từ hai thư mục có độ sâu khác nhau, Rust sinh ra giống từng byte;
//! - **nguồn gốc capability**: `flow inspect --json` nêu package/function/file/line (`tests/packages-inspect/`);
//! - **package từ git** (không dùng mạng, repo git cục bộ qua `url.*.insteadOf`): chọn bản semver,
//!   `Flow.lock`, thư mục con `//`, offline/cache, đổi tag → E5008, khác major → E5008, nguồn xấu → E5004,
//!   pin theo commit 40 hex;
//! - **lệnh package**: `flow init --package --name`, `flow check`, `flow doc`, và lỗi `flow init <tên>`.

use std::fs;
use std::path::{Path, PathBuf};

use crate::common;

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn package_dirs(root: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(root.join("packages"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    dirs
}

fn check_one(flowc: &Path, dir: &Path, failures: &mut Vec<String>) {
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let manifest = fs::read_to_string(dir.join("Flow.toml")).unwrap_or_default();
    if !manifest.contains("[package]") || manifest.contains("[project]") {
        failures.push(format!(
            "packages/{name}: Flow.toml phải có [package], không [project]"
        ));
    }
    if !manifest.contains(&format!("name = \"{name}\"")) {
        failures.push(format!("packages/{name}: [package] name phải = \"{name}\""));
    }
    if manifest.contains("[permissions]") {
        failures.push(format!("packages/{name}: package không có [permissions]"));
    }
    if !dir.join("README.md").is_file() {
        failures.push(format!("packages/{name}: thiếu README.md"));
    }
    let has_src = fs::read_dir(dir.join("src"))
        .map(|rd| {
            rd.flatten()
                .any(|e| e.path().extension().is_some_and(|x| x == "flow"))
        })
        .unwrap_or(false);
    if !has_src {
        failures.push(format!("packages/{name}: thiếu src/*.flow"));
    }
    if !dir.join("tests").is_dir() {
        failures.push(format!("packages/{name}: thiếu tests/"));
        return;
    }
    match common::exec(flowc, &["test"], dir) {
        Ok(run) if run.ok() => println!("ok packages/{name} (flow test)"),
        Ok(run) => failures.push(format!(
            "packages/{name}: `flow test` đỏ:\n{}",
            run.detail()
        )),
        Err(e) => failures.push(format!("packages/{name}: không chạy được flowc: {e}")),
    }
}

fn determinism(root: &Path, flowc: &Path, failures: &mut Vec<String>) {
    let work = root.join("target").join("packages-check");
    let _ = fs::remove_dir_all(&work);
    let mut outputs: Vec<String> = Vec::new();
    for sub in ["a", "b/deeper/still"] {
        let base = work.join(sub);
        let copied = copy_dir(
            &root.join("demos").join("orders-api"),
            &base.join("demos").join("orders-api"),
        )
        .and_then(|_| copy_dir(&root.join("packages"), &base.join("packages")));
        if let Err(e) = copied {
            failures.push(format!("determinism: chép thư mục: {e}"));
            return;
        }
        match common::exec(
            flowc,
            &["emit", "main.flow"],
            &base.join("demos").join("orders-api"),
        ) {
            Ok(run) if run.ok() => outputs.push(run.stdout),
            Ok(run) => {
                failures.push(format!("determinism: emit lỗi:\n{}", run.detail()));
                return;
            }
            Err(e) => {
                failures.push(format!("determinism: {e}"));
                return;
            }
        }
    }
    if outputs.len() == 2 && outputs[0] != outputs[1] {
        failures.push("determinism: Rust sinh ra khác nhau giữa hai thư mục checkout".to_string());
    } else {
        println!("ok determinism (orders-api từ hai thư mục)");
    }
    let _ = fs::remove_dir_all(&work);
}

/// `flow inspect --json` phải nêu package/function/file/line của lời gọi API có capability (U5).
fn inspect_provenance(root: &Path, flowc: &Path, failures: &mut Vec<String>) {
    let dir = root.join("tests").join("packages-inspect");
    match common::exec(flowc, &["inspect", "main.flow", "--json"], &dir) {
        Ok(run) if run.ok() => {
            for needle in [
                "\"package\":\"f\"",
                "\"function\":\"f__io__load\"",
                "\"api\":\"fs.read_text\"",
                "\"capability\":[\"fs.read\"]",
                "\"file\":\"pk/f/src/io.flow\"",
                "\"line\":2",
                "\"column\":",
            ] {
                if !run.stdout.contains(needle) {
                    failures.push(format!("inspect: JSON thiếu {needle}:\n{}", run.stdout));
                    return;
                }
            }
            println!("ok inspect provenance (package/function/file/line)");
        }
        Ok(run) => failures.push(format!("inspect lỗi:\n{}", run.detail())),
        Err(e) => failures.push(format!("inspect: {e}")),
    }
}

/// Xoá thư mục kể cả file read-only (`.git/objects` trên Windows đặt cờ read-only).
fn remove_tree(path: &Path) {
    if !path.exists() {
        return;
    }
    clear_readonly(path);
    let _ = fs::remove_dir_all(path);
}

#[allow(clippy::permissions_set_readonly_false)]
fn clear_readonly(path: &Path) {
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = fs::set_permissions(path, perms);
        }
    }
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                clear_readonly(&p);
            } else if let Ok(meta) = entry.metadata() {
                let mut perms = meta.permissions();
                if perms.readonly() {
                    perms.set_readonly(false);
                    let _ = fs::set_permissions(&p, perms);
                }
            }
        }
    }
}

/// Chạy lệnh `git` với cấu hình tác giả cố định (không phụ thuộc cấu hình git của máy).
fn git_cmd(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut full = vec![
        "-c",
        "user.name=flow",
        "-c",
        "user.email=flow@example.invalid",
        "-c",
        "commit.gpgsign=false",
        "-c",
        "core.autocrlf=false",
    ];
    full.extend_from_slice(args);
    let run = common::exec("git", &full, dir)
        .map_err(|e| format!("không chạy được git {:?}: {e}", args))?;
    if !run.ok() {
        return Err(format!("git {:?} lỗi:\n{}", args, run.detail()));
    }
    Ok(run.stdout)
}

/// Tạo repo git cục bộ `remote/<tên>` với nhánh `main`.
fn init_repo(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("tạo {}: {e}", dir.display()))?;
    git_cmd(dir, &["init", "-b", "main"])?;
    Ok(())
}

/// Ghi tập file, commit, gắn tag, trả về mã băm 40 hex của commit.
fn commit_tag(dir: &Path, files: &[(&str, &str)], tag: &str) -> Result<String, String> {
    for (rel, body) in files {
        common::write_text(&dir.join(rel), body)
            .map_err(|e| format!("ghi {}/{rel}: {e}", dir.display()))?;
    }
    git_cmd(dir, &["add", "."])?;
    git_cmd(dir, &["commit", "-m", tag])?;
    git_cmd(dir, &["tag", tag])?;
    Ok(git_cmd(dir, &["rev-parse", "HEAD"])?.trim().to_string())
}

/// Khoá `url.file:///<đường dẫn tuyệt đối>/.insteadOf` cho `GIT_CONFIG_KEY_0`.
fn file_url_key(remote_dir: &Path) -> String {
    let abs = fs::canonicalize(remote_dir).unwrap_or_else(|_| remote_dir.to_path_buf());
    let mut text = abs.to_string_lossy().replace('\\', "/");
    if let Some(stripped) = text.strip_prefix("//?/") {
        text = stripped.to_string();
    }
    let trimmed = text.trim_start_matches('/').trim_end_matches('/');
    format!("url.file:///{trimmed}/.insteadOf")
}

/// Kiểm tra một dòng `Flow.lock` có dạng `<name> <source_ver> <40 hex>` không.
fn is_lock_line(line: &str, name: &str, source_ver: &str) -> bool {
    let mut parts = line.split_whitespace();
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(n), Some(sv), Some(sha), None) => {
            n == name
                && sv == source_ver
                && sha.len() == 40
                && sha.bytes().all(|b| b.is_ascii_hexdigit())
        }
        _ => false,
    }
}

fn lock_entries(app: &Path) -> Vec<String> {
    common::read_text(&app.join("Flow.lock"))
        .map(|text| {
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Có `Flow.lock` ở đâu đó dưới `dir` không.
fn has_lock(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|rd| {
        rd.flatten().any(|e| {
            let path = e.path();
            e.file_name() == "Flow.lock" || (path.is_dir() && has_lock(&path))
        })
    })
}

struct StepRunner<'a> {
    flowc: &'a Path,
    envs: Vec<(&'a str, &'a str)>,
}

impl<'a> StepRunner<'a> {
    fn step(
        &self,
        label: &str,
        args: &[&str],
        cwd: &Path,
        offline: bool,
        failures: &mut Vec<String>,
    ) -> Option<common::Run> {
        let mut envs = self.envs.clone();
        if offline {
            envs.push(("FLOW_OFFLINE", "1"));
        }
        match common::exec_env(self.flowc, args, cwd, &envs) {
            Ok(run) => Some(run),
            Err(e) => {
                failures.push(format!("{label}: không chạy được flowc: {e}"));
                None
            }
        }
    }

    fn expect_ok(
        &self,
        label: &str,
        args: &[&str],
        cwd: &Path,
        offline: bool,
        failures: &mut Vec<String>,
    ) -> Option<common::Run> {
        let run = self.step(label, args, cwd, offline, failures)?;
        if !run.ok() {
            failures.push(format!(
                "{label}: mong exit 0, nhận {}:\n{}",
                run.code,
                run.detail()
            ));
            return None;
        }
        Some(run)
    }

    fn expect_err(
        &self,
        label: &str,
        args: &[&str],
        cwd: &Path,
        offline: bool,
        needle: &str,
        failures: &mut Vec<String>,
    ) {
        let Some(run) = self.step(label, args, cwd, offline, failures) else {
            return;
        };
        if run.ok() {
            failures.push(format!("{label}: mong lỗi `{needle}`, nhưng exit 0"));
        } else if !run.detail().contains(needle) {
            failures.push(format!(
                "{label}: stderr thiếu `{needle}`:\n{}",
                run.detail()
            ));
        }
    }
}

struct Fixtures {
    money_v1_sha: String,
    retry_v010_sha: String,
    retry_nightly_sha: String,
    retry_dir: PathBuf,
}

fn setup_git_fixtures(remote: &Path) -> Result<Fixtures, String> {
    // Repo `money`: v1.0.0 (a+b), v1.2.0 (a+b+100), v2.0.0 (a+b+200).
    let money = remote.join("money");
    init_repo(&money)?;
    git_cmd(&money, &["config", "uploadpack.allowAnySHA1InWant", "true"])?;
    let money_v1_sha = commit_tag(
        &money,
        &[
            (
                "Flow.toml",
                "[package]\nname = \"money\"\nversion = \"1.0.0\"\nmin_flow = \"0.6.0\"\n",
            ),
            (
                "src/calc.flow",
                "pub fn add(a: int, b: int) -> int {\n    return a + b\n}\n",
            ),
        ],
        "v1.0.0",
    )?;
    commit_tag(
        &money,
        &[
            (
                "Flow.toml",
                "[package]\nname = \"money\"\nversion = \"1.2.0\"\nmin_flow = \"0.6.0\"\n",
            ),
            (
                "src/calc.flow",
                "pub fn add(a: int, b: int) -> int {\n    return a + b + 100\n}\n",
            ),
        ],
        "v1.2.0",
    )?;
    commit_tag(
        &money,
        &[
            (
                "Flow.toml",
                "[package]\nname = \"money\"\nversion = \"2.0.0\"\nmin_flow = \"0.6.0\"\n",
            ),
            (
                "src/calc.flow",
                "pub fn add(a: int, b: int) -> int {\n    return a + b + 200\n}\n",
            ),
        ],
        "v2.0.0",
    )?;

    // Repo `retry`: phụ thuộc `money@v1.2.0`, có tag v0.3.0, v0.10.0, `nightly`.
    let retry = remote.join("retry");
    init_repo(&retry)?;
    let retry_manifest = |ver: &str| {
        format!(
            "[package]\nname = \"retry\"\nversion = \"{ver}\"\nmin_flow = \"0.6.0\"\n\n\
             [dependencies]\nmoney = \"flow.test/t/money@v1.2.0\"\n"
        )
    };
    let m03 = retry_manifest("0.3.0");
    commit_tag(
        &retry,
        &[
            ("Flow.toml", &m03),
            (
                "src/policy.flow",
                "use money.calc\n\npub fn wait(a: int, b: int) -> int {\n    return calc.add(a, b)\n}\n",
            ),
        ],
        "v0.3.0",
    )?;
    let m010 = retry_manifest("0.10.0");
    let retry_v010_sha = commit_tag(
        &retry,
        &[
            ("Flow.toml", &m010),
            (
                "src/policy.flow",
                "use money.calc\n\npub fn wait(a: int, b: int) -> int {\n    return calc.add(a, b) + 1\n}\n",
            ),
        ],
        "v0.10.0",
    )?;
    let m011 = retry_manifest("0.11.0");
    let retry_nightly_sha = commit_tag(&retry, &[("Flow.toml", &m011)], "nightly")?;

    // Repo `libs`: package ở thư mục con `sub/x`, tag v0.1.0.
    let libs = remote.join("libs");
    init_repo(&libs)?;
    commit_tag(
        &libs,
        &[
            (
                "sub/x/Flow.toml",
                "[package]\nname = \"x\"\nversion = \"0.1.0\"\nmin_flow = \"0.6.0\"\n",
            ),
            (
                "sub/x/src/a.flow",
                "pub fn val() -> int {\n    return 7\n}\n",
            ),
        ],
        "v0.1.0",
    )?;

    Ok(Fixtures {
        money_v1_sha,
        retry_v010_sha,
        retry_nightly_sha,
        retry_dir: retry,
    })
}

/// Kiểm tra toàn bộ vòng đời package từ git (không dùng mạng, qua repo cục bộ).
fn git_packages(root: &Path, flowc: &Path, failures: &mut Vec<String>) {
    match common::exec("git", &["--version"], root) {
        Ok(run) if run.ok() => {}
        _ => {
            failures.push("git-packages: thiếu `git` trên PATH".to_string());
            return;
        }
    }

    let work = root.join("target").join("packages-git");
    remove_tree(&work);
    let remote = work.join("remote");
    // Đường dẫn cache có dấu cách thì compiler dời cache sang ProgramData (`toolchain.usable_cache`), nên xoá
    // `cache` không còn tác dụng ở bước 6–7: đặt trong target của cargo thay vì trong repo.
    let cache = common::cargo_target_dir(root).join("packages-git-cache");
    remove_tree(&cache);
    let app = work.join("app");
    if let Err(e) = fs::create_dir_all(&app).and_then(|_| fs::create_dir_all(&cache)) {
        failures.push(format!("git-packages: tạo thư mục làm việc: {e}"));
        return;
    }

    let fixtures = match setup_git_fixtures(&remote) {
        Ok(f) => f,
        Err(e) => {
            failures.push(format!("git-packages: tạo repo mẫu: {e}"));
            remove_tree(&work);
            return;
        }
    };

    let url_key = file_url_key(&remote);
    let cache_str = cache.to_string_lossy().into_owned();
    let runner = StepRunner {
        flowc,
        envs: vec![
            ("GIT_CONFIG_COUNT", "1"),
            ("GIT_CONFIG_KEY_0", &url_key),
            ("GIT_CONFIG_VALUE_0", "https://flow.test/t/"),
            ("GIT_ALLOW_PROTOCOL", "file"),
            ("LOCALAPPDATA", &cache_str),
            ("XDG_CACHE_HOME", &cache_str),
        ],
    };
    let start_failures = failures.len();

    // Khởi tạo app mẫu.
    if runner
        .expect_ok(
            "git-packages/init",
            &["init", "--name", "app"],
            &app,
            false,
            failures,
        )
        .is_none()
    {
        remove_tree(&work);
        return;
    }

    // 1. `flowc add flow.test/t/retry`: chọn v0.10.0 (semver > v0.3.0, bỏ `nightly`) và ghi Flow.lock.
    if runner
        .expect_ok(
            "git-packages/1-add-retry",
            &["add", "flow.test/t/retry"],
            &app,
            false,
            failures,
        )
        .is_some()
    {
        let manifest = common::read_text(&app.join("Flow.toml")).unwrap_or_default();
        if !manifest.contains("retry = \"flow.test/t/retry@v0.10.0\"") {
            failures.push(format!(
                "git-packages/1-add-retry: Flow.toml thiếu `retry = \"flow.test/t/retry@v0.10.0\"`:\n{manifest}"
            ));
        }
        let entries = lock_entries(&app);
        let ok_lock = entries.len() == 2
            && is_lock_line(&entries[0], "money", "flow.test/t/money@v1.2.0")
            && is_lock_line(&entries[1], "retry", "flow.test/t/retry@v0.10.0");
        if !ok_lock {
            failures.push(format!(
                "git-packages/1-add-retry: Flow.lock không đúng thứ tự/định dạng:\n{}",
                entries.join("\n")
            ));
        }
    }

    // 1b. Xem package từ nguồn git, không cần thêm vào app; cache dùng chung không bị ghi `Flow.lock`.
    if let Some(run) = runner.expect_ok(
        "git-packages/1b-doc-source",
        &["doc", "flow.test/t/retry@v0.3.0"],
        &app,
        false,
        failures,
    ) {
        if !run.stdout.contains("pub fn wait(a: int, b: int) -> int") {
            failures.push(format!(
                "git-packages/1b-doc-source: thiếu chữ ký `wait`:\n{}",
                run.stdout
            ));
        }
    }
    if has_lock(&cache) {
        failures.push("git-packages/1b-doc-source: có Flow.lock trong cache dùng chung".into());
    }

    // 2. `flowc add flow.test/t/libs//sub/x`: stdout có `use x.a`.
    if let Some(run) = runner.expect_ok(
        "git-packages/2-add-sub",
        &["add", "flow.test/t/libs//sub/x"],
        &app,
        false,
        failures,
    ) {
        if !run.stdout.contains("use x.a") {
            failures.push(format!(
                "git-packages/2-add-sub: stdout thiếu `use x.a`:\n{}",
                run.stdout
            ));
        }
    }

    // 3. `flowc add flow.test/t/money@v1.0.0`: lock vẫn giữ `money@v1.2.0` (cao nhất cùng major).
    if runner
        .expect_ok(
            "git-packages/3-add-money-v1",
            &["add", "flow.test/t/money@v1.0.0"],
            &app,
            false,
            failures,
        )
        .is_some()
    {
        let entries = lock_entries(&app);
        if !entries
            .iter()
            .any(|line| is_lock_line(line, "money", "flow.test/t/money@v1.2.0"))
        {
            failures.push(format!(
                "git-packages/3-add-money-v1: Flow.lock không giữ `money@v1.2.0`:\n{}",
                entries.join("\n")
            ));
        }
    }

    // 4. Ghi `src/main.flow` dùng cả ba, check online và check với `FLOW_OFFLINE=1`.
    let main_src = "use retry.policy\nuse x.a\nuse money.calc\n\n\
                    print(str(policy.wait(1, 2) + a.val() + calc.add(3, 4)))\n";
    if let Err(e) = common::write_text(&app.join("src").join("main.flow"), main_src) {
        failures.push(format!("git-packages/4-write-main: {e}"));
    } else {
        runner.expect_ok("git-packages/4-check", &["check"], &app, false, failures);
        runner.expect_ok(
            "git-packages/4-check-offline",
            &["check"],
            &app,
            true,
            failures,
        );
    }

    // 5. `flowc add flow.test/t/money@v2.0.0`: E5008 và `Flow.toml` giữ nguyên từng byte.
    let toml_before = fs::read(app.join("Flow.toml")).unwrap_or_default();
    runner.expect_err(
        "git-packages/5-major-conflict",
        &["add", "flow.test/t/money@v2.0.0"],
        &app,
        false,
        "E5008",
        failures,
    );
    let toml_after = fs::read(app.join("Flow.toml")).unwrap_or_default();
    if toml_before != toml_after {
        failures.push(
            "git-packages/5-major-conflict: Flow.toml bị thay đổi sau khi add lỗi".to_string(),
        );
    }

    // 6. Xoá cache, `FLOW_OFFLINE=1 flowc check` → E5001.
    remove_tree(&cache);
    runner.expect_err(
        "git-packages/6-offline-miss",
        &["check"],
        &app,
        true,
        "E5001",
        failures,
    );

    // 7. Dời tag `v0.10.0` của `retry` sang commit mới → E5008; trả tag cũ → xoá cache → check exit 0.
    let move_args = ["tag", "-f", "v0.10.0", &fixtures.retry_nightly_sha];
    let restore_args = ["tag", "-f", "v0.10.0", &fixtures.retry_v010_sha];
    if let Err(e) = git_cmd(&fixtures.retry_dir, &move_args) {
        failures.push(format!("git-packages/7-move-tag: {e}"));
    } else {
        runner.expect_err(
            "git-packages/7-tag-moved",
            &["check"],
            &app,
            false,
            "E5008",
            failures,
        );
        if let Err(e) = git_cmd(&fixtures.retry_dir, &restore_args) {
            failures.push(format!("git-packages/7-restore-tag: {e}"));
        } else {
            remove_tree(&cache);
            runner.expect_ok(
                "git-packages/7-restored-check",
                &["check"],
                &app,
                false,
                failures,
            );
        }
    }

    // 8. `flowc remove x` → `Flow.lock` không còn `x`.
    if runner
        .expect_ok(
            "git-packages/8-remove-x",
            &["remove", "x"],
            &app,
            false,
            failures,
        )
        .is_some()
    {
        let entries = lock_entries(&app);
        if entries.iter().any(|line| line.starts_with("x ")) {
            failures.push(format!(
                "git-packages/8-remove-x: Flow.lock vẫn còn `x`:\n{}",
                entries.join("\n")
            ));
        }
    }

    // 9. Nguồn xấu, mỗi cái phải E5004.
    for bad in [
        "flow.test/t/../x@v1.0.0",
        "-x.y/a@v1.0.0",
        "flow.test/t/money@latest",
        "flow.test/t/libs@v0.1.0",
    ] {
        let label = format!("git-packages/9-bad-source({bad})");
        runner.expect_err(&label, &["add", bad], &app, false, "E5004", failures);
    }

    // 10. Commit 40 hex của `money` v1.0.0 trong một app riêng chỉ có `money` → check exit 0.
    let app_sha = work.join("app-sha");
    if let Err(e) = fs::create_dir_all(&app_sha) {
        failures.push(format!("git-packages/10-sha-dir: {e}"));
    } else if runner
        .expect_ok(
            "git-packages/10-init",
            &["init", "--name", "app_sha"],
            &app_sha,
            false,
            failures,
        )
        .is_some()
    {
        let spec = format!("flow.test/t/money@{}", fixtures.money_v1_sha);
        if runner
            .expect_ok(
                "git-packages/10-add-sha",
                &["add", &spec],
                &app_sha,
                false,
                failures,
            )
            .is_some()
        {
            let sha_main = "use money.calc\n\nprint(str(calc.add(2, 3)))\n";
            if let Err(e) = common::write_text(&app_sha.join("src").join("main.flow"), sha_main) {
                failures.push(format!("git-packages/10-write-main: {e}"));
            } else {
                runner.expect_ok(
                    "git-packages/10-check",
                    &["check"],
                    &app_sha,
                    false,
                    failures,
                );
            }
        }
    }

    remove_tree(&work);
    remove_tree(&cache);
    if failures.len() == start_failures {
        println!("ok git-packages (10 bước)");
    }
}

/// Kiểm tra các lệnh khung package: `init --package`, `check`, `doc`, lỗi cú pháp, `init <tên>`.
fn package_commands(root: &Path, flowc: &Path, failures: &mut Vec<String>) {
    let work = root.join("target").join("packages-git");
    let dir = work.join("newpkg");
    let bad_init = work.join("badinit");
    remove_tree(&work);
    if let Err(e) = fs::create_dir_all(&dir).and_then(|_| fs::create_dir_all(&bad_init)) {
        failures.push(format!("package-commands: tạo thư mục: {e}"));
        return;
    }

    let runner = StepRunner {
        flowc,
        envs: Vec::new(),
    };
    let start_failures = failures.len();

    if runner
        .expect_ok(
            "package-commands/init",
            &["init", "--package", "--name", "newpkg"],
            &dir,
            false,
            failures,
        )
        .is_some()
    {
        runner.expect_ok("package-commands/check", &["check"], &dir, false, failures);

        if let Some(run) = runner.expect_ok("package-commands/doc", &["doc"], &dir, false, failures)
        {
            if !run.stdout.contains("pub fn hello(name: string) -> string") {
                failures.push(format!(
                    "package-commands/doc: stdout thiếu `pub fn hello(name: string) -> string`:\n{}",
                    run.stdout
                ));
            }
        }

        if let Err(e) = common::write_text(
            &dir.join("src").join("newpkg.flow"),
            "pub fn broken( -> int {\n",
        ) {
            failures.push(format!("package-commands/write-broken: {e}"));
        } else {
            runner.expect_err(
                "package-commands/check-syntax-err",
                &["check"],
                &dir,
                false,
                "src/newpkg.flow",
                failures,
            );
        }
    }

    runner.expect_err(
        "package-commands/init-positional",
        &["init", "t1"],
        &bad_init,
        false,
        "--name",
        failures,
    );

    remove_tree(&work);
    if failures.len() == start_failures {
        println!("ok package-commands (init/check/doc)");
    }
}

pub fn run(root: &Path) -> bool {
    let flowc = common::gate_compiler(root);
    if !flowc.is_file() {
        println!("FAIL: thiếu compiler {}", flowc.display());
        return false;
    }
    let mut failures: Vec<String> = Vec::new();
    let dirs = package_dirs(root);
    if dirs.is_empty() {
        failures.push("không có packages/<tên>/".to_string());
    }
    for dir in &dirs {
        check_one(&flowc, dir, &mut failures);
    }
    if root.join("demos").join("orders-api").is_dir() {
        determinism(root, &flowc, &mut failures);
    }
    inspect_provenance(root, &flowc, &mut failures);
    git_packages(root, &flowc, &mut failures);
    package_commands(root, &flowc, &mut failures);
    for f in &failures {
        println!("FAIL {f}");
    }
    if failures.is_empty() {
        println!("PASS: check-packages ({} package)", dirs.len());
        true
    } else {
        false
    }
}
