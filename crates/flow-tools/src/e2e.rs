//! Build CLI, build ví dụ, chạy binary và so output — cùng gate cho compiler V2
//! (B0–B3) và differential golden.

use std::path::{Path, PathBuf};

use crate::common::{self, RepoLock, EXE};
use crate::docs;

/// Ví dụ trong phạm vi M1: stdout mong đợi, từng dòng.
const CASES: &[(&str, &[&str])] = &[
    ("hello", &["Hello, Flow"]),
    ("vars", &["total = 1", "ratio = 3.5", "enabled = true"]),
    ("functions", &["10! = 3628800", "fib(20) = 6765"]),
    ("control", &["nhiều số chẵn: 4"]),
    ("loops", &["táo", "cam", "ổi", "tổng = 10"]),
    ("enums", &["ident:let", "number:42", "eof"]),
    ("modules", &["xin chào!", "a, b, c"]),
    ("modules_math", &["5", "2 chẵn", "4 chẵn"]),
    ("modules_text", &["x-y!"]),
    ("records", &["dev-1 camera-01 online"]),
    ("maps", &["a = 3", "b = 2", "số key = 2"]),
    (
        "lists",
        &[
            "doubled: 6",
            "doubled: 2",
            "doubled: 4",
            "even: 2",
            "sorted: 3",
            "sorted: 2",
            "sorted: 1",
            "stack size = 2",
        ],
    ),
    (
        "files",
        &[
            "bytes = 12",
            "số file .flow = 31",
            "sẽ xóa 1 mục (dry_run = true)",
        ],
    ),
    ("json", &["name = flow", "version = 1", "json lại = 1"]),
    ("nested_assign", &["a* 5 -1 2", "b* 5 -1 2", "5 1"]),
    ("borrow_place", &["-2 b*", "40 3"]),
];

/// Ví dụ chỉ ghi ra stderr (module log): so khớp chuỗi con.
const STDERR_CASES: &[(&str, &[&str])] = &[(
    "logging",
    &[
        "\"level\":\"debug\"",
        "\"level\":\"info\"",
        "\"level\":\"error\"",
    ],
)];

/// Ví dụ chỉ cần parse được (không chạy: cần mạng/desktop/chưa hỗ trợ).
const UNSUPPORTED_PARSE_OK: &[&str] = &["process", "results", "options", "desktop"];

/// Subsystem trong optional header PE: 2 = GUI, 3 = console.
fn pe_subsystem(path: &Path) -> Option<u16> {
    let data = std::fs::read(path).ok()?;
    if data.len() < 0x40 {
        return None;
    }
    let e_lfanew = u32::from_le_bytes(data[0x3C..0x40].try_into().ok()?) as usize;
    let offset = e_lfanew + 24 + 68;
    let bytes = data.get(offset..offset + 2)?;
    Some(u16::from_le_bytes(bytes.try_into().ok()?))
}

fn build_only() -> Vec<&'static str> {
    // `api_service` bind cổng 8080 nên chỉ build trong e2e; hành vi serve + job
    // song song được kiểm ở `flow-std/tests/http_server.rs` và test CLI.
    let mut names = vec!["http", "parallel", "job", "api_service", "api_framework"];
    if cfg!(windows) {
        names.push("desktop");
    }
    names
}

fn gui_cases() -> &'static [&'static str] {
    if cfg!(windows) {
        &["gui_msgbox", "gui_input", "gui_form"]
    } else {
        &[]
    }
}

fn exe_path(out: &Path, name: &str) -> PathBuf {
    out.join(format!("{name}{EXE}"))
}

/// Những gì mọi bước của gate cần: gốc repo, thư mục output, compiler gate (`flow`) và seed.
struct Ctx<'a> {
    root: &'a Path,
    root_str: String,
    out: PathBuf,
    flow: String,
    seed: String,
}

/// Chạy lệnh; lỗi khởi chạy được ghi vào `failures` (`<label>: <e>`) và trả `Run` rỗng (code -1).
fn exec_or_record(
    program: &str,
    args: &[&str],
    cwd: &Path,
    label: &str,
    failures: &mut Vec<String>,
) -> common::Run {
    match common::exec(program, args, cwd) {
        Ok(run) => run,
        Err(e) => {
            failures.push(format!("{label}: {e}"));
            common::Run {
                code: -1,
                stdout: String::new(),
                stderr: String::new(),
            }
        }
    }
}

