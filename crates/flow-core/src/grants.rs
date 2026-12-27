//! Quyền lúc chạy (E3002).
//!
//! Binary sinh ra nhúng capability/scope đã parse của `[permissions]`; lần
//! chạy đầu gọi `init_grants_literal(...)`. API của `flow-std` gọi `allows(cap, value)`
//! trước khi chạm tài nguyên. Chưa init ⇒ **từ chối tất cả** (fail-closed, spec
//! `specs/capabilities.md` §"Fail-safe"). `init_grants(raw)` giữ cho embedder/test.

use std::sync::OnceLock;

#[derive(Debug, PartialEq)]
enum Scope {
    Any,
    Patterns(Vec<String>),
}

#[derive(Debug, Default, PartialEq)]
struct Grants {
    entries: Vec<(String, Scope)>,
}

static GRANTS: OnceLock<Grants> = OnceLock::new();

fn set_grants(next: Grants) {
    if let Err(duplicate) = GRANTS.set(next) {
        debug_assert_eq!(
            GRANTS.get(),
            Some(&duplicate),
            "grants phải được khởi tạo một lần với cùng giá trị"
        );
    }
}

/// Nhận text các dòng trong `[permissions]` (dạng `"cap" = value`).
pub fn init_grants(raw: &str) {
    set_grants(Grants {
        entries: parse_entries(raw),
    });
}

/// Nhận capability + scope đã parse từ compiler (`[]` = boolean true).
pub fn init_grants_literal(entries: &[(&str, &[&str])]) {
    let entries = entries
        .iter()
        .map(|(cap, scopes)| {
            let scope = if scopes.is_empty() {
                Scope::Any
            } else {
                Scope::Patterns(scopes.iter().map(|scope| (*scope).to_string()).collect())
            };
            ((*cap).to_string(), scope)
        })
        .collect();
    set_grants(Grants { entries });
}

fn parse_scope(value: &str) -> Scope {
    if value == "true" {
        return Scope::Any;
    }
    let mut patterns = Vec::new();
    if let Some(list) = value.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        for pattern in list.split(',') {
            let pattern = pattern.trim().trim_matches('"');
            if !pattern.is_empty() {
                patterns.push(pattern.to_string());
            }
        }
    }
    Scope::Patterns(patterns)
}

fn bracket_depth(text: &str) -> i32 {
    let mut depth = 0;
    let mut in_string = false;
    let mut escaped = false;
    for ch in text.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_string && ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_string = !in_string;
            continue;
        }
        if in_string {
            continue;
        }
        match ch {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
    }
    depth
}

/// Gom cả mảng nhiều dòng (`"fs.read" = [\n "a",\n "b"\n]`), khớp parser lúc build.
fn parse_entries(raw: &str) -> Vec<(String, Scope)> {
    let mut entries = Vec::new();
    let mut pending_key: Option<String> = None;
    let mut pending_value = String::new();
    for raw_line in raw.lines() {
        let line = crate::strip_inline_comment(raw_line).trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(key) = pending_key.take() {
            pending_value.push(' ');
            pending_value.push_str(line);
            if bracket_depth(&pending_value) > 0 {
                pending_key = Some(key);
            } else {
                entries.push((key, parse_scope(&std::mem::take(&mut pending_value))));
            }
            continue;
        }
        if line.starts_with('[') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().trim_matches('"');
        let value = value.trim();
        if key.is_empty() || value == "false" {
            continue;
        }
        if value.starts_with('[') && bracket_depth(value) > 0 {
            pending_key = Some(key.to_string());
            pending_value = value.to_string();
        } else {
            entries.push((key.to_string(), parse_scope(value)));
        }
    }
    if let Some(key) = pending_key {
        entries.push((key, parse_scope(&pending_value)));
    }
    entries
}

/// `value` là đường dẫn/host cần kiểm; capability boolean chỉ cần có mặt.
pub fn allows(capability: &str, value: &str) -> bool {
    let Some(grants) = GRANTS.get() else {
        return false;
    };

    if matches!(capability, "fs.read" | "fs.write" | "fs.delete")
        && value.replace('\\', "/").split('/').any(ambiguous_segment)
    {
        return false;
    }

    for (cap, scope) in &grants.entries {
        if cap != capability {
            continue;
        }

        match scope {
            Scope::Any => return true,
            Scope::Patterns(patterns) => {
                for pattern in patterns {
                    if glob_match(pattern, &normalize_scope_path(value)) {
                        return true;
                    }
                }
            }
        }
    }

    false
}

/// Thành phần mà Windows hiểu khác chuỗi: kết thúc bằng `.`/dấu cách (trừ `.` và `..`), hoặc tên thiết bị DOS
/// (CON, PRN, AUX, NUL, COM1–COM9, LPT1–LPT9, kể cả có đuôi như `nul.txt`). Từ chối trên mọi nền để scope deterministic.
fn ambiguous_segment(segment: &str) -> bool {
    if segment != "." && segment != ".." && (segment.ends_with('.') || segment.ends_with(' ')) {
        return true;
    }
    let stem = segment
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ');
    const DEVICES: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    DEVICES
        .iter()
        .any(|device| stem.eq_ignore_ascii_case(device))
}

