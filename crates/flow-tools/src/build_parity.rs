//! Gate **check ⇒ build**: chương trình `flow check` sạch phải phát được Rust và build được.
//!
//! Sinh ra từ lỗi thật (`docs/review20261213.md` §2.1): `enum` chứa chính nó, `map<int, …>` và
//! `xs.len()` từng qua `check` rồi chết ở rustc/codegen — người dùng (và AI) chỉ thấy `E5003`.
//! Checker đã được sửa để từ chối ba hình dạng đó (`specs/language.md` §4.0); gate này giữ cho
//! **bất biến** không tái phát: nó không chứng minh bất biến toàn cục, chỉ chặn hồi quy.
//!
//! Phạm vi: `examples/*.flow`, `demos/*/main.flow`, `compiler-v3/cli/main.flow`,
//! `tests/suite/{unit,function,syntax,borrow,logic,security,migration}/`, `checks/negative/*.flow`.
//! - `examples/`, `demos/`, `compiler-v3/cli/main.flow`, `checks/negative/ok_*` và mọi ca `suite`
//!   không có `.err`/`main.err` mà `check` **đỏ** → FAIL.
//! - Ca `suite` có `.err`/`main.err` mà `check` đỏ → bỏ qua (`suite` khẳng định mã lỗi).
//! - File trong `checks/negative/` (trừ `ok_*`) **phải** đỏ.
//! - File `check` xanh → phải `emit --rust` được; thêm `--build` thì build thật bằng cargo.

use std::path::{Path, PathBuf};

use crate::common;

/// File `check` xanh nhưng phát Rust / build hỏng.
pub fn run(root: &Path, build: bool) -> bool {
    let Some((compiler, out_dir)) = common::gate_setup(root, "build-parity") else {
        return false;
    };

    // Chỉ **entry**: `examples/*.flow`, `demos/*/main.flow`, `compiler-v3/cli/main.flow`,
    // `checks/negative/ok_*` (bắt buộc xanh) và các tầng `suite` (chỉ bỏ qua khi có `.err`/`main.err`).
    // File module (ví dụ `cyc/b.flow`) không phải chương trình độc lập.
    let mut must_pass = Vec::new();
    collect_flows(&root.join("examples"), &mut must_pass);
    collect_entries(&root.join("demos"), &mut must_pass);
    // Entry của chính compiler: `e2e` từng bắt được ở đây một call site lỗi thời mà gate nhanh
    // không thấy — thêm vào để bắt ngay ở `--no-build`.
    let compiler_entry = root.join("compiler-v3/cli/main.flow");
    if compiler_entry.is_file() {
        must_pass.push(compiler_entry);
    }

    // `ok_*` là ca **phải nhận**: đưa vào `must_pass` để `--no-build` cũng kiểm `check` + `emit`.
    // Đây là lưới chống báo oan (luật checker mới không được từ chối code hợp lệ).
    let mut negatives = Vec::new();
    for file in sorted_flows(&root.join("checks").join("negative")) {
        let name = file
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if name.starts_with("ok_") {
            must_pass.push(file);
        } else {
            negatives.push(file);
        }
    }
    must_pass.sort();
    must_pass.dedup();

    let mut suite_cases = Vec::new();
    let suite_dir = root.join("tests").join("suite");
    for tier in crate::suite::CASE_TIERS {
        collect_suite_tier(&suite_dir.join(tier), tier == "migration", &mut suite_cases);
    }
    suite_cases.sort();
    suite_cases.dedup();

    let mut failures = Vec::new();
    let mut checked = 0;
    let mut skipped = 0;
    let mut emitted = 0;
    let mut built = 0;

    for file in &negatives {
        let rel = rel(root, file);
        let checked_ok = common::exec(&compiler, &["check", &rel], root)
            .map(|run| run.ok())
            .unwrap_or(false);
        if checked_ok {
            failures.push(format!("{rel}: ca âm nhưng `check` lại sạch"));
        }
    }

    for (file, allow_err_skip) in must_pass
        .iter()
        .map(|p| (p, false))
        .chain(suite_cases.iter().map(|p| (p, true)))
    {
        let rel = rel(root, file);
        let Ok(check) = common::exec(&compiler, &["check", &rel], root) else {
            failures.push(format!("{rel}: không chạy được `check`"));
            continue;
        };
        if !check.ok() {
            if allow_err_skip && has_err_file(file) {
                // Ca âm trong `tests/suite/` có `.err`/`main.err`: bộ `suite` khẳng định mã lỗi.
                skipped += 1;
            } else {
                failures.push(format!(
                    "{rel}: `check` lỗi — {}",
                    first_error(&check.detail())
                ));
            }
            continue;
        }
        checked += 1;
        let Ok(emit) = common::exec(&compiler, &["emit", "--rust", &rel], root) else {
            failures.push(format!("{rel}: không chạy được `emit --rust`"));
            continue;
        };
        if !emit.ok() || emit.stdout.trim().is_empty() {
            failures.push(format!(
                "{rel}: check sạch nhưng `emit --rust` hỏng — {}",
                first_error(&emit.detail())
            ));
            continue;
        }
        emitted += 1;
        if !build {
            continue;
        }
        let out = out_dir.join(format!("{}.exe", stem(file)));
        let out_text = out.to_string_lossy().to_string();
        let Ok(built_run) = common::exec(&compiler, &["build", &rel, "--out", &out_text], root)
        else {
            failures.push(format!("{rel}: không chạy được `build`"));
            continue;
        };
        if !built_run.ok() {
            failures.push(format!(
                "{rel}: check sạch nhưng `build` hỏng — {}",
                first_error(&built_run.detail())
            ));
            continue;
        }
        built += 1;
    }

    if !failures.is_empty() {
        println!("FAIL — {} lỗi", failures.len());
        for failure in failures.iter().take(20) {
            println!("  - {failure}");
        }
        if failures.len() > 20 {
            println!("  … còn {} lỗi nữa", failures.len() - 20);
        }
        return false;
    }
    println!(
        "OK — {checked} chương trình check sạch, {emitted} phát Rust, {built} build{}, {skipped} ca âm bỏ qua; {} ca âm trong checks/negative đều bị chặn",
        if build { "" } else { " (bỏ qua: --no-build)" },
        negatives.len()
    );
    true
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "out".to_string())
}

