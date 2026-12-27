//! Gate `suite` — bộ test một cửa, chạy sau mỗi version: **unit · function · migration · selfbuild**.
//!
//! Vì sao một lệnh: trước đây mỗi tầng nằm một nơi (`flow test`, `e2e`, `check-*`, `selfhost*`), nên
//! "đã chạy hết chưa" phải nhớ. Từ đây, `flow-tools suite` là câu trả lời duy nhất, và
//! `flow-tools package` gọi nó trước khi đóng gói.
//!
//! Quy ước ca (chi tiết: `tests/suite/README.md`):
//! - `unit/<tên>.flow` + `<tên>.out` (stdout) hoặc `<tên>.err` (stderr).
//! - `function/<tên>/main.flow` (+ `Flow.toml`) + `main.out`/`main.err`.
//! - `migration/<phiên bản>/<tên>/main.flow` + `main.out` — code bản cũ, không sửa ca.
//!
//! `.out` có ⇒ phải exit 0 và stdout khớp (so sau `trim_end`, như `flow test`).
//! `.err` có ⇒ stderr phải chứa chuỗi đó; nếu **không** có `.out` thì chương trình phải thất bại
//! (build hoặc chạy) — dùng cho cả `E3001` lúc check và `E4005` lúc chạy.
//!
//! Mọi ca build trong `target/suite/work/**` (runner tạo sẵn `build/`), nên không rác vào thư mục
//! ca và không phụ thuộc cwd của người chạy.

use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::common;

fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

fn indent(text: &str) -> String {
    text.lines().map(|line| format!("    {line}\n")).collect()
}

struct Report {
    passed: usize,
    failed: Vec<String>,
}

impl Report {
    fn new() -> Self {
        Report {
            passed: 0,
            failed: Vec::new(),
        }
    }

    fn ok(&mut self, label: &str) {
        self.passed += 1;
        println!("ok {label}");
    }

    fn fail(&mut self, label: &str, why: String) {
        println!("FAIL {label}\n{}", indent(&why));
        self.failed.push(label.to_string());
    }
}

/// Build `entry` trong `scratch` rồi chạy; trả (lần build, lần chạy nếu build xong).
fn build_and_run(
    binary: &Path,
    entry: &Path,
    scratch: &Path,
) -> (common::Run, Option<common::Run>) {
    let _ = std::fs::create_dir_all(scratch.join("build"));
    let out = scratch.join(exe("main"));
    let built = match common::exec(
        binary,
        &[
            "build",
            &entry.to_string_lossy(),
            "--out",
            &out.to_string_lossy(),
        ],
        scratch,
    ) {
        Ok(run) => run,
        Err(e) => common::Run {
            code: -1,
            stdout: String::new(),
            stderr: format!("không chạy được {}: {e}", binary.display()),
        },
    };
    if !built.ok() || !out.is_file() {
        return (built, None);
    }
    let ran = common::exec(&out, &[], scratch).ok();
    (built, ran)
}

/// So một ca đã build xong với kỳ vọng `.out`/`.err` (None = không có file).
fn judge(
    report: &mut Report,
    label: &str,
    built: &common::Run,
    ran: Option<common::Run>,
    expect_out: Option<String>,
    expect_err: Option<String>,
) {
    let stderr_all = format!(
        "{}{}",
        built.stderr,
        ran.as_ref().map(|r| r.stderr.clone()).unwrap_or_default()
    );

    if let Some(want) = &expect_err {
        if !stderr_all.contains(want.trim()) {
            report.fail(
                label,
                format!("stderr thiếu {:?}:\n{}", want.trim(), stderr_all.trim()),
            );
            return;
        }
    }

    if expect_out.is_none() {
        if expect_err.is_some() {
            // Chỉ có `.err`: phải thất bại ở build hoặc lúc chạy.
            let ran_failed = ran.as_ref().map(|r| !r.ok()).unwrap_or(false);
            if built.ok() && !ran_failed {
                report.fail(
                    label,
                    "mong lỗi nhưng chương trình chạy thành công".to_string(),
                );
            } else {
                report.ok(label);
            }
        } else {
            report.fail(label, "thiếu file kỳ vọng (.out/.err)".to_string());
        }
        return;
    }

    if !built.ok() {
        report.fail(label, format!("build lỗi:\n{}", built.stderr.trim()));
        return;
    }
    let Some(ran) = ran else {
        report.fail(label, "không chạy được binary".to_string());
        return;
    };
    if !ran.ok() {
        report.fail(
            label,
            format!("chạy lỗi (exit {}):\n{}", ran.code, ran.stderr.trim()),
        );
        return;
    }
    let want = expect_out.unwrap_or_default();
    if ran.stdout.trim_end() != want.trim_end() {
        report.fail(
            label,
            format!(
                "stdout lệch\n--- mong ---\n{}\n--- thật ---\n{}",
                want.trim_end(),
                ran.stdout.trim_end()
            ),
        );
    } else {
        report.ok(label);
    }
}

