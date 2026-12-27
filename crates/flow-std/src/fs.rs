//! `fs` — thao tác file/thư mục. Chữ ký khớp `registry/fs.toml`.
//!
//! ponytail: glob ở `find` chỉ hỗ trợ `*`, `?`, `**` (đủ cho ví dụ và cho
//! automation thường gặp). Khi cần đầy đủ thì thay bằng `globset` — đó là
//! dependency đã nằm trong danh sách chờ duyệt ở PLAN §14.

use std::fs as std_fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use flow_core::{FlowError, FlowResult};

#[derive(Debug, Clone)]
pub struct DeleteReport {
    pub paths: Vec<String>,
    pub count: i64,
    pub dry_run: bool,
}

fn require(cap: &str, path: &str) -> FlowResult<()> {
    if flow_core::grants::allows(cap, path) {
        Ok(())
    } else {
        Err(FlowError::new(
            "E3002",
            format!("{cap}: '{path}' ngoài scope được cấp trong Flow.toml"),
        ))
    }
}

/// `[limits]` của Flow.toml (E3003): số mục xóa tối đa, bắt buộc dry_run.
fn enforce_delete_policy(count: i64, dry_run: bool) -> FlowResult<()> {
    if let Some(max) = flow_core::limits::max_delete_entries() {
        if count > max {
            return Err(FlowError::new(
                "E3003",
                format!("fs.delete: {count} mục vượt [limits] max_delete_entries = {max}"),
            ));
        }
    }
    if flow_core::limits::dry_run_required() && !dry_run {
        return Err(FlowError::new(
            "E3003",
            "fs.delete: [limits] dry_run_required = true, phải gọi với dry_run = true",
        ));
    }
    Ok(())
}
fn io_err(operation: &str, path: &Path, e: std::io::Error) -> FlowError {
    let code = if e.kind() == std::io::ErrorKind::PermissionDenied {
        "E4004"
    } else if e.kind() == std::io::ErrorKind::NotFound {
        "E4007"
    } else {
        "E4001"
    };
    let mut err = FlowError::new(code, format!("{operation} {}: {e}", path.display()));
    err.operation = operation.to_string();
    err
}

pub fn read_text(path: &str) -> FlowResult<String> {
    require("fs.read", path)?;
    std_fs::read_to_string(path).map_err(|e| io_err("fs.read_text", Path::new(path), e))
}

pub fn write_text(path: &str, content: &str, overwrite: bool) -> FlowResult<()> {
    require("fs.write", path)?;
    let p = Path::new(path);
    if !overwrite && p.exists() {
        return Err(FlowError::new(
            "E4001",
            format!("fs.write_text {path}: file đã tồn tại và overwrite = false"),
        ));
    }
    std_fs::write(p, content).map_err(|e| io_err("fs.write_text", p, e))
}

/// `fs.read_bytes` — đọc cả file dạng byte (ảnh, file nén…), không đòi UTF-8.
pub fn read_bytes(path: &str) -> FlowResult<Vec<u8>> {
    require("fs.read", path)?;
    std_fs::read(path).map_err(|e| io_err("fs.read_bytes", Path::new(path), e))
}

/// `fs.write_bytes` — ghi byte ra file; từ chối nếu đã tồn tại và `overwrite = false`.
pub fn write_bytes(path: &str, data: &[u8], overwrite: bool) -> FlowResult<()> {
    require("fs.write", path)?;
    let p = Path::new(path);
    if !overwrite && p.exists() {
        return Err(FlowError::new(
            "E4001",
            format!("fs.write_bytes {path}: file đã tồn tại và overwrite = false"),
        ));
    }
    std_fs::write(p, data).map_err(|e| io_err("fs.write_bytes", p, e))
}

pub fn append_text(path: &str, content: &str) -> FlowResult<()> {
    require("fs.write", path)?;
    use std::io::Write;
    let p = Path::new(path);
    let mut file = std_fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(p)
        .map_err(|e| io_err("fs.append_text", p, e))?;
    file.write_all(content.as_bytes())
        .map_err(|e| io_err("fs.append_text", p, e))
}

/// `fs.mkdir` — tạo thư mục. `parents = true` tạo cả thư mục cha (idempotent).
///
/// Đã tồn tại và là thư mục ⇒ `Ok` (chạy lại job không lỗi); tồn tại mà là file ⇒ `E4007`.
pub fn mkdir(path: &str, parents: bool) -> FlowResult<()> {
    require("fs.write", path)?;
    let target = Path::new(path);
    if target.exists() {
        return if target.is_dir() {
            Ok(())
        } else {
            Err(FlowError::new(
                "E4007",
                format!("fs.mkdir: '{path}' đã tồn tại và không phải thư mục"),
            ))
        };
    }
    let created = if parents {
        std::fs::create_dir_all(target)
    } else {
        std::fs::create_dir(target)
    };
    created.map_err(|e| io_err("fs.mkdir", target, e))
}

