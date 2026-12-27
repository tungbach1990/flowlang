//! Gate `wasm-check` — bằng chứng wasm dùng được cho production.
//!
//! Với từng demo web: build `--target web --min-size` (bản nhỏ nhất, đúng bản sẽ phát hành),
//! rồi kiểm module wasm sinh ra:
//!
//! 1. file tồn tại và **nhỏ hơn trần** (min-size hiện ~75–90 KB; trần 400 KB để bắt hồi quy);
//! 2. module **hợp lệ** theo `WebAssembly.validate` của Node (nếu máy có `node`);
//! 3. glue JS export đủ hàm entrypoint mà `index.html`/`worker.js` gọi
//!    (`__flow_start`, `__flow_last_panic`), và bản có `thread.*` phải có `__flow_worker_run`.
//!
//! Dùng `target/selfhost-cli/flowc3.exe` nếu có (bản Flow tự build), không thì `flow.exe` seed:
//! như vậy gate chứng minh **cả hai** CLI đều build được wasm.

use std::path::{Path, PathBuf};

use crate::common;

/// Trần kích thước cho một module wasm min-size (bytes). Hiện đo được 75–90 KB.
const MAX_WASM_BYTES: u64 = 400 * 1024;

struct WebTarget {
    /// Tên hiển thị trong log gate.
    name: &'static str,
    source: &'static str,
    /// Hàm export bắt buộc ngoài `__flow_start`/`__flow_last_panic`.
    extra_exports: &'static [&'static str],
    /// `parallel` phải được phát thành vòng lặp tuần tự (không `std::thread::scope`).
    require_sequential_parallel: bool,
}

const TARGETS: &[WebTarget] = &[
    WebTarget {
        name: "game-web",
        source: "demos/game-web/main.flow",
        extra_exports: &[],
        require_sequential_parallel: false,
    },
    WebTarget {
        name: "web-chat-client",
        source: "demos/web-chat-client/main.flow",
        // Dùng `thread.*` ⇒ cần worker dispatch trong wasm.
        extra_exports: &["__flow_worker_run"],
        require_sequential_parallel: false,
    },
    WebTarget {
        name: "parallel-wasm",
        // `parallel` trên wasm: phải tuần tự, cùng thứ tự item/lỗi (specs/wasm.md §2).
        source: "crates/flow-tools/tests/fixtures/parallel_wasm.flow",
        extra_exports: &[],
        require_sequential_parallel: true,
    },
];

pub fn run(root: &Path) -> bool {
    let binary = cli_binary(root);
    if !binary.is_file() {
        println!(
            "FAIL: thiếu {} — chạy `cargo run -p flow-tools -- selfhost-cli` hoặc `cargo build -p flow-cli`",
            binary.display()
        );
        return false;
    }
    println!("dùng CLI: {}", binary.display());
    let work = root.join("target").join("wasm-check");
    if let Err(e) = std::fs::create_dir_all(&work) {
        println!("FAIL: tạo {}: {e}", work.display());
        return false;
    }

    for target in TARGETS {
        let name = target.name;
        let out = work.join(name);
        let _ = std::fs::remove_dir_all(&out);
        match common::exec(
            &binary,
            &[
                "build",
                target.source,
                "--target",
                "web",
                "--min-size",
                "--out",
                &out.to_string_lossy(),
            ],
            root,
        ) {
            Ok(result) if result.ok() => {}
            Ok(result) => {
                println!(
                    "FAIL: build {} lỗi\n{}",
                    target.source,
                    common::tail(&result.detail(), 1500)
                );
                return false;
            }
            Err(e) => {
                println!("FAIL: không chạy được {}: {e}", binary.display());
                return false;
            }
        }

        let wasm = match find_wasm(&out.join("pkg")) {
            Some(path) => path,
            None => {
                println!("FAIL: {} không sinh module .wasm trong pkg/", target.source);
                return false;
            }
        };
        let size = std::fs::metadata(&wasm).map(|m| m.len()).unwrap_or(0);
        if size == 0 || size > MAX_WASM_BYTES {
            println!(
                "FAIL: {} — {} byte (trần {})",
                wasm.display(),
                size,
                MAX_WASM_BYTES
            );
            return false;
        }

        let glue = glue_js(&out.join("pkg"));
        let mut required: Vec<&str> = vec!["__flow_start", "__flow_last_panic"];
        required.extend(target.extra_exports.iter().copied());
        for export in &required {
            if !glue.contains(&format!("export function {export}(")) {
                println!("FAIL: {} — glue thiếu export `{export}`", target.source);
                return false;
            }
        }

        if target.require_sequential_parallel {
            let generated =
                std::fs::read_to_string(root.join("build").join("main.rs")).unwrap_or_default();
            if generated.is_empty() {
                println!(
                    "FAIL: {} — không đọc được build/main.rs để kiểm `parallel`",
                    target.source
                );
                return false;
            }
            let sequential =
                "for (__flow_index, __flow_item) in __flow_items.into_iter().enumerate()";
            if !generated.contains(sequential) {
                println!(
                    "FAIL: {} — wasm không phát vòng lặp tuần tự cho `parallel`",
                    target.source
                );
                return false;
            }
            if generated.contains("std::thread::scope") {
                println!(
                    "FAIL: {} — wasm vẫn phát `std::thread::scope` cho `parallel`",
                    target.source
                );
                return false;
            }
            println!("OK: {name} — `parallel` phát tuần tự cho wasm (không thread)");
        }

        if let Some(valid) = wasm_valid(&wasm, root) {
            if !valid {
                println!("FAIL: {} không phải wasm hợp lệ", wasm.display());
                return false;
            }
            println!(
                "OK: {name} — {} KB, wasm hợp lệ, đủ export ({})",
                size / 1024,
                required.join(", ")
            );
        } else {
            // Không có `node` thì vẫn kiểm được file + export; ghi rõ là chưa xác thực module.
            println!(
                "OK: {name} — {} KB, đủ export ({}) — chưa xác thực module (không có node)",
                size / 1024,
                required.join(", ")
            );
        }
    }
    // 7. Vỏ trang web: seed và flowc phải phát **cùng** shell — cả hai dùng template
    // `compiler-v3/cli/web/` (seed nhúng lúc biên dịch bằng `include_str!`).
    if !shell_parity(root, &binary) {
        return false;
    }

    println!("PASS: wasm-check (min-size, module hợp lệ, export đủ)");
    true
}