fn read_opt(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// Ca một file: `<case>.flow` + `<case>.out|.err`.
fn run_file_case(report: &mut Report, binary: &Path, tier: &str, file: &Path, work: &Path) {
    let name = file
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let label = format!("{tier}/{name}");
    let scratch = work.join(tier).join(&name);
    let _ = std::fs::create_dir_all(&scratch);
    let (built, ran) = build_and_run(binary, file, &scratch);
    judge(
        report,
        &label,
        &built,
        ran,
        read_opt(&file.with_extension("out")),
        read_opt(&file.with_extension("err")),
    );
}

/// Ca một thư mục: `main.flow` (+ `Flow.toml`) + `main.out|main.err`.
fn run_dir_case(report: &mut Report, binary: &Path, tier: &str, dir: &Path, work: &Path) {
    let entry = dir.join("main.flow");
    let name = dir
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let group = dir
        .parent()
        .filter(|p| p.file_name().is_some_and(|n| n != tier && n != "migration"))
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_default();
    let label = if group.is_empty() {
        format!("{tier}/{name}")
    } else {
        format!("{tier}/{group}/{name}")
    };
    if !entry.is_file() {
        report.fail(&label, "thiếu main.flow".to_string());
        return;
    }
    let scratch = work.join(tier).join(&group).join(&name);
    let _ = std::fs::create_dir_all(&scratch);
    let (built, ran) = build_and_run(binary, &entry, &scratch);
    judge(
        report,
        &label,
        &built,
        ran,
        read_opt(&dir.join("main.out")),
        read_opt(&dir.join("main.err")),
    );
}

/// Thu thập ca của một tầng: file `.flow` phẳng + thư mục con một cấp (hoặc hai cấp với migration).
fn collect_tier(dir: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut files = Vec::new();
    let mut dirs = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("flow") {
                files.push(path);
            } else if path.is_dir() {
                dirs.push(path);
            }
        }
    }
    files.sort();
    dirs.sort();
    (files, dirs)
}

pub fn run(root: &Path, only: Option<&str>) -> bool {
    let binary = common::gate_compiler(root);
    if !binary.is_file() {
        println!("FAIL: thiếu compiler {}", binary.display());
        return false;
    }
    let suite_dir = root.join("tests").join("suite");
    let work = root.join("target").join("suite").join("work");
    let want = |tier: &str| only.is_none_or(|value| value == tier);

    println!("compiler: {}", binary.display());
    let started = Instant::now();
    let mut report = Report::new();
    let mut summary: Vec<String> = Vec::new();

    for tier in ["unit", "function", "migration"] {
        if !want(tier) {
            continue;
        }
        let dir = suite_dir.join(tier);
        let tier_started = Instant::now();
        let passed_before = report.passed;
        let failed_before = report.failed.len();
        let (files, dirs) = collect_tier(&dir);
        for file in &files {
            run_file_case(&mut report, &binary, tier, file, &work);
        }
        for entry in &dirs {
            if tier == "migration" {
                // migration/<phiên bản>/<tên>/main.flow
                let (_, cases) = collect_tier(entry);
                for case in cases {
                    run_dir_case(&mut report, &binary, tier, &case, &work);
                }
            } else {
                run_dir_case(&mut report, &binary, tier, entry, &work);
            }
        }
        summary.push(format!(
            "{tier}: {} đạt, {} hỏng ({:.1} s)",
            report.passed - passed_before,
            report.failed.len() - failed_before,
            tier_started.elapsed().as_secs_f64()
        ));
    }

    if want("selfbuild") {
        let started_self = Instant::now();
        match selfbuild(root) {
            Ok(note) => {
                report.ok("selfbuild");
                summary.push(format!(
                    "selfbuild: {note} ({:.1} s)",
                    started_self.elapsed().as_secs_f64()
                ));
            }
            Err(why) => {
                report.fail("selfbuild", why);
                summary.push("selfbuild: hỏng".to_string());
            }
        }
    }

    println!();
    for line in &summary {
        println!("{line}");
    }
    if report.failed.is_empty() {
        println!(
            "PASS: suite ({} ca, {:.1} s)",
            report.passed,
            started.elapsed().as_secs_f64()
        );
        true
    } else {
        println!("FAIL — {} ca hỏng:", report.failed.len());
        for label in &report.failed {
            println!("  - {label}");
        }
        false
    }
}

