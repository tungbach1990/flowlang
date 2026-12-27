//! Gate đột biến: tìm lỗi "`flow check` sạch nhưng build hỏng".
//!
//! Sinh từ `docs/20261221.md` §0.1 mục 6. Hôm nay ba ca (đọc `xs[i]` thành move, `10 / 0`,
//! `i64::MAX + 1`) được tìm tay; gate này đột biến file `.flow` có sẵn để tự động lặp lại việc
//! đó. Không thêm dependency: bộ sinh giả ngẫu nhiên là LCG tự viết, nên cùng `seed` cho cùng
//! thứ tự biến thể trên mọi máy (AGENTS §7).
//!
//! Nguồn: `examples/*.flow`, `tests/suite/unit/*.flow` (một tầng). Bỏ file `use` module cục bộ
//! (tên module có dấu chấm) và file `check` đang đỏ. Mỗi file × bốn toán tử đột biến:
//! - M1: số nguyên thập phân đầu tiên (ngoài chuỗi/comment) → `0`;
//! - M2: số đó → `9223372036854775807`;
//! - M3: nhân đôi dòng `print(...)` đầu-cột-0 đầu tiên;
//! - M4: `+` nhị phân đầu tiên → `/`.
//!
//! Biến thể ghi vào `target/mutate/`. `check` đỏ ⇒ bỏ qua (đúng). `check` xanh ⇒ `build`;
//! build hỏng là ca FAIL, giữ file lại để người sửa compiler xem. Không chạy file `.exe`.

use std::path::{Path, PathBuf};

use crate::common;

/// Chạy gate. Trả `true` chỉ khi không có ca "check sạch ⇒ build hỏng".
///
/// `limit == 0` nghĩa là không giới hạn (cùng quy ước với `benchmark`), còn `seed` cố định
/// thứ tự xáo trộn để kết quả tất định.
pub fn run(root: &Path, limit: usize, seed: u64) -> bool {
    let Some((compiler, out_dir)) = common::gate_setup(root, "mutate") else {
        return false;
    };

    let mut sources = Vec::new();
    collect_flows(&root.join("examples"), &mut sources);
    collect_flows(&root.join("tests").join("suite").join("unit"), &mut sources);
    sources.sort();
    sources.dedup();

    let mut variants: Vec<Variant> = Vec::new();
    let mut skipped_sources = 0usize;
    let mut green_sources = 0usize;

    for file in &sources {
        let text = match common::read_text(file) {
            Ok(text) => text,
            Err(_) => {
                skipped_sources += 1;
                continue;
            }
        };
        if uses_local_module(&text) {
            skipped_sources += 1;
            continue;
        }
        let rel_source = rel(root, file);
        let green = common::exec(&compiler, &["check", &rel_source], root)
            .map(|run| run.ok())
            .unwrap_or(false);
        if !green {
            skipped_sources += 1;
            continue;
        }
        green_sources += 1;

        let base = base_name(root, file);
        let mask = code_mask(&text);
        for mutation in 1..=4u8 {
            let mutated = match mutation {
                1 => mutate_int(&text, &mask, "0"),
                2 => mutate_int(&text, &mask, "9223372036854775807"),
                3 => mutate_dup_print(&text),
                4 => mutate_plus_to_div(&text, &mask),
                _ => None,
            };
            match mutated {
                Some(m) if m != text => variants.push(Variant {
                    base: base.clone(),
                    mutation,
                    text: m,
                }),
                _ => {}
            }
        }
    }

    shuffle(&mut variants, seed);
    let take = if limit == 0 {
        variants.len()
    } else {
        limit.min(variants.len())
    };

    let mut red = 0usize;
    let mut built_ok = 0usize;
    let mut failures = 0usize;

    for variant in &variants[..take] {
        let file_name = variant.file_name();
        let path = out_dir.join(&file_name);
        if common::write_text(&path, &variant.text).is_err() {
            println!("FAIL {file_name}: không ghi được biến thể");
            failures += 1;
            continue;
        }

        let rel_variant = rel(root, &path);
        let check = match common::exec(&compiler, &["check", &rel_variant], root) {
            Ok(run) => run,
            Err(e) => {
                println!("FAIL {file_name}: không chạy được `check` — {e}");
                failures += 1;
                continue;
            }
        };
        if !check.ok() {
            // Đột biến làm chương trình sai cú pháp/kiểu: checker bắt được, hành vi đúng.
            red += 1;
            continue;
        }

        let exe = out_dir.join(format!("{}.exe", variant.base));
        let exe_text = exe.to_string_lossy().to_string();
        let build = match common::exec(
            &compiler,
            &["build", &rel_variant, "--out", &exe_text],
            root,
        ) {
            Ok(run) => run,
            Err(e) => {
                println!("FAIL {file_name}: không chạy được `build` — {e}");
                failures += 1;
                continue;
            }
        };
        if !build.ok() {
            println!("FAIL {file_name}: {}", first_error(&build.detail()));
            failures += 1;
        } else {
            built_ok += 1;
        }
    }

    let status = if failures == 0 { "OK" } else { "FAIL" };
    println!(
        "{status} — {take} biến thể thử ({green_sources} nguồn xanh, {skipped_sources} nguồn bỏ qua), \
         {red} check đỏ (bỏ qua), {built_ok} build sạch, {failures} FAIL"
    );
    failures == 0
}

