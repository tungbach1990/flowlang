//! `parallel` cho các nhánh mượn chung biến ngoài (`specs/language.md` §6), nên mọi kiểu dựng sẵn chép được
//! phải `Send + Sync`. Thiếu một trong hai thì chương trình `check` sạch mà build hỏng.
#![cfg(all(
    not(target_arch = "wasm32"),
    feature = "http",
    feature = "desktop",
    feature = "gui",
    feature = "vision",
    feature = "db-postgres"
))]

fn shared<T: Send + Sync + Clone>() {}

/// Liệt kê kiểu ở một chỗ: vừa kiểm trait lúc biên dịch, vừa so với `registry/types.toml`.
macro_rules! shared_types {
    ($($ty:path),* $(,)?) => {{
        $(shared::<$ty>();)*
        [$(stringify!($ty)),*].map(|name| name.replace(' ', ""))
    }};
}

#[test]
fn opaque_types_can_be_borrowed_across_parallel_branches() {
    let checked = shared_types![
        flow_std::fs::DeleteReport,
        flow_std::process::ProcessResult,
        flow_std::http::HttpResponse,
        flow_std::http::HttpRequest,
        flow_std::ws_hub::WsEvent,
        flow_std::json::JsonValue,
        flow_std::desktop::Window,
        flow_std::desktop::WindowInfo,
        flow_std::vision::Frame,
        flow_std::vision::Match,
        flow_std::vision::Point,
        flow_std::gui::GuiWindow,
        flow_std::gui::GuiControl,
        flow_std::gui::GuiEvent,
        flow_std::sql::SqlValue,
        flow_std::sql::SqlRow,
        flow_std::pg::PgTx,
    ];
    let registry = include_str!("../../../registry/types.toml");
    for block in registry.split("\n[[type]]\n").skip(1) {
        let rust = block
            .lines()
            .find_map(|line| line.strip_prefix("rust = "))
            .map(|value| value.trim().trim_matches('"').to_string())
            .expect("mỗi [[type]] có dòng rust");
        if block.contains("clone_ok = false") {
            assert!(!checked.contains(&rust), "{rust} không chép được");
        } else {
            assert!(checked.contains(&rust), "thêm {rust} vào danh sách trên");
        }
    }
}
