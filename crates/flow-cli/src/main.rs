//! CLI của Flow.
//!
//! flow check [--json] <file>
//! flow emit --rust <file>
//! flow build [--release] [--min-size] [--offline] [--out <path>] <file>
//! flow run <file>
//! flow inspect [--json] [--fail-on-destructive] <file>
//! flow diff [--json] <before> <after>
//! flow ai context <modules...> [--json]
//! flow api list | show <id>
//! flow init [--name <name>]
//! flow test [--cases <n>] [--seed <n>]
//! flow vendor [--out <dir>]

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
// Lý do: panic trong thư viện là lỗi của thư viện, không phải của người dùng.
// Chỗ nào buộc phải panic thì ghi `#[allow(clippy::expect_used)]` + giải thích ngay đó.
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use clap::{Parser, Subcommand};

mod registry;

/// Chuỗi của `flow --version`: phiên bản + **commit, tác giả, ngày** để người nhận
/// một `flow.exe` rời biết ngay bản đó cũ hay mới (`build.rs` nhúng lúc biên dịch).
const VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (",
    env!("FLOW_GIT_COMMIT"),
    " · ",
    env!("FLOW_GIT_AUTHOR"),
    " · ",
    env!("FLOW_GIT_DATE"),
    ")",
);

#[derive(Parser)]
#[command(
    name = "flow",
    version = VERSION,
    about = "Flow — ngôn ngữ automation cho AI viết, engine Rust thực thi"
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Build sẵn runtime vào target dùng chung để lần `flow build` đầu không trả giá cold
    Setup,
    /// Parse + kiểm tra kiểu, không sinh binary
    Check {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// In Rust source hoặc IR đã resolve
    Emit {
        file: PathBuf,
        #[arg(long)]
        rust: bool,
        /// In IR text (chuẩn hoá, deterministic) thay cho Rust
        #[arg(long)]
        ir: bool,
    },
    /// Sinh Rust rồi gọi cargo để tạo binary
    Build {
        file: PathBuf,
        #[arg(long)]
        release: bool,
        /// Tối ưu dung lượng (opt-level=z, LTO, strip, panic=abort)
        #[arg(long = "min-size")]
        min_size: bool,
        #[arg(long)]
        out: Option<PathBuf>,
        /// Không build, chỉ in Rust source
        #[arg(long = "emit-rust")]
        emit_rust: bool,
        /// Không cho cargo ra mạng (dùng sau `flow vendor`)
        #[arg(long)]
        offline: bool,
        /// Binary giao diện: không mở console; lỗi không bắt hiện hộp thoại
        #[arg(long)]
        gui: bool,
        /// Nền đích: `host` (mặc định) hoặc `web` (wasm32 + wasm-bindgen)
        #[arg(long, default_value = "host")]
        target: String,
    },
    /// Phân tích tác động tĩnh (capability, thao tác phá hủy, unknowns)
    Inspect {
        file: PathBuf,
        #[arg(long)]
        json: bool,
        /// Thoát 1 nếu có thao tác phá hủy (dùng được trong CI)
        #[arg(long = "fail-on-destructive")]
        fail_on_destructive: bool,
    },
    /// Văn bản nén về ngôn ngữ + API cho LLM
    Ai {
        /// Module cần lấy (mặc định: core)
        modules: Vec<String>,
        #[arg(long)]
        json: bool,
    },
    /// So hai phiên bản, gắn nhãn risk
    Diff {
        before: PathBuf,
        after: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Format file tại chỗ (chuẩn hoá thụt lề, giữ nguyên comment)
    Fmt {
        file: PathBuf,
        /// Chỉ kiểm tra; exit 1 nếu file cần format
        #[arg(long)]
        check: bool,
    },
    /// Build rồi chạy, trả exit code của chương trình
    Run {
        file: PathBuf,
        #[arg(long)]
        release: bool,
        /// Chạy đúng một job rồi thoát (bỏ qua main). Xem specs/language.md §6.
        #[arg(long)]
        job: Option<String>,
        /// Build ở chế độ giao diện (không console) rồi chạy
        #[arg(long)]
        gui: bool,
        /// In dòng span của từng API ra stderr (mặc định tắt; xem specs/observability.md §1)
        #[arg(long)]
        trace: bool,
        /// Không cho cargo ra mạng khi build (dùng sau `flow vendor`)
        #[arg(long)]
        offline: bool,
        /// Tham số truyền cho chương trình (sau `--`); chương trình đọc bằng `os.args()`
        #[arg(last = true)]
        args: Vec<String>,
    },
    /// Tra registry API (source of truth)
    Api {
        #[command(subcommand)]
        action: ApiCmd,
    },
    /// Tạo project trong thư mục hiện tại
    Init {
        /// Kèm mẫu service: job định kỳ + systemd unit + GitHub Actions deploy
        #[arg(long)]
        service: bool,
        /// Tên project (mặc định: tên thư mục hiện tại)
        #[arg(long)]
        name: Option<String>,
    },
    /// Chạy tests/**/*.flow (so stdout với *.out cùng thư mục), rồi property test cho hàm có requires/ensures
    Test {
        /// Số ca property test mỗi hàm (mặc định 200)
        #[arg(long)]
        cases: Option<String>,
        /// Seed sinh đầu vào (mặc định 1)
        #[arg(long)]
        seed: Option<String>,
    },
    /// Vendor dependency vào ~/.flow/vendor để build offline
    Vendor {
        /// Thư mục đích (mặc định ~/.flow/vendor)
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum ApiCmd {
    /// Liệt kê toàn bộ API theo module
    List,
    /// In chi tiết một API
    Show { id: String },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli.command) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("flow: {message}");
            ExitCode::from(2)
        }
    }
}

