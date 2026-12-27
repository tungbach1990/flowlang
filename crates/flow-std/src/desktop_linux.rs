//! `desktop` trên Linux — X11 qua `wmctrl`/`xdotool`, cùng API và ngữ nghĩa với bản Windows.
//!
//! Không thêm dependency Rust: gọi công cụ hệ thống qua `platform::run_tool`. Thiếu công cụ
//! hoặc thiếu X server thì trả `E2015` kèm gói cần cài (`specs/platform.md` §2).

use flow_core::{FlowError, FlowResult};

use crate::platform;
use crate::x11_parse::{parse_geometry, parse_wmctrl_lp};

#[derive(Debug, Clone)]
pub struct Window {
    /// X window id — module `vision` dùng để chụp đúng cửa sổ.
    xid: i64,
    pub title: String,
    pub pid: i64,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

impl Window {
    pub fn xid(&self) -> i64 {
        self.xid
    }
}

#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub title: String,
    pub pid: i64,
}

fn require_display(api: &str) -> FlowResult<()> {
    if platform::has_display() {
        Ok(())
    } else {
        Err(platform::display_missing(api))
    }
}

fn list_raw(api: &str) -> FlowResult<Vec<(i64, i64, String)>> {
    require_display(api)?;
    let text = platform::run_tool(api, "wmctrl", "wmctrl", &["-lp"])?;
    Ok(parse_wmctrl_lp(&text))
}

fn geometry(xid: i64) -> FlowResult<(i64, i64, i64, i64)> {
    let id = xid.to_string();
    let text = platform::run_tool(
        "desktop.window",
        "xdotool",
        "xdotool",
        &["getwindowgeometry", "--shell", &id],
    )?;
    parse_geometry(&text).ok_or_else(|| {
        FlowError::new(
            "E4001",
            "desktop.window: không đọc được hình học cửa sổ X11",
        )
    })
}

fn from_xid(xid: i64, pid: i64, title: String) -> FlowResult<Window> {
    let (x, y, width, height) = geometry(xid)?;
    Ok(Window {
        xid,
        title,
        pid,
        x,
        y,
        width,
        height,
    })
}

pub fn windows() -> FlowResult<Vec<WindowInfo>> {
    crate::require_grant("window.manage", "desktop.windows")?;
    let mut out = Vec::new();
    for (_, pid, title) in list_raw("desktop.windows")? {
        if title.is_empty() {
            continue;
        }
        out.push(WindowInfo { title, pid });
    }
    Ok(out)
}

pub fn window(title: &str) -> FlowResult<Window> {
    crate::require_grant("window.manage", "desktop.window")?;
    let needle = title.to_lowercase();
    for (xid, pid, found) in list_raw("desktop.window")? {
        if found.to_lowercase().contains(&needle) {
            return from_xid(xid, pid, found);
        }
    }
    Err(FlowError::new(
        "E4007",
        format!("desktop.window: không thấy cửa sổ có tiêu đề chứa {title:?}"),
    ))
}

pub fn foreground() -> FlowResult<Window> {
    crate::require_grant("window.manage", "desktop.foreground")?;
    require_display("desktop.foreground")?;
    let text = platform::run_tool(
        "desktop.foreground",
        "xdotool",
        "xdotool",
        &["getactivewindow"],
    )?;
    let xid = text.trim().parse::<i64>().map_err(|_| {
        FlowError::new(
            "E4007",
            "desktop.foreground: không có cửa sổ nào có tiêu điểm",
        )
    })?;
    for (id, pid, title) in list_raw("desktop.foreground")? {
        if id == xid {
            return from_xid(id, pid, title);
        }
    }
    Err(FlowError::new(
        "E4007",
        "desktop.foreground: cửa sổ có tiêu điểm không nằm trong danh sách wmctrl",
    ))
}

pub fn focus(window: &Window) -> FlowResult<()> {
    crate::require_grant("window.manage", "desktop.focus")?;
    focus_inner(window)
}

fn focus_inner(window: &Window) -> FlowResult<()> {
    require_display("desktop.focus")?;
    let id = format!("0x{:x}", window.xid);
    platform::run_tool("desktop.focus", "wmctrl", "wmctrl", &["-i", "-a", &id])?;
    Ok(())
}

pub fn click(window: &Window, x: i64, y: i64, button: &str, clicks: i64) -> FlowResult<()> {
    crate::require_grant("input.mouse", "desktop.click")?;
    // Kiểm tham số TRƯỚC khi kiểm môi trường: sai nút là lỗi lập trình, phải báo như nhau
    // ở mọi máy, không phụ thuộc có X server hay không.
    let (_, button_number) = match button {
        "left" => ("", "1"),
        "middle" => ("", "2"),
        "right" => ("", "3"),
        other => {
            return Err(FlowError::new(
                "E2003",
                format!("desktop.click: nút {other:?} không hỗ trợ (left/middle/right)"),
            ))
        }
    };
    require_display("desktop.click")?;
    // Toạ độ tương đối trong cửa sổ, giống bản Windows.
    let moved = window_position(window, x, y);
    if !moved {
        return Err(FlowError::new(
            "E4001",
            "desktop.click: không di chuyển được con trỏ (cửa sổ đã đóng?)",
        ));
    }
    let repeat = clicks.max(1).to_string();
    platform::run_tool(
        "desktop.click",
        "xdotool",
        "xdotool",
        &["click", "--repeat", &repeat, button_number],
    )?;
    Ok(())
}

/// Đưa con trỏ tới toạ độ tương đối trong cửa sổ. Trả false nếu không đặt được.
fn window_position(window: &Window, x: i64, y: i64) -> bool {
    let id = window.xid.to_string();
    platform::run_tool(
        "desktop.move",
        "xdotool",
        "xdotool",
        &["mousemove", "--window", &id, &x.to_string(), &y.to_string()],
    )
    .is_ok()
}

pub fn r#move(window: &Window, x: i64, y: i64) -> FlowResult<()> {
    crate::require_grant("input.mouse", "desktop.move")?;
    require_display("desktop.move")?;
    if window_position(window, x, y) {
        Ok(())
    } else {
        Err(FlowError::new(
            "E4001",
            "desktop.move: không di chuyển được con trỏ tới toạ độ yêu cầu",
        ))
    }
}

pub fn key_press(window: &Window, keys: &[String]) -> FlowResult<()> {
    crate::require_grant("input.keyboard", "desktop.key_press")?;
    require_display("desktop.key_press")?;
    focus_inner(window)?;
    let combo = keys.join("+");
    platform::run_tool("desktop.key_press", "xdotool", "xdotool", &["key", &combo])?;
    Ok(())
}

pub fn type_text(window: &Window, text: &str) -> FlowResult<()> {
    crate::require_grant("input.keyboard", "desktop.type_text")?;
    require_display("desktop.type_text")?;
    focus_inner(window)?;
    let id = window.xid.to_string();
    platform::run_tool(
        "desktop.type_text",
        "xdotool",
        "xdotool",
        &["type", "--window", &id, "--delay", "0", text],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Các parser thuần chạy được cả trên Windows: đây là phần dễ sai nhất.

    #[test]
    fn rejects_unknown_mouse_button() {
        crate::init_test_grants();
        let window = Window {
            xid: 1,
            title: String::new(),
            pid: 1,
            x: 0,
            y: 0,
            width: 10,
            height: 10,
        };
        let error = click(&window, 0, 0, "giữa", 1).unwrap_err();
        assert_eq!(error.code, "E2003");
    }
}
