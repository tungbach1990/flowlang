//! Helper dùng chung: đường dẫn repo, chạy process, đọc/ghi text, khoá tác vụ.

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Đuôi binary theo nền tảng.
pub const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

/// Gốc repo, tính từ vị trí crate (không phụ thuộc thư mục gọi lệnh).
/// Manifest cấp **mọi** capability: dùng cho gate biên dịch ví dụ trong docs và demo.
///
/// Mục đích là kiểm cú pháp/kiểu, không phải kiểm quyền — quyền được kiểm ở test riêng.
pub const ALL_CAPS_MANIFEST: &str = r#"[project]
name = "docs-check"
version = "0.0.0"
src = "."

[permissions]
"fs.read" = ["**"]
"fs.write" = ["**"]
"fs.delete" = ["**"]
"network.http" = ["example.com:443/**", "127.0.0.1:8090/**"]
"net.listen" = ["127.0.0.1:8090"]
"process.spawn" = true
"env.read" = true
"ui.show" = true
"window.manage" = true
"input.mouse" = true
"input.keyboard" = true
"screen.capture" = true
"web.canvas" = true
"thread.spawn" = true
"clipboard.read" = true
"clipboard.write" = true
"web.gpu" = true
"db.postgres" = ["localhost:5432"]
"db.redis" = ["localhost:6379"]
"#;
pub fn repo_root() -> PathBuf {
    // Tìm gốc repo **lúc chạy**, không tin `env!("CARGO_MANIFEST_DIR")`: cargo băm artifact theo
    // đường dẫn tương đối với workspace, nên các worktree dùng chung target-dir dùng chung luôn
    // binary này, và giá trị `env!` khi đó trỏ về worktree build đầu tiên (gate sẽ kiểm nhầm cây).
    // Thứ tự: biến `CARGO_MANIFEST_DIR` do `cargo run`/`cargo test` đặt → thư mục hiện tại → `env!`.
    let runtime = std::env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from);
    let cwd = std::env::current_dir().ok();
    for start in runtime.iter().chain(cwd.iter()) {
        if let Some(root) = find_repo_root(start) {
            return root;
        }
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")))
        .to_path_buf()
}

/// Thư mục tổ tiên gần nhất của `start` có `registry/` và `compiler-v3/` (gốc repo Flow).
fn find_repo_root(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|dir| dir.join("registry").is_dir() && dir.join("compiler-v3").is_dir())
        .map(Path::to_path_buf)
}

/// Kết quả một process: exit code đã chuẩn hoá, stdout/stderr dạng text.
pub struct Run {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Run {
    pub fn ok(&self) -> bool {
        self.code == 0
    }

    /// stdout + stderr, dùng cho thông báo lỗi.
    pub fn detail(&self) -> String {
        let mut text = String::new();
        text.push_str(&self.stderr);
        text.push_str(&self.stdout);
        text
    }
}

/// Chạy một process với danh sách argument (không qua shell) tại `cwd`.
pub fn exec<P: AsRef<OsStr>>(program: P, args: &[&str], cwd: &Path) -> io::Result<Run> {
    exec_env(program, args, cwd, &[])
}

/// Chạy một process với biến môi trường bổ sung tại `cwd`.
pub fn exec_env<P: AsRef<OsStr>>(
    program: P,
    args: &[&str],
    cwd: &Path,
    envs: &[(&str, &str)],
) -> io::Result<Run> {
    let mut cmd = Command::new(program.as_ref());
    cmd.args(args).current_dir(cwd);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let output = cmd.output()?;
    Ok(Run {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// Đọc text, đưa CRLF về LF để so sánh ổn định giữa Windows/Linux.
pub fn read_text(path: &Path) -> io::Result<String> {
    Ok(fs::read_to_string(path)?.replace("\r\n", "\n"))
}

/// Ghi text với newline cố định LF, tạo thư mục cha nếu cần.
pub fn write_text(path: &Path, text: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, text.as_bytes())
}

/// Dòng không rỗng, giữ nguyên nội dung (giống `splitlines()` của Python).
pub fn nonempty_lines(text: &str) -> Vec<String> {
    text.replace("\r\n", "\n")
        .split('\n')
        .filter(|line| !line.trim().is_empty())
        .map(str::to_string)
        .collect()
}

/// Thư mục `target` mà cargo dùng cho repo này.
///
/// Thứ tự: `CARGO_TARGET_DIR` → `[build] target-dir` trong `.cargo/config.toml` →
/// `target/`. Nhờ vậy `perf`/`selfhost` không ghi cache vào thư mục đồng bộ khi máy
/// đã cấu hình target dir riêng.
pub fn cargo_target_dir(root: &Path) -> PathBuf {
    if let Some(value) = std::env::var_os("CARGO_TARGET_DIR") {
        if !value.is_empty() {
            return root.join(value);
        }
    }
    let config = root.join(".cargo").join("config.toml");
    if let Ok(text) = fs::read_to_string(&config) {
        if let Some(dir) = target_dir_from_config(&text) {
            return root.join(dir);
        }
    }
    root.join("target")
}

/// Đọc `[build] target-dir` từ nội dung config; `None` khi thiếu hoặc sai cú pháp.
fn target_dir_from_config(text: &str) -> Option<String> {
    let value: toml::Value = toml::from_str(text).ok()?;
    Some(value.get("build")?.get("target-dir")?.as_str()?.to_string())
}

/// Binary `flow`: nằm cạnh `flow-tools` trong cùng thư mục profile của cargo.
///
/// Không đoán `target/debug/` vì `target-dir` có thể bị đổi (`.cargo/config.toml`).
pub fn flow_bin(root: &Path) -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join(format!("flow{EXE}"));
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    root.join("target").join("debug").join(format!("flow{EXE}"))
}

/// Danh sách `registry/*.toml` theo thứ tự tên file (ổn định giữa các máy).
pub fn registry_paths(root: &Path) -> Result<Vec<PathBuf>, String> {
    let dir = root.join("registry");
    let entries = fs::read_dir(&dir).map_err(|e| format!("đọc {}: {e}", dir.display()))?;
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("đọc {}: {e}", dir.display()))?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        paths.push(path);
    }
    paths.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    Ok(paths)
}

