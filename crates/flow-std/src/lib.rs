//! Module chuẩn của Flow.
//!
//! API có capability kiểm qua `flow_core::grants::allows` (mặc định deny-all khi chưa
//! `init_grants`); capability không phải sandbox OS — xem `specs/capabilities.md`.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
// Lý do: panic trong thư viện là lỗi của thư viện, không phải của người dùng.
// Chỗ nào buộc phải panic thì ghi `#[allow(clippy::expect_used)]` + giải thích ngay đó.
#[cfg(not(target_arch = "wasm32"))]
pub mod api;
#[cfg(all(feature = "http", not(target_arch = "wasm32")))]
pub mod api_async;
// `desktop`: Windows = Win32, Linux = X11 qua công cụ hệ thống, nền khác = stub trả E2015.
#[cfg(not(target_arch = "wasm32"))]
pub mod clipboard;
#[cfg(all(not(target_arch = "wasm32"), windows, feature = "desktop"))]
pub mod desktop;
#[cfg(all(not(target_arch = "wasm32"), target_os = "linux", feature = "desktop"))]
#[path = "desktop_linux.rs"]
pub mod desktop;
#[cfg(all(
    not(target_arch = "wasm32"),
    not(windows),
    not(target_os = "linux"),
    feature = "desktop"
))]
#[path = "desktop_unsupported.rs"]
pub mod desktop;
#[cfg(not(target_arch = "wasm32"))]
pub mod fs;
// `gui`: Windows = Win32, Linux = zenity (sẽ thêm), nền khác = stub trả E2015.
#[cfg(all(not(target_arch = "wasm32"), windows, feature = "gui"))]
pub mod gui;
#[cfg(all(not(target_arch = "wasm32"), not(windows), feature = "gui"))]
#[path = "gui_unsupported.rs"]
pub mod gui;
#[cfg(all(feature = "http", not(target_arch = "wasm32")))]
pub mod http;
pub mod json;
#[cfg(all(feature = "http", not(target_arch = "wasm32")))]
pub mod ws;
#[cfg(all(feature = "http", not(target_arch = "wasm32")))]
pub mod ws_hub;
// Cổng giám sát (M5): dùng lại HTTP/1 parser của module http nên cần feature đó.
#[cfg(feature = "obs")]
pub mod obs_http;
pub mod os;
// Database (docs/astrareview.md §5): `sql` là kiểu giá trị dùng chung; `pg` sau feature `db-postgres`.
#[cfg(all(feature = "db-postgres", not(target_arch = "wasm32")))]
pub mod pg;
pub mod platform;
#[cfg(not(target_arch = "wasm32"))]
pub mod process;
#[cfg(all(feature = "db-redis", not(target_arch = "wasm32")))]
pub mod redis;
pub mod sql;
pub mod thread;
#[cfg(all(not(target_arch = "wasm32"), windows, feature = "vision"))]
pub mod vision;
#[cfg(all(not(target_arch = "wasm32"), not(windows), feature = "vision"))]
#[path = "vision_unsupported.rs"]
pub mod vision;
pub mod web;
// Wire format protobuf + khung gRPC (PLAN §P4). Hạ tầng: code do `compiler-v3/proto` sinh ra
// gọi, người dùng không thấy — nên không có trong `registry/*.toml`.
pub mod protobuf;
// Ngữ nghĩa gRPC unary (khung + `grpc-status`) dùng chung cho gRPC-Web và đường qua proxy.
pub mod grpc;
// gfx.* — vẽ 3D trên WebGL2 (chỉ wasm; host trả E2015).
pub mod gfx;
// Parser X11: cần cho backend Linux, và cho unit test chạy cả trên Windows.
#[cfg(any(unix, test))]
mod x11_parse;

/// Kiểm capability boolean lúc chạy (E3002) cho các module native của `flow-std`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn require_grant(capability: &str, api: &str) -> flow_core::FlowResult<()> {
    if flow_core::grants::allows(capability, api) {
        Ok(())
    } else {
        Err(flow_core::FlowError::new(
            "E3002",
            format!("{capability}: '{api}' chưa được cấp trong Flow.toml"),
        ))
    }
}

/// Quyền dùng chung cho mọi unit test của crate. `grants` là `OnceLock` (khởi tạo lại bằng giá trị
/// khác là lỗi), nên test nào cần quyền cũng gọi hàm này thay vì tự `init_grants`.
#[cfg(test)]
pub(crate) fn init_test_grants() {
    flow_core::grants::init_grants(
        "\"process.spawn\" = true\n\"fs.write\" = true\n\"clipboard.read\" = true\n\"clipboard.write\" = true\n\"window.manage\" = true\n\"input.mouse\" = true\n\"input.keyboard\" = true\n\"screen.capture\" = true\n\"ui.show\" = true\n\"db.postgres\" = [\"db.internal:5432\", \"localhost:5432\", \"127.0.0.1:1\"]",
    );
}