fn run(cmd: Cmd) -> Result<ExitCode, String> {
    match cmd {
        Cmd::Setup => run_setup(),
        Cmd::Check { file, json } => check(&file, json),
        Cmd::Emit { file, rust, ir } => emit(&file, rust, ir),
        Cmd::Build {
            file,
            release,
            min_size,
            out,
            emit_rust,
            offline,
            gui,
            target,
        } => build(
            &file, release, min_size, out, emit_rust, offline, gui, &target,
        ),
        Cmd::Inspect {
            file,
            json,
            fail_on_destructive,
        } => inspect(&file, json, fail_on_destructive),
        Cmd::Ai { modules, json } => ai_context(&modules, json),
        Cmd::Diff {
            before,
            after,
            json,
        } => diff_files(&before, &after, json),
        Cmd::Fmt { file, check } => fmt_file(&file, check),
        Cmd::Run {
            file,
            release,
            job,
            gui,
            trace,
            offline,
            args,
        } => run_program(&file, release, job.as_deref(), gui, trace, offline, &args),
        Cmd::Api { action } => api(action),
        Cmd::Init { name, service } => init_project(name, service),
        Cmd::Test { cases, seed } => run_tests(cases, seed),
        Cmd::Vendor { out } => vendor(out),
    }
}

/// Nền đích của `flow build`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Host,
    Web,
}

impl Target {
    fn parse(text: &str) -> Result<Target, String> {
        match text {
            "host" => Ok(Target::Host),
            "web" | "wasm32" => Ok(Target::Web),
            other => Err(format!("--target {other:?} không hợp lệ (chọn: host, web)")),
        }
    }
}

fn check(file: &Path, json: bool) -> Result<ExitCode, String> {
    // `flowc check` là đường duy nhất (P1.4); manifest do parser của flowc kiểm.
    let flowc = require_flowc()?;
    let code = run_flowc_check(&flowc, file, json)
        .ok_or_else(|| "flowc check lỗi (xem stderr)".to_string())?;
    if code != ExitCode::SUCCESS {
        return Ok(code);
    }
    if !json {
        warn_unused_capabilities(file, &flowc);
    }
    Ok(ExitCode::SUCCESS)
}

