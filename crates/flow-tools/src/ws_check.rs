//! Gate `ws-check` — WebSocket hai đầu viết bằng Flow (`specs/websocket.md` §6).
//!
//! Build `tests/ws/server.flow` bản `--release` (bản debug từng che lỗi service không chạy) và
//! `tests/ws/bot.flow` (client Windows/Linux, `ws.connect`), `tests/ws/client.flow` bản web, rồi
//! `tools/wasm/ws.mjs` chạy cả ba; client web nằm trong Chrome headless.
//!
//! Rồi `tools/ws/world.mjs` chạy `demos/ws-world` (hub, một handler cho mọi kết nối) với client WebSocket của Node.
//!
//! Cần: node + Chrome (hoặc đặt `CHROME`); dùng cổng cố định 18780, 18791 và 8092.

use std::path::Path;

use crate::common;

pub fn run(root: &Path) -> bool {
    let binary = crate::wasm_check::cli_binary(root);
    let mut programs = Vec::new();
    for (name, source) in [
        ("server", "tests/ws/server.flow"),
        ("bot", "tests/ws/bot.flow"),
        ("world", "demos/ws-world/main.flow"),
    ] {
        let file = format!("ws-check-{name}{}", std::env::consts::EXE_SUFFIX);
        let out = root
            .join("target")
            .join(file)
            .to_string_lossy()
            .into_owned();
        let args = ["build", source, "--release", "--out", &out];
        match common::exec(&binary, &args, root) {
            Ok(result) if result.ok() => programs.push(out),
            Ok(result) => {
                println!(
                    "FAIL: build {source} lỗi\n{}",
                    common::tail(&result.detail(), 1200)
                );
                return false;
            }
            Err(e) => {
                println!("FAIL: không chạy được {}: {e}", binary.display());
                return false;
            }
        }
    }
    let world = programs.pop().unwrap_or_default();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    let Some(stdout) = common::browser_demo_gate(
        root,
        &binary,
        "ws-check",
        "tests/ws/client.flow",
        "--min-size",
        "tools/wasm/ws.mjs",
        &programs,
    ) else {
        return false;
    };
    let hub = match common::exec(Path::new("node"), &["tools/ws/world.mjs", &world], root) {
        Ok(result) if result.ok() => result.stdout,
        Ok(result) => {
            println!(
                "FAIL: tools/ws/world.mjs\n{}",
                common::tail(&result.detail(), 1200)
            );
            return false;
        }
        Err(e) => {
            println!("FAIL: không chạy được node: {e}");
            return false;
        }
    };
    print!("{hub}");
    let passed = stdout
        .lines()
        .chain(hub.lines())
        .filter(|line| line.starts_with("OK"))
        .count();
    println!("PASS: ws-check ({passed} mục: server release + client release + client wasm + hub)");
    true
}