/// Dòng lỗi đầu tiên trong output (stderr trước), để báo cáo ngắn.
fn first_error(text: &str) -> String {
    text.lines()
        .find(|line| !line.trim().is_empty() && !line.contains("\"flow\":\"lifecycle\""))
        .map(|line| line.trim().to_string())
        .unwrap_or_else(|| "(không có output)".to_string())
}

/// Ca có file kỳ vọng lỗi `.err` đi kèm (`<tên>.err`, hoặc `main.err` với ca dạng thư mục).
fn has_err_file(entry: &Path) -> bool {
    let main_err = entry
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == "main.flow")
        && entry
            .parent()
            .is_some_and(|dir| dir.join("main.err").is_file());
    entry.with_extension("err").is_file() || main_err
}

/// Thu thập entry của một tầng `tests/suite/<tier>`: file `.flow` phẳng và `<case>/main.flow`
/// (riêng `migration`: `<phiên bản>/<case>/main.flow`).
fn collect_suite_tier(tier_dir: &Path, is_migration: bool, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(tier_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("flow") {
            out.push(path);
        } else if path.is_dir() {
            if is_migration {
                collect_entries(&path, out);
            } else {
                let main = path.join("main.flow");
                if main.is_file() {
                    out.push(main);
                }
            }
        }
    }
}

/// `dir/<tên>/main.flow` cho mỗi thư mục con (một chương trình một thư mục).
fn collect_entries(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let main = entry.path().join("main.flow");
        if main.is_file() {
            out.push(main);
        }
    }
}

fn sorted_flows(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_flows(dir, &mut files);
    files.sort();
    files
}

fn collect_flows(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_flows(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("flow") {
            out.push(path);
        }
    }
}