fn emit(file: &Path, _rust: bool, ir: bool) -> Result<ExitCode, String> {
    if ir {
        // IR của `flowc` giờ **chi tiết như seed** (biểu thức đầy đủ) và khớp byte 38/55 chương
        // trình; phần lệch còn lại chỉ ở thân job (seed chèn `?` khi hạ job thành fn). Đủ để
        // `flow emit --ir` đi qua `flowc` (P1.4) — specs/bootstrap-gaps.md.
        let flowc = require_flowc()?;
        let text = run_flowc_ir(&flowc, file)
            .ok_or_else(|| "flowc emit --ir lỗi (xem stderr)".to_string())?;
        print!("{text}");
        return Ok(ExitCode::SUCCESS);
    }
    match compile_rust(file, false)? {
        Some(rust) => {
            print!("{rust}");
            Ok(ExitCode::SUCCESS)
        }
        None => Ok(ExitCode::from(1)),
    }
}

/// Compile một project; in chẩn đoán và trả Rust source (None nếu có lỗi).
fn compile_rust(file: &Path, gui: bool) -> Result<Option<String>, String> {
    compile_rust_target(file, gui, false)
}

/// Như [`compile_rust`] nhưng chỉ rõ nền đích (wasm ⇒ `parallel` tuần tự).
fn compile_rust_target(file: &Path, gui: bool, wasm: bool) -> Result<Option<String>, String> {
    // Manifest do `flowc` kiểm (permissions/limits/observability).
    // `flowc` là đường **duy nhất** phát Rust (P1.4). Không còn nhánh seed: nếu flowc hỏng thì báo lỗi
    // rõ ràng thay vì âm thầm đổi compiler.
    let flowc = require_flowc()?;
    if let Some(rust) = compile_with_flowc_flag(&flowc, file, gui, wasm, None)? {
        return Ok(Some(rust));
    }
    Err("flowc không phát được Rust (xem stderr phía trên)".to_string())
}

fn ai_context(modules: &[String], json: bool) -> Result<ExitCode, String> {
    // `flowc ai` (P1.4) cho cả text và `--json` (cùng định dạng).
    if let Some(flowc) = flowc_binary() {
        let mut command = std::process::Command::new(&flowc);
        command.arg("ai");
        if !json {
            command.arg("context");
        }
        if json {
            command.arg("--json");
        }
        for module in modules {
            if module != "context" {
                command.arg(module);
            }
        }
        if let Ok(output) = command.output() {
            if output.status.success() {
                print!("{}", String::from_utf8_lossy(&output.stdout));
                return Ok(ExitCode::SUCCESS);
            }
        }
    }
    // `flow ai context fs log`: từ "context" là hình thức, phần còn lại là module.
    Err("cần `flowc` (compiler self-host) cho `flow ai`".to_string())
}

fn fmt_file(file: &Path, check: bool) -> Result<ExitCode, String> {
    // `flowc fmt` (P1.4) có cùng định dạng; dùng nó khi có.
    if let Some(flowc) = flowc_binary() {
        let mut command = std::process::Command::new(&flowc);
        command.arg("fmt").arg(file);
        if check {
            command.arg("--check");
        }
        if let Ok(output) = command.output() {
            print!("{}", String::from_utf8_lossy(&output.stdout));
            eprint!("{}", String::from_utf8_lossy(&output.stderr));
            return Ok(if output.status.success() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            });
        }
    }
    Err("cần `flowc` (compiler self-host) cho `flow fmt`".to_string())
}

fn diff_files(before: &Path, after: &Path, json: bool) -> Result<ExitCode, String> {
    // `flowc` là đường duy nhất (P1.4): cùng hình dạng JSON `{risk, changes}`.
    let flowc = require_flowc()?;
    run_flowc_diff(&flowc, before, after, json)
        .ok_or_else(|| "flowc diff lỗi (xem stderr)".to_string())
}

