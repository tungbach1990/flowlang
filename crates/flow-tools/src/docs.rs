//! Mọi khối ```flow trong [`DOCS`] phải `flow check` được.

use std::fs;
use std::path::Path;

use crate::common;

/// Tài liệu mà người đọc sẽ chép code ra chạy.
const DOCS: [&str; 2] = ["docs/ai-guide.md", "docs/formal.md"];

/// `(dòng bắt đầu, nội dung)` cho mỗi khối ```flow.
fn blocks(text: &str) -> Vec<(usize, String)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        if lines[index].trim() == "```flow" {
            let start = index + 2; // 1-based, sau dòng mở
            let mut body = String::new();
            index += 1;
            while index < lines.len() && lines[index].trim() != "```" {
                body.push_str(lines[index]);
                body.push('\n');
                index += 1;
            }
            out.push((start, body));
        }
        index += 1;
    }
    out
}

fn is_gui(code: &str) -> bool {
    code.contains("use gui") || code.contains("gui.")
}

pub fn run(root: &Path, flow: Option<&Path>, quiet: bool) -> bool {
    let flow = flow
        .map(Path::to_path_buf)
        .unwrap_or_else(|| common::gate_compiler(root));

    if !flow.is_file() {
        println!("FAIL: thiếu {} — chạy `cargo build` trước", flow.display());
        return false;
    }
    let work = root.join("target").join("docs-check");
    if let Err(e) = fs::create_dir_all(&work) {
        println!("FAIL: tạo {}: {e}", work.display());
        return false;
    }
    if let Err(e) = common::write_text(&work.join("Flow.toml"), common::ALL_CAPS_MANIFEST) {
        println!("FAIL: ghi Flow.toml: {e}");
        return false;
    }

    let mut found: Vec<(&str, usize, String)> = Vec::new();
    for doc in DOCS {
        match common::read_text(&root.join(doc)) {
            Ok(text) => {
                found.extend(
                    blocks(&text)
                        .into_iter()
                        .map(|(line, code)| (doc, line, code)),
                );
            }
            Err(e) => {
                println!("FAIL: đọc {doc}: {e}");
                return false;
            }
        }
    }

    let mut failures: Vec<String> = Vec::new();
    let mut checked = 0usize;
    let mut skipped = 0usize;

    for (doc, line, code) in found {
        // GUI chỉ có trên Windows: bỏ qua để CI Linux vẫn kiểm phần còn lại.
        if !cfg!(windows) && is_gui(&code) {
            skipped += 1;
            continue;
        }
        let path = work.join(format!(
            "{}_{line}.flow",
            doc.trim_start_matches("docs/").trim_end_matches(".md")
        ));
        if let Err(e) = common::write_text(&path, &code) {
            failures.push(format!("{doc}:{line}: ghi block lỗi: {e}"));
            continue;
        }
        let result = match common::exec(&flow, &["check", &path.to_string_lossy()], &work) {
            Ok(result) => result,
            Err(e) => {
                failures.push(format!("{doc}:{line}: chạy flow lỗi: {e}"));
                continue;
            }
        };
        if !result.ok() || !result.stdout.contains("ok") {
            let detail: Vec<String> = result
                .detail()
                .trim()
                .lines()
                .map(|row| format!("    {row}"))
                .collect();
            failures.push(format!(
                "{doc}:{line}: khối ```flow không check được\n{}",
                detail.join("\n")
            ));
        }
        checked += 1;
    }

    if !failures.is_empty() {
        println!("FAIL — {} khối hỏng", failures.len());
        for failure in &failures {
            println!("  - {failure}");
        }
        return false;
    }

    let note = if skipped > 0 {
        format!(", bỏ qua {skipped} khối GUI (không phải Windows)")
    } else {
        String::new()
    };
    if !quiet {
        println!(
            "OK — {checked} khối ```flow trong {} check sạch{note}",
            DOCS.join(", ")
        );
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_report_first_body_line() {
        let text = "# t\n```flow\nlet a = 1\nprint(a)\n```\n";
        let found = blocks(text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, 3);
        assert_eq!(found[0].1, "let a = 1\nprint(a)\n");
    }

    #[test]
    fn blocks_ignore_other_languages() {
        let text = "```rust\nfn main() {}\n```\n```flow\nprint(1)\n```\n";
        let found = blocks(text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1, "print(1)\n");
    }

    #[test]
    fn gui_blocks_are_recognised() {
        assert!(is_gui("use gui\nlet a = gui.msgbox(\"x\")"));
        assert!(!is_gui("use fs\n"));
    }
}