struct Variant {
    base: String,
    mutation: u8,
    text: String,
}

impl Variant {
    fn file_name(&self) -> String {
        format!("{}__M{}.flow", self.base, self.mutation)
    }
}

/// `examples/*.flow` kiểu một tầng: chỉ file `.flow` nằm trực tiếp trong `dir`.
fn collect_flows(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("flow") {
            out.push(path);
        }
    }
}

/// File có `use <module>` mà tên module chứa dấu chấm (module cục bộ) thì không phải chương
/// trình độc lập — bỏ, như cách gate `build-parity` chỉ nhận entry.
fn uses_local_module(text: &str) -> bool {
    for line in text.lines() {
        let trimmed = line.trim_start();
        let Some(rest) = trimmed.strip_prefix("use ") else {
            continue;
        };
        let Some(module) = rest.split_whitespace().next() else {
            continue;
        };
        if module.contains('.') {
            return true;
        }
    }
    false
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Tên nguồn đã làm sạch, duy nhất cho từng file (giữ thư mục cha để tránh trùng `hello`).
fn base_name(root: &Path, path: &Path) -> String {
    let rel_path = path.strip_prefix(root).unwrap_or(path);
    let text = rel_path.to_string_lossy().replace('\\', "/");
    let stem = text.strip_suffix(".flow").unwrap_or(text.as_str());
    stem.replace('/', "_")
}

/// Dòng lỗi đầu tiên trong output (bỏ dòng lifecycle JSON ồn ào), để báo cáo ngắn.
fn first_error(text: &str) -> String {
    let quiet = |line: &&str| !line.trim().is_empty() && !line.contains("\"flow\":\"lifecycle\"");
    // Ưu tiên dòng `error…`/`E####:` (bỏ qua `warning:` của cargo đứng trước lỗi thật).
    text.lines()
        .find(|line| quiet(line) && (line.starts_with("error") || line.starts_with('E')))
        .or_else(|| text.lines().find(quiet))
        .map(|line| line.trim().to_string())
        .unwrap_or_else(|| "(không có output)".to_string())
}

/// Đánh dấu byte nào là "code" (ngoài chuỗi `"…"` và comment `//`). Chỉ số theo byte, đủ cho
/// việc tìm chữ số ASCII và dấu `+` vì chuỗi/comment luôn được bỏ qua.
fn code_mask(text: &str) -> Vec<bool> {
    let bytes = text.as_bytes();
    let mut mask = vec![true; bytes.len()];
    let mut in_string = false;
    let mut in_comment = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_comment {
            if b == b'\n' {
                in_comment = false;
            } else {
                mask[i] = false;
            }
            i += 1;
            continue;
        }
        if in_string {
            mask[i] = false;
            if b == b'\\' {
                if i + 1 < bytes.len() {
                    mask[i + 1] = false;
                    i += 2;
                    continue;
                }
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            mask[i] = false;
        } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            in_comment = true;
            mask[i] = false;
            mask[i + 1] = false;
            i += 2;
            continue;
        }
        i += 1;
    }
    mask
}

