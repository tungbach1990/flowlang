//! `package` — đóng gói **một thư mục** phát hành cho người dùng cuối.
//!
//! Gốc gói chỉ có thứ người dùng cần nhìn; mọi phần nội bộ nằm trong `lib/`:
//!
//! ```text
//! dist/flow-<version>/
//!   flow.exe      # file chạy duy nhất
//!   README.md     # cách dùng
//!   docs/ specs/  # tài liệu ngôn ngữ và API (không có tài liệu phát triển nội bộ)
//!   demos/ examples/ packages/
//!   licenses/
//!   lib/          # nội bộ: runtime `flow build` liên kết vào, template web/service
//! ```
//!
//! `flow.exe` tự tìm `lib/` cạnh nó (`find_resource` trong `compiler-v3/cli/main.flow`). Có
//! `lib/crates` cũng là dấu hiệu "đang chạy bản phát hành": CLI không ghi file trung gian vào thư
//! mục người dùng. Registry đã nhúng trong binary nên không cần chép.

use std::fs;
use std::path::{Path, PathBuf};

use crate::common;

/// Thư mục con copy nguyên vào gói (đường dẫn tương đối từ repo root).
/// `packages/` có mặt vì `demos/orders-api` khai dependency vào đó.
const TREES: &[&str] = &["demos", "examples", "packages"];

/// Tài liệu cho người dùng. Danh sách **cho phép**: `docs/` còn nhiều nhật ký và bản rà soát nội bộ.
const DOCS: &[&str] = &[
    "ai-guide.md",
    "api-examples.md",
    "api-reference.md",
    "formal.md",
    "packages.md",
];

/// Spec chỉ dành cho người phát triển Flow, không đưa vào gói.
const INTERNAL_SPECS: &[&str] = &[
    "api-contract.md",
    "bootstrap-gaps.md",
    "kpi.md",
    "toolchain.md",
];

/// Template CLI cần lúc chạy: (nguồn trong repo, đích trong gói).
const TEMPLATES: &[(&str, &str)] = &[
    ("compiler-v3/cli/web", "lib/templates/web"),
    ("compiler-v3/cli/service", "lib/templates/service"),
];

/// Thư mục chứa phần nội bộ của gói.
const LIB: &str = "lib";

/// Crate runtime: chỉ `Cargo.toml` + `src/` (bỏ `target/`, test data, ...).
const CRATES: &[&str] = &["flow-core", "flow-std"];

/// License, chép vào `licenses/`.
const LICENSES: &[&str] = &["LICENSE", "THIRD-PARTY-NOTICES"];

pub fn run(root: &Path, out: Option<&Path>, skip_build: bool) -> bool {
    // Trước `preflight`: tầng `selfbuild` của `suite` dựng lại flowc3 tại chỗ.
    let given = match keep_given_binary(root, skip_build) {
        Ok(given) => given,
        Err(e) => {
            println!("FAIL: {e}");
            return false;
        }
    };
    let Some(version) = preflight(root, given.as_deref()) else {
        return false;
    };
    let Some(dest) = prepare_dest(root, out, &version) else {
        return false;
    };
    let mut c = Copier::default();
    let lib = dest.join(LIB);
    copy_crates(&mut c, root, &lib);
    copy_trees(&mut c, root, &dest);
    copy_docs(&mut c, root, &dest);
    copy_lock_and_licenses(&mut c, root, &dest);
    write_package_md(&mut c, root, &dest, &version);
    check_shipped_links(&mut c, &dest);
    copy_binary(&mut c, root, &dest, given);
    write_workspace_manifest(&mut c, root, &lib);

    if c.problems.is_empty() {
        if let Err(e) = smoke(&dest) {
            c.problems.push(format!("chạy thử gói: {e}"));
        }
    }

    if !c.problems.is_empty() {
        println!("FAIL — {} lỗi", c.problems.len());
        for problem in &c.problems {
            println!("  - {problem}");
        }
        return false;
    }

    println!(
        "OK — {} ({} tệp, {:.1} MB) — chạy `./{} --version` trong đó để kiểm",
        dest.display(),
        c.copied,
        c.bytes as f64 / (1024.0 * 1024.0),
        binary_name()
    );
    true
}

