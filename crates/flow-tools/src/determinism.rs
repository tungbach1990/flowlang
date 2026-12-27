//! Gate tất định: cùng một file, hai **tiến trình** riêng, phải phát ra Rust giống từng byte.
//!
//! Vì sao tách riêng khỏi `e2e`/`golden`: hai lần chạy trong cùng tiến trình dùng chung hash seed nên
//! không bắt được chỗ nào lỡ dùng `HashMap` (thứ tự lặp đổi theo seed). Chạy hai tiến trình thì seed
//! khác nhau, nên gate này bắt được đúng lớp lỗi "thứ tự không xác định lọt vào codegen"
//! (`AGENTS.md` #7).
//!
//! Phạm vi: entry của compiler + vài chương trình đại diện (record/enum/list/map/async). Không chạy
//! `cargo build` — chỉ so mã sinh ra, nên gate rẻ.

use std::path::Path;

use crate::common;

/// Chương trình đại diện: đủ hình dạng để lộ thứ tự không xác định (map, enum, async, module).
const PROGRAMS: [&str; 6] = [
    "compiler-v3/cli/main.flow",
    "examples/enums.flow",
    "examples/maps.flow",
    "examples/modules.flow",
    "examples/functions.flow",
    "demos/todo-cli/main.flow",
];

pub fn run(root: &Path) -> bool {
    let compiler = common::gate_compiler(root);
    if !compiler.is_file() {
        println!("FAIL: thiếu compiler {}", compiler.display());
        return false;
    }
    let mut failures = Vec::new();
    let mut checked = 0;

    for program in PROGRAMS {
        let path = root.join(program);
        if !path.is_file() {
            failures.push(format!("{program}: không có file"));
            continue;
        }
        let first = match emit(&compiler, program, root) {
            Some(text) => text,
            None => {
                failures.push(format!("{program}: `emit --rust` lỗi"));
                continue;
            }
        };
        let second = match emit(&compiler, program, root) {
            Some(text) => text,
            None => {
                failures.push(format!("{program}: `emit --rust` lỗi ở lần hai"));
                continue;
            }
        };
        checked += 1;
        if first != second {
            failures.push(format!(
                "{program}: hai tiến trình phát Rust KHÁC nhau ({} vs {} byte) — codegen phụ thuộc thứ tự không xác định",
                first.len(),
                second.len()
            ));
        }
    }

    if !failures.is_empty() {
        println!("FAIL — {} lỗi", failures.len());
        for failure in &failures {
            println!("  - {failure}");
        }
        return false;
    }
    println!("OK — {checked} chương trình phát Rust giống từng byte ở hai tiến trình riêng");
    true
}

fn emit(compiler: &Path, program: &str, root: &Path) -> Option<String> {
    let run = common::exec(compiler, &["emit", "--rust", program], root).ok()?;
    if !run.ok() || run.stdout.trim().is_empty() {
        return None;
    }
    Some(run.stdout)
}