fn inspect(entry: &Path, json: bool, fail_on_destructive: bool) -> Result<ExitCode, String> {
    // `flowc` là đường duy nhất (P1.4).
    let flowc = require_flowc()?;
    run_flowc_inspect(&flowc, entry, json, fail_on_destructive)
        .ok_or_else(|| "flowc inspect lỗi (xem stderr)".to_string())
}

#[allow(clippy::too_many_arguments)]
fn build(
    file: &Path,
    release: bool,
    min_size: bool,
    out: Option<PathBuf>,
    emit_rust: bool,
    offline: bool,
    gui: bool,
    target_name: &str,
) -> Result<ExitCode, String> {
    let _ = &target_name;
    let target = Target::parse(target_name)?;
    if emit_rust {
        return emit(file, true, false);
    }
    if target == Target::Web {
        return build_web(file, release, min_size, offline, gui, out);
    }

    let stem = sanitize_name(file.file_stem().and_then(|s| s.to_str()).unwrap_or("main"));
    let target = out.unwrap_or_else(|| default_binary(&stem));
    if build_to(file, release, min_size, offline, gui, &target)? {
        println!("{}", target.display());
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::from(1))
    }
}

fn default_binary(stem: &str) -> PathBuf {
    PathBuf::from("target")
        .join("flow-out")
        .join(stem)
        .with_extension(if cfg!(windows) { "exe" } else { "" })
}

/// Build web do `flowc build --target web` làm trọn (kể cả tải wasm-bindgen); `flow-cli` chỉ kiểm
/// manifest và chuyển cờ.
fn build_web(
    file: &Path,
    release: bool,
    min_size: bool,
    offline: bool,
    gui: bool,
    out: Option<PathBuf>,
) -> Result<ExitCode, String> {
    let flowc = require_flowc()?;
    let mut command = Command::new(flowc);
    command.arg("build").arg(file).args(["--target", "web"]);
    if let Some(out) = out {
        command.arg("--out").arg(out);
    }
    if release {
        command.arg("--release");
    }
    if min_size {
        command.arg("--min-size");
    }
    if offline {
        command.arg("--offline");
    }
    if gui {
        command.arg("--gui");
    }
    let status = command
        .status()
        .map_err(|e| format!("không chạy được flowc build web: {e}"))?;
    if !status.success() {
        eprintln!("flow: E5003 build wasm thất bại");
        return Ok(ExitCode::from(1));
    }
    Ok(ExitCode::SUCCESS)
}

/// Build host do **`flowc`** làm trọn (manifest, cargo, copy binary); `flow-cli` chỉ kiểm
/// manifest và chuyển cờ. `Ok(false)` = lỗi đã in.
fn build_to(
    file: &Path,
    release: bool,
    min_size: bool,
    offline: bool,
    gui: bool,
    target: &Path,
) -> Result<bool, String> {
    let flowc = require_flowc()?;
    let mut command = Command::new(flowc);
    command.arg("build").arg(file).arg("--out").arg(target);
    if release {
        command.arg("--release");
    }
    if min_size {
        command.arg("--min-size");
    }
    if offline {
        command.arg("--offline");
    }
    if gui {
        command.arg("--gui");
    }
    let status = command
        .status()
        .map_err(|e| format!("không chạy được flowc build: {e}"))?;
    if !status.success() {
        eprintln!("flow: E5003 build Rust thất bại");
        return Ok(false);
    }
    Ok(true)
}