/// Người nhận gói không có repo: link markdown trong `docs/` gửi đi không được trỏ tới file chỉ có trong repo.
fn check_shipped_links(c: &mut Copier, dest: &Path) {
    for name in DOCS {
        let path = dest.join("docs").join(name);
        let Ok(text) = fs::read_to_string(&path) else {
            c.problems.push(format!("không đọc được docs/{name}"));
            continue;
        };
        for target in crate::m0::markdown_links(&text) {
            if !target.contains("://") && !dest.join("docs").join(&target).exists() {
                c.problems.push(format!(
                    "docs/{name}: link tới '{target}' không có trong gói"
                ));
            }
        }
    }
}

/// Dùng gói như người dùng: chạy `hello.flow` từ một thư mục trống ngoài repo. Hỏng nếu sai output
/// hoặc Flow để lại file nào khác trong thư mục đó (mã sinh ra phải nằm trong cache).
fn smoke(dest: &Path) -> Result<(), String> {
    let work = std::env::temp_dir().join(format!("flow-package-smoke-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|e| format!("tạo {}: {e}", work.display()))?;
    let result = smoke_in(dest, &work);
    let _ = fs::remove_dir_all(&work);
    result
}

fn smoke_in(dest: &Path, work: &Path) -> Result<(), String> {
    fs::copy(
        dest.join("examples").join("hello.flow"),
        work.join("hello.flow"),
    )
    .map_err(|e| format!("chép hello.flow: {e}"))?;
    let exe = dest
        .join(binary_name())
        .canonicalize()
        .map_err(|e| format!("tìm {}: {e}", binary_name()))?;
    let out = std::process::Command::new(exe)
        .args(["run", "hello.flow"])
        .current_dir(work)
        .env_remove("FLOW_HOME")
        // Phải qua đúng đường của người dùng: bộ dịch do gói tự tải, không phải Rust của máy dev.
        .env_remove("FLOW_TOOLCHAIN")
        .output()
        .map_err(|e| format!("không chạy được: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() || stdout.trim() != "Hello, Flow" {
        return Err(format!(
            "`flow run hello.flow` ra {stdout:?}, stderr: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let mut extra: Vec<String> = fs::read_dir(work)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| name != "hello.flow")
        .collect();
    extra.sort();
    if !extra.is_empty() {
        return Err(format!(
            "để lại file trong thư mục người dùng: {}",
            extra.join(", ")
        ));
    }
    println!("OK: chạy thử gói trong thư mục trống, không để lại file nào");
    Ok(())
}

/// Chạy gate `suite`, kiểm lock/notices và đọc version gói. `given` là binary sẽ đóng gói (nếu có sẵn): `suite` thử đúng file đó.
fn preflight(root: &Path, given: Option<&Path>) -> Option<String> {
    // Gate: không đóng gói khi bộ test chưa xanh. `FLOW_SKIP_SUITE=1` chỉ để debug và luôn in cảnh
    // báo, để không ai tưởng gói đã được kiểm.
    if std::env::var("FLOW_SKIP_SUITE").is_ok() {
        println!("CẢNH BÁO: bỏ qua `suite` (FLOW_SKIP_SUITE) — gói này chưa được kiểm.");
    } else {
        println!("=== bộ test trước khi đóng gói (`suite`)");
        if !crate::suite::run(root, None, given) {
            println!("FAIL: `suite` đỏ — không đóng gói.");
            return None;
        }
        println!();
    }
    println!("=== kiểm pin dependency + notices");
    if !crate::runtime_lock::run(root, true) || !crate::notices::run(root, true) {
        println!("FAIL: lock/notices chưa đúng — không đóng gói.");
        return None;
    }
    match package_version(root) {
        Ok(version) => Some(version),
        Err(e) => {
            println!("FAIL: {e}");
            None
        }
    }
}

/// Tính thư mục đích, xoá bản cũ nếu có và tạo thư mục mới.
fn prepare_dest(root: &Path, out: Option<&Path>, version: &str) -> Option<PathBuf> {
    let dest = out
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.join("dist"))
        .join(format!("flow-{version}"));
    if dest.exists() {
        if let Err(e) = fs::remove_dir_all(&dest) {
            println!("FAIL: xoá {}: {e}", dest.display());
            return None;
        }
    }
    if let Err(e) = fs::create_dir_all(&dest) {
        println!("FAIL: tạo {}: {e}", dest.display());
        return None;
    }
    Some(dest)
}

/// Chép hai crate runtime vào gói: `Cargo.toml`, `src/`, `assets/` và `tests/`.
fn copy_crates(c: &mut Copier, root: &Path, dest: &Path) {
    for name in CRATES {
        let from = root.join("crates").join(name);
        if !from.join("Cargo.toml").is_file() {
            c.problems.push(format!("thiếu crate {}", from.display()));
            continue;
        }
        let to = dest.join("crates").join(name);
        c.file(&from.join("Cargo.toml"), &to.join("Cargo.toml"));
        c.tree(&from.join("src"), &to.join("src"));
        // `include_str!("../assets/…")` (flow-std/obs_http) cần `assets/` cạnh `src/`.
        if from.join("assets").is_dir() {
            c.tree(&from.join("assets"), &to.join("assets"));
        }
        // Crate khai `[[test]]` trỏ vào `tests/`: thiếu thư mục đó thì cargo không parse nổi
        // manifest. Test chỉ ~70 KB nên ship luôn cho gói tự kiểm được.
        if from.join("tests").is_dir() {
            c.tree(&from.join("tests"), &to.join("tests"));
        }
    }
}

/// Chép các thư mục trong `TREES`; lỗi báo bằng tên ngắn như cũ.
fn copy_trees(c: &mut Copier, root: &Path, dest: &Path) {
    for tree in TREES {
        let from = root.join(tree);
        if !from.is_dir() {
            c.problems.push(format!("thiếu thư mục {}", from.display()));
            continue;
        }
        if let Err(e) = copy_tree(&from, &dest.join(tree), &mut c.copied, &mut c.bytes) {
            c.problems.push(format!("copy {tree}: {e}"));
        }
    }
    // `examples/files.flow` ghi file này khi chạy gate `e2e`; nó không phải ví dụ.
    let leftover = dest.join("examples").join("out.txt");
    if leftover.exists() {
        if let Err(e) = fs::remove_file(&leftover) {
            c.problems.push(format!("bỏ examples/out.txt: {e}"));
        }
    }
}

/// Chép template của CLI, tài liệu người dùng và spec (trừ `INTERNAL_SPECS`).
fn copy_docs(c: &mut Copier, root: &Path, dest: &Path) {
    for (from, to) in TEMPLATES {
        c.tree(&root.join(from), &dest.join(to));
    }
    for name in DOCS {
        c.file(&root.join("docs").join(name), &dest.join("docs").join(name));
    }
    let specs = dest.join("specs");
    c.tree(&root.join("specs"), &specs);
    for name in INTERNAL_SPECS {
        if let Err(e) = fs::remove_file(specs.join(name)) {
            c.problems.push(format!("bỏ specs/{name}: {e}"));
        }
    }
}

/// Chép `runtime.lock` + manifest mẫu cho `flow vendor` vào `lib/crates`, license vào `licenses/`.
fn copy_lock_and_licenses(c: &mut Copier, root: &Path, dest: &Path) {
    let lock = crate::runtime_lock::lock_path(root);
    let crates = dest.join(LIB).join("crates");
    if lock.is_file() {
        c.file(&lock, &crates.join("runtime.lock"));
    } else {
        c.problems.push(format!(
            "thiếu {} — chạy `cargo run -p flow-tools -- runtime-lock`",
            lock.display()
        ));
    }

    match crate::runtime_lock::vendor_manifest(root) {
        Ok(text) => {
            if let Err(e) = common::write_text(&crates.join("vendor-manifest.toml"), &text) {
                c.problems.push(format!("ghi vendor-manifest.toml: {e}"));
            }
        }
        Err(e) => c.problems.push(e),
    }

    for file in LICENSES {
        let from = root.join(file);
        if !from.is_file() {
            c.problems
                .push(format!("thiếu {} — chép vào gói bắt buộc", from.display()));
            continue;
        }
        c.file(&from, &dest.join("licenses").join(file));
    }
}

/// Ghi `README.md` của gói.
fn write_package_md(c: &mut Copier, root: &Path, dest: &Path, version: &str) {
    // Ghi hướng dẫn riêng của gói (khác README của repo).
    let stats = match package_stats(root) {
        Ok(stats) => stats,
        Err(e) => {
            c.problems.push(format!("README.md: {e}"));
            return;
        }
    };
    if let Err(e) = common::write_text(&dest.join("README.md"), &package_readme(version, &stats)) {
        c.problems.push(format!("ghi README.md: {e}"));
    }
}

/// `--skip-build`: giữ bản sao của flowc3 đang có ở target/selfhost-cli để đóng gói đúng file đó. Gói Linux
/// đưa vào file tĩnh dựng ở máy khác, bị thay bằng bản của máy này thì không chạy được trên glibc cũ.
fn keep_given_binary(root: &Path, skip_build: bool) -> Result<Option<PathBuf>, String> {
    let dir = root.join("target").join("selfhost-cli");
    let existing = dir.join(format!("flowc3{}", common::EXE));
    if !skip_build || !existing.is_file() {
        return Ok(None);
    }
    let kept = dir.join(format!("flowc3-package{}", common::EXE));
    fs::copy(&existing, &kept).map_err(|e| format!("giữ bản sao {}: {e}", existing.display()))?;
    Ok(Some(kept))
}

/// Chép binary phát hành `flowc3` vào gốc gói, build nếu cần.
fn copy_binary(c: &mut Copier, root: &Path, dest: &Path, given: Option<PathBuf>) {
    // Binary phát hành là flowc3 do Flow tự build (snapshot → flowc1 → flowc2 → flowc3).
    let flowc = given.or_else(|| crate::selfhost_cli::build_flowc3(root));
    match flowc {
        Some(binary) => match fs::copy(&binary, dest.join(binary_name())) {
            Ok(_) => {
                c.copied += 1;
                c.bytes += fs::metadata(&binary).map(|m| m.len()).unwrap_or(0);
            }
            Err(e) => c.problems.push(format!("copy flowc: {e}")),
        },
        None => c
            .problems
            .push("không build được flowc (Flow build Flow)".to_string()),
    }
}

/// Ghi `Cargo.toml` workspace tối thiểu vào `lib/`.
fn write_workspace_manifest(c: &mut Copier, root: &Path, dest: &Path) {
    // Workspace tối thiểu: `flow-core`/`flow-std` kế thừa `version`/`edition`/`license` từ
    // `[workspace.package]`, nên ngoài repo chúng không parse được nếu thiếu file này.
    match workspace_manifest(root) {
        Ok(text) => {
            if let Err(e) = common::write_text(&dest.join("Cargo.toml"), &text) {
                c.problems.push(format!("ghi Cargo.toml: {e}"));
            }
        }
        Err(e) => c.problems.push(e),
    }
}

/// `Cargo.toml` tối thiểu của gói: chỉ hai crate runtime + `[workspace.package]` chép từ repo.
///
/// Không chép `Cargo.lock` của repo: lock đó mô tả cả workspace dev (flow-cli, flow-tools…),
/// đem sang gói 2 thành viên chỉ gây lệch. Gói ship `lib/crates/runtime.lock` (chỉ flow-core +
/// flow-std); `flowc` chép file đó thành `Cargo.lock` của project sinh ra.
fn workspace_manifest(root: &Path) -> Result<String, String> {
    let manifest = root.join("Cargo.toml");
    let text =
        common::read_text(&manifest).map_err(|e| format!("đọc {}: {e}", manifest.display()))?;
    let mut package_section: Vec<String> = Vec::new();
    let mut deps_section: Vec<String> = Vec::new();
    let mut section = "";
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            section = trimmed;
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        match section {
            "[workspace.package]" => package_section.push(trimmed.to_string()),
            "[workspace.dependencies]" => {
                // Chỉ giữ dependency `path = "crates/..."` có thật trong gói: crate runtime
                // kế thừa `flow-core = { workspace = true }`; flow-compiler/flow-tools không
                // nằm trong gói nên phải bỏ.
                if let Some(at) = trimmed.find("path = \"") {
                    let rest = &trimmed[at + "path = \"".len()..];
                    if let Some(end) = rest.find('"') {
                        // Chỉ dependency trỏ vào crate **có trong gói**.
                        let shipped = rest[..end]
                            .rsplit('/')
                            .next()
                            .map(|name| CRATES.contains(&name))
                            .unwrap_or(false);
                        if shipped {
                            deps_section.push(trimmed.to_string());
                        }
                    }
                } else {
                    deps_section.push(trimmed.to_string());
                }
            }
            _ => {}
        }
    }
    if package_section.is_empty() {
        return Err(format!(
            "không thấy [workspace.package] trong {}",
            manifest.display()
        ));
    }
    let mut out = String::new();
    out.push_str(
        "# Sinh bởi `flow-tools package` — workspace tối thiểu để hai crate runtime build được.\n",
    );
    out.push_str("[workspace]\n");
    out.push_str("members = [\"crates/flow-core\", \"crates/flow-std\"]\n");
    out.push_str("resolver = \"2\"\n\n");
    out.push_str("[workspace.package]\n");
    for line in &package_section {
        out.push_str(line);
        out.push('\n');
    }
    if !deps_section.is_empty() {
        out.push_str("\n[workspace.dependencies]\n");
        for line in &deps_section {
            out.push_str(line);
            out.push('\n');
        }
    }
    Ok(out)
}
fn binary_name() -> &'static str {
    if cfg!(windows) {
        "flow.exe"
    } else {
        "flow"
    }
}

/// Version lấy từ `crates/flow-cli/Cargo.toml` (`version = "x.y.z"`).
fn package_version(root: &Path) -> Result<String, String> {
    // `crates/flow-cli/Cargo.toml` ghi `version.workspace = true`, nên số thật nằm ở
    // `[workspace.package]` của Cargo.toml gốc. Đọc thẳng chỗ đó.
    let manifest = root.join("Cargo.toml");
    let text =
        common::read_text(&manifest).map_err(|e| format!("đọc {}: {e}", manifest.display()))?;
    let mut in_section = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_section = line == "[workspace.package]";
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some(rest) = line.strip_prefix("version") {
            let rest = rest.trim_start_matches(' ').trim_start_matches('=').trim();
            let value = rest.trim_matches('"');
            if !value.is_empty() {
                return Ok(value.to_string());
            }
        }
    }
    Err(format!(
        "không thấy version trong [workspace.package] của {}",
        manifest.display()
    ))
}
/// Số thật cho README của gói (P6): đếm từ registry/docs/demos thay vì viết cứng.
fn package_stats(root: &Path) -> Result<PackageStats, String> {
    let apis = common::registry_apis(root)?.len();
    let api_examples = fs::read_to_string(root.join("docs").join("api-examples.md"))
        .map(|text| text.lines().filter(|line| line.starts_with("## ")).count())
        .unwrap_or(0);
    let demos = fs::read_dir(root.join("demos"))
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().join("main.flow").is_file())
                .count()
        })
        .unwrap_or(0);
    let examples = fs::read_dir(root.join("examples"))
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().extension().and_then(|e| e.to_str()) == Some("flow"))
                .count()
        })
        .unwrap_or(0);
    Ok(PackageStats {
        apis,
        api_examples,
        demos,
        examples,
    })
}