/// Đọc `registry/<name>`; thiếu file hoặc lỗi đọc là `Err` nêu đường dẫn.
pub fn registry_file(root: &Path, name: &str) -> Result<String, String> {
    let path = root.join("registry").join(name);
    fs::read_to_string(&path).map_err(|e| format!("đọc {}: {e}", path.display()))
}

/// Mọi API trong `registry/*.toml` kèm tên module (file stem), theo thứ tự file và
/// thứ tự khai báo trong file. Bỏ qua `capabilities.toml` như bản cũ; lỗi đọc/parse là `Err`.
pub fn registry_apis(root: &Path) -> Result<Vec<(String, toml::Value)>, String> {
    let mut out = Vec::new();
    for path in registry_paths(root)? {
        let Some(module) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if module == "capabilities" {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let text = registry_file(root, name)?;
        let value = text
            .parse::<toml::Value>()
            .map_err(|e| format!("parse registry/{name}: {e}"))?;
        let Some(list) = value.get("api").and_then(|v| v.as_array()) else {
            continue;
        };
        for api in list {
            out.push((module.to_string(), api.clone()));
        }
    }
    Ok(out)
}

/// Binary `flowc` do Flow tự build (bản phát hành), nếu đã có.
pub fn flowc_bin(root: &Path) -> Option<PathBuf> {
    let dir = cargo_target_dir(root);
    let candidates = [
        // `selfhost-cli` ghi vào `root/target/selfhost-cli` (không theo `target-dir` của cargo).
        root.join("target")
            .join("selfhost-cli")
            .join(format!("flowc3{EXE}")),
        dir.join("selfhost-cli").join(format!("flowc3{EXE}")),
        dir.join("release").join(format!("flow{EXE}")),
        dir.join("debug").join(format!("flow{EXE}")),
    ];
    candidates.into_iter().find(|path| path.is_file())
}

/// Compiler dùng cho **gate** (docs/examples/demos): `flowc` nếu có, ngược lại seed.
///
/// Đổi mặc định sang `flowc` để feature ngôn ngữ mới không bắt buộc sửa seed: gate chỉ cần
/// compiler mà người dùng thật sự chạy. Seed còn được canh riêng bởi gate `bootstrap-check`.
pub fn gate_compiler(root: &Path) -> PathBuf {
    flowc_bin(root).unwrap_or_else(|| flow_bin(root))
}
/// Khoá để hai tác vụ dùng chung `build/main.rs` không chạy đồng thời.
pub struct RepoLock {
    path: PathBuf,
}

impl RepoLock {
    pub fn acquire(root: &Path, task: &str) -> Result<Self, String> {
        let dir = root.join("target");
        fs::create_dir_all(&dir).map_err(|e| format!("tạo {}: {e}", dir.display()))?;
        let path = dir.join("flow-tools.lock");
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                let _ = writeln!(file, "task {task}\npid {}", std::process::id());
                Ok(Self { path })
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(format!(
                "`{task}` không chạy được: {} đang được tác vụ khác giữ. \
                 Chạy tuần tự, hoặc xoá file đó nếu chắc chắn không có tác vụ nào đang chạy.",
                path.display()
            )),
            Err(e) => Err(format!("tạo {}: {e}", path.display())),
        }
    }
}

