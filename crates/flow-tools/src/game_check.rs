//! Gate `game-check` — chơi thử `demos/game-web` trong Chrome headless bằng CDP.
//!
//! Khác `wasm-check` (chỉ boot + kiểm module/export), gate này **điều khiển game thật**:
//! `tools/wasm/play.mjs` ra lệnh từng khung hình: bấm space, bắn hạ một con quái, chờ hết máu, bấm chơi lại — và bắt buộc
//! thấy chuỗi marker `scene=menu` → `play` → `hit` → `over` → `restart` trong console.
//!
//! Cần: node + Chrome (script tự tìm, hoặc đặt `CHROME`). Không có thì gate FAIL kèm hướng dẫn —
//! "chơi được" không thể chứng minh bằng cách bỏ qua.

use std::path::Path;

use crate::common;

pub fn run(root: &Path) -> bool {
    let binary = crate::wasm_check::cli_binary(root);
    let Some(stdout) = common::browser_demo_gate(
        root,
        &binary,
        "game-check",
        "demos/game-web/main.flow",
        "--min-size",
        "tools/wasm/play.mjs",
        &[],
    ) else {
        return false;
    };
    for line in stdout.lines().filter(|line| line.starts_with("OK")) {
        println!("{line}");
    }
    println!("PASS: game-check (menu → play → bắn trúng → over → restart)");
    true
}
