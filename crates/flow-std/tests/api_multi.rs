//! M5c-3: nhiều service, chọn route theo listener nhận kết nối (không theo Host header).
#![cfg(feature = "http")]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::OnceLock;

use flow_std::api::{serve_all, BoundRoute, Route, ServiceConfig};

mod common;

const PORT_A: u16 = 19880;
const PORT_B: u16 = 19881;

fn handler_a(request: flow_std::http::HttpRequest) -> flow_std::api::HandlerFuture {
    Box::pin(async move { Ok(flow_std::api::ok_text(format!("A:{}", request.path))) })
}

fn handler_b(request: flow_std::http::HttpRequest) -> flow_std::api::HandlerFuture {
    Box::pin(async move { Ok(flow_std::api::ok_text(format!("B:{}", request.path))) })
}

fn start_services() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        flow_core::grants::init_grants(&format!(
            "\"net.listen\" = [\"127.0.0.1:{PORT_A}\", \"127.0.0.1:{PORT_B}\"]"
        ));
        std::thread::spawn(move || {
            let _ = serve_all(
                vec![
                    ServiceConfig {
                        name: "a".to_string(),
                        address: format!("127.0.0.1:{PORT_A}"),
                        docs: false,
                        threads: 2,
                        max_body: "8MiB".to_string(),
                        ws_origins: Vec::new(),
                        max_ws_connections: 1024,
                        max_ws_message: "8MiB".to_string(),
                        schemas: "{}",
                    },
                    ServiceConfig {
                        name: "b".to_string(),
                        address: format!("127.0.0.1:{PORT_B}"),
                        docs: true,
                        threads: 2,
                        max_body: "8MiB".to_string(),
                        ws_origins: Vec::new(),
                        max_ws_connections: 1024,
                        max_ws_message: "8MiB".to_string(),
                        schemas: "{}",
                    },
                ],
                vec![
                    Route {
                        service: "a".to_string(),
                        method: "get".to_string(),
                        path: "/x".to_string(),
                        operation: "{}",
                    },
                    Route {
                        service: "b".to_string(),
                        method: "get".to_string(),
                        path: "/x".to_string(),
                        operation: "{}",
                    },
                    Route {
                        service: "b".to_string(),
                        method: "get".to_string(),
                        path: "/only-b".to_string(),
                        operation: "{}",
                    },
                ],
                vec![
                    BoundRoute {
                        route_index: 0,
                        handler: handler_a,
                        binary: false,
                    },
                    BoundRoute {
                        route_index: 1,
                        handler: handler_b,
                        binary: false,
                    },
                    BoundRoute {
                        route_index: 2,
                        handler: handler_b,
                        binary: false,
                    },
                ],
            );
        });
        common::wait_listening(PORT_A);
        common::wait_listening(PORT_B);
    });
}

fn get_with(port: u16, path: &str, host: &str, listener: Option<&str>) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    let mut request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n");
    if let Some(listener) = listener {
        request.push_str(&format!("x-flow-listener: {listener}\r\n"));
    }
    request.push_str("Connection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).expect("write");
    let mut response = String::new();
    stream.read_to_string(&mut response).expect("read");
    response
}

fn get(port: u16, path: &str) -> String {
    get_with(port, path, &format!("127.0.0.1:{port}"), None)
}

#[test]
fn two_services_do_not_mix_routes() {
    start_services();

    let a = get(PORT_A, "/x");
    let b = get(PORT_B, "/x");
    assert!(a.contains("A:/x"), "service a: {a}");
    assert!(b.contains("B:/x"), "service b: {b}");

    // Docs bật/tắt theo từng service (chọn theo listener nhận kết nối).
    let docs_b = get(PORT_B, "/docs");
    assert!(docs_b.contains("<html>"), "b docs phải 200: {docs_b}");
    let docs_a = get(PORT_A, "/docs");
    assert!(docs_a.contains("404"), "a docs phải 404: {docs_a}");
}

#[test]
fn host_header_cannot_cross_service() {
    start_services();

    let host_b = format!("127.0.0.1:{PORT_B}");
    let response = get_with(PORT_A, "/only-b", &host_b, None);
    assert!(
        response.contains("404"),
        "Host của client không được chọn service B: {response}"
    );
    let legit = get(PORT_B, "/only-b");
    assert!(legit.contains("B:/only-b"), "service b: {legit}");
}

#[test]
fn client_listener_header_cannot_cross_service() {
    start_services();

    let host_a = format!("127.0.0.1:{PORT_A}");
    let listener_b = format!("127.0.0.1:{PORT_B}");
    let response = get_with(PORT_A, "/only-b", &host_a, Some(&listener_b));
    assert!(
        response.contains("404"),
        "x-flow-listener client gửi phải bị ghi đè: {response}"
    );
}
