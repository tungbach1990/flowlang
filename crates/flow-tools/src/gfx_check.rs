//! Gate `gfx-check` — chứng minh `gfx.*` **vẽ thật** trong Chrome headless (P5B).
//!
//! Khác `wasm-check` (chỉ boot) và `game-check` (2D, điều khiển game): gate này build
//! `demos/3d-cube` sang wasm rồi dùng `tools/wasm/shot.mjs` chụp **hai** khung hình cách nhau,
//! đòi: (a) không có lỗi console, (b) có lời gọi `gfx.flush` (đếm trong JS), (c) hai khung khác
//! nhau > 1 % byte — tức vòng lặp frame đang vẽ và cảnh đang quay.
//!
//! Sau đó build `tests/web/layers.flow` và đọc điểm ảnh (`tools/wasm/layers.mjs`): lớp 2D còn trên cảnh 3D, vật thể
//! thêm sau khung đầu vẫn hiện, chuột phải không tính là `web.clicked`.
//!
//! `tests/web/text.flow` + `tools/wasm/text.mjs`: chữ của `web.text` giống từng điểm ảnh với chữ trình duyệt tự vẽ, gồm mọi chữ
//! tiếng Việt có dấu ở hai dạng Unicode (specs/wasm.md §10.3).
//!
//! Rồi `tests/web/gfx.flow` + `tools/wasm/gfx.mjs`: texture, vật liệu, lật gương, sprite trong cảnh, thứ tự vẽ, giải phóng, mã
//! lỗi (specs/wasm.md §12). Cuối cùng dựng đi dựng lại `demos/3d-scene`: không lỗi, bộ nhớ GPU không tăng.
//!
//! Cần: node + Chrome (script tự tìm, đặt `CHROME` để chỉ định). Không có thì FAIL kèm hướng dẫn.

use std::path::Path;

use crate::common;

pub fn run(root: &Path) -> bool {
    let binary = crate::wasm_check::cli_binary(root);
    let shot_text = root
        .join("target")
        .join("gfx-check.png")
        .to_string_lossy()
        .into_owned();
    let Some(stdout) = common::browser_demo_gate(
        root,
        &binary,
        "gfx-check",
        "demos/3d-cube/main.flow",
        "--release",
        "tools/wasm/shot.mjs",
        &[&shot_text, "900"],
    ) else {
        return false;
    };
    for line in stdout.lines().filter(|line| !line.trim().is_empty()) {
        println!("  {line}");
    }
    let Some(stdout) = common::browser_demo_gate(
        root,
        &binary,
        "gfx-check-layers",
        "tests/web/layers.flow",
        "--min-size",
        "tools/wasm/layers.mjs",
        &[],
    ) else {
        return false;
    };
    for line in stdout.lines().filter(|line| line.starts_with("OK")) {
        println!("  {line}");
    }
    let Some(stdout) = common::browser_demo_gate(
        root,
        &binary,
        "gfx-check-text",
        "tests/web/text.flow",
        "--min-size",
        "tools/wasm/text.mjs",
        &[],
    ) else {
        return false;
    };
    let checks = stdout.lines().filter(|line| line.starts_with("OK")).count();
    println!("  {checks} mục chữ của tests/web/text.flow");
    let Some(stdout) = common::browser_demo_gate(
        root,
        &binary,
        "gfx-check-scenes",
        "tests/web/gfx.flow",
        "--min-size",
        "tools/wasm/gfx.mjs",
        &[],
    ) else {
        return false;
    };
    let checks = stdout.lines().filter(|line| line.starts_with("OK")).count();
    println!("  {checks} mục điểm ảnh của tests/web/gfx.flow");
    let Some(stdout) = common::browser_demo_gate(
        root,
        &binary,
        "gfx-check-demo",
        "demos/3d-scene/main.flow",
        "--release",
        "tools/wasm/scene.mjs",
        &[],
    ) else {
        return false;
    };
    for line in stdout.lines().filter(|line| line.starts_with("OK")) {
        println!("  {line}");
    }
    println!("PASS: gfx-check (demo vẽ được, khung hình thay đổi, lớp 2D, chữ và chuột đúng, từng cảnh đúng điểm ảnh)");
    true
}
