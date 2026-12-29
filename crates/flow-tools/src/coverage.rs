//! Gate tài liệu: **mỗi API phải có ví dụ chạy được**, và **bộ demo phải dùng đủ API**.
//!
//! Hai lệnh:
//!
//! - `check-examples` — `docs/api-examples.md` có đúng một mục `## <api id>` cho mỗi API
//!   trong registry (không thừa, không thiếu), mỗi mục có **một** khối ```flow và khối đó
//!   `flow check` sạch.
//! - `check-demos` — mỗi `demos/<tên>/` có `main.flow`, `Flow.toml`, `README.md`; `main.flow`
//!   `flow check` sạch; và **hợp** các demo phủ hết mọi API trong registry.
//!
//! Nhờ vậy "docs 100%" là điều kiện build chứ không phải lời hứa: thêm API mà quên ví dụ,
//! hoặc viết ví dụ sai, hoặc demo bỏ sót API đều làm gate đỏ.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use crate::common;

/// `api id -> module`, đọc thẳng `registry/*.toml` (bỏ `capabilities.toml`).
fn registry_ids(root: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for (module, api) in crate::common::registry_apis(root)? {
        if matches!(
            module.as_str(),
            "capabilities" | "rules" | "types" | "features"
        ) {
            continue;
        }
        let Some(id) = api.get("id").and_then(|v| v.as_str()) else {
            continue;
        };
        out.insert(id.to_string(), module);
    }
    Ok(out)
}

/// `(api id, nội dung khối ```flow, dòng bắt đầu)` cho mỗi mục `## <id>`.
fn example_sections(text: &str) -> Vec<(String, Option<String>, usize)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<(String, Option<String>, usize)> = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index].trim();
        if let Some(rest) = line.strip_prefix("## ") {
            let id = rest.split_whitespace().next().unwrap_or("").to_string();
            let header = index + 1;
            // Khối ```flow đầu tiên sau tiêu đề, dừng ở tiêu đề kế tiếp.
            let mut block: Option<String> = None;
            let mut cursor = index + 1;
            while cursor < lines.len() {
                if lines[cursor].trim().starts_with("## ") {
                    break;
                }
                if lines[cursor].trim() == "```flow" {
                    let mut body = String::new();
                    cursor += 1;
                    while cursor < lines.len() && lines[cursor].trim() != "```" {
                        body.push_str(lines[cursor]);
                        body.push('\n');
                        cursor += 1;
                    }
                    block = Some(body);
                    break;
                }
                cursor += 1;
            }
            out.push((id, block, header));
            index = cursor;
            continue;
        }
        index += 1;
    }
    out
}

fn flow_bin(root: &Path, flow: Option<&Path>) -> std::path::PathBuf {
    flow.map(Path::to_path_buf)
        .unwrap_or_else(|| common::gate_compiler(root))
}