/// Chuẩn hoá đường dẫn để so scope: bỏ segment rỗng và `.`, xử lý `..` theo ngăn xếp.
/// Không chạm đĩa (đường dẫn có thể chưa tồn tại) nên `..` vượt gốc được giữ nguyên dưới dạng
/// `../…` — khi đó glob `out/**` **không** khớp, đúng ý đồ capability.
fn normalize_scope_path(value: &str) -> String {
    let unified = value.replace('\\', "/");
    let mut out: Vec<&str> = Vec::new();
    for segment in unified.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if matches!(out.last(), Some(&last) if last != "..") {
                    out.pop();
                } else {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    let joined = out.join("/");
    if unified.starts_with('/') {
        // Giữ dấu gốc của đường dẫn tuyệt đối (`/data/a` không được thành `data/a`).
        return format!("/{joined}");
    }
    joined
}

/// Glob theo segment: `*` và `?` không vượt `/`, `**` khớp nhiều segment.
fn glob_match(pattern: &str, value: &str) -> bool {
    // Chuẩn hoá `\` thành `/`: trên Windows đường dẫn thật là `a\b\c` còn glob trong
    // Flow.toml viết `a/**`; không chuẩn hoá thì mọi quyền đều bị từ chối (E3002).
    let pattern = pattern.replace('\\', "/");
    let value = value.replace('\\', "/");
    let p: Vec<&str> = pattern.split('/').collect();
    let v: Vec<&str> = value.split('/').collect();
    match_segments(&p, &v)
}

fn match_segments(pattern: &[&str], value: &[&str]) -> bool {
    if pattern.is_empty() {
        return value.is_empty();
    }
    if pattern[0] == "**" {
        return (0..=value.len()).any(|skip| match_segments(&pattern[1..], &value[skip..]));
    }
    if value.is_empty() {
        return false;
    }
    segment_match(pattern[0], value[0]) && match_segments(&pattern[1..], &value[1..])
}

fn segment_match(pattern: &str, value: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let v: Vec<char> = value.chars().collect();
    let (mut pi, mut vi) = (0usize, 0usize);
    let (mut star, mut mark) = (None, 0usize);

    while vi < v.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == v[vi]) {
            pi += 1;
            vi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = vi;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            vi = mark;
        } else {
            return false;
        }
    }

    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Các test dưới dùng process riêng nên `OnceLock` chỉ set một lần/test-binary;
    // vì vậy gộp mọi scenario vào một test duy nhất.
    #[test]
    fn windows_separators_match_the_same_globs() {
        // Người dùng Windows gõ `examples\hello.flow`; glob trong manifest là `examples/**`.
        assert!(glob_match("examples/**", r"examples\hello.flow"));
        assert!(glob_match("examples/*.flow", r"examples\hello.flow"));
        assert!(!glob_match("examples/*.flow", r"examples\sub\hello.flow"));
        assert!(glob_match("out/**", r"out\2026-12-06\report.json"));
    }

    #[test]
    fn ambiguous_segments_are_rejected() {
        assert!(ambiguous_segment(".. "));
        assert!(ambiguous_segment("a."));
        assert!(ambiguous_segment("x "));
        assert!(ambiguous_segment("NUL"));
        assert!(ambiguous_segment("nul.txt"));
        assert!(ambiguous_segment("Com1"));
        assert!(!ambiguous_segment("."));
        assert!(!ambiguous_segment(".."));
        assert!(!ambiguous_segment("a.b"));
        assert!(!ambiguous_segment("console"));
        assert!(!ambiguous_segment("com10"));
        assert!(!ambiguous_segment("data"));
    }

    #[test]
    fn multiline_permission_arrays_parse() {
        let entries = parse_entries(
            "\"fs.read\" = [\n  \"a/**\", # comment\n  \"b/**\",\n]\n\"net.listen\" = true # comment\n",
        );
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].0, "fs.read");
        assert!(matches!(entries[0].1, Scope::Patterns(ref p) if p.len() == 2));
        assert_eq!(entries[1], ("net.listen".to_string(), Scope::Any));
    }

    #[test]
    fn scope_matching_and_boolean_caps() {
        init_grants(
            r#"
            "fs.read" = ["/data/**", "examples/*.flow"]
            "fs.delete" = []
            "process.spawn" = true
            "input.mouse" = false
            "#,
        );

        assert!(allows("fs.read", "/data/a/b.txt"));
        assert!(allows("fs.read", "/data"));
        assert!(allows("fs.read", "examples/hello.flow"));
        assert!(!allows("fs.read", "examples/sub/hello.flow"));
        assert!(!allows("fs.read", "/etc/passwd"));

        // `a/../b` KHÔNG được lách scope (2026-12-14: từng lọt vì so chuỗi thô với glob).
        // Dùng chính bộ quyền ở trên (`fs.read = ["/data/**", "examples/*.flow"]`).
        assert!(
            allows("fs.read", "/data/sub/../a.txt"),
            "chuẩn hoá về /data/a.txt: trong scope"
        );
        assert!(
            !allows("fs.read", "/data/../etc/passwd"),
            "/data/../etc/passwd phải bị chặn"
        );
        assert!(!allows("fs.read", "examples/../secret.flow"));
        assert!(allows("fs.read", "/data/./a/b.txt"), "/./ giữ nguyên scope");

        // Scoped capability với danh sách rỗng = không cấp gì.
        assert!(!allows("fs.delete", "/tmp/x"));

        // Boolean capability.
        assert!(allows("process.spawn", "anything"));
        assert!(!allows("input.mouse", "x"));
        assert!(!allows("env.read", "HOME"));
    }
}