/// Bộ đếm và danh sách lỗi khi chép vào gói; lỗi được gom lại để báo một lần cuối `run`.
#[derive(Default)]
struct Copier {
    copied: usize,
    bytes: u64,
    problems: Vec<String>,
}

impl Copier {
    /// Chép một tệp, gom lỗi vào `problems`.
    fn file(&mut self, from: &Path, to: &Path) {
        if let Some(parent) = to.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                self.problems.push(format!("tạo {}: {e}", parent.display()));
                return;
            }
        }
        match fs::copy(from, to) {
            Ok(_) => {
                self.copied += 1;
                self.bytes += fs::metadata(from).map(|m| m.len()).unwrap_or(0);
            }
            Err(e) => self.problems.push(format!("copy {}: {e}", from.display())),
        }
    }

    /// Chép cây thư mục, gom lỗi vào `problems`.
    fn tree(&mut self, from: &Path, to: &Path) {
        if let Err(e) = copy_tree(from, to, &mut self.copied, &mut self.bytes) {
            self.problems.push(format!("copy {}: {e}", from.display()));
        }
    }
}

fn copy_tree(from: &Path, to: &Path, copied: &mut usize, bytes: &mut u64) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)?.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let target = to.join(&name);
        if path.is_dir() {
            // Không chép artifact build: `demos/<x>/target` từng làm gói phình 772 MB.
            let skip = matches!(
                name.to_string_lossy().as_ref(),
                "target" | "build" | ".git" | "node_modules"
            );
            if skip {
                continue;
            }
            copy_tree(&path, &target, copied, bytes)?;
        } else if path.is_file() {
            fs::copy(&path, &target)?;
            *copied += 1;
            *bytes += fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        }
    }
    Ok(())
}