/// seed → flowc1 → 2 → 3 → **4**: bốn stage, `flowc3` và `flowc4` phải phát Rust **giống từng byte**
/// cho chính source compiler; `flowc3 --version` khớp version crate; `flowc4` build + chạy `probe.flow`.
fn selfbuild(root: &Path) -> Result<String, String> {
    let flowc3 = crate::selfhost_cli::build_flowc3(root)
        .ok_or_else(|| "chuỗi seed → flowc1 → flowc2 → flowc3 hỏng".to_string())?;
    let version = env!("CARGO_PKG_VERSION");
    let shown = common::exec(&flowc3, &["--version"], root).map_err(|e| e.to_string())?;
    if !shown.ok() || !shown.stdout.contains(version) {
        return Err(format!(
            "`flowc3 --version` không chứa {version}: {:?}",
            shown.stdout.trim()
        ));
    }

    let scratch = root.join("target").join("suite").join("selfbuild");
    std::fs::create_dir_all(scratch.join("build")).map_err(|e| e.to_string())?;
    let flowc4 = scratch.join(exe("flowc4"));
    let source = root.join("compiler-v3").join("cli").join("main.flow");
    let built = common::exec(
        &flowc3,
        &[
            "build",
            &source.to_string_lossy(),
            "--out",
            &flowc4.to_string_lossy(),
        ],
        &scratch,
    )
    .map_err(|e| format!("flowc3 build flowc4: {e}"))?;
    if !built.ok() || !flowc4.is_file() {
        return Err(format!(
            "flowc3 không build được flowc4:\n{}",
            built.stderr.trim()
        ));
    }

    let emit3 = common::exec(&flowc3, &["emit", &source.to_string_lossy()], root)
        .map_err(|e| format!("flowc3 emit: {e}"))?;
    let emit4 = common::exec(&flowc4, &["emit", &source.to_string_lossy()], root)
        .map_err(|e| format!("flowc4 emit: {e}"))?;
    if !emit3.ok() || !emit4.ok() {
        return Err(format!(
            "emit lỗi (flowc3={}, flowc4={})",
            emit3.code, emit4.code
        ));
    }
    if emit3.stdout != emit4.stdout {
        return Err(format!(
            "flowc3 và flowc4 phát Rust khác nhau ({} vs {} byte)",
            emit3.stdout.len(),
            emit4.stdout.len()
        ));
    }

    let probe = root
        .join("tests")
        .join("suite")
        .join("selfbuild")
        .join("probe.flow");
    let probe_bin = scratch.join(exe("probe"));
    let probe_build = common::exec(
        &flowc4,
        &[
            "build",
            &probe.to_string_lossy(),
            "--out",
            &probe_bin.to_string_lossy(),
        ],
        &scratch,
    )
    .map_err(|e| format!("flowc4 build probe: {e}"))?;
    if !probe_build.ok() || !probe_bin.is_file() {
        return Err(format!(
            "flowc4 không build được probe.flow:\n{}",
            probe_build.stderr.trim()
        ));
    }
    let probe_run = common::exec(&probe_bin, &[], &scratch).map_err(|e| format!("probe: {e}"))?;
    if !probe_run.ok() || probe_run.stdout.trim() != "flow tự build chính nó" {
        return Err(format!("probe in sai: {:?}", probe_run.stdout.trim()));
    }

    Ok(format!(
        "4 stage, Rust giống nhau {} byte, version {version}",
        emit3.stdout.len()
    ))
}
