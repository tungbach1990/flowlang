//! `os` — thông tin môi trường. Chữ ký khớp `registry/os.toml`.

use flow_core::{FlowError, FlowResult};

pub fn env_get(name: &str) -> FlowResult<String> {
    if !flow_core::grants::allows("env.read", name) {
        return Err(FlowError::new(
            "E3002",
            format!("env.read: '{name}' chưa được cấp trong Flow.toml"),
        ));
    }

    std::env::var(name).map_err(|_| {
        let mut err = FlowError::new("E4007", format!("biến môi trường không có: {name}"));
        err.operation = "os.env.get".to_string();
        err
    })
}

pub fn args() -> Vec<String> {
    std::env::args().skip(1).collect()
}

pub fn platform() -> String {
    let arm = cfg!(target_arch = "aarch64");
    let name = match (cfg!(windows), cfg!(target_os = "macos"), arm) {
        (true, _, _) => "windows-x64",
        (_, true, true) => "macos-arm64",
        (_, true, false) => "macos-x64",
        (_, _, true) => "linux-arm64",
        _ => "linux-x64",
    };
    name.to_string()
}

pub fn hostname() -> FlowResult<String> {
    for key in ["COMPUTERNAME", "HOSTNAME"] {
        if let Ok(value) = std::env::var(key) {
            if !value.is_empty() {
                return Ok(value);
            }
        }
    }
    Ok("unknown".to_string())
}

/// Đường dẫn của chính binary đang chạy.
///
/// CLI cần nó để tìm `crates/` và `registry/` **cạnh chính nó** (gói phát hành tự đủ, chạy
/// được từ bất kỳ thư mục nào). `os.args()` không có argv[0] nên không thay thế được.
/// Thư mục làm việc hiện tại.
///
/// CLI dùng để tạo project (`init`), tìm `tests/`, chọn thư mục đích — những việc mà
/// `os.exe_path()` không trả lời được.
pub fn cwd() -> FlowResult<String> {
    std::env::current_dir()
        .map(|path| path.to_string_lossy().into_owned())
        .map_err(|e| {
            let mut err = FlowError::new(
                "E4001",
                format!("os.cwd: không đọc được thư mục hiện tại: {e}"),
            );
            err.operation = "os.cwd".to_string();
            err
        })
}

/// Trần đọc stdin mặc định (64 MiB) để tránh cạn bộ nhớ khi nguồn không có giới hạn.
pub const MAX_STDIN: u64 = 64 * 1024 * 1024;

fn os_error(operation: &str, message: impl Into<String>) -> FlowError {
    let mut err = FlowError::new("E4001", message);
    err.operation = operation.to_string();
    err
}