/// Build `examples/<name>.flow`; lỗi khởi chạy ghi `failures` và trả `None` (còn lại trả `Some`).
fn build_example(
    ctx: &Ctx,
    name: &str,
    target: &Path,
    failures: &mut Vec<String>,
) -> Option<common::Run> {
    let source = format!("{}/examples/{name}.flow", ctx.root_str);
    match common::exec(
        &ctx.flow,
        &["build", &source, "--out", &target.to_string_lossy()],
        ctx.root,
    ) {
        Ok(run) => Some(run),
        Err(e) => {
            failures.push(format!("{name}: chạy flow lỗi: {e}"));
            None
        }
    }
}

/// Build `examples/<name>.flow` rồi chạy binary; trả `Run` khi cả hai bước chạy được, lỗi thì ghi `failures`.
fn build_and_run(ctx: &Ctx, name: &str, failures: &mut Vec<String>) -> Option<common::Run> {
    let target = exe_path(&ctx.out, name);
    let compiled = build_example(ctx, name, &target, failures)?;
    if !compiled.ok() {
        failures.push(format!(
            "{name}: build lỗi\n{}{}",
            compiled.stderr, compiled.stdout
        ));
        return None;
    }

    match common::exec(&target, &[], ctx.root) {
        Ok(run) => Some(run),
        Err(e) => {
            failures.push(format!("{name}: chạy binary lỗi: {e}"));
            None
        }
    }
}

pub fn run(root: &Path) -> bool {
    let _lock = match RepoLock::acquire(root, "e2e") {
        Ok(lock) => lock,
        Err(e) => {
            println!("FAIL — {e}");
            return false;
        }
    };

    let mut failures: Vec<String> = Vec::new();

    // Chỉ build CLI: không đụng tới binary đang chạy (flow-tools) và không
    // rebuild workspace rộng hơn mức cần cho gate này.
    let build = match common::exec("cargo", &["build", "-q", "-p", "flow-cli"], root) {
        Ok(build) => build,
        Err(e) => {
            println!("FAIL: chạy cargo build: {e}");
            return false;
        }
    };
    if !build.ok() {
        println!("{}", build.stderr);
        return false;
    }

    let out = root.join("target").join("e2e");
    if let Err(e) = std::fs::create_dir_all(&out) {
        println!("FAIL: tạo {}: {e}", out.display());
        return false;
    }

    // Phần **người dùng** (build/run example, `test`, `check`, `fmt`, `ai`, `api`) chạy `flowc` để
    // feature ngôn ngữ mới không cần seed. Phần kiểm riêng của seed (inspect/diff/IR của compiler)
    // vẫn dùng seed — seed được canh bởi `bootstrap-check`.
    let flow = common::gate_compiler(root);
    let seed = common::flow_bin(root);
    let seed = seed.to_string_lossy().into_owned();
    let flow = flow.to_string_lossy().into_owned();
    let root_str = root.to_string_lossy().into_owned();

    let ctx = Ctx {
        root,
        root_str,
        out,
        flow,
        seed,
    };

    check_run_cases(&ctx, &mut failures);

    check_stderr_cases(&ctx, &mut failures);

    check_build_only(&ctx, &mut failures);

    check_gui_cases(&ctx, &mut failures);

    check_cli_commands(&ctx, &mut failures);

    check_format(&ctx, &mut failures);

    check_ir_golden_and_compiler_tests(&ctx, &mut failures);

    check_parse_only(&ctx, &mut failures);

    if !failures.is_empty() {
        println!("FAIL — {} lỗi", failures.len());
        for failure in &failures {
            println!("  - {failure}");
        }
        return false;
    }

    let gui_note = if !gui_cases().is_empty() {
        format!(", {} ví dụ GUI build không console", gui_cases().len())
    } else {
        String::new()
    };
    println!(
        "OK — {} ví dụ build+chạy đúng, {} ví dụ log đúng stderr, {} ví dụ chỉ build, {} ví dụ parse được (chưa hỗ trợ module API){gui_note}",
        CASES.len(),
        STDERR_CASES.len(),
        build_only().len(),
        UNSUPPORTED_PARSE_OK.len()
    );
    true
}

/// Vòng `CASES`: build + chạy binary + so stdout từng dòng.
fn check_run_cases(ctx: &Ctx, failures: &mut Vec<String>) {
    for (name, expected) in CASES {
        let Some(ran) = build_and_run(ctx, name, failures) else {
            continue;
        };
        let actual = common::nonempty_lines(&ran.stdout);
        if !ran.ok() {
            failures.push(format!(
                "{name}: chạy lỗi (exit {})\n{}",
                ran.code, ran.stderr
            ));
        } else if actual
            .iter()
            .map(String::as_str)
            .ne(expected.iter().copied())
        {
            failures.push(format!(
                "{name}: output sai\n  mong đợi: {expected:?}\n  thực tế: {actual:?}"
            ));
        }
    }
}

