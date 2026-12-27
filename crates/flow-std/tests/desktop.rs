//! Test desktop (Windows x64). Chỉ chạm API không tác động input; click/gõ phím
//! được nghiệm thu thủ công theo `docs/desktop-manual-test.md`.

#![cfg(all(windows, feature = "desktop"))]

use flow_std::desktop;

/// `desktop.*` kiểm quyền lúc chạy (E3002) nên test phải tự cấp.
fn grant() {
    flow_core::grants::init_grants(
        "\"window.manage\" = true\n\"input.mouse\" = true\n\"input.keyboard\" = true",
    );
}

#[test]
fn windows_are_listed() {
    grant();
    let list = desktop::windows().expect("liệt kê cửa sổ phải thành công");
    assert!(!list.is_empty(), "phải có ít nhất một cửa sổ hiển thị");
    assert!(
        list.iter().any(|info| !info.title.is_empty()),
        "phải có cửa sổ có tiêu đề"
    );
}

#[test]
fn missing_window_is_e4007() {
    grant();
    let err = desktop::window("flow-khong-bao-gio-co-cua-so-nay-xyz").unwrap_err();
    assert_eq!(err.code, "E4007");
    assert!(err.message.contains("không thấy cửa sổ"), "{}", err.message);
}

#[test]
fn foreground_window_has_sane_geometry() {
    grant();
    let Ok(window) = desktop::foreground() else {
        // Không có cửa sổ tiền cảnh (phiên headless): bỏ qua.
        return;
    };
    assert!(window.width > 0, "width = {}", window.width);
    assert!(window.height > 0, "height = {}", window.height);
}

#[test]
fn invalid_input_is_e4005_before_touching_desktop() {
    grant();
    let Ok(window) = desktop::foreground() else {
        return;
    };

    // Tên phím/chuột lạ phải bị chặn trước khi đổi cửa sổ tiền cảnh.
    let err = desktop::key_press(&window, &["khong-phai-phim".to_string()]).unwrap_err();
    assert_eq!(err.code, "E4005");

    let err = desktop::click(&window, 0, 0, "chuot-la", 1).unwrap_err();
    assert_eq!(err.code, "E4005");

    let err = desktop::click(&window, 0, 0, "left", 0).unwrap_err();
    assert_eq!(err.code, "E4005");
}
