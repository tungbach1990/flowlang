//! gRPC unary qua transport HTTP/1.1 thật (P4.7b): route `GrpcRoute` + khung + trailer.
//!
//! Một test duy nhất vì `serve_all` dùng `OnceLock` cho bảng route.
#![cfg(all(feature = "http", feature = "async"))]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;

use flow_std::api::{serve_all, BoundRoute, HandlerFuture, Route, ServiceConfig};
use flow_std::http::HttpRequest;
use flow_std::protobuf::{frame, parse_frames};

mod common;

fn plain(request: HttpRequest) -> HandlerFuture {
    Box::pin(async move { Ok(flow_std::api::ok_text(format!("path={}", request.path))) })
}

/// Handler gRPC: echo payload kèm tiền tố `pong:`.
fn start(port: u16) {
    flow_core::limits::init_limits("max_concurrency = 8\nkeepalive_idle = \"1s\"\n");
    flow_core::grants::init_grants(&format!("\"net.listen\" = [\"127.0.0.1:{port}\"]"));
    flow_std::grpc::set_routes(vec![flow_std::grpc::GrpcRoute {
        service: "app1".to_string(),
        path: "/demo.EchoService/Ping".to_string(),
        handler: Arc::new(|payload: &[u8]| {
            let mut out = b"pong:".to_vec();
            out.extend_from_slice(payload);
            Ok(out)
        }),
    }])
    .expect("set_routes");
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
    common::wait_listening(port);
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
fn grpc_web_unary_roundtrip_over_http1() {
    let port = 18931;
    start(port);

    // 1. Unary thành công: khung message + trailer grpc-status 0.
    let request = frame(b"\x08\x2a");
    let raw = call(
        port,
        "/demo.EchoService/Ping",
        "application/grpc-web+proto",
        &request,
    );
    let text = String::from_utf8_lossy(&raw[..80]).to_string();
    assert!(text.starts_with("HTTP/1.1 200"), "{text}");
    assert!(text.contains("application/grpc-web+proto"), "{text}");
    let body = body_of(&raw);
    let frames = parse_frames(&body).expect("parse frames");
    assert_eq!(frames.len(), 2, "message + trailer");
    assert_eq!(frames[0].payload, b"pong:\x08\x2a");
    let trailer = String::from_utf8(frames[1].payload.to_vec()).expect("utf8");
    assert!(trailer.contains("grpc-status: 0"), "{trailer}");

    // 2. Path không có route gRPC → rơi về HTTP thường (404), không phải khung gRPC.
    let raw = call(port, "/khong-co", "application/grpc-web+proto", &request);
    let text = String::from_utf8_lossy(&raw[..40]).to_string();
    assert!(text.starts_with("HTTP/1.1 404"), "{text}");

    // 3. gRPC native (qua proxy): body chỉ có khung message, status ở header.
    let raw = call(port, "/demo.EchoService/Ping", "application/grpc", &request);
    let text = String::from_utf8_lossy(&raw[..raw.len().min(200)]).to_string();
    assert!(
        text.to_ascii_lowercase().contains("grpc-status: 0"),
        "{text}"
    );
    let body = body_of(&raw);
    let frames = parse_frames(&body).expect("parse frames");
    assert_eq!(frames.len(), 1, "chỉ khung message");
}
