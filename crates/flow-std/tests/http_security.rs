//! Test scope riêng cho `http`: redirect ngoài scope (E3002) và `http.download` kiểm `fs.write` cho `<dest>.part`.
//!
//! Tách file riêng vì `flow_core::grants` dùng `OnceLock` cho mỗi binary test.

#![cfg(feature = "http")]

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use flow_std::http;

#[test]
fn redirect_outside_scope_and_download_part_scope() {
    let allowed = TcpListener::bind("127.0.0.1:0").expect("bind allowed");
    let allowed_addr = allowed.local_addr().expect("allowed addr");
    let blocked = TcpListener::bind("127.0.0.1:0").expect("bind blocked");
    let blocked_addr = blocked.local_addr().expect("blocked addr");

    let dir = std::env::temp_dir().join(format!("flow-std-http-sec-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tạo thư mục tạm");
    let dest = dir.join("only.bin").to_string_lossy().to_string();

    let allowed_scope = format!("127.0.0.1:{}/**", allowed_addr.port());
    flow_core::grants::init_grants_literal(&[
        ("network.http", &[allowed_scope.as_str()]),
        // Chỉ cấp đúng `dest`, KHÔNG cấp `<dest>.part`.
        ("fs.write", &[dest.as_str()]),
    ]);

    let hits = Arc::new(AtomicUsize::new(0));
    let hits_server = Arc::clone(&hits);
    thread::spawn(move || {
        for stream in allowed.incoming() {
            let Ok(mut stream) = stream else { break };
            hits_server.fetch_add(1, Ordering::AcqRel);
            let mut buffer = [0u8; 4096];
            let _ = stream.read(&mut buffer);
            let reply = format!(
                "HTTP/1.1 302 Found\r\nLocation: http://user:pass@{blocked_addr}/escape?token=SECRET#frag\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.write_all(reply.as_bytes());
            let _ = stream.flush();
        }
    });

    // 1. Redirect ra ngoài scope `network.http` phải trả E3002 và không rò userinfo/query/fragment.
    let err = http::get(
        &format!("http://{allowed_addr}/redir?token=SECRET"),
        Duration::from_secs(5),
        0,
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(err.code, "E3002", "{}", err.message);
    for secret in ["pass", "SECRET", "frag"] {
        assert!(
            !err.message.contains(secret),
            "rò '{secret}': {}",
            err.message
        );
    }

    // 2. `http.download` phải kiểm `fs.write` cho `<dest>.part` TRƯỚC khi mở mạng.
    let before = hits.load(Ordering::Acquire);
    let err = http::download(
        &format!("http://{allowed_addr}/file"),
        &dest,
        Duration::from_secs(5),
        false,
    )
    .unwrap_err();
    assert_eq!(err.code, "E3002", "{}", err.message);
    assert!(
        err.message.contains(".part"),
        "lỗi phải nêu rõ cần cấp quyền cho <dest>.part: {}",
        err.message
    );
    assert_eq!(
        hits.load(Ordering::Acquire),
        before,
        "phải từ chối trước khi mở mạng"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