fn read_line_from(reader: &mut impl std::io::BufRead, max: u64) -> FlowResult<Option<String>> {
    use std::io::{BufRead, Read};

    let mut buf = Vec::new();
    let n = reader
        .take(max.saturating_add(1))
        .read_until(b'\n', &mut buf)
        .map_err(|e| {
            os_error(
                "os.read_line",
                format!("os.read_line: không đọc được stdin: {e}"),
            )
        })?;
    if n == 0 {
        return Ok(None);
    }
    if (buf.len() as u64) > max {
        return Err(os_error(
            "os.read_line",
            format!("os.read_line: dòng vượt trần {max} byte"),
        ));
    }
    if buf.last() == Some(&b'\n') {
        buf.pop();
        if buf.last() == Some(&b'\r') {
            buf.pop();
        }
    }
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

fn read_all_from(reader: &mut impl std::io::BufRead, max: u64) -> FlowResult<String> {
    use std::io::Read;

    let mut buf = Vec::new();
    reader
        .take(max.saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|e| {
            os_error(
                "os.read_all",
                format!("os.read_all: không đọc được stdin: {e}"),
            )
        })?;
    if (buf.len() as u64) > max {
        return Err(os_error(
            "os.read_all",
            format!("os.read_all: dữ liệu vượt trần {max} byte"),
        ));
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Đọc một dòng từ stdin (bỏ `\n` cuối và `\r` ngay trước nó); hết dữ liệu trả `None`.
///
/// Flush stdout trước khi đọc để lời nhắc in bằng `print` hiện ra kịp.
/// Byte không phải UTF-8 được thay bằng U+FFFD; vượt `MAX_STDIN` trả `E4001`.
pub fn read_line() -> FlowResult<Option<String>> {
    use std::io::Write;

    // Bỏ qua lỗi flush (ví dụ pipe stdout đã đóng hoặc tiến trình không có console);
    // nếu stdin cũng lỗi thì bước đọc ngay sau báo `E4001`.
    let _ = std::io::stdout().flush();
    let stdin = std::io::stdin();
    let mut locked = stdin.lock();
    read_line_from(&mut locked, MAX_STDIN)
}

/// Đọc toàn bộ stdin tới EOF.
///
/// Byte không phải UTF-8 được thay bằng U+FFFD; vượt `MAX_STDIN` trả `E4001`.
pub fn read_all() -> FlowResult<String> {
    let stdin = std::io::stdin();
    let mut locked = stdin.lock();
    read_all_from(&mut locked, MAX_STDIN)
}

pub fn exe_path() -> FlowResult<String> {
    std::env::current_exe()
        .map(|path| path.to_string_lossy().into_owned())
        .map_err(|e| {
            let mut err = FlowError::new(
                "E4001",
                format!("os.exe_path: không đọc được đường dẫn binary: {e}"),
            );
            err.operation = "os.exe_path".to_string();
            err
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cwd_points_at_a_real_dir() {
        let dir = cwd().expect("os.cwd phải đọc được");
        assert!(
            std::path::Path::new(&dir).is_dir(),
            "cwd phải là thư mục thật: {dir}"
        );
    }
    #[test]
    fn exe_path_points_at_a_real_file() {
        let path = exe_path().expect("đọc được đường dẫn binary");
        assert!(!path.is_empty(), "không được rỗng");
        assert!(
            std::path::Path::new(&path).is_file(),
            "phải là file thật: {path}"
        );
        let name = std::path::Path::new(&path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let expected = if cfg!(windows) {
            name.ends_with(".exe")
        } else {
            !name.is_empty()
        };
        assert!(expected, "tên binary không hợp lệ cho nền này: {name}");
    }

    #[test]
    fn read_line_two_lines_then_eof() {
        let mut cur = std::io::Cursor::new(b"mot\nhai\n");
        assert_eq!(
            read_line_from(&mut cur, MAX_STDIN).expect("line 1"),
            Some("mot".to_string())
        );
        assert_eq!(
            read_line_from(&mut cur, MAX_STDIN).expect("line 2"),
            Some("hai".to_string())
        );
        assert_eq!(read_line_from(&mut cur, MAX_STDIN).expect("eof"), None);
    }

    #[test]
    fn read_line_last_line_without_newline() {
        let mut cur = std::io::Cursor::new(b"mot\nhai");
        assert_eq!(
            read_line_from(&mut cur, MAX_STDIN).expect("line 1"),
            Some("mot".to_string())
        );
        assert_eq!(
            read_line_from(&mut cur, MAX_STDIN).expect("line 2"),
            Some("hai".to_string())
        );
        assert_eq!(read_line_from(&mut cur, MAX_STDIN).expect("eof"), None);
    }

    #[test]
    fn read_line_handles_crlf_only_before_newline() {
        let mut cur = std::io::Cursor::new(b"a\r\nb\r");
        assert_eq!(
            read_line_from(&mut cur, MAX_STDIN).expect("line 1"),
            Some("a".to_string())
        );
        assert_eq!(
            read_line_from(&mut cur, MAX_STDIN).expect("line 2"),
            Some("b\r".to_string())
        );
        assert_eq!(read_line_from(&mut cur, MAX_STDIN).expect("eof"), None);
    }

    #[test]
    fn read_line_empty_line_differs_from_eof() {
        let mut cur = std::io::Cursor::new(b"\n\r\n");
        assert_eq!(
            read_line_from(&mut cur, MAX_STDIN).expect("empty lf"),
            Some(String::new())
        );
        assert_eq!(
            read_line_from(&mut cur, MAX_STDIN).expect("empty crlf"),
            Some(String::new())
        );
        assert_eq!(read_line_from(&mut cur, MAX_STDIN).expect("eof"), None);
    }

    #[test]
    fn read_line_enforces_max_limit() {
        let mut ok_cur = std::io::Cursor::new(b"1234");
        assert_eq!(
            read_line_from(&mut ok_cur, 4).expect("exact fit"),
            Some("1234".to_string())
        );

        let mut too_long = std::io::Cursor::new(b"12345\n");
        let err = read_line_from(&mut too_long, 4).expect_err("over limit");
        assert_eq!(err.code, "E4001");
        assert_eq!(err.operation, "os.read_line");

        let mut with_nl = std::io::Cursor::new(b"1234\n");
        let err = read_line_from(&mut with_nl, 4).expect_err("over limit with newline");
        assert_eq!(err.code, "E4001");
        assert_eq!(err.operation, "os.read_line");
    }

    #[test]
    fn read_line_replaces_invalid_utf8() {
        let mut cur = std::io::Cursor::new(b"hi \xff\xfe\n");
        assert_eq!(
            read_line_from(&mut cur, MAX_STDIN).expect("lossy"),
            Some("hi \u{FFFD}\u{FFFD}".to_string())
        );
    }

    #[test]
    fn read_all_reads_content_limit_and_lossy_utf8() {
        let mut empty = std::io::Cursor::new(b"");
        assert_eq!(read_all_from(&mut empty, MAX_STDIN).expect("empty"), "");

        let mut multi = std::io::Cursor::new(b"a\nb\r\nc");
        assert_eq!(
            read_all_from(&mut multi, 6).expect("exact fit"),
            "a\nb\r\nc"
        );

        let mut too_long = std::io::Cursor::new(b"12345");
        let err = read_all_from(&mut too_long, 4).expect_err("over limit");
        assert_eq!(err.code, "E4001");
        assert_eq!(err.operation, "os.read_all");

        let mut bad_utf8 = std::io::Cursor::new(b"x\xffy");
        assert_eq!(
            read_all_from(&mut bad_utf8, 10).expect("lossy"),
            "x\u{FFFD}y"
        );
    }
}
