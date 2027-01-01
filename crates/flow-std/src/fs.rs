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
    if !overwrite {
        use std::io::Write;
        let mut file = std_fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(p)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    FlowError::new(
                        "E4001",
                        format!("fs.write_text {path}: file đã tồn tại và overwrite = false"),
                    )
                } else {
                    io_err("fs.write_text", p, e)
                }
            })?;
        return file
            .write_all(content.as_bytes())
            .map_err(|e| io_err("fs.write_text", p, e));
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
    if !overwrite {
        use std::io::Write;
        let mut file = std_fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(p)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    FlowError::new(
                        "E4001",
                        format!("fs.write_bytes {path}: file đã tồn tại và overwrite = false"),
                    )
                } else {
                    io_err("fs.write_bytes", p, e)
                }
            })?;
        return file
            .write_all(data)
            .map_err(|e| io_err("fs.write_bytes", p, e));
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
    let created = if parents {
        std_fs::create_dir_all(target)
    } else {
        std_fs::create_dir(target)
    };
    match created {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            if target.is_dir() {
                Ok(())
            } else {
                Err(FlowError::new(
                    "E4007",
                    format!("fs.mkdir: '{path}' đã tồn tại và không phải thư mục"),
                ))
            }
        }
        Err(e) => Err(io_err("fs.mkdir", target, e)),
    }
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
    delete_with(paths, limit, dry_run, |path| require("fs.delete", path))
}

fn delete_with(
    paths: &[String],
    limit: i64,
    dry_run: bool,
    mut check: impl FnMut(&str) -> FlowResult<()>,
) -> FlowResult<DeleteReport> {
    enforce_delete_policy(paths.len() as i64, dry_run)?;
    // Kiểm quyền toàn bộ danh sách trước khi xoá bất kỳ mục nào.
    for path in paths {
        check(path)?;
    }

    let mut removed = Vec::new();
    for path in paths {
        if removed.len() as i64 >= limit {
            return Err(FlowError::new(
                "E3003",
                format!("fs.delete vượt limit = {limit}"),
            ));
        }
        let p = Path::new(path);
        let meta = match std_fs::symlink_metadata(p) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(io_err("fs.delete", p, e)),
        };
        if !dry_run {
            remove_entry(p, &meta).map_err(|e| io_err("fs.delete", p, e))?;
        }
        removed.push(path.clone());
    }

    Ok(DeleteReport {
        count: removed.len() as i64,
        paths: removed,
        dry_run,
    })
}