/// Vòng `STDERR_CASES`: build, chạy binary và kiểm chuỗi con trên stderr.
fn check_stderr_cases(ctx: &Ctx, failures: &mut Vec<String>) {
    for (name, needles) in STDERR_CASES {
        let Some(ran) = build_and_run(ctx, name, failures) else {
            continue;
        };
        let missing: Vec<&str> = needles
            .iter()
            .copied()
            .filter(|needle| !ran.stderr.contains(needle))
            .collect();
        if !missing.is_empty() {
            let stderr: String = ran.stderr.trim().chars().take(400).collect();
            failures.push(format!(
                "{name}: stderr thiếu {missing:?}\n  stderr: {stderr}"
            ));
        }
    }
}

/// Vòng `build_only()`: chỉ build, không chạy (và phải có ra file).
fn check_build_only(ctx: &Ctx, failures: &mut Vec<String>) {
    for name in build_only() {
        let target = exe_path(&ctx.out, name);
        let Some(compiled) = build_example(ctx, name, &target, failures) else {
            continue;
        };
        if !compiled.ok() || !target.is_file() {
            failures.push(format!(
                "{name}: build lỗi\n{}{}",
                compiled.stderr, compiled.stdout
            ));
        }
    }
}

/// Vòng `gui_cases()`: build `--gui` rồi kiểm subsystem PE (2 = GUI).
fn check_gui_cases(ctx: &Ctx, failures: &mut Vec<String>) {
    for name in gui_cases() {
        let source = format!("{}/examples/{name}.flow", ctx.root_str);
        let target = ctx.out.join(format!("{name}.exe"));
        let compiled = match common::exec(
            &ctx.flow,
            &[
                "build",
                &source,
                "--gui",
                "--out",
                &target.to_string_lossy(),
            ],
            ctx.root,
        ) {
            Ok(run) => run,
            Err(e) => {
                failures.push(format!("{name}: chạy flow lỗi: {e}"));
                continue;
            }
        };
        if !compiled.ok() || !target.is_file() {
            failures.push(format!(
                "{name}: build --gui lỗi\n{}{}",
                compiled.stderr, compiled.stdout
            ));
        } else {
            let subsystem = pe_subsystem(&target);
            if subsystem != Some(2) {
                failures.push(format!(
                    "{name}: --gui phải ra subsystem 2, thấy {subsystem:?}"
                ));
            }
        }
    }
}

/// `mã:dòng:cột` của từng chẩn đoán trong output `flow check --json`, cách nhau dấu cách.
fn diagnostic_spots(stdout: &str) -> String {
    let parsed: serde_json::Value = match serde_json::from_str(stdout.trim()) {
        Ok(value) => value,
        Err(e) => return format!("không phải JSON: {e}"),
    };
    let spots: Vec<String> = parsed["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| {
            let code = d["code"].as_str().unwrap_or("?");
            format!("{code}:{}:{}", d["line"], d["column"])
        })
        .collect();
    spots.join(" ")
}