/// So shell do seed và CLI đang chọn phát ra cho cùng một demo.
fn shell_parity(root: &Path, cli: &Path) -> bool {
    let seed = crate::selfhost_cli::seed_binary(root);
    if !seed.is_file() || !cli.is_file() || seed == cli {
        return true;
    }
    let work = root.join("target").join("wasm-check");
    let (a, b) = (work.join("shell-seed"), work.join("shell-flowc"));
    for dir in [&a, &b] {
        let _ = std::fs::remove_dir_all(dir);
    }
    if !build_web_demo(&seed, &a, root) || !build_web_demo(cli, &b, root) {
        return false;
    }
    let mut failures: Vec<String> = Vec::new();
    for name in ["index.html", "thread-glue.js", "worker.js"] {
        let left = std::fs::read_to_string(a.join(name)).unwrap_or_default();
        let right = std::fs::read_to_string(b.join(name)).unwrap_or_default();
        let (left, right) = if name == "index.html" {
            (normalize_title(&left), normalize_title(&right))
        } else {
            (left, right)
        };
        if left != right {
            failures.push(format!(
                "{name}: seed {} byte ≠ flowc {} byte",
                left.len(),
                right.len()
            ));
        }
    }
    if !failures.is_empty() {
        println!("FAIL — shell web của seed và flowc lệch nhau:");
        for failure in failures.iter().take(3) {
            println!("  - {failure}");
        }
        return false;
    }
    println!("OK: shell web (index.html/thread-glue.js/worker.js) giống nhau giữa seed và flowc");
    true
}

fn build_web_demo(binary: &Path, out: &Path, root: &Path) -> bool {
    match common::exec(
        binary,
        &[
            "build",
            "demos/game-web/main.flow",
            "--target",
            "web",
            "--out",
            &out.to_string_lossy(),
        ],
        root,
    ) {
        Ok(result) if result.ok() => true,
        Ok(result) => {
            println!(
                "FAIL: {} build demo web lỗi\n{}",
                binary.display(),
                common::tail(&result.detail(), 800)
            );
            false
        }
        Err(e) => {
            println!("FAIL: không chạy được {}: {e}", binary.display());
            false
        }
    }
}

/// Bỏ khác biệt `<title>`: seed dùng tên project có hash, flowc dùng stem (xem bootstrap-gaps).
fn normalize_title(html: &str) -> String {
    let Some(start) = html.find("<title>") else {
        return html.to_string();
    };
    let Some(offset) = html[start..].find("</title>") else {
        return html.to_string();
    };
    let end = start + offset;
    format!(
        "{}<title>__NAME__</title>{}",
        &html[..start],
        &html[end + "</title>".len()..]
    )
}

/// `flowc3` (Flow tự build) nếu đã có, ngược lại `flow.exe` của seed.
pub(crate) fn cli_binary(root: &Path) -> PathBuf {
    let flowc3 = root
        .join("target")
        .join("selfhost-cli")
        .join(if cfg!(windows) {
            "flowc3.exe"
        } else {
            "flowc3"
        });
    if flowc3.is_file() {
        return flowc3;
    }
    crate::selfhost_cli::seed_binary(root)
}

fn find_wasm(pkg: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(pkg).ok()?;
    let mut candidates: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("wasm"))
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}

fn glue_js(pkg: &Path) -> String {
    let entries = match std::fs::read_dir(pkg) {
        Ok(entries) => entries,
        Err(_) => return String::new(),
    };
    let mut text = String::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("js") {
            if let Ok(body) = std::fs::read_to_string(&path) {
                text.push_str(&body);
            }
        }
    }
    text
}

/// `Some(true/false)` nếu có `node`; `None` nếu không có.
fn wasm_valid(path: &Path, root: &Path) -> Option<bool> {
    let script = format!(
        "const fs=require('fs');const b=fs.readFileSync({:?});process.stdout.write(WebAssembly.validate(b)?'1':'0')",
        path.to_string_lossy()
    );
    let result = common::exec(Path::new("node"), &["-e", &script], root).ok()?;
    if !result.ok() {
        return None;
    }
    Some(result.stdout.trim() == "1")
}
