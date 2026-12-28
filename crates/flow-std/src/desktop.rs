//! `desktop` — điều khiển cửa sổ/chuột/bàn phím, chỉ Windows x64. Chữ ký khớp
//! `registry/desktop.toml`.
//!
//! Toạ độ tương đối tính từ góc trên-trái của **window rect** (gồm viền/title
//! bar), khớp với ảnh `vision.capture` của cùng cửa sổ.
//!
//! `unsafe` ở đây chỉ gọi Win32; mọi con trỏ đều trỏ tới biến cục bộ còn sống
//! trong suốt lời gọi, không lưu ra ngoài.

use flow_core::{FlowError, FlowResult};

use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEINPUT, MOUSE_EVENT_FLAGS, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsWindow, IsWindowVisible, SetCursorPos, SetForegroundWindow,
    ShowWindow, SW_RESTORE,
};

#[derive(Debug, Clone)]
pub struct Window {
    /// Giá trị của HWND. Giữ dạng số vì con trỏ thô không `Send`/`Sync`, còn handle cửa sổ dùng được từ mọi
    /// thread: có `Window` trong scope thì `parallel` vẫn build được.
    hwnd: isize,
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

impl Window {
    /// HWND để module khác (vision) dùng lại.
    pub fn hwnd(&self) -> HWND {
        HWND(self.hwnd as *mut core::ffi::c_void)
    }
}

pub fn windows() -> FlowResult<Vec<WindowInfo>> {
    crate::require_grant("window.manage", "desktop.windows")?;
    let handles = top_level_windows();
    let mut out = Vec::new();
    for hwnd in handles {
        let Some(title) = title_of(hwnd) else {
            continue;
        };
        if title.is_empty() {
            continue;
        }
        out.push(WindowInfo {
            title,
            pid: pid_of(hwnd),
        });
    }
    Ok(out)
}

pub fn window(title: &str) -> FlowResult<Window> {
    crate::require_grant("window.manage", "desktop.window")?;
    let needle = title.to_lowercase();
    for hwnd in top_level_windows() {
        let Some(found) = title_of(hwnd) else {
            continue;
        };
        if found.to_lowercase().contains(&needle) {
            return from_hwnd(hwnd);
        }
    }
    Err(FlowError::new(
        "E4007",
        format!("desktop.window: không thấy cửa sổ có tiêu đề chứa {title:?}"),
    ))
}

pub fn foreground() -> FlowResult<Window> {
    crate::require_grant("window.manage", "desktop.foreground")?;
    // SAFETY: GetForegroundWindow không nhận tham số, trả HWND (có thể null).
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_invalid() {
        return Err(FlowError::new(
            "E4007",
            "desktop.foreground: không có cửa sổ nào có tiêu điểm",
        ));
    }
    from_hwnd(hwnd)
}

pub fn focus(window: &Window) -> FlowResult<()> {
    crate::require_grant("window.manage", "desktop.focus")?;
    focus_inner(window)
}

fn focus_inner(window: &Window) -> FlowResult<()> {
    ensure_alive(window)?;
    // SAFETY: HWND lấy từ cửa sổ đã kiểm bằng IsWindow.
    let restored = unsafe { ShowWindow(window.hwnd(), SW_RESTORE) };
    let _ = restored;
    // SAFETY: cùng HWND đã kiểm.
    if unsafe { SetForegroundWindow(window.hwnd()) }.as_bool() {
        Ok(())
    } else {
        Err(FlowError::new(
            "E4001",
            "desktop.focus: Windows từ chối đổi cửa sổ tiền cảnh",
        ))
    }
}

pub fn click(window: &Window, x: i64, y: i64, button: &str, clicks: i64) -> FlowResult<()> {
    crate::require_grant("input.mouse", "desktop.click")?;
    if !(1..=3).contains(&clicks) {
        return Err(FlowError::new(
            "E4005",
            format!("desktop.click: clicks phải trong 1..3, thấy {clicks}"),
        ));
    }
    let (down, up) = match button.to_ascii_lowercase().as_str() {
        "left" => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        other => {
            return Err(FlowError::new(
                "E4005",
                format!("desktop.click: button phải là left/right/middle, thấy {other:?}"),
            ))
        }
    };

    move_cursor(window, x, y)?;
    for _ in 0..clicks {
        send_inputs(&[mouse_input(down), mouse_input(up)])?;
    }
    Ok(())
}

/// Tên Rust là `r#move` vì `move` là từ khóa; registry vẫn ghi `move`.
pub fn r#move(window: &Window, x: i64, y: i64) -> FlowResult<()> {
    crate::require_grant("input.mouse", "desktop.move")?;
    move_cursor(window, x, y)
}

pub fn key_press(window: &Window, keys: &[String]) -> FlowResult<()> {
    crate::require_grant("input.keyboard", "desktop.key_press")?;
    if keys.is_empty() {
        return Err(FlowError::new(
            "E4005",
            "desktop.key_press: danh sách phím rỗng",
        ));
    }

    // Kiểm phím trước khi đổi cửa sổ tiền cảnh: input sai không được chạm desktop.
    let mut codes = Vec::with_capacity(keys.len());
    for key in keys {
        codes.push(virtual_key(key)?);
    }

    focus_inner(window)?;

    let mut inputs = Vec::with_capacity(codes.len() * 2);
    for code in &codes {
        inputs.push(key_input(*code, KEYBD_EVENT_FLAGS(0)));
    }
    for code in codes.iter().rev() {
        inputs.push(key_input(*code, KEYEVENTF_KEYUP));
    }
    send_inputs(&inputs)
}