/// Các lệnh CLI: check hello, inspect --json, ai context, api list, docs và flow test.
fn check_cli_commands(ctx: &Ctx, failures: &mut Vec<String>) {
    let checked_hello = exec_or_record(
        &ctx.seed,
        &["check", &format!("{}/examples/hello.flow", ctx.root_str)],
        ctx.root,
        "check hello: chạy flow lỗi",
        failures,
    );
    if !checked_hello.stderr.contains("capability không dùng") {
        failures.push("check: thiếu cảnh báo quyền thừa trên hello.flow".to_string());
    }

    let inspected = exec_or_record(
        &ctx.seed,
        &[
            "inspect",
            "--json",
            &format!("{}/examples/files.flow", ctx.root_str),
        ],
        ctx.root,
        "inspect: chạy flow lỗi",
        failures,
    );
    if !inspected.ok() || !inspected.stdout.contains("\"fs.delete\"") {
        failures.push(format!(
            "inspect: JSON sai\n{}{}",
            inspected.stdout, inspected.stderr
        ));
    } else if !inspected.stdout.contains("\"destructive\":true") {
        failures.push("inspect: thiếu destructive op cho fs.delete".to_string());
    }

    let ai = exec_or_record(
        &ctx.seed,
        &["ai", "context", "fs", "log"],
        ctx.root,
        "ai context: chạy flow lỗi",
        failures,
    );
    if !ai.ok() || !ai.stdout.contains("read_text(") || !ai.stdout.contains("RULES:") {
        failures.push(format!(
            "ai context: output sai\n{}{}",
            ai.stdout, ai.stderr
        ));
    } else if ai.stdout.contains("API context") {
        failures.push("ai context: từ 'context' bị hiểu là module".to_string());
    }

    let api_list = exec_or_record(
        &ctx.flow,
        &["api", "list"],
        ctx.root,
        "api list: chạy flow lỗi",
        failures,
    );
    if !api_list.ok()
        || !api_list
            .stdout
            .contains("get_at(value: JsonValue, path: string)")
    {
        failures.push(format!(
            "api list: output sai\n{}{}",
            api_list.stdout, api_list.stderr
        ));
    }

    // (file, [mã:dòng:cột]) — đúng danh sách, đúng thứ tự: thiếu là dừng sớm, thừa là lỗi giả.
    let diagnostics = [
        ("syntax-many", "E1003:2:1 E1001:3:10 E1001:5:13 E1003:8:6"),
        ("columns", "E2003:11:18 E2003:12:17 E2003:15:8"),
    ];
    for (name, want) in diagnostics {
        let file = format!("{}/checks/diagnostics/{name}.flow", ctx.root_str);
        let checked = exec_or_record(
            &ctx.flow,
            &["check", "--json", &file],
            ctx.root,
            "check --json: chạy flow lỗi",
            failures,
        );
        let got = diagnostic_spots(&checked.stdout);
        if got != want {
            failures.push(format!("{name}: chẩn đoán {got:?}, cần {want:?}"));
        }
    }

    if !docs::run(ctx.root, Some(Path::new(&ctx.flow)), true) {
        failures.push("docs/ai-guide.md: code mẫu hỏng".to_string());
    }

    let tested = exec_or_record(
        &ctx.flow,
        &["test"],
        ctx.root,
        "flow test: chạy lỗi",
        failures,
    );
    if !tested.ok() || !tested.stdout.contains(" 0 fail") {
        failures.push(format!(
            "flow test: output sai\n{}{}",
            tested.stdout, tested.stderr
        ));
    }
}

/// Kiểm `flow fmt --check` cho demos/compiler-v3/tests và check + fmt cho examples.
fn check_format(ctx: &Ctx, failures: &mut Vec<String>) {
    // `demos/` và `compiler-v3/` cũng phải ở dạng `flow fmt` chuẩn: trước 2026-12-14 có 29 file
    // lệch (chủ yếu thiếu newline cuối) mà không gate nào bắt.
    // `bench/`, `packages/`, `dist/` **không** đưa vào: chúng là chương trình dò cố ý viết lạ hoặc
    // artefact sinh tự động. `tests/` thì có (fixture hành vi, format không đổi ngữ nghĩa).
    for dir in ["demos", "compiler-v3", "tests"] {
        for source in walk_flows(&ctx.root.join(dir)) {
            // `tests/proto/*.flow` do `flowc proto` sinh; golden của `proto-check` so **byte** với
            // đầu ra generator nên format chúng là làm hỏng gate đó.
            if source.components().any(|c| c.as_os_str() == "proto") {
                continue;
            }
            let path = source.to_string_lossy().into_owned();
            let name = source
                .strip_prefix(ctx.root)
                .unwrap_or(&source)
                .to_string_lossy()
                .into_owned();
            match common::exec(&ctx.flow, &["fmt", "--check", &path], ctx.root) {
                Ok(run) if run.ok() => {}
                Ok(run) => failures.push(format!(
                    "fmt --check {name}: chưa chuẩn\n{}{}",
                    run.stderr, run.stdout
                )),
                Err(e) => failures.push(format!("fmt --check {name}: chạy lỗi: {e}")),
            }
        }
    }

    // Mọi ví dụ phải `flow check` sạch và đã ở dạng `flow fmt` chuẩn.
    for source in examples(ctx.root) {
        let name = source
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let path = source.to_string_lossy().into_owned();
        let checked = match common::exec(&ctx.flow, &["check", &path], ctx.root) {
            Ok(run) => run,
            Err(e) => {
                failures.push(format!("check {name}: chạy lỗi: {e}"));
                continue;
            }
        };
        if !checked.ok() {
            failures.push(format!(
                "check {name}: lỗi\n{}{}",
                checked.stderr, checked.stdout
            ));
        }
        let formatted = match common::exec(&ctx.flow, &["fmt", "--check", &path], ctx.root) {
            Ok(run) => run,
            Err(e) => {
                failures.push(format!("fmt --check {name}: chạy lỗi: {e}"));
                continue;
            }
        };
        if !formatted.ok() {
            failures.push(format!(
                "fmt --check {name}: cần format\n{}",
                formatted.stderr
            ));
        }
    }
}