struct PackageStats {
    apis: usize,
    api_examples: usize,
    demos: usize,
    examples: usize,
}

/// Phần README khác nhau giữa hai nền.
struct Platform {
    start: &'static str,
    app: &'static str,
    needs: &'static str,
    first_run: &'static str,
    app_note: &'static str,
    missing: &'static str,
}

impl Platform {
    fn current() -> Platform {
        if cfg!(windows) {
            Platform {
                start: "Giải nén cả thư mục vào chỗ bạn muốn rồi chạy `flow.exe`. Muốn gõ `flow` ở mọi nơi thì thêm thư mục này\nvào `PATH`.",
                app: "xin-chao.exe",
                needs: "Không cần cài gì.",
                first_run: "khoảng 230 MB, chừng một phút, chiếm 1,5 GB đĩa",
                app_note: "",
                missing: "",
            }
        } else {
            Platform {
                start: "Dành cho Linux x64. Giải nén cả thư mục vào chỗ bạn muốn (ví dụ `~/.local/share`), rồi thêm thư mục đó vào\n`PATH`, hoặc tạo lối tắt: `ln -s \"$PWD/flow\" ~/.local/bin/flow`.",
                app: "xin-chao",
                needs: "`curl` và trình biên dịch C của hệ thống: `sudo apt install curl build-essential` (Debian, Ubuntu) hoặc\n`sudo dnf install curl gcc` (Fedora, RHEL). Alpine và các bản dùng musl chưa chạy được `flow build`.",
                first_run: "khoảng 145 MB",
                app_note: " Máy đó cần glibc\nbằng hoặc mới hơn máy build.",
                missing: "| `E5001` cần `cc` hoặc `curl` | cài hai gói ở mục \"Cần cài thêm gì\" |\n",
            }
        }
    }
}

