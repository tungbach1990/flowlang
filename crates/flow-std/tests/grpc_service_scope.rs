//! Route gRPC chỉ khớp service của listener nhận kết nối (docs/pony.md S5 #14).
//!
//! Một test duy nhất vì `serve_all` và `grpc::set_routes` dùng `OnceLock`.
#![cfg(all(feature = "http", feature = "async"))]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;

use flow_std::api::{serve_all, BoundRoute, HandlerFuture, Route, ServiceConfig};
use flow_std::http::HttpRequest;
use flow_std::protobuf::{frame, parse_frames};

mod common;

const PORT_PUBLIC: u16 = 18951;
const PORT_ADMIN: u16 = 18952;

fn plain(request: HttpRequest) -> HandlerFuture {
    Box::pin(async move { Ok(flow_std::api::ok_text(format!("path={}", request.path))) })
}

fn start() {
    flow_core::limits::init_limits("max_concurrency = 8\nkeepalive_idle = \"1s\"\n");
    flow_core::grants::init_grants(&format!(
        "\"net.listen\" = [\"127.0.0.1:{PORT_PUBLIC}\", \"127.0.0.1:{PORT_ADMIN}\"]"
    ));
    flow_std::grpc::set_routes(vec![flow_std::grpc::GrpcRoute {
        service: "admin".to_string(),
        path: "/demo.Admin/Wipe".to_string(),
        handler: Arc::new(|_payload: &[u8]| Ok(b"wiped".to_vec())),
    }])
    .expect("set_routes");
    std::thread::spawn(move || {
        let _ = serve_all(
            vec![
                ServiceConfig {
                    name: "public".to_string(),
                    address: format!("127.0.0.1:{PORT_PUBLIC}"),
                    docs: false,
                    threads: 1,
                    max_body: "8MiB".to_string(),
                    ws_origins: Vec::new(),
                    max_ws_connections: 1024,
                    max_ws_message: "8MiB".to_string(),
                    schemas: "{}",
                },
                ServiceConfig {
                    name: "admin".to_string(),
                    address: format!("127.0.0.1:{PORT_ADMIN}"),
                    docs: false,
                    threads: 1,
                    max_body: "8MiB".to_string(),
                    ws_origins: Vec::new(),
                    max_ws_connections: 1024,
                    max_ws_message: "8MiB".to_string(),
                    schemas: "{}",
                },
            ],
            vec![Route {
                service: "public".to_string(),
                method: "get".to_string(),
                path: "/a".to_string(),
                operation: "{}",
            }],
            vec![BoundRoute {
                route_index: 0,
                handler: plain,
                binary: false,
            }],
        );
    });
    common::wait_listening(PORT_PUBLIC);
    common::wait_listening(PORT_ADMIN);
}

fn call(port: u16, path: &str, content_type: &str, body: &[u8]) -> Vec<u8> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("kết nối");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).expect("ghi head");
    stream.write_all(body).expect("ghi body");
    let mut out = Vec::new();
    stream.read_to_end(&mut out).expect("đọc response");
    out
}

fn body_of(response: &[u8]) -> Vec<u8> {
    let split = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("có header");
    response[split + 4..].to_vec()
}

#[test]
fn grpc_route_only_on_its_own_service() {
    start();

    let request = frame(b"\x08\x01");

    // a) Gọi đúng listener admin → 200, khung đầu payload == b"wiped".
    let admin_raw = call(
        PORT_ADMIN,
        "/demo.Admin/Wipe",
        "application/grpc-web+proto",
        &request,
    );
    let admin_head = String::from_utf8_lossy(&admin_raw[..admin_raw.len().min(80)]).to_string();
    assert!(admin_head.starts_with("HTTP/1.1 200"), "{admin_head}");
    let admin_body = body_of(&admin_raw);
    let frames = parse_frames(&admin_body).expect("parse frames");
    assert!(!frames.is_empty(), "cần có ít nhất một khung");
    assert_eq!(frames[0].payload, b"wiped");

    // b) Cùng request tới listener public → 404 và body không chứa "wiped".
    let public_raw = call(
        PORT_PUBLIC,
        "/demo.Admin/Wipe",
        "application/grpc-web+proto",
        &request,
    );
    let public_head = String::from_utf8_lossy(&public_raw[..public_raw.len().min(40)]).to_string();
    assert!(public_head.starts_with("HTTP/1.1 404"), "{public_head}");
    let public_body = body_of(&public_raw);
    assert!(
        !public_body.windows(b"wiped".len()).any(|w| w == b"wiped"),
        "body không được chứa wiped: {}",
        String::from_utf8_lossy(&public_body)
    );
}
