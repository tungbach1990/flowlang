//! Chọn backend theo nền — người viết không cần biết mình đang ở đâu.
//!
//! Cùng một `.flow`, cùng một lệnh `flow build`/`flow run`. Runtime quyết định backend:
//! Windows dùng Win32, Linux dùng công cụ X11 (`xdotool`, `wmctrl`, `zenity`, `scrot`).
//!
//! Khi máy thiếu công cụ, API trả `E2015` **kèm tên gói cần cài** — đó là lỗi môi trường,
//! không phải "nền này không hỗ trợ". Xem `specs/platform.md`.

use flow_core::{FlowError, FlowResult};

/// Lỗi môi trường: thiếu công cụ hệ thống mà backend Linux cần.
///
/// `api` là id API (ví dụ `desktop.click`) để thông điệp chỉ đúng chỗ;
/// `package` là gói cần cài (ví dụ `xdotool`).
pub fn tool_missing(api: &str, package: &str) -> FlowError {
    FlowError::new(
        "E2015",
        format!("{api} cần '{package}' trên Linux — cài rồi chạy lại (xem specs/platform.md)"),
    )
}

/// Như [`tool_missing`] nhưng cho trường hợp không có X server.
pub fn display_missing(api: &str) -> FlowError {
    FlowError::new(
        "E2015",
        format!("{api} cần X server (DISPLAY) trên Linux; Wayland thuần chưa hỗ trợ"),
    )
}

/// Bọc một lệnh ngoài: chạy và trả stdout, hoặc lỗi môi trường nếu không có công cụ.
pub fn run_tool(api: &str, package: &str, program: &str, args: &[&str]) -> FlowResult<String> {
    let output = std::process::Command::new(program)
        .args(args)
        .output()
        .map_err(|_| tool_missing(api, package))?;
    if !output.status.success() {
        return Err(FlowError::new(
            "E4005",
            format!(
                "{api}: {program} lỗi: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Có chạy dưới X server không? Backend Linux dùng hàm này trước khi gọi `xdotool`.
#[cfg(unix)]
pub fn has_display() -> bool {
    std::env::var_os("DISPLAY").is_some_and(|value| !value.is_empty())
}

/// Test-only: giả lập kết quả của `has_display`.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_missing_names_the_package_and_api() {
        let error = tool_missing("desktop.click", "xdotool");
        assert_eq!(error.code, "E2015");
        assert!(error.message.contains("desktop.click"));
        assert!(error.message.contains("xdotool"));
    }

    #[test]
    fn run_tool_reports_missing_binary_as_e2015() {
        let error = run_tool("desktop.click", "xdotool", "khong-co-lenh-nay", &[]).unwrap_err();
        assert_eq!(error.code, "E2015");
        assert!(error.message.contains("xdotool"));
    }
}