fn package_readme(version: &str, stats: &PackageStats) -> String {
    let apis = stats.apis;
    let api_examples = stats.api_examples;
    let demos = stats.demos;
    let examples = stats.examples;
    let exe = binary_name();
    let Platform {
        start,
        app,
        needs,
        first_run,
        app_note,
        missing,
    } = Platform::current();
    format!(
        r#"# Flow {version}

{start}

```bash
flow init --name xin-chao          # tạo project mới
flow check src/main.flow           # kiểm lỗi, chạy được ngay
flow run src/main.flow             # dịch rồi chạy
flow test                          # chạy tests/, rồi tự sinh ca thử cho hàm có requires/ensures
flow build src/main.flow --release --out {app}
flow add <nguồn>                   # thêm package từ git hoặc thư mục
flow doc <tên>                     # xem phần pub của package
flow init --package                # tạo khung package mới
```

## Dùng AI để viết code Flow

Cho AI đọc `docs/ai-guide.md` trước khi viết (hoặc dán kết quả của `flow ai context`). Trong đó mục 7 là **bắt buộc**: AI
phải ghi `requires`/`ensures` cho hàm tính toán và chạy `flow test` tới khi xanh rồi mới báo xong.

## Cần cài thêm gì

{needs} Lần `flow run`/`flow build` đầu tiên, Flow tự tải bộ dịch mã máy đúng phiên bản của nó ({first_run},
cần mạng) vào thư mục riêng; không đụng tới công cụ có sẵn trên máy. Các lần sau không tải lại. `flow check`,
`flow fmt`, `flow api` chạy được ngay cả khi chưa tải.

File chạy tạo ra bởi `flow build` gửi cho người khác dùng được, máy họ không cần Flow.{app_note}

## Trong gói có gì

| Đường dẫn | Nội dung |
|---|---|
| `{exe}` | chương trình Flow |
| `docs/ai-guide.md` | hướng dẫn viết code Flow: cú pháp, bảng "muốn X viết Y", lỗi hay mắc |
| `docs/formal.md` | kiểm chứng code: `requires`/`ensures`, test tự sinh của `flow test`, mẫu theo loại hàm |
| `docs/api-reference.md` | {apis} API: chữ ký, tham số mặc định, quyền cần cấp, mã lỗi |
| `docs/api-examples.md` | ví dụ cho từng API ({api_examples} mục) |
| `docs/packages.md` | hướng dẫn dùng, viết và phát hành package Flow |
| `specs/` | đặc tả chi tiết: ngôn ngữ, kiểu, mã lỗi, quyền |
| `demos/`, `examples/` | {demos} sản phẩm mẫu và {examples} ví dụ ngắn |
| `packages/` | thư viện mẫu viết bằng Flow (`demos/orders-api` dùng chúng) |
| `licenses/` | giấy phép của Flow (MIT) và của thư viện bên thứ ba |
| `lib/` | phần bên trong của Flow. Không cần mở, nhưng **đừng xoá** |

## Lỗi hay gặp

| Triệu chứng | Cách xử lý |
|---|---|
| `E5001` không tải được | kiểm tra mạng; sau proxy thì đặt biến `HTTPS_PROXY`, rồi chạy lại |
{missing}| `E5001` bộ cài thiếu `lib` | `{exe}` bị chép riêng khỏi gói: giải nén lại cả thư mục |
| `E2007` không tìm thấy module | sai tên sau `use`; danh sách module ở `docs/ai-guide.md` |
| `E3001` thiếu quyền | thêm quyền vào `[permissions]` trong `Flow.toml` (`specs/capabilities.md`) |
| `E2015` | API chỉ có trên nền khác (`specs/platform.md`) |

Dịch khi không có mạng: chạy `flow vendor` một lần lúc có mạng, làm theo phần nó in ra, sau đó dùng
`flow build --offline`. Xem và dọn bộ nhớ đệm của phiên bản cũ: `flow cache size`,
`flow cache clean`.
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `toolchain.flow` ghim phiên bản riêng (nó chạy ở máy không có repo) nên phải khớp nguồn gốc.
    #[test]
    fn pinned_toolchain_matches_repo() {
        let root = crate::common::repo_root();
        let read = |path: &str| fs::read_to_string(root.join(path)).expect(path);
        let source = read("compiler-v3/cli/toolchain.flow");
        let pinned = |name: &str| -> String {
            let body = source
                .split(&format!("fn {name}() -> string {{"))
                .nth(1)
                .expect(name);
            body.split('"').nth(1).expect(name).to_string()
        };
        assert!(
            read("rust-toolchain.toml")
                .contains(&format!("channel = \"{}\"", pinned("rust_version"))),
            "rust_version() lệch rust-toolchain.toml"
        );
        let bindgen = pinned("bindgen_version");
        let lock = read("crates/runtime.lock").replace("\r\n", "\n");
        assert!(
            lock.contains(&format!("name = \"wasm-bindgen\"\nversion = \"{bindgen}\"")),
            "bindgen_version() lệch crates/runtime.lock"
        );
        assert!(source.contains(&format!("download/{bindgen}/wasm-bindgen-{bindgen}-")));
    }

    #[test]
    fn version_is_parsed_from_manifest() {
        let root = common::repo_root();
        let version = package_version(&root).expect("đọc được version");
        assert!(!version.is_empty(), "version rỗng");
        assert!(version.starts_with(char::is_numeric), "version: {version}");
    }
}