pub fn exists(path: &str) -> FlowResult<bool> {
    require("fs.read", path)?;
    let p = Path::new(path);
    match std_fs::metadata(p) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(io_err("fs.exists", p, e)),
    }
}

pub fn list(dir: &str) -> FlowResult<Vec<String>> {
    require("fs.read", dir)?;
    let p = Path::new(dir);
    let mut names = Vec::new();
    for entry in std_fs::read_dir(p).map_err(|e| io_err("fs.list", p, e))? {
        let entry = entry.map_err(|e| io_err("fs.list", p, e))?;
        names.push(entry.file_name().to_string_lossy().to_string());
    }
    names.sort();
    Ok(names)
}

pub fn find(root: &str, glob: &str, older_than: Duration, limit: i64) -> FlowResult<Vec<String>> {
    require("fs.read", root)?;
    let base = Path::new(root);
    if !base.is_dir() {
        return Err(FlowError::new(
            "E4007",
            format!("fs.find {root}: không phải thư mục"),
        ));
    }

    let now = SystemTime::now();
    let mut out = Vec::new();
    let mut stack = vec![base.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let entries = std_fs::read_dir(&dir).map_err(|e| io_err("fs.find", &dir, e))?;
        for entry in entries {
            let entry = entry.map_err(|e| io_err("fs.find", &dir, e))?;
            let path = entry.path();
            let meta = entry
                .metadata()
                .map_err(|e| io_err("fs.find", &entry.path(), e))?;

            if meta.is_dir() {
                stack.push(path);
                continue;
            }

            let name = entry.file_name().to_string_lossy().to_string();
            if !glob_match(glob, &name) {
                continue;
            }
            if !older_than.is_zero() {
                let age = meta
                    .modified()
                    .ok()
                    .and_then(|m| now.duration_since(m).ok())
                    .unwrap_or_default();
                if age < older_than {
                    continue;
                }
            }

            out.push(path.to_string_lossy().to_string());
            if out.len() as i64 >= limit {
                break;
            }
        }
        if out.len() as i64 >= limit {
            break;
        }
    }

    out.sort();
    Ok(out)
}

pub fn delete(paths: &[String], limit: i64, dry_run: bool) -> FlowResult<DeleteReport> {
    enforce_delete_policy(paths.len() as i64, dry_run)?;
    let mut removed = Vec::new();

    for path in paths {
        if removed.len() as i64 >= limit {
            return Err(FlowError::new(
                "E3003",
                format!("fs.delete vượt limit = {limit}"),
            ));
        }
        require("fs.delete", path)?;
        let p = Path::new(path);
        if !p.exists() {
            continue;
        }
        if !dry_run {
            let meta = std_fs::metadata(p).map_err(|e| io_err("fs.delete", p, e))?;
            if meta.is_dir() {
                std_fs::remove_dir_all(p).map_err(|e| io_err("fs.delete", p, e))?;
            } else {
                std_fs::remove_file(p).map_err(|e| io_err("fs.delete", p, e))?;
            }
        }
        removed.push(path.clone());
    }

    Ok(DeleteReport {
        count: removed.len() as i64,
        paths: removed,
        dry_run,
    })
}

pub fn copy(from: &str, to: &str, overwrite: bool) -> FlowResult<()> {
    require("fs.read", from)?;
    require("fs.write", to)?;
    let dest = Path::new(to);
    if !overwrite && dest.exists() {
        return Err(FlowError::new(
            "E4001",
            format!("fs.copy {to}: đích đã tồn tại và overwrite = false"),
        ));
    }
    std_fs::copy(from, dest)
        .map(|_| ())
        .map_err(|e| io_err("fs.copy", Path::new(from), e))
}

/// Glob tối giản: `*` (trong một segment), `?`, `**` (mọi segment).
fn glob_match(pattern: &str, name: &str) -> bool {
    if pattern.contains("**") {
        // Mọi đường dẫn đều khớp `**`; phần sau `**` áp lên tên file.
        let rest = pattern.rsplit("**").next().unwrap_or("");
        let tail = rest.trim_start_matches('/');
        return tail.is_empty() || segment_match(tail, name);
    }
    segment_match(pattern, name)
}

