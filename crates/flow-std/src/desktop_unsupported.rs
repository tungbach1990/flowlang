//! `desktop` trên nền chưa có backend (macOS, BSD…) — cùng kiểu dữ liệu, mọi hàm trả `E2015`.
//!
//! Mục đích: **cùng một source build được mọi nền**. Chương trình dùng `desktop.*` vẫn biên dịch;
//! nếu thực sự gọi trên nền chưa hỗ trợ thì lỗi rõ ràng, bắt được bằng `try/catch`.

use flow_core::{FlowError, FlowResult};

#[derive(Debug, Clone)]
pub struct Window {
    pub title: String,
    pub pid: i64,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub title: String,
    pub pid: i64,
}

fn unsupported(api: &str) -> FlowError {
    FlowError::new(
        "E2015",
        format!(
            "{api}: nền {} chưa có backend desktop (xem specs/platform.md)",
            std::env::consts::OS
        ),
    )
}

pub fn windows() -> FlowResult<Vec<WindowInfo>> {
    crate::require_grant("window.manage", "desktop.windows")?;
    Err(unsupported("desktop.windows"))
}

pub fn window(_title: &str) -> FlowResult<Window> {
    crate::require_grant("window.manage", "desktop.window")?;
    Err(unsupported("desktop.window"))
}

pub fn foreground() -> FlowResult<Window> {
    crate::require_grant("window.manage", "desktop.foreground")?;
    Err(unsupported("desktop.foreground"))
}

pub fn focus(_window: &Window) -> FlowResult<()> {
    crate::require_grant("window.manage", "desktop.focus")?;
    Err(unsupported("desktop.focus"))
}

pub fn click(_window: &Window, _x: i64, _y: i64, _button: &str, _clicks: i64) -> FlowResult<()> {
    crate::require_grant("input.mouse", "desktop.click")?;
    Err(unsupported("desktop.click"))
}

pub fn r#move(_window: &Window, _x: i64, _y: i64) -> FlowResult<()> {
    crate::require_grant("input.mouse", "desktop.move")?;
    Err(unsupported("desktop.move"))
}

pub fn key_press(_window: &Window, _keys: &[String]) -> FlowResult<()> {
    crate::require_grant("input.keyboard", "desktop.key_press")?;
    Err(unsupported("desktop.key_press"))
}

pub fn type_text(_window: &Window, _text: &str) -> FlowResult<()> {
    crate::require_grant("input.keyboard", "desktop.type_text")?;
    Err(unsupported("desktop.type_text"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_call_is_e2015() {
        crate::init_test_grants();
        let error = window("x").unwrap_err();
        assert_eq!(error.code, "E2015");
        assert!(error.message.contains("desktop.window"));
    }
}