/// Xoá một mục mà không bao giờ đi theo symlink hay junction.
fn remove_entry(p: &Path, meta: &std_fs::Metadata) -> std::io::Result<()> {
    let ft = meta.file_type();
    #[cfg(windows)]
    {
        use std::os::windows::fs::{FileTypeExt, MetadataExt};
        const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        let attrs = meta.file_attributes();
        let is_reparse_dir =
            (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0 && (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0;
        if ft.is_symlink_dir() || is_reparse_dir {
            return std_fs::remove_dir(p);
        }
        if ft.is_symlink() {
            return std_fs::remove_file(p);
        }
    }
    #[cfg(not(windows))]
    {
        if ft.is_symlink() {
            return std_fs::remove_file(p);
        }
    }
    if ft.is_dir() {
        std_fs::remove_dir_all(p)
    } else {
        std_fs::remove_file(p)
    }
}

pub fn copy(from: &str, to: &str, overwrite: bool) -> FlowResult<()> {
    require("fs.read", from)?;
    require("fs.write", to)?;
    copy_unchecked(from, to, overwrite)
}

fn copy_unchecked(from: &str, to: &str, overwrite: bool) -> FlowResult<()> {
    let src_path = Path::new(from);
    let dest = Path::new(to);
    if !overwrite {
        let mut src = std_fs::File::open(src_path).map_err(|e| io_err("fs.copy", src_path, e))?;
        let perms = src
            .metadata()
            .map_err(|e| io_err("fs.copy", src_path, e))?
            .permissions();
        let mut dst = std_fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dest)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    FlowError::new(
                        "E4001",
                        format!("fs.copy {to}: đích đã tồn tại và overwrite = false"),
                    )
                } else {
                    io_err("fs.copy", dest, e)
                }
            })?;
        let copied = std::io::copy(&mut src, &mut dst).and_then(|_| dst.set_permissions(perms));
        if let Err(e) = copied {
            drop(dst);
            let _ = std_fs::remove_file(dest);
            return Err(io_err("fs.copy", dest, e));
        }
        return Ok(());
    }
    std_fs::copy(src_path, dest)
        .map(|_| ())
        .map_err(|e| io_err("fs.copy", src_path, e))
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

    #[test]
    fn concurrent_mkdir_without_parents_is_idempotent() {
        let base = temp("concurrent");
        std::fs::create_dir_all(&base).expect("base");
        let target = base.join("shared");
        let target_str = target.to_str().expect("utf8").to_string();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
        let mut handles = Vec::new();
        for _ in 0..8 {
            let b = std::sync::Arc::clone(&barrier);
            let p = target_str.clone();
            handles.push(std::thread::spawn(move || {
                b.wait();
                mkdir(&p, false)
            }));
        }
        for handle in handles {
            handle.join().expect("thread").expect("mkdir song song");
        }
        assert!(target.is_dir());
        let _ = std::fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod safety_tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        crate::init_test_grants();
        let dir = std::env::temp_dir().join(format!("flow-fs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn try_symlink_file(target: &Path, link: &Path) -> bool {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link).expect("symlink file");
            true
        }
        #[cfg(windows)]
        {
            std::os::windows::fs::symlink_file(target, link).is_ok()
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = (target, link);
            false
        }
    }

    fn try_symlink_dir(target: &Path, link: &Path) -> bool {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link).expect("symlink dir");
            true
        }
        #[cfg(windows)]
        {
            std::os::windows::fs::symlink_dir(target, link).is_ok()
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = (target, link);
            false
        }
    }

    #[test]
    fn write_and_copy_refuse_existing_when_no_overwrite() {
        let base = temp("no-overwrite");
        let text_file = base.join("a.txt");
        let text_path = text_file.to_str().expect("utf8");
        write_text(text_path, "lan 1", false).expect("write_text");
        let err = write_text(text_path, "lan 2", false).unwrap_err();
        assert_eq!(err.code, "E4001");
        assert_eq!(std::fs::read_to_string(&text_file).expect("read"), "lan 1");

        let bin_file = base.join("b.bin");
        let bin_path = bin_file.to_str().expect("utf8");
        write_bytes(bin_path, b"1", false).expect("write_bytes");
        let err = write_bytes(bin_path, b"2", false).unwrap_err();
        assert_eq!(err.code, "E4001");
        assert_eq!(std::fs::read(&bin_file).expect("read"), b"1");

        let copied = base.join("c.txt");
        let copied_path = copied.to_str().expect("utf8");
        copy_unchecked(text_path, copied_path, false).expect("copy");
        assert_eq!(std::fs::read_to_string(&copied).expect("read"), "lan 1");
        let err = copy_unchecked(text_path, copied_path, false).unwrap_err();
        assert_eq!(err.code, "E4001");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&text_file, std::fs::Permissions::from_mode(0o751))
                .expect("chmod");
            let perm_copy = base.join("perm.txt");
            let perm_path = perm_copy.to_str().expect("utf8");
            copy_unchecked(text_path, perm_path, false).expect("copy perms");
            let mode = std::fs::metadata(&perm_copy)
                .expect("meta")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o751);
        }

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn write_and_copy_reject_broken_symlink_when_no_overwrite() {
        let base = temp("broken-symlink");
        let missing = base.join("missing.txt");
        let link = base.join("link.txt");
        if !try_symlink_file(&missing, &link) {
            let _ = std::fs::remove_dir_all(&base);
            return;
        }
        let link_str = link.to_str().expect("utf8");

        let err = write_text(link_str, "x", false).unwrap_err();
        assert_eq!(err.code, "E4001");
        assert!(!missing.exists());

        let err = write_bytes(link_str, b"x", false).unwrap_err();
        assert_eq!(err.code, "E4001");
        assert!(!missing.exists());

        let src = base.join("src.txt");
        std::fs::write(&src, "ok").expect("src");
        let err = copy_unchecked(src.to_str().expect("utf8"), link_str, false).unwrap_err();
        assert_eq!(err.code, "E4001");
        assert!(!missing.exists());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn delete_checks_all_permissions_before_deleting_any() {
        let base = temp("delete-all-check");
        let ok_file = base.join("ok.txt");
        let blocked = base.join("ngoai_scope.txt");
        std::fs::write(&ok_file, "giu nguyen").expect("write");
        let paths = vec![
            ok_file.to_str().expect("utf8").to_string(),
            blocked.to_str().expect("utf8").to_string(),
        ];

        let err = delete_with(&paths, 10, false, |path| {
            if path.contains("ngoai_scope") {
                Err(FlowError::new("E3002", "ngoai scope"))
            } else {
                Ok(())
            }
        })
        .unwrap_err();
        assert_eq!(err.code, "E3002");
        assert!(
            ok_file.exists(),
            "file hợp lệ không được xoá khi mục sau bị E3002"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn delete_removes_dir_symlink_without_touching_target() {
        let base = temp("delete-dir-symlink");
        let target_dir = base.join("target");
        std::fs::create_dir_all(&target_dir).expect("target dir");
        let keep = target_dir.join("keep.txt");
        std::fs::write(&keep, "con nguyen").expect("keep");
        let link = base.join("dir-link");
        if !try_symlink_dir(&target_dir, &link) {
            let _ = std::fs::remove_dir_all(&base);
            return;
        }

        let paths = vec![link.to_str().expect("utf8").to_string()];
        let report = delete_with(&paths, 10, false, |_| Ok(())).expect("delete symlink");
        assert_eq!(report.count, 1);
        assert!(std::fs::symlink_metadata(&link).is_err());
        assert!(keep.exists(), "thư mục đích của symlink phải còn nguyên");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn delete_removes_broken_symlink() {
        let base = temp("delete-broken-symlink");
        let missing = base.join("missing.txt");
        let link = base.join("broken");
        if !try_symlink_file(&missing, &link) {
            let _ = std::fs::remove_dir_all(&base);
            return;
        }

        let paths = vec![link.to_str().expect("utf8").to_string()];
        let report = delete_with(&paths, 10, false, |_| Ok(())).expect("delete broken");
        assert_eq!(report.count, 1);
        assert!(std::fs::symlink_metadata(&link).is_err());

        let _ = std::fs::remove_dir_all(&base);
    }
}