pub fn type_text(window: &Window, text: &str) -> FlowResult<()> {
    crate::require_grant("input.keyboard", "desktop.type_text")?;
    focus_inner(window)?;

    let mut inputs = Vec::new();
    for unit in text.encode_utf16() {
        inputs.push(unicode_input(unit, KEYEVENTF_UNICODE));
        inputs.push(unicode_input(unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }
    send_inputs(&inputs)
}

fn from_hwnd(hwnd: HWND) -> FlowResult<Window> {
    let mut rect = RECT::default();
    // SAFETY: `rect` là biến cục bộ; HWND do Win32 trả về.
    unsafe { GetWindowRect(hwnd, &mut rect) }
        .map_err(|e| FlowError::new("E4007", format!("desktop: không đọc được cửa sổ: {e}")))?;

    Ok(Window {
        hwnd: hwnd.0 as isize,
        title: title_of(hwnd).unwrap_or_default(),
        pid: pid_of(hwnd),
        x: i64::from(rect.left),
        y: i64::from(rect.top),
        width: i64::from(rect.right - rect.left),
        height: i64::from(rect.bottom - rect.top),
    })
}

fn ensure_alive(window: &Window) -> FlowResult<()> {
    // SAFETY: chỉ kiểm tra handle, không thao tác.
    if unsafe { IsWindow(window.hwnd()) }.as_bool() {
        Ok(())
    } else {
        Err(FlowError::new("E4007", "desktop: cửa sổ đã đóng"))
    }
}

fn move_cursor(window: &Window, x: i64, y: i64) -> FlowResult<()> {
    ensure_alive(window)?;
    let screen_x = window.x + x;
    let screen_y = window.y + y;
    // SAFETY: chỉ đặt vị trí con trỏ.
    unsafe { SetCursorPos(screen_x as i32, screen_y as i32) }
        .map_err(|e| FlowError::new("E4001", format!("desktop.move: {e}")))
}

fn top_level_windows() -> Vec<HWND> {
    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` là con trỏ tới Vec còn sống trong EnumWindows (cùng
        // khung gọi); windows crate dùng LPARAM isize như wiki Win32.
        let handles = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
        if unsafe { IsWindowVisible(hwnd) }.as_bool() {
            handles.push(hwnd);
        }
        BOOL(1)
    }

    let mut handles: Vec<HWND> = Vec::new();
    // SAFETY: callback chỉ ghi vào `handles` còn sống trong lời gọi.
    let _ = unsafe {
        EnumWindows(
            Some(collect),
            LPARAM(&mut handles as *mut Vec<HWND> as isize),
        )
    };
    handles
}

fn title_of(hwnd: HWND) -> Option<String> {
    // SAFETY: hỏi độ dài trước để cấp đúng buffer.
    let length = unsafe { GetWindowTextLengthW(hwnd) };
    if length <= 0 {
        return Some(String::new());
    }
    let mut buffer = vec![0u16; length as usize + 1];
    // SAFETY: buffer có độ dài length+1 như GetWindowTextW yêu cầu.
    let written = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    if written <= 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buffer[..written as usize]))
}

fn pid_of(hwnd: HWND) -> i64 {
    let mut pid = 0u32;
    // SAFETY: `pid` là biến cục bộ.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    i64::from(pid)
}

fn send_inputs(inputs: &[INPUT]) -> FlowResult<()> {
    if inputs.is_empty() {
        return Ok(());
    }
    // SAFETY: mảng INPUT hợp lệ, kích thước đúng cấu trúc Win32.
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err(FlowError::new(
            "E4001",
            format!(
                "desktop: SendInput chỉ gửi được {sent}/{} sự kiện",
                inputs.len()
            ),
        ))
    }
}

fn key_input(vk: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn unicode_input(unit: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: unit,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn mouse_input(flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Tên phím → virtual-key code. Đủ cho automation thường gặp; tên lạ → E4005.
fn virtual_key(name: &str) -> FlowResult<u16> {
    let lower = name.to_ascii_lowercase();
    let code = match lower.as_str() {
        "ctrl" | "control" => 0x11,
        "alt" => 0x12,
        "shift" => 0x10,
        "win" | "meta" => 0x5B,
        "enter" | "return" => 0x0D,
        "tab" => 0x09,
        "esc" | "escape" => 0x1B,
        "space" => 0x20,
        "backspace" => 0x08,
        "delete" | "del" => 0x2E,
        "insert" | "ins" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "up" => 0x26,
        "down" => 0x28,
        "left" => 0x25,
        "right" => 0x27,
        "capslock" => 0x14,
        other => {
            if let Some(function) = other.strip_prefix('f') {
                if let Ok(number) = function.parse::<u16>() {
                    if (1..=12).contains(&number) {
                        return Ok(0x70 + number - 1);
                    }
                }
            }
            let mut chars = other.chars();
            match (chars.next(), chars.next()) {
                (Some(ch), None) if ch.is_ascii_alphabetic() => ch.to_ascii_uppercase() as u16,
                (Some(ch), None) if ch.is_ascii_digit() => ch as u16,
                _ => {
                    return Err(FlowError::new(
                        "E4005",
                        format!("desktop.key_press: không biết phím {name:?}"),
                    ))
                }
            }
        }
    };
    Ok(code)
}
