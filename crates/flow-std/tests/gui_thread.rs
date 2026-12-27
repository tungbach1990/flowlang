//! M3b (an toàn): GUI là thread-affine — gọi từ thread khác phải E4008, không hỏng cửa sổ.
#![cfg(all(windows, feature = "gui"))]

use flow_std::gui;

#[test]
fn gui_calls_are_thread_affine() {
    flow_core::grants::init_grants("\"ui.show\" = true");
    let window = gui::window("test", 200, 120, false).expect("tạo cửa sổ trên thread hiện tại");
    let handle = std::thread::spawn(move || gui::next_event(&window, 10).map(|_| ()));
    let result = handle.join().expect("join");
    let error = result.expect_err("thread khác phải bị từ chối");
    assert_eq!(error.code, "E4008", "phải E4008: {error:?}");
}
