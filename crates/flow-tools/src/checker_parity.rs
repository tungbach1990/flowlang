//! Gate `checker-parity` — `flowc` phải báo đúng mã lỗi kỳ vọng trên mọi chương trình sai
//! trong `checks/negative/`.
//!
//! Không so với snapshot `bootstrap/flowc` nữa: snapshot là output cơ học của codegen; thay đổi
//! checker không cần sinh lại snapshot, và fixed point do `bootstrap-check` giữ. Gate nay chỉ canh
//! hành vi checker hiện tại với bộ ca âm (gồm lưới `ok_*` chống báo oan).
//!
//! Mỗi file khai `// expect: E2004` (mã mong đợi) và có thể `// flowc: ...` (giữ tương thích; nếu
//! có thì phải trùng `expect`). `flowc: skip` bị coi là chưa đạt.

use std::path::Path;

use crate::common;

/// Một ca âm tính đọc từ `checks/negative/*.flow`.
struct Case {
    file: String,
    expect: String,
}

pub fn run(root: &Path) -> bool {
    let dir = root.join("checks").join("negative");
    let mut cases: Vec<Case> = Vec::new();
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) => {
            println!("FAIL: không đọc được {}: {e}", dir.display());
            return false;
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("flow") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let expect = directive(&text, "// expect:").unwrap_or_else(|| "E2003".to_string());
        let flowc = directive(&text, "// flowc:").unwrap_or_else(|| expect.clone());
        if flowc == "skip" {
            println!(
                "FAIL: {} còn `flowc: skip` — port xong rồi mới đếm",
                path.display()
            );
            return false;
        }
        if flowc != expect {
            println!(
                "FAIL: {} có expect={expect} lệch flowc={flowc}",
                path.display()
            );
            return false;
        }
        cases.push(Case {
            file: format!("checks/negative/{}", entry.file_name().to_string_lossy()),
            expect,
        });
    }
    cases.sort_by(|a, b| a.file.cmp(&b.file));
    if cases.is_empty() {
        println!("FAIL: không có ca nào trong {}", dir.display());
        return false;
    }

    let flowc = crate::wasm_check::cli_binary(root);
    if !flowc.is_file() {
        println!("FAIL: thiếu CLI flowc={}", flowc.display());
        return false;
    }
    println!("flowc: {}", flowc.display());

    // `flowc3` là bản **cache** của `selfhost-cli`: nếu cũ hơn source thì gate sẽ đo compiler cũ.
    if let Some(stale) = stale_since(root, &flowc) {
        println!(
            "FAIL: flowc cũ hơn {stale} — chạy `cargo run -p flow-tools -- selfhost-cli --quick` rồi thử lại"
        );
        return false;
    }

    let mut failures: Vec<String> = Vec::new();
    for case in &cases {
        let flowc_code = check(&flowc, root, &case.file);
        if flowc_code != case.expect {
            failures.push(format!(
                "{}: flowc báo {} nhưng kỳ vọng {}",
                case.file, flowc_code, case.expect
            ));
        }
    }

    if !failures.is_empty() {
        println!("FAIL — {} ca lệch:", failures.len());
        for failure in failures.iter().take(10) {
            println!("  - {failure}");
        }
        return false;
    }
    println!(
        "PASS: checker-parity ({}/{} ca khớp)",
        cases.len(),
        cases.len()
    );
    true
}

/// Mã lỗi CLI trả về: `E4001` nếu không thấy mã nào (không phải lỗi checker).
fn check(binary: &Path, root: &Path, file: &str) -> String {
    match common::exec(binary, &["check", file], root) {
        Ok(result) if result.ok() => "ok".to_string(),
        Ok(result) => {
            let text = result.detail();
            let mut best = "E4001".to_string();
            for word in text.split(|c: char| !c.is_ascii_alphanumeric()) {
                if word.len() == 5
                    && word.starts_with('E')
                    && word[1..].chars().all(|c| c.is_ascii_digit())
                {
                    best = word.to_string();
                    break;
                }
            }
            best
        }
        Err(_) => "E0000".to_string(),
    }
}

fn directive(text: &str, prefix: &str) -> Option<String> {
    text.lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix(prefix)
                .map(|rest| rest.trim().to_string())
        })
        .filter(|value| !value.is_empty())
}

/// Source mới nhất mà `flowc` phải trẻ hơn (rỗng = không cũ).
pub(crate) fn stale_since(root: &Path, flowc: &Path) -> Option<String> {
    let built = std::fs::metadata(flowc).ok()?.modified().ok()?;
    let mut newest: Option<(std::time::SystemTime, String)> = None;
    for dir in ["compiler-v3", "registry"] {
        let mut stack = vec![root.join(dir)];
        while let Some(current) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&current) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    // Bỏ qua thư mục build: `compiler-v3/target/**` có `Cargo.toml` sinh tự động,
                    // không phải nguồn compiler.
                    let skip = path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .map(|name| matches!(name, "target" | "build" | ".git"))
                        .unwrap_or(false);
                    if !skip {
                        stack.push(path);
                    }
                    continue;
                }
                let relevant = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|ext| ext == "flow" || ext == "toml")
                    .unwrap_or(false);
                if !relevant {
                    continue;
                }
                let Ok(modified) = entry.metadata().and_then(|m| m.modified()) else {
                    continue;
                };
                if newest
                    .as_ref()
                    .map(|(time, _)| modified > *time)
                    .unwrap_or(true)
                {
                    newest = Some((modified, path.display().to_string()));
                }
            }
        }
    }
    let (time, name) = newest?;
    if time > built {
        Some(name)
    } else {
        None
    }
}
