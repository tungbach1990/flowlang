//! Golden Rust do **flowc** sinh — nguồn sự thật cho codegen. Lưu ở `tests/golden-v3/<tên>.rs`;
//! `flow-tools golden` so output hiện tại với chúng (`--write` để sinh lại khi đổi codegen có chủ ý).
//!
//! Sinh lại (chỉ khi đổi codegen có chủ ý, cùng commit):
//!
//! ```powershell
//! cargo run -q -p flow-tools -- golden --write
//! ```
//!
//! Cùng gate này ghim số `.clone()` của mã sinh ra (`tests/golden-v3/clones.txt`, kể cả snapshot của chính
//! compiler) để bản chép thừa không tăng lại, và cấm hai hình dạng luôn sai: `&mut <…>.clone()` (sửa trên
//! bản chép, người gọi không thấy thay đổi — Rust không báo) và `.clone()).clone()`.
//!
//! Nội dung golden là Rust **có nhúng grants** (sinh qua `build --emit-rust` trên `examples/`,
//! nơi có `Flow.toml`), đúng thứ `e2e` so sánh.

use std::path::Path;

use crate::common;

/// Danh sách chương trình có golden (trùng danh sách của `e2e`).
pub const GOLDENS: &[&str] = &[
    "api_framework",
    "nested_assign",
    "borrow_place",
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

/// Snapshot của compiler: chương trình Flow lớn nhất trong repo, đếm `.clone()` ở đây có ý nghĩa nhất.
const SNAPSHOT: &str = "bootstrap/flowc/main.rs";

fn count_clones(code: &str) -> usize {
    code.matches(".clone()").count()
}

/// Đối số `&mut <biểu thức>` của một lời gọi, cắt ở dấu phẩy/ngoặc đóng cùng cấp.
fn mut_operand(rest: &str) -> &str {
    let mut depth = 0i32;
    for (at, c) in rest.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => return &rest[..at],
            ')' | ']' | '}' => depth -= 1,
            ',' | ';' | '\n' if depth == 0 => return &rest[..at],
            _ => {}
        }
    }
    rest
}

/// Hình dạng chép luôn sai trong mã sinh ra.
fn bad_copies(name: &str, code: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(at) = code
        .match_indices("&mut ")
        .map(|(at, m)| at + m.len())
        .find(|at| {
            code.get(*at..)
                .is_some_and(|rest| mut_operand(rest).trim_end().ends_with(".clone()"))
        })
    {
        let shown = code.get(at..).map(mut_operand).unwrap_or_default();
        out.push(format!(
            "{name}: `&mut {shown}` sửa trên bản chép — thay đổi bị mất"
        ));
    }
    let doubled = code.matches(".clone()).clone()").count();
    if doubled > 0 {
        out.push(format!("{name}: {doubled} chỗ chép hai lần liền nhau"));
    }
    out
}

/// So (hoặc ghi) số `.clone()`: tăng là lỗi, giảm thì nhắc ghi lại để giữ mức mới.
fn check_clones(root: &Path, write: bool, counts: &[(String, usize)]) -> Vec<String> {
    let path = dir(root).join("clones.txt");
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let known: std::collections::BTreeMap<&str, usize> = old
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once(' '))
        .filter_map(|(name, count)| count.trim().parse().ok().map(|count| (name, count)))
        .collect();
    let mut failures = Vec::new();
    let mut text = String::from(
        "# Số `.clone()` trong mã Rust sinh ra (`flow-tools golden --write`). Tăng phải có lý do trong commit.\n",
    );
    for (name, count) in counts {
        text.push_str(&format!("{name} {count}\n"));
        let before = known.get(name.as_str()).copied();
        if write {
            if before != Some(*count) {
                println!("clones {name}: {before:?} -> {count}");
            }
            continue;
        }
        if before != Some(*count) {
            failures.push(format!(
                "{name}: {count} `.clone()`, clones.txt ghi {before:?} — bớt được bản chép (hoặc tăng có \
                 lý do) thì chạy `flow-tools golden --write`"
            ));
        }
    }
    if write {
        if let Err(e) = std::fs::write(&path, text) {
            failures.push(format!("ghi {}: {e}", path.display()));
        }
    }
    failures
}

/// So (hoặc ghi) golden. Trả danh sách lỗi.
pub fn check_or_write(root: &Path, write: bool) -> Vec<String> {
    let compiler = common::gate_compiler(root);
    if !compiler.is_file() {
        return vec![format!("thiếu compiler {}", compiler.display())];
    }
    let dir = dir(root);
    let mut failures = Vec::new();
    let mut counts = Vec::new();
    match std::fs::read_to_string(root.join(SNAPSHOT)) {
        Ok(code) => {
            failures.extend(bad_copies(SNAPSHOT, &code));
            counts.push((SNAPSHOT.to_string(), count_clones(&code)));
        }
        Err(e) => failures.push(format!("đọc {SNAPSHOT}: {e}")),
    }
    for name in GOLDENS {
        let path = dir.join(format!("{name}.rs"));
        let generated = match emit(root, &compiler, name) {
            Ok(text) => text,
            Err(e) => {
                failures.push(e);
                continue;
            }
        };
        failures.extend(bad_copies(name, &generated));
        counts.push((name.to_string(), count_clones(&generated)));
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
    failures.extend(check_clones(root, write, &counts));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_writes_that_land_on_a_copy() {
        let lost = "    f(&mut w.maps[(i + 1) as usize].one.clone(), 2);\n";
        assert_eq!(bad_copies("x", lost).len(), 1);
        let kept = "    f(&mut w.maps[i as usize].one, a.clone());\n    let n: &mut T = &mut x;\n";
        assert!(bad_copies("x", kept).is_empty());
        assert_eq!(bad_copies("x", "(a.clone()).clone()").len(), 1);
    }
}
