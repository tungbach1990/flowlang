//! Handler async không giữ worker: nhiều request `sleep` phải chạy chồng nhau.
#![cfg(all(feature = "http", feature = "async"))]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use flow_std::api::{serve_all, BoundRoute, Route, ServiceConfig};

mod common;

fn slow(_request: flow_std::http::HttpRequest) -> flow_std::api::HandlerFuture {
    Box::pin(async move {
        tokio::time::sleep(Duration::from_millis(50)).await;
        Ok(flow_std::api::ok_text("ok".to_string()))
    })
}

fn get(port: u16) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream
        .write_all(b"GET /slow HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n")
        .expect("write");
    let mut response = String::new();
    stream.read_to_string(&mut response).expect("read");
    assert!(response.contains("200"), "phải 200: {response}");
}

#[test]
fn async_handlers_run_concurrently() {
    let port = 19895u16;
    flow_core::grants::init_grants(&format!("\"net.listen\" = [\"127.0.0.1:{port}\"]"));
    std::thread::spawn(move || {
        let _ = serve_all(
            vec![ServiceConfig {
                name: "app1".to_string(),
                address: format!("127.0.0.1:{port}"),
                docs: false,
                // `threads` không còn giới hạn handler async.
                threads: 1,
                max_body: "8MiB".to_string(),
                ws_origins: Vec::new(),
                max_ws_connections: 1024,
                max_ws_message: "8MiB".to_string(),
                schemas: "{}",
            }],
            vec![Route {
                service: "app1".to_string(),
                method: "get".to_string(),
                path: "/slow".to_string(),
                operation: "{}",
            }],
            vec![BoundRoute {
                route_index: 0,
                handler: slow,
                binary: false,
            }],
        );
    });
    common::wait_listening(port);

    let started = Instant::now();
    let mut handles = Vec::new();
    for _ in 0..16 {
        handles.push(std::thread::spawn(move || get(port)));
    }
    for handle in handles {
        handle.join().expect("client");
    }
    // Tuần tự 16 × 50 ms = 800 ms; chồng nhau phải xong sớm hơn nhiều.
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_millis(500),
        "handler async bị tuần tự hoá: {elapsed:?}"
    );
}