fn segment_match(pattern: &str, name: &str) -> bool {
    // Đường nóng (`fs.find` gọi hàm này cho **mọi** entry): pattern không có `?` thì so trên byte,
    // khỏi cấp phát hai `Vec<char>` mỗi lần. `?` hiếm nên nhánh chậm vẫn giữ ngữ nghĩa Unicode.
    // Đo: quét 100k file, 1,33× → 1,05× so với Rust viết tay (docs/perf.md).
    if !pattern.contains('?') {
        return wildcard_bytes(pattern.as_bytes(), name.as_bytes());
    }
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    let (mut pi, mut ni) = (0usize, 0usize);
    let (mut star, mut mark) = (None, 0usize);

    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }

    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Như `segment_match` nhưng trên byte: chỉ dùng khi pattern **không** có `?`.
///
/// `*` khớp mọi dãy byte; so sánh byte trùng kết quả so sánh ký tự khi không có `?`
/// (mỗi ký tự Unicode là một dãy byte, và `*` không phân biệt biên ký tự).
fn wildcard_bytes(pattern: &[u8], name: &[u8]) -> bool {
    let (mut pi, mut ni) = (0usize, 0usize);
    let (mut star, mut mark) = (None, 0usize);
    while ni < name.len() {
        if pi < pattern.len() && pattern[pi] == name[ni] {
            pi += 1;
            ni += 1;
        } else if pi < pattern.len() && pattern[pi] == b'*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    while pi < pattern.len() && pattern[pi] == b'*' {
        pi += 1;
    }
    pi == pattern.len()
}

#[cfg(feature = "async")]
pub async fn read_text_async(path: &str) -> FlowResult<String> {
    let path = path.to_string();
    flow_core::runtime::blocking_call(move || read_text(&path)).await
}

#[cfg(feature = "async")]
pub async fn write_text_async(path: &str, content: &str, overwrite: bool) -> FlowResult<()> {
    let path = path.to_string();
    let content = content.to_string();
    flow_core::runtime::blocking_call(move || write_text(&path, &content, overwrite)).await
}

#[cfg(feature = "async")]
pub async fn append_text_async(path: &str, content: &str) -> FlowResult<()> {
    let path = path.to_string();
    let content = content.to_string();
    flow_core::runtime::blocking_call(move || append_text(&path, &content)).await
}

#[cfg(test)]
mod glob_tests {
    use super::*;

    /// Đường nóng của `fs.find` (không có `?` → so trên byte). Test khoá cả hai nhánh.
    #[test]
    fn glob_matches_without_question_mark_use_byte_path() {
        assert!(glob_match("*.dat", "f000001.dat"));
        assert!(!glob_match("*.dat", "f000001.txt"));
        assert!(glob_match("f*.dat", "f000001.dat"));
        assert!(glob_match("*", "anything"));
        assert!(!glob_match("*.dat", "f.dat.bak"));
        // `**` vẫn khớp mọi segment, phần sau áp lên tên file.
        assert!(glob_match("**/*.dat", "x.dat"));
        assert!(glob_match("**", "x.dat"));
    }

    /// Nhánh chậm (`?` khớp đúng một ký tự, kể cả ký tự Unicode nhiều byte).
    #[test]
    fn glob_question_mark_matches_one_char() {
        assert!(glob_match("f?.dat", "fa.dat"));
        assert!(!glob_match("f?.dat", "faa.dat"));
        assert!(glob_match("f?.dat", "fế.dat"));
        assert!(!glob_match("f?.dat", "f.dat"));
    }
}

#[cfg(test)]
mod mkdir_tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        crate::init_test_grants();
        let dir = std::env::temp_dir().join(format!("flow-mkdir-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn creates_nested_directories_with_parents() {
        let base = temp("nested");
        let target = base.join("a").join("b");
        mkdir(target.to_str().expect("utf8"), true).expect("mkdir");
        assert!(target.is_dir());
        // Chạy lại không lỗi (job chạy định kỳ).
        mkdir(target.to_str().expect("utf8"), true).expect("mkdir lần 2");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn refuses_when_path_is_a_file() {
        let base = temp("file");
        std::fs::create_dir_all(&base).expect("base");
        let file = base.join("x.txt");
        std::fs::write(&file, "hi").expect("write");
        let error = mkdir(file.to_str().expect("utf8"), false).unwrap_err();
        assert_eq!(error.code, "E4007");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn missing_parent_without_flag_is_e4007() {
        let base = temp("noparent");
        let target = base.join("a").join("b");
        let error = mkdir(target.to_str().expect("utf8"), false).unwrap_err();
        assert_eq!(error.code, "E4007");
    }
}
