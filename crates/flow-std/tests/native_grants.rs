//! Không cấp quyền thì API native phải dừng ở `E3002` **trước khi** chạm hệ thống, kể cả khi lời gọi
//! không đi qua `flow check` (specs/capabilities.md §3). File riêng vì `grants` là `OnceLock`.

use flow_std::{clipboard, process};

#[test]
fn process_and_clipboard_need_a_grant() {
    // pid lạ: nếu thiếu lời kiểm quyền thì lỗi sẽ là mã khác, không phải E3002.
    assert_eq!(process::kill(i64::MAX).unwrap_err().code, "E3002");
    assert_eq!(clipboard::get().unwrap_err().code, "E3002");
    assert_eq!(clipboard::put("x").unwrap_err().code, "E3002");
}

#[cfg(feature = "desktop")]
#[test]
fn desktop_needs_a_grant() {
    let err = flow_std::desktop::windows().map(|_| ()).unwrap_err();
    assert_eq!(err.code, "E3002");
    let err = flow_std::desktop::foreground().map(|_| ()).unwrap_err();
    assert_eq!(err.code, "E3002");
}

#[cfg(feature = "gui")]
#[test]
fn gui_needs_a_grant() {
    let err = flow_std::gui::window("x", 200, 120, false)
        .map(|_| ())
        .unwrap_err();
    assert_eq!(err.code, "E3002");
}
