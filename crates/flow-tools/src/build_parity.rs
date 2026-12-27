//! Gate **check ⇒ build**: chương trình `flow check` sạch phải phát được Rust và build được.
//!
//! Sinh ra từ lỗi thật (`docs/review20261213.md` §2.1): `enum` chứa chính nó, `map<int, …>` và
//! `xs.len()` từng qua `check` rồi chết ở rustc/codegen — người dùng (và AI) chỉ thấy `E5003`.
//! Checker đã được sửa để từ chối ba hình dạng đó (`specs/language.md` §4.0); gate này giữ cho
//! **bất biến** không tái phát: nó không chứng minh bất biến toàn cục, chỉ chặn hồi quy.
//!
//! Phạm vi: `examples/*.flow`, `demos/*/main.flow`, `tests/suite/**/*.flow`, `checks/negative/*.flow`.
//! - File `check` **đỏ** → coi là ca âm, bỏ qua (nhưng file trong `checks/negative/` **phải** đỏ).
//! - File `check` xanh → phải `emit --rust` được; thêm `--build` thì build thật bằng cargo.

use std::path::{Path, PathBuf};

use crate::common;

/// File `check` xanh nhưng phát Rust / build hỏng.
pub fn run(root: &Path, build: bool) -> bool {
    let Some((compiler, out_dir)) = common::gate_setup(root, "build-parity") else {
        return false;
    };

    // Chỉ **entry**: `examples/*.flow`, `demos/*/main.flow`, `tests/suite/{unit/*.flow,
    // function/*/main.flow}`. File module (ví dụ `cyc/b.flow`) không phải chương trình độc lập.
    let mut positives = Vec::new();
    collect_flows(&root.join("examples"), &mut positives);
    collect_entries(&root.join("demos"), &mut positives);
    collect_flows(
        &root.join("tests").join("suite").join("unit"),
        &mut positives,
    );
    collect_entries(
        &root.join("tests").join("suite").join("function"),
        &mut positives,
    );
    // Entry của chính compiler: `e2e` từng bắt được ở đây một call site lỗi thời mà gate nhanh
    // không thấy — thêm vào để bắt ngay ở `--no-build`.
    let compiler_entry = root.join("compiler-v3/cli/main.flow");
    if compiler_entry.is_file() {
        positives.push(compiler_entry);
    }
    positives.sort();

    // `ok_*` là ca **phải nhận**: đưa vào positives để `--no-build` cũng kiểm `check` + `emit`.
    // Đây là lưới chống báo oan (luật checker mới không được từ chối code hợp lệ).
    let mut negatives = Vec::new();
    for file in sorted_flows(&root.join("checks").join("negative")) {
        let name = file
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if name.starts_with("ok_") {
            positives.push(file);
        } else {
            negatives.push(file);
        }
    }
    positives.sort();
    positives.dedup();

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

    for file in &positives {
        let rel = rel(root, file);
        let Ok(check) = common::exec(&compiler, &["check", &rel], root) else {
            failures.push(format!("{rel}: không chạy được `check`"));
            continue;
        };
        if !check.ok() {
            // Fixture âm nằm lẫn trong `tests/suite/function` (pgtx-*, sdf-*, redis-*) nên
            // `check` đỏ ở đây là bình thường; bộ `suite`/`checker-parity` mới là nơi khẳng định
            // chúng phải đỏ. Gate này chỉ canh chiều "check xanh ⇒ build được".
            skipped += 1;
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