/// Vị trí `[start, end)` của số nguyên thập phân đầu tiên ngoài chuỗi/comment.
///
/// Bỏ qua chữ số dính định danh (`x1`) và số thực (`2.6`) / hậu tố (`10ms`) để chỉ đột biến
/// literal nguyên thuần.
fn find_int(text: &str, mask: &[bool]) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if mask[i] && bytes[i].is_ascii_digit() {
            let prev_ok = i == 0 || {
                let p = bytes[i - 1];
                !(p.is_ascii_alphanumeric() || p == b'_')
            };
            let start = i;
            let mut end = i;
            while end < bytes.len() && mask[end] && bytes[end].is_ascii_digit() {
                end += 1;
            }
            let suffix_ok = end >= bytes.len() || {
                let n = bytes[end];
                !(n == b'.' || n.is_ascii_alphabetic() || n == b'_')
            };
            if prev_ok && suffix_ok {
                return Some((start, end));
            }
            i = end;
            continue;
        }
        i += 1;
    }
    None
}

fn mutate_int(text: &str, mask: &[bool], replacement: &str) -> Option<String> {
    let (start, end) = find_int(text, mask)?;
    let mut out = String::with_capacity(text.len() + replacement.len());
    out.push_str(&text[..start]);
    out.push_str(replacement);
    out.push_str(&text[end..]);
    Some(out)
}

/// Nhân đôi dòng `print(...)` đầu tiên bắt đầu ở cột 0 (không thụt lề).
fn mutate_dup_print(text: &str) -> Option<String> {
    let mut offset = 0usize;
    for line in text.split('\n') {
        if line.starts_with("print(") {
            let mut out = String::with_capacity(text.len() + line.len() + 1);
            out.push_str(&text[..offset + line.len()]);
            out.push('\n');
            out.push_str(line);
            out.push_str(&text[offset + line.len()..]);
            return Some(out);
        }
        offset += line.len() + 1;
    }
    None
}

/// Thay `+` nhị phân đầu tiên (giữa hai toán hạng, ngoài chuỗi/comment) bằng `/`.
fn mutate_plus_to_div(text: &str, mask: &[bool]) -> Option<String> {
    let bytes = text.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b != b'+' || !mask[i] {
            continue;
        }
        // Bỏ `+=` và `++` để không phá cú pháp gán/tăng.
        if i + 1 < bytes.len() && (bytes[i + 1] == b'=' || bytes[i + 1] == b'+') {
            continue;
        }
        if i > 0 && (bytes[i - 1] == b'+' || bytes[i - 1] == b'=') {
            continue;
        }
        let Some(prev) = prev_nonspace(bytes, i) else {
            continue;
        };
        let Some(next) = next_nonspace(bytes, i + 1) else {
            continue;
        };
        if is_operand_end(prev) && is_operand_start(next) {
            let mut out = String::with_capacity(text.len());
            out.push_str(&text[..i]);
            out.push('/');
            out.push_str(&text[i + 1..]);
            return Some(out);
        }
    }
    None
}

fn prev_nonspace(bytes: &[u8], from: usize) -> Option<u8> {
    let mut i = from;
    while i > 0 {
        i -= 1;
        let b = bytes[i];
        if !b.is_ascii_whitespace() {
            return Some(b);
        }
    }
    None
}

fn next_nonspace(bytes: &[u8], from: usize) -> Option<u8> {
    let mut i = from;
    while i < bytes.len() {
        let b = bytes[i];
        if !b.is_ascii_whitespace() {
            return Some(b);
        }
        i += 1;
    }
    None
}

fn is_operand_end(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b')' || b == b']' || b == b'}' || b == b'"'
}

fn is_operand_start(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || b == b'_'
        || b == b'('
        || b == b'['
        || b == b'{'
        || b == b'"'
        || b == b'-'
}

/// Fisher–Yates với LCG tự viết: cùng `seed` ⇒ cùng thứ tự trên mọi máy.
fn shuffle(items: &mut [Variant], seed: u64) {
    let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
    if state == 0 {
        state = 1;
    }
    for i in (1..items.len()).rev() {
        state = lcg(state);
        let j = (state % (i as u64 + 1)) as usize;
        items.swap(i, j);
    }
}

fn lcg(state: u64) -> u64 {
    state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407)
}