/// Kiểm IR cuối (`emit --ir`), golden Rust (`golden`) và `flow test` của compiler-v3.
fn check_ir_golden_and_compiler_tests(ctx: &Ctx, failures: &mut Vec<String>) {
    let ir = exec_or_record(
        &ctx.seed,
        &[
            "emit",
            "--ir",
            &format!("{}/examples/hello.flow", ctx.root_str),
        ],
        ctx.root,
        "emit --ir: chạy lỗi",
        failures,
    );
    if !ir.ok() || !ir.stdout.contains("call print(") {
        failures.push(format!("emit --ir: output sai\n{}{}", ir.stdout, ir.stderr));
    }

    // Differential: Rust do **flowc** sinh phải khớp golden đã check-in.
    // Golden là bản `flowc` sinh (`tests/golden-v3/`), không phải seed: seed đóng băng
    // (PLAN §17.4) nên khi codegen đổi có chủ ý thì golden được sinh lại bằng
    // `flow-tools golden --write`, và `e2e` canh đúng bản flowc đang dùng.
    for failure in crate::golden::check_or_write(ctx.root, false) {
        failures.push(failure);
    }

    // `flow test` của compiler-v3: lexer/parser/checker/IR (B0–B2).
    let compiler_src = ctx.root.join("compiler-v3");
    let v2_tests = exec_or_record(
        &ctx.seed,
        &["test"],
        &compiler_src,
        "flow test compiler-v3: chạy lỗi",
        failures,
    );
    if !v2_tests.ok() || !v2_tests.stdout.contains(" 0 fail") {
        failures.push(format!(
            "flow test compiler-v3: lỗi\n{}{}",
            v2_tests.stdout, v2_tests.stderr
        ));
    }
}

/// Vòng `UNSUPPORTED_PARSE_OK`: `check --json` không được báo lỗi cú pháp E1001.
fn check_parse_only(ctx: &Ctx, failures: &mut Vec<String>) {
    for name in UNSUPPORTED_PARSE_OK {
        let checked = exec_or_record(
            &ctx.flow,
            &[
                "check",
                "--json",
                &format!("{}/examples/{name}.flow", ctx.root_str),
            ],
            ctx.root,
            &format!("{name}: chạy lỗi"),
            failures,
        );
        if checked.stdout.contains("\"code\":\"E1001\"") {
            failures.push(format!("{name}: lỗi cú pháp (phải parse được ở M1)"));
        }
    }
}

/// Mọi file `.flow` dưới `dir` (đệ quy) — dùng cho gate `fmt --check`.
fn walk_flows(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(walk_flows(&path));
        } else if path.extension().and_then(|e| e.to_str()) == Some("flow") {
            out.push(path);
        }
    }
    out.sort();
    out
}

/// `examples/*.flow` đã sắp xếp, bỏ `desktop` ngoài Windows.
fn examples(root: &Path) -> Vec<PathBuf> {
    let dir = root.join("examples");
    let mut files: Vec<PathBuf> = match std::fs::read_dir(&dir) {
        Ok(entries) => entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("flow"))
            .collect(),
        Err(_) => Vec::new(),
    };
    files.retain(|path| {
        cfg!(windows) || path.file_stem().and_then(|s| s.to_str()) != Some("desktop")
    });
    files.sort();
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pe_subsystem_reports_none_on_short_files() {
        let dir = std::env::temp_dir().join(format!("flow-tools-pe-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("short.exe");
        std::fs::write(&path, b"MZ").unwrap();
        assert_eq!(pe_subsystem(&path), None);
        assert_eq!(pe_subsystem(&dir.join("missing.exe")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pe_subsystem_reads_optional_header() {
        let mut data = vec![0u8; 0x100];
        data[0..2].copy_from_slice(b"MZ");
        let lfanew: u32 = 0x80;
        data[0x3C..0x40].copy_from_slice(&lfanew.to_le_bytes());
        let offset = 0x80 + 24 + 68;
        data[offset..offset + 2].copy_from_slice(&2u16.to_le_bytes());
        let dir = std::env::temp_dir().join(format!("flow-tools-pe2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("gui.exe");
        std::fs::write(&path, &data).unwrap();
        assert_eq!(pe_subsystem(&path), Some(2));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
