//! Gate `ws-check` — WebSocket hai đầu viết bằng Flow (`specs/websocket.md` §6).
//!
//! Build `tests/ws/server.flow` bản `--release` (bản debug từng che lỗi service không chạy) và
//! `tests/ws/client.flow` bản web, rồi `tools/wasm/ws.mjs` chạy cả hai trong Chrome headless.
//!
//! Cần: node + Chrome (hoặc đặt `CHROME`); dùng cổng cố định 18780 và 18791.

use std::path::Path;

use crate::common;

pub fn run(root: &Path) -> bool {
    let binary = crate::wasm_check::cli_binary(root);
    let name = format!("ws-check-server{}", std::env::consts::EXE_SUFFIX);
    let server = root.join("target").join(name);
    let server_text = server.to_string_lossy().into_owned();
    let args = [
        "build",
        "tests/ws/server.flow",
        "--release",
        "--out",
        server_text.as_str(),
    ];
    match common::exec(&binary, &args, root) {
        Ok(result) if result.ok() => {}
        Ok(result) => {
            println!(
                "FAIL: build tests/ws/server.flow lỗi\n{}",
                common::tail(&result.detail(), 1200)
            );
            return false;
        }
        Err(e) => {
            println!("FAIL: không chạy được {}: {e}", binary.display());
            return false;
        }
    }
    let Some(stdout) = common::browser_demo_gate(
        root,
        &binary,
        "ws-check",
        "tests/ws/client.flow",
        "--min-size",
        "tools/wasm/ws.mjs",
        &[server_text.as_str()],
    ) else {
        return false;
    };
    let passed = stdout.lines().filter(|line| line.starts_with("OK")).count();
    println!("PASS: ws-check ({passed} mục: server release + client wasm)");
    true
}
