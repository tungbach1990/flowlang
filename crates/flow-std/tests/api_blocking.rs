//! Handler đồng bộ (blocking) trong service async không được làm đứng worker `/health`.

#![cfg(all(feature = "http", feature = "async"))]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use flow_std::api::{serve_all, BoundRoute, Route, ServiceConfig};

mod common;

fn slow_blocking(_request: flow_std::http::HttpRequest) -> flow_std::api::HandlerFuture {
    Box::pin(async move {
        std::thread::sleep(Duration::from_millis(400));
        Ok(flow_std::api::ok_text("slow".to_string()))
    })
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind tạm");
    listener.local_addr().expect("local_addr").port()
}

fn get(port: u16, path: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
    stream
        .write_all(
            format!("GET {path} HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n").as_bytes(),
        )
        .expect("write");
    let mut response = String::new();
    stream.read_to_string(&mut response).expect("read");
    response
}

#[test]
fn blocking_handler_does_not_starve_workers() {
    let port = free_port();
    flow_core::grants::init_grants(&format!("\"net.listen\" = [\"127.0.0.1:{port}\"]"));
    std::thread::spawn(move || {
        let _ = serve_all(
            vec![ServiceConfig {
                name: "app1".to_string(),
                address: format!("127.0.0.1:{port}"),
                docs: false,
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
                handler: slow_blocking,
                binary: false,
            }],
        );
    });
    common::wait_listening(port);

    let mut slow_clients = Vec::new();
    for _ in 0..24 {
        slow_clients.push(std::thread::spawn(move || get(port, "/slow")));
    }
    std::thread::sleep(Duration::from_millis(100));

    let started = Instant::now();
    let health = get(port, "/health");
    let elapsed = started.elapsed();
    assert!(health.contains("200"), "health: {health}");
    assert!(
        elapsed < Duration::from_millis(150),
        "worker bị handler blocking chặn: /health mất {elapsed:?}"
    );

    for client in slow_clients {
        let response = client.join().expect("client");
        assert!(response.contains("200"), "slow response: {response}");
    }
}