fn run_program(
    file: &Path,
    release: bool,
    job: Option<&str>,
    gui: bool,
    trace: bool,
    offline: bool,
    args: &[String],
) -> Result<ExitCode, String> {
    let build_out = build(file, release, false, None, false, offline, gui, "host")?;
    if build_out != ExitCode::SUCCESS {
        return Ok(build_out);
    }

    let stem = sanitize_name(file.file_stem().and_then(|s| s.to_str()).unwrap_or("main"));
    let binary = default_binary(&stem);

    let mut command = Command::new(&binary);
    command.args(args);
    if trace {
        // Span là tuỳ chọn (mặc định tắt) — bật đúng cho lần chạy này.
        command.env("FLOW_OBS", "stderr");
    }
    if let Some(job) = job {
        // Binary đọc biến này để chạy đúng một job (xem codegen `job__`).
        command.env("FLOW_JOB", job);
    }
    let status = command
        .status()
        .map_err(|e| format!("không chạy được {}: {e}", binary.display()))?;

    Ok(ExitCode::from(status.code().unwrap_or(1) as u8))
}

fn api(action: ApiCmd) -> Result<ExitCode, String> {
    match action {
        ApiCmd::List => api_list(),
        ApiCmd::Show { id } => api_show(&id),
    }
}

fn api_list() -> Result<ExitCode, String> {
    let apis = registry::load_all();
    if apis.is_empty() {
        return Err("không đọc được registry/*.toml".to_string());
    }

    let mut current = String::new();
    for api in &apis {
        let module = api.id.rsplit_once('.').map(|(m, _)| m).unwrap_or("");
        if module != current {
            current = module.to_string();
            println!("{module}");
        }
        println!("  {}", registry::signature(api));
    }
    Ok(ExitCode::SUCCESS)
}

fn api_show(id: &str) -> Result<ExitCode, String> {
    let Some(api) = registry::find(id) else {
        return Err(format!("API '{id}' không có trong registry"));
    };

    println!("{}", api.id);
    println!("  rust: {}", api.rust);
    println!("  {}", api.description);
    println!("  signature: {}", registry::signature(&api));
    let caps = if api.capabilities.is_empty() {
        "(không cần)".to_string()
    } else {
        api.capabilities.join(", ")
    };
    println!("  capabilities: {caps}");
    if api.destructive {
        println!("  destructive: true");
    }
    if !api.params.is_empty() {
        println!("  params:");
        for param in &api.params {
            let note = match (&param.default, param.required) {
                (Some(default), _) => format!(" (mặc định: {default})"),
                (None, false) => " (không bắt buộc)".to_string(),
                (None, true) => String::new(),
            };
            println!("    {}: {}{note}", param.name, param.ty);
        }
    }
    println!("  returns: {}", api.returns);
    if !api.errors.is_empty() {
        println!("  errors: {}", api.errors.join(", "));
    }
    Ok(ExitCode::SUCCESS)
}

