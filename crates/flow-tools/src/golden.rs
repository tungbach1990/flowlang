//! Golden Rust do **flowc** sinh — nguồn sự thật cho codegen. Lưu ở `tests/golden-v3/<tên>.rs`;
//! `flow-tools golden` so output hiện tại với chúng (`--write` để sinh lại khi đổi codegen có chủ ý).
//!
//! Sinh lại (chỉ khi đổi codegen có chủ ý, cùng commit):
//!
//! ```powershell
//! cargo run -q -p flow-tools -- golden --write
//! ```
//!
//! Nội dung golden là Rust **có nhúng grants** (sinh qua `build --emit-rust` trên `examples/`,
//! nơi có `Flow.toml`), đúng thứ `e2e` so sánh.

use std::path::Path;

use crate::common;

/// Danh sách chương trình có golden (trùng danh sách của `e2e`).
pub const GOLDENS: &[&str] = &[
    "api_framework",
    "nested_assign",
    "hello",
    "vars",
    "functions",
    "control",
    "enums",
    "records",
    "lists",
    "maps",
    "files",
    "json",
    "logging",
    "http",
    "parallel",
    "job",
];

pub fn dir(root: &Path) -> std::path::PathBuf {
    root.join("tests").join("golden-v3")
}

/// Rust do `flowc` sinh cho một chương trình trong `examples/`.
pub fn emit(root: &Path, compiler: &Path, name: &str) -> Result<String, String> {
    let out = root.join("target").join(format!("golden-{name}"));
    let result = common::exec(
        compiler,
        &[
            "build",
            &format!("examples/{name}.flow"),
            "--emit-rust",
            "--out",
            &out.to_string_lossy(),
        ],
        root,
    )
    .map_err(|e| format!("chạy {name}: {e}"))?;
    if !result.ok() {
        return Err(format!("emit {name} lỗi\n{}", result.detail().trim()));
    }
    Ok(result.stdout.replace("\r\n", "\n"))
}

/// So (hoặc ghi) golden. Trả danh sách lỗi.
pub fn check_or_write(root: &Path, write: bool) -> Vec<String> {
    let compiler = common::gate_compiler(root);
    if !compiler.is_file() {
        return vec![format!("thiếu compiler {}", compiler.display())];
    }
    let dir = dir(root);
    let mut failures = Vec::new();
    for name in GOLDENS {
        let path = dir.join(format!("{name}.rs"));
        let generated = match emit(root, &compiler, name) {
            Ok(text) => text,
            Err(e) => {
                failures.push(e);
                continue;
            }
        };
        if write {
            if let Err(e) = std::fs::create_dir_all(&dir) {
                failures.push(format!("tạo {}: {e}", dir.display()));
                break;
            }
            if let Err(e) = std::fs::write(&path, &generated) {
                failures.push(format!("ghi {}: {e}", path.display()));
            }
            continue;
        }
        match std::fs::read_to_string(&path) {
            Ok(expected) => {
                let expected = expected.replace("\r\n", "\n");
                if expected != generated {
                    failures.push(format!(
                        "{name}: Rust sinh khác golden — nếu cố ý, chạy `flow-tools golden --write`"
                    ));
                }
            }
            Err(e) => failures.push(format!("{name}: đọc {}: {e}", path.display())),
        }
    }
    failures
}

/// Lệnh `flow-tools golden`.
pub fn run(root: &Path, write: bool) -> bool {
    let failures = check_or_write(root, write);
    if !failures.is_empty() {
        println!("FAIL — {} lỗi:", failures.len());
        for failure in &failures {
            println!("  - {failure}");
        }
        return false;
    }
    if write {
        println!(
            "OK — ghi {} golden vào {}",
            GOLDENS.len(),
            dir(root).display()
        );
    } else {
        println!(
            "PASS: golden-v3 ({} chương trình khớp flowc)",
            GOLDENS.len()
        );
    }
    true
}
