//! `clipboard.*` — đọc/ghi clipboard, chọn backend theo nền (specs/platform.md).
//!
//! Không thêm dependency: Windows dùng `powershell Get-Clipboard/Set-Clipboard`, Linux dùng
//! `xclip` (thiếu ⇒ E2015 nêu gói), macOS dùng `pbpaste/pbcopy`.

use flow_core::{FlowError, FlowResult};

use crate::platform;

/// `clipboard.get()` — nội dung text hiện tại.
pub fn get() -> FlowResult<String> {
    crate::require_grant("clipboard.read", "clipboard.get")?;
    #[cfg(windows)]
    {
        let text = platform::run_tool(
            "clipboard.get",
            "powershell",
            "powershell",
            &["-NoProfile", "-Command", "Get-Clipboard -Raw"],
        )?;
        return Ok(text);
    }
    #[cfg(target_os = "linux")]
    {
        if platform::has_display() {
            return platform::run_tool(
                "clipboard.get",
                "xclip",
                "xclip",
                &["-selection", "clipboard", "-o"],
            );
        }
        return Err(platform::display_missing("clipboard.get"));
    }
    #[cfg(target_os = "macos")]
    {
        return platform::run_tool("clipboard.get", "pbpaste", "pbpaste", &[]);
    }
    #[allow(unreachable_code)]
    Err(FlowError::new(
        "E2015",
        "clipboard.get: nền này chưa có backend (specs/platform.md)",
    ))
}

/// `clipboard.put(text)` — ghi text vào clipboard.
pub fn put(text: &str) -> FlowResult<()> {
    crate::require_grant("clipboard.write", "clipboard.put")?;
    #[cfg(windows)]
    {
        // Đưa text qua stdin để không phải quote/escape trong dòng lệnh PowerShell.
        write_stdin(
            "clipboard.put",
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "Set-Clipboard -Value ([Console]::In.ReadToEnd())",
            ],
            text,
        )
    }
    #[cfg(target_os = "linux")]
    {
        if !platform::has_display() {
            return Err(platform::display_missing("clipboard.put"));
        }
        write_stdin("clipboard.put", "xclip", &["-selection", "clipboard"], text)
    }
    #[cfg(target_os = "macos")]
    {
        write_stdin("clipboard.put", "pbcopy", &[], text)
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        let _ = text;
        Err(FlowError::new(
            "E2015",
            "clipboard.put: nền này chưa có backend (specs/platform.md)",
        ))
    }
}

/// Ghi `text` vào stdin của công cụ hệ thống.
fn write_stdin(api: &str, program: &str, args: &[&str], text: &str) -> FlowResult<()> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|_| platform::tool_missing(api, program))?;
    if let Some(stdin) = child.stdin.as_mut() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| FlowError::new("E4001", format!("{api}: ghi stdin: {e}")))?;
    }
    let status = child
        .wait()
        .map_err(|e| FlowError::new("E4001", format!("{api}: chờ {program}: {e}")))?;
    if status.success() {
        Ok(())
    } else {
        Err(FlowError::new(
            "E4001",
            format!("{api}: {program} thoát với lỗi"),
        ))
    }
}
#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn put_then_get_round_trips_and_restores() {
        crate::init_test_grants();
        // Giữ nội dung cũ để trả lại sau test (không để lại rác trên máy người dùng).
        let saved = get().unwrap_or_default();
        let marker = "flow-clipboard-test";
        put(marker).expect("put");
        // Clipboard của Windows là tài nguyên **chia sẻ, cập nhật bất đồng bộ**: đọc ngay sau
        // khi ghi có thể thấy nội dung cũ (đo được: flake ~1/20 lần khi chạy song song với
        // test khác). Thử lại trong ~1 s rồi mới kết luận.
        let mut read = get().expect("get");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
        while !read.trim_end().ends_with(marker) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
            read = get().expect("get");
        }
        assert!(
            read.trim_end().ends_with(marker),
            "đọc lại phải thấy marker: {read:?}"
        );
        let _ = put(&saved);
    }
}