/// `flow init` giao cho `flowc init`; lỗi vẫn exit 2 như CLI cũ (không ghi đè).
fn init_project(name: Option<String>, service: bool) -> Result<ExitCode, String> {
    let flowc = require_flowc()?;
    let mut command = Command::new(flowc);
    command.arg("init");
    if let Some(name) = name {
        command.arg("--name").arg(name);
    }
    if service {
        command.arg("--service");
    }
    let status = command
        .status()
        .map_err(|e| format!("không chạy được flowc init: {e}"))?;
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(2)
    })
}
/// `flow test` giao cho `flowc test`: file trong `tests/`, rồi contract (docs/formal.md §4).
fn run_tests(cases: Option<String>, seed: Option<String>) -> Result<ExitCode, String> {
    let flowc = require_flowc()?;
    let mut command = Command::new(flowc);
    command.arg("test");
    for (flag, value) in [("--cases", cases), ("--seed", seed)] {
        if let Some(value) = value {
            command.arg(flag).arg(value);
        }
    }
    let status = command
        .status()
        .map_err(|e| format!("không chạy được flowc test: {e}"))?;
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

/// `flow vendor` giao cho `flowc vendor` (cargo vendor + config).
fn vendor(out: Option<PathBuf>) -> Result<ExitCode, String> {
    let flowc = require_flowc()?;
    let mut command = Command::new(flowc);
    command.arg("vendor");
    if let Some(out) = out {
        command.arg("--out").arg(out);
    }
    let status = command
        .status()
        .map_err(|e| format!("không chạy được flowc vendor: {e}"))?;
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}
fn sanitize_name(raw: &str) -> String {
    let mut name: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if name.is_empty()
        || name
            .chars()
            .next()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(true)
    {
        name.insert(0, 'f');
    }
    name
}

/// `flow setup`: build một chương trình tối thiểu vào target dùng chung để runtime (flow-core,
/// flow-std) nằm sẵn — lần `flow build` đầu không trả giá cold (specs/toolchain.md §6).
fn run_setup() -> Result<ExitCode, String> {
    let dir = std::env::temp_dir().join(format!("flow-setup-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("tạo {}: {e}", dir.display()))?;
    let file = dir.join("warm.flow");
    std::fs::write(&file, "print(\"warm\")\n")
        .map_err(|e| format!("ghi {}: {e}", file.display()))?;
    let out = dir.join(if cfg!(windows) { "warm.exe" } else { "warm" });
    let built = build_to(&file, false, false, false, false, &out)?;
    let _ = std::fs::remove_dir_all(&dir);
    if !built {
        return Err("warm build thất bại".to_string());
    }
    println!("runtime đã build sẵn");
    Ok(ExitCode::SUCCESS)
}
/// Đường dẫn `flowc` (compiler self-host) nếu có: `FLOWC` → `target/selfhost-cli/flowc3`.
fn flowc_binary() -> Option<std::path::PathBuf> {
    if let Ok(path) = std::env::var("FLOWC") {
        let candidate = std::path::PathBuf::from(path);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let exe = if cfg!(windows) {
        "flowc3.exe"
    } else {
        "flowc3"
    };
    let fallback = if cfg!(windows) { "flowc.exe" } else { "flowc" };
    // Tìm theo thư mục hiện tại **và** theo gốc repo (test chạy với cwd khác nhau).
    let mut roots: Vec<std::path::PathBuf> = vec![std::path::PathBuf::from(".")];
    let manifest = registry::dev_manifest_dir();
    if let Some(root) = manifest.parent().and_then(|p| p.parent()) {
        roots.push(root.to_path_buf());
    }
    for root in roots {
        for name in [exe, fallback] {
            let candidate = root.join("target").join("selfhost-cli").join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Capability mà chương trình dùng, hỏi `flowc caps` (mỗi dòng một cái). `None` = không dùng được.
fn flowc_caps(flowc: &std::path::Path, file: &Path) -> Option<Vec<String>> {
    let output = std::process::Command::new(flowc)
        .arg("caps")
        .arg(file)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let caps: Vec<String> = text
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    Some(caps)
}

/// Dòng capability được cấp do `flowc grants` in ra.
fn flowc_grants(flowc: &std::path::Path, file: &Path) -> Option<Vec<String>> {
    let output = std::process::Command::new(flowc)
        .arg("grants")
        .arg(file)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty())
            .collect(),
    )
}

/// IR do `flowc emit --ir` in ra. `None` = rơi về seed.
fn run_flowc_ir(flowc: &std::path::Path, file: &Path) -> Option<String> {
    let output = std::process::Command::new(flowc)
        .args(["emit", "--ir"])
        .arg(file)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    if text.trim().is_empty() {
        return None;
    }
    Some(text)
}

/// Chạy `flowc inspect` và chuyển nguyên output/mã thoát. `None` = không dùng được (rơi về seed).
fn run_flowc_inspect(
    flowc: &std::path::Path,
    entry: &Path,
    json: bool,
    fail_on_destructive: bool,
) -> Option<ExitCode> {
    let mut command = std::process::Command::new(flowc);
    command.arg("inspect").arg(entry);
    if json {
        command.arg("--json");
    }
    if fail_on_destructive {
        command.arg("--fail-on-destructive");
    }
    let output = command.output().ok()?;
    print!("{}", String::from_utf8_lossy(&output.stdout));
    eprint!("{}", String::from_utf8_lossy(&output.stderr));
    // `flowc` trả 1 khi có API phá huỷ (đúng ngữ nghĩa `--fail-on-destructive`) hoặc khi lỗi.
    Some(if output.status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

/// Chạy `flowc diff` và chuyển nguyên output/mã thoát. `None` = không dùng được (rơi về seed).
fn run_flowc_diff(
    flowc: &std::path::Path,
    before: &Path,
    after: &Path,
    json: bool,
) -> Option<ExitCode> {
    let mut command = std::process::Command::new(flowc);
    command.arg("diff").arg(before).arg(after);
    if json {
        command.arg("--json");
    }
    let output = command.output().ok()?;
    print!("{}", String::from_utf8_lossy(&output.stdout));
    eprint!("{}", String::from_utf8_lossy(&output.stderr));
    Some(if output.status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

/// `flowc` là **bắt buộc** cho mọi lệnh (P1.4): compiler self-host là đường duy nhất.
fn require_flowc() -> Result<std::path::PathBuf, String> {
    flowc_binary().ok_or_else(|| {
        "cần `flowc` (compiler self-host): chạy `cargo run -p flow-tools -- selfhost-cli`, hoặc đặt biến FLOWC trỏ tới binary flowc".to_string()
    })
}

/// In cảnh báo "capability được cấp nhưng không dùng" bằng `flowc caps`.
fn warn_unused_capabilities(file: &Path, flowc: &std::path::Path) {
    let Some(grants) = flowc_grants(flowc, file) else {
        return;
    };
    let Some(caps) = flowc_caps(flowc, file) else {
        return;
    };
    let mut unused: Vec<&String> = grants
        .iter()
        .filter(|cap| !caps.iter().any(|used| used == *cap))
        .collect();
    unused.sort();
    if !unused.is_empty() {
        let list: Vec<&str> = unused.iter().map(|c| c.as_str()).collect();
        eprintln!(
            "flow: cảnh báo — capability không dùng: {} (xoá khỏi [permissions] để giảm quyền)",
            list.join(", ")
        );
    }
}

/// Như `compile_with_flowc` nhưng trả `None` khi flowc lỗi (để rơi về seed).
fn compile_with_flowc_flag(
    flowc: &std::path::Path,
    file: &Path,
    gui: bool,
    wasm: bool,
    obs_address: Option<&str>,
) -> Result<Option<String>, String> {
    let mut command = std::process::Command::new(flowc);
    command.arg("build").arg(file).arg("--emit-rust");
    if wasm {
        command.arg("--target").arg("web");
    }
    if gui {
        command.arg("--gui");
    }
    if let Some(address) = obs_address {
        command.arg("--obs-address").arg(address);
    }
    let output = match command.output() {
        Ok(output) => output,
        Err(_) => return Ok(None),
    };
    if !output.status.success() {
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
        return Ok(None);
    }
    let rust = String::from_utf8_lossy(&output.stdout).into_owned();
    if rust.trim().is_empty() || rust.starts_with("dist") {
        return Ok(None);
    }
    Ok(Some(rust))
}

/// Chạy `flowc check <file> [--json]`. `None` = không chạy được.
fn run_flowc_check(flowc: &std::path::Path, file: &Path, json: bool) -> Option<ExitCode> {
    let mut command = std::process::Command::new(flowc);
    command.arg("check").arg(file);
    if json {
        command.arg("--json");
    }
    let output = command.output().ok()?;
    print!("{}", String::from_utf8_lossy(&output.stdout));
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !json {
        eprint!("{stderr}");
    }
    Some(if output.status.success() {
        ExitCode::SUCCESS
    } else if stderr.contains("Flow.toml:") || stderr.contains("E5004") {
        // Lỗi manifest (Flow.toml / E5004) giữ exit code 2 như CLI cũ; lỗi nguồn vẫn 1.
        ExitCode::from(2)
    } else {
        ExitCode::from(1)
    })
}