/// Chạy `flow check` cho nhiều file, **song song** theo số nhân.
///
/// Mỗi lần check là một process (~10 ms, phần lớn là khởi động process); 134 ví dụ chạy
/// tuần tự mất ~1,7 s. Chạy song song còn vài trăm ms. Chế độ `build` giữ tuần tự: nhiều
/// `cargo` dùng chung target dir sẽ tranh khoá và chậm hơn, không nhanh hơn.
fn run_jobs(
    flow: &Path,
    dir: &Path,
    jobs: &[(PathBuf, String)],
    build: bool,
    workers: Option<usize>,
) -> Vec<String> {
    let mut failures = Vec::new();
    if jobs.is_empty() {
        return failures;
    }
    if build {
        for (file, label) in jobs {
            build_one(flow, dir, file, label, &mut failures);
        }
        return failures;
    }

    let workers = workers.unwrap_or_else(|| {
        std::thread::available_parallelism()
            .map(|value| value.get())
            .unwrap_or(4)
    });
    let workers = workers.clamp(1, 64);
    let next = AtomicUsize::new(0);
    let collected: Mutex<Vec<String>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some((file, label)) = jobs.get(index) else {
                    return;
                };
                let mut local = Vec::new();
                check_one(flow, dir, file, label, &mut local);
                if local.is_empty() {
                    continue;
                }
                match collected.lock() {
                    Ok(mut guard) => guard.append(&mut local),
                    Err(poisoned) => poisoned.into_inner().append(&mut local),
                }
            });
        }
    });
    match collected.into_inner() {
        Ok(list) => list,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// In lỗi theo thứ tự cố định: chạy song song nhưng output không được nhảy lung tung.
fn report(failures: &mut [String], ok_message: String) -> bool {
    failures.sort();
    if failures.is_empty() {
        println!("{ok_message}");
        return true;
    }
    println!("FAIL — {} lỗi", failures.len());
    for failure in failures.iter() {
        println!("  - {failure}");
    }
    false
}

fn check_one(flow: &Path, dir: &Path, file: &Path, label: &str, failures: &mut Vec<String>) {
    match common::exec(flow, &["check", &file.to_string_lossy()], dir) {
        Ok(result) if result.ok() && result.stdout.contains("ok") => {}
        Ok(result) => failures.push(format!(
            "{label}: `flow check` không sạch\n{}",
            indent(&result.detail())
        )),
        Err(e) => failures.push(format!("{label}: chạy flow lỗi: {e}")),
    }
}

/// Biên dịch thật (chậm hơn `check` nhiều): bắt lỗi chỉ hiện lúc sinh Rust, ví dụ dùng
/// `?` sai chỗ hay kiểu generic bị ghi cứng.
fn build_one(flow: &Path, dir: &Path, file: &Path, label: &str, failures: &mut Vec<String>) {
    let out = dir.join("bin").join(format!(
        "{}.bin",
        file.file_stem().and_then(|s| s.to_str()).unwrap_or("x")
    ));
    if let Some(parent) = out.parent() {
        let _ = fs::create_dir_all(parent);
    }
    match common::exec(
        flow,
        &[
            "build",
            &file.to_string_lossy(),
            "--out",
            &out.to_string_lossy(),
        ],
        dir,
    ) {
        Ok(result) if result.ok() => {}
        Ok(result) => failures.push(format!("{label}: build lỗi\n{}", indent(&result.detail()))),
        Err(e) => failures.push(format!("{label}: chạy flow lỗi: {e}")),
    }
}

fn indent(text: &str) -> String {
    text.trim()
        .lines()
        .map(|row| format!("    {row}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Mỗi API có đúng một ví dụ, và ví dụ đó chạy được.
pub fn check_examples(
    root: &Path,
    flow: Option<&Path>,
    build: bool,
    workers: Option<usize>,
) -> bool {
    let flow = flow_bin(root, flow);
    println!("dùng CLI: {}", flow.display());
    if !flow.is_file() {
        println!("FAIL: thiếu {} — chạy `cargo build` trước", flow.display());
        return false;
    }
    let doc = root.join("docs").join("api-examples.md");
    let text = match common::read_text(&doc) {
        Ok(text) => text,
        Err(e) => {
            println!("FAIL: đọc {}: {e}", doc.display());
            return false;
        }
    };

    let work = root.join("target").join("examples-check");
    if let Err(e) = fs::create_dir_all(&work) {
        println!("FAIL: tạo {}: {e}", work.display());
        return false;
    }
    if let Err(e) = common::write_text(&work.join("Flow.toml"), common::ALL_CAPS_MANIFEST) {
        println!("FAIL: ghi Flow.toml: {e}");
        return false;
    }

    let apis = match registry_ids(root) {
        Ok(apis) => apis,
        Err(e) => {
            println!("FAIL: {e}");
            return false;
        }
    };
    let sections = example_sections(&text);

    let mut failures: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut jobs: Vec<(PathBuf, String)> = Vec::new();

    for (id, block, line) in &sections {
        let label = format!("docs/api-examples.md:{line} ({id})");
        if !apis.contains_key(id) {
            failures.push(format!("{label}: api không có trong registry"));
            continue;
        }
        if !seen.insert(id.clone()) {
            failures.push(format!("{label}: mục trùng"));
            continue;
        }
        let Some(code) = block else {
            failures.push(format!("{label}: thiếu khối ```flow"));
            continue;
        };
        let file = work.join(format!("{}.flow", id.replace('.', "_")));
        if let Err(e) = common::write_text(&file, code) {
            failures.push(format!("{label}: ghi file lỗi: {e}"));
            continue;
        }
        jobs.push((file, label));
    }

    failures.extend(run_jobs(&flow, &work, &jobs, build, workers));

    for id in apis.keys() {
        if !seen.contains(id) {
            failures.push(format!("docs/api-examples.md: thiếu ví dụ cho `{id}`"));
        }
    }

    report(
        &mut failures,
        format!(
            "OK — {} API đều có ví dụ ```flow check sạch",
            sections.len()
        ),
    )
}

/// Dạng gọi của một API trong mã Flow: khác nhau theo module.
///
/// - `core.*` gọi bằng tên ngắn (`core.print` → `print(`), riêng namespace `list.`/`map.`/
///   `str.`/`time.`/`path.` thì gọi đúng phần sau `core.` (`list.map(`).
/// - `ws.*` là method trên `WsConn` (`conn.recv()`), nên chỉ khớp tên method; riêng `ws.connect`, `ws.send_many*` gọi đủ tên, `ws.hub_x` gọi là `hub.x`
///   (`pg.connect`/`redis.connect` không được tính thay).
/// - còn lại khớp đầy đủ `module.tên(`.
fn call_form(id: &str, module: &str) -> String {
    if module == "core" {
        return format!("{}(", id.trim_start_matches("core."));
    }
    if let Some(method) = id.strip_prefix("ws.hub_") {
        return format!("hub.{method}(");
    }
    if module == "ws" && id != "ws.connect" && !id.starts_with("ws.send_many") {
        let tail = id.rsplit('.').next().unwrap_or(id);
        return format!("{tail}(");
    }
    format!("{id}(")
}

fn demo_sources(dir: &Path) -> Vec<std::path::PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<std::path::PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(demo_sources(&path));
        } else if path.extension().and_then(|e| e.to_str()) == Some("flow") {
            out.push(path);
        }
    }
    out
}

/// Mỗi demo hợp lệ và cả bộ phủ hết API.
pub fn check_demos(root: &Path, flow: Option<&Path>, workers: Option<usize>) -> bool {
    let flow = flow_bin(root, flow);
    println!("dùng CLI: {}", flow.display());
    if !flow.is_file() {
        println!("FAIL: thiếu {} — chạy `cargo build` trước", flow.display());
        return false;
    }
    let demos_dir = root.join("demos");
    let Ok(entries) = fs::read_dir(&demos_dir) else {
        println!("FAIL: thiếu thư mục {}", demos_dir.display());
        return false;
    };

    let mut failures: Vec<String> = Vec::new();
    let mut demos: Vec<std::path::PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    demos.sort();

    let mut corpus = String::new();
    let mut jobs: Vec<(PathBuf, String)> = Vec::new();
    for demo in &demos {
        let name = demo
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        for required in ["main.flow", "Flow.toml", "README.md"] {
            if !demo.join(required).is_file() {
                failures.push(format!("demos/{name}: thiếu {required}"));
            }
        }
        let main = demo.join("main.flow");
        if main.is_file() {
            jobs.push((main, format!("demos/{name}/main.flow")));
        }
        for source in demo_sources(demo) {
            if let Ok(text) = fs::read_to_string(&source) {
                corpus.push_str(&text);
                corpus.push('\n');
            }
        }
    }
    let count = jobs.len();
    failures.extend(run_jobs(&flow, &demos_dir, &jobs, false, workers));

    let apis = match registry_ids(root) {
        Ok(apis) => apis,
        Err(e) => {
            println!("FAIL: {e}");
            return false;
        }
    };
    let mut missing: Vec<String> = Vec::new();
    for (id, module) in &apis {
        if !corpus.contains(&call_form(id, module)) {
            missing.push(id.clone());
        }
    }
    if !missing.is_empty() {
        failures.push(format!(
            "bộ demo chưa dùng {} API: {}",
            missing.len(),
            missing.join(", ")
        ));
    }

    report(
        &mut failures,
        format!(
            "OK — {count} demo `flow check` sạch, phủ {}/{} API",
            apis.len(),
            apis.len()
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_need_one_flow_block_each() {
        let text = "## core.print\n\n```flow\nprint(1)\n```\n\n## core.len\n\nkhông có khối\n";
        let found = example_sections(text);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].0, "core.print");
        assert_eq!(found[0].1.as_deref(), Some("print(1)\n"));
        assert_eq!(found[1].0, "core.len");
        assert!(found[1].1.is_none(), "mục thiếu khối phải là None");
    }

    #[test]
    fn call_forms_follow_module_naming() {
        assert_eq!(call_form("core.print", "core"), "print(");
        assert_eq!(call_form("core.list.map", "core"), "list.map(");
        assert_eq!(call_form("fs.read_text", "fs"), "fs.read_text(");
        assert_eq!(call_form("ws.send", "ws"), "send(");
        assert_eq!(call_form("ws.connect", "ws"), "ws.connect(");
        assert_eq!(call_form("ws.send_many", "ws"), "ws.send_many(");
        assert_eq!(call_form("ws.hub_send", "ws"), "hub.send(");
    }
}
