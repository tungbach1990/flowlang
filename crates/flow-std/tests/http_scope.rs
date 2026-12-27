//! Test E3002 cho `network.http`/`fs.write` lúc chạy. File riêng để
//! `init_grants` (global mỗi tiến trình) không ảnh hưởng test khác.

#![cfg(feature = "http")]

use std::collections::BTreeMap;
use std::time::Duration;

use flow_std::http;

#[test]
fn http_scope_is_e3002() {
    flow_core::grants::init_grants(
        "\"network.http\" = [\"127.0.0.1:*/fine\"]\n\"fs.write\" = [\"/tmp/**\"]\n",
    );

    // Host ngoài scope → chặn trước khi mở kết nối.
    let err = http::get(
        "http://example.com/x",
        Duration::from_secs(1),
        0,
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(err.code, "E3002");

    // Đúng host:port nhưng path ngoài scope → vẫn E3002.
    let err = http::get(
        "http://127.0.0.1:1/other",
        Duration::from_secs(1),
        0,
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(err.code, "E3002");

    // Trong scope → qua policy; lỗi còn lại là lỗi kết nối, không phải E3002.
    let err = http::get(
        "http://127.0.0.1:1/fine",
        Duration::from_secs(1),
        0,
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_ne!(err.code, "E3002");

    // download kiểm fs.write cho đích trước khi tải.
    let err = http::download(
        "http://127.0.0.1:1/fine",
        "/etc/flow-download",
        Duration::from_secs(1),
        true,
    )
    .unwrap_err();
    assert_eq!(err.code, "E3002");
}