impl Drop for RepoLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// `limit` ký tự cuối của `text` (đã trim), thêm "…" ở đầu khi bị cắt — để in lỗi dài gọn.
pub fn tail(text: &str, limit: usize) -> String {
    let trimmed = text.trim();
    let count = trimmed.chars().count();
    if count <= limit {
        return trimmed.to_string();
    }
    let rest: String = trimmed.chars().skip(count - limit).collect();
    format!("…{rest}")
}

/// Gate demo web trong Chrome headless (`game-check`, `gfx-check`): kiểm có `node`, build `demo`
/// bằng `binary` sang `--target web` với cờ `profile` (`--min-size`/`--release`) vào `target/<gate>`,
/// rồi chạy `node <script> <thư mục out> <extra...>`. Trả stdout của script khi mọi bước OK; bước nào
/// lỗi thì in `FAIL: …` và trả `None`.
pub fn browser_demo_gate(
    root: &Path,
    binary: &Path,
    gate: &str,
    demo: &str,
    profile: &str,
    script: &str,
    extra: &[&str],
) -> Option<String> {
    match exec(Path::new("node"), &["--version"], root) {
        Ok(result) if result.ok() => {}
        _ => {
            println!("FAIL: không có `node` trong PATH — gate {gate} cần node + Chrome");
            return None;
        }
    }
    if !binary.is_file() {
        println!(
            "FAIL: thiếu CLI {} — chạy `cargo build -p flow-cli` hoặc `selfhost-cli`",
            binary.display()
        );
        return None;
    }
    let out = root.join("target").join(gate);
    let _ = fs::remove_dir_all(&out);
    let out_text = out.to_string_lossy().into_owned();
    match exec(
        binary,
        &[
            "build", demo, "--target", "web", profile, "--out", &out_text,
        ],
        root,
    ) {
        Ok(result) if result.ok() => {}
        Ok(result) => {
            println!("FAIL: build {demo} lỗi\n{}", tail(&result.detail(), 1200));
            return None;
        }
        Err(e) => {
            println!("FAIL: không chạy được {}: {e}", binary.display());
            return None;
        }
    }
    let mut args = vec![script, out_text.as_str()];
    args.extend_from_slice(extra);
    match exec(Path::new("node"), &args, root) {
        Ok(result) if result.ok() => Some(result.stdout),
        Ok(result) => {
            println!("FAIL: {script}\n{}", tail(&result.detail(), 2000));
            None
        }
        Err(e) => {
            println!("FAIL: không chạy được node {script}: {e}");
            None
        }
    }
}

/// Chuẩn bị gate dùng compiler: trả `(compiler, target/<name>)`; thiếu compiler hoặc không tạo
/// được thư mục thì in `FAIL: …` và trả `None`.
pub fn gate_setup(root: &Path, name: &str) -> Option<(PathBuf, PathBuf)> {
    let compiler = gate_compiler(root);
    if !compiler.is_file() {
        println!("FAIL: thiếu compiler {}", compiler.display());
        return None;
    }
    let out_dir = root.join("target").join(name);
    if fs::create_dir_all(&out_dir).is_err() {
        println!("FAIL: không tạo được {}", out_dir.display());
        return None;
    }
    Some((compiler, out_dir))
}

/// Đường dẫn tương đối theo gốc repo để in; ngoài repo thì in nguyên.
pub fn shown_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|relative| relative.display().to_string())
        .unwrap_or_else(|_| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_keeps_suffix() {
        assert_eq!(tail("abcdef", 3), "…def");
        assert_eq!(tail("  abc \n", 10), "abc");
        assert_eq!(tail("ẩẩẩb", 2), "…ẩb");
    }

    #[test]
    fn target_dir_from_config_reads_build_target_dir() {
        assert_eq!(
            target_dir_from_config("[build]\ntarget-dir = \"E:/tmp/x\"\n").as_deref(),
            Some("E:/tmp/x")
        );
        assert_eq!(target_dir_from_config("[build]\n"), None);
        assert_eq!(target_dir_from_config("không phải toml"), None);
    }
}
