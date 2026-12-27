//! Gate `proto-check` — parser proto3 của `compiler-v3/proto/pb.flow` (bước 4.5 của gRPC).
//!
//! Hai phần:
//! 1. `tests/proto/*.proto` → `<tên>.txt` phải khớp **từng byte** (AST chuẩn hoá).
//! 2. `tests/proto/errors/*.proto` → `<tên>.err` phải là chuỗi con của lỗi in ra, và lệnh
//!    phải exit khác 0 (kiểm cả thông điệp lỗi, không chỉ "có lỗi").
//!
//! Dùng `gate_compiler` (flowc) giống các gate docs/examples: seed Rust không có lệnh `proto`.

use std::path::Path;

use crate::common::{self, EXE};

pub fn run(root: &Path) -> bool {
    let compiler = common::gate_compiler(root);
    if !compiler.is_file() {
        println!("FAIL: thiếu compiler {}", compiler.display());
        return false;
    }
    let dir = root.join("tests").join("proto");
    let mut failures: Vec<String> = Vec::new();
    let mut checked = 0;

    let cases = collect(&dir, "proto");
    if cases.is_empty() {
        println!("FAIL: không có ca nào trong {}", dir.display());
        return false;
    }
    for case in &cases {
        checked += 1;
        let name = stem(case);
        let expected_path = case.with_extension("txt");
        let Ok(expected) = common::read_text(&expected_path) else {
            failures.push(format!("{name}: thiếu {}", expected_path.display()));
            continue;
        };
        match common::exec(&compiler, &["proto", &case.to_string_lossy()], root) {
            Ok(run) if run.ok() => {
                let got = run.stdout.replace("\r\n", "\n");
                if got != expected {
                    failures.push(format!(
                        "{name}: AST khác golden\n--- mong đợi ---\n{expected}--- nhận được ---\n{got}"
                    ));
                }
            }
            Ok(run) => failures.push(format!("{name}: lệnh lỗi\n{}", run.detail().trim())),
            Err(e) => failures.push(format!("{name}: không chạy được compiler: {e}")),
        }
        // `<tên>.flow`: source Flow sinh từ `.proto` (`--flow`).
        let flow_path = case.with_extension("flow");
        if let Ok(expected_flow) = common::read_text(&flow_path) {
            match common::exec(
                &compiler,
                &["proto", &case.to_string_lossy(), "--flow"],
                root,
            ) {
                Ok(run) if run.ok() => {
                    let got = run.stdout.replace("\r\n", "\n");
                    if got != expected_flow {
                        failures.push(format!(
                            "{name}: source Flow khác golden\n--- mong đợi ---\n{expected_flow}--- nhận được ---\n{got}"
                        ));
                    }
                }
                Ok(run) => {
                    failures.push(format!("{name} --flow: lệnh lỗi\n{}", run.detail().trim()))
                }
                Err(e) => failures.push(format!("{name} --flow: không chạy được: {e}")),
            }
            // Biên dịch thật: bắt lỗi trong phần **sinh encode/decode** (`__pb_encode_*`),
            // thứ mà so text không phát hiện được.
            let build_dir = root.join("target").join("proto-check").join(&name);
            let entry = build_dir.join("main.flow");
            let out = build_dir.join(format!("pb{EXE}"));
            if let Err(e) = std::fs::create_dir_all(&build_dir) {
                failures.push(format!(
                    "{name}: không tạo được {}: {e}",
                    build_dir.display()
                ));
                continue;
            }
            if let Err(e) = std::fs::copy(&flow_path, &entry) {
                failures.push(format!("{name}: không copy được flow: {e}"));
                continue;
            }
            match common::exec(
                &compiler,
                &[
                    "build",
                    &entry.to_string_lossy(),
                    "--out",
                    &out.to_string_lossy(),
                ],
                root,
            ) {
                Ok(run) if run.ok() && out.is_file() => {}
                Ok(run) => failures.push(format!(
                    "{name}: Flow sinh từ .proto không build được\n{}",
                    run.detail().trim()
                )),
                Err(e) => failures.push(format!("{name}: build lỗi: {e}")),
            }
        }
    }

    let err_dir = dir.join("errors");
    for case in collect(&err_dir, "proto") {
        checked += 1;
        let name = format!("errors/{}", stem(&case));
        let expected_path = case.with_extension("err");
        let Ok(expected) = common::read_text(&expected_path) else {
            failures.push(format!("{name}: thiếu {}", expected_path.display()));
            continue;
        };
        match common::exec(&compiler, &["proto", &case.to_string_lossy()], root) {
            Ok(run) if run.ok() => {
                failures.push(format!("{name}: mong lỗi nhưng parse thành công"));
            }
            Ok(run) => {
                let all = format!("{}{}", run.stderr, run.stdout);
                if !all.contains(expected.trim()) {
                    failures.push(format!(
                        "{name}: lỗi không chứa {:?}\n{}",
                        expected.trim(),
                        all.trim()
                    ));
                }
            }
            Err(e) => failures.push(format!("{name}: không chạy được compiler: {e}")),
        }
    }

    if failures.is_empty() {
        println!("PASS: proto-check ({checked} ca)");
        return true;
    }
    println!("FAIL — {} ca hỏng:", failures.len());
    for failure in &failures {
        println!("  - {failure}");
    }
    false
}

fn collect(dir: &Path, extension: &str) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some(extension) {
            out.push(path);
        }
    }
    out.sort();
    out
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}
