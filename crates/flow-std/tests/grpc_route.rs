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
    flow_std::grpc::set_routes(vec![
        flow_std::grpc::GrpcRoute {
            service: "app1".to_string(),
            path: "/demo.EchoService/Ping".to_string(),
            handler: Arc::new(|payload: &[u8]| {
                let mut out = b"pong:".to_vec();
                out.extend_from_slice(payload);
                Ok(out)
            }),
        },
        flow_std::grpc::GrpcRoute {
            service: "app1".to_string(),
            path: "/demo.EchoService/Fail".to_string(),
            handler: Arc::new(|_payload: &[u8]| {
                Err(flow_core::FlowError::new(
                    "E4001",
                    "C:\\secret\\db_password",
                ))
            }),
        },
    ])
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

fn read_one_http_response(stream: &mut TcpStream, buffer: &mut Vec<u8>) -> Vec<u8> {
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        if let Some(pos) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        let n = stream.read(&mut chunk).expect("đọc header keep-alive");
        assert!(n > 0, "server đóng kết nối sớm");
        buffer.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buffer[..header_end]);
    let length: usize = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            if name.eq_ignore_ascii_case("content-length") {
                value.trim().parse().ok()
            } else {
                None
            }
        })
        .expect("có Content-Length");
    let total = header_end + length;
    while buffer.len() < total {
        let n = stream.read(&mut chunk).expect("đọc body keep-alive");
        assert!(n > 0, "server đóng kết nối giữa body");
        buffer.extend_from_slice(&chunk[..n]);
    }
    buffer.drain(..total).collect()
}

#[test]
fn grpc_web_unary_roundtrip_over_http1() {
    flow_core::obs::init("grpc-route-test");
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

    // 4. Handler lỗi: không rò error.message nội bộ về client (cả web lẫn native).
    let raw = call(
        port,
        "/demo.EchoService/Fail",
        "application/grpc-web+proto",
        &request,
    );
    let body = body_of(&raw);
    let frames = parse_frames(&body).expect("parse fail frames");
    let trailer = String::from_utf8(frames[0].payload.to_vec()).expect("utf8");
    assert!(trailer.contains("grpc-status: 13"), "{trailer}");
    assert!(trailer.contains("E4001"), "{trailer}");
    assert!(!trailer.contains("secret"), "{trailer}");
    assert!(!trailer.contains("db_password"), "{trailer}");

    let raw = call(port, "/demo.EchoService/Fail", "application/grpc", &request);
    let text = String::from_utf8_lossy(&raw).to_string();
    assert!(
        text.to_ascii_lowercase().contains("grpc-status: 13"),
        "{text}"
    );
    assert!(text.contains("E4001"), "{text}");
    assert!(!text.contains("secret"), "{text}");
    assert!(!text.contains("db_password"), "{text}");

    // 5. 50 request gRPC trên cùng kết nối keep-alive không được rò `active_spans`.
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("kết nối keep-alive");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    let mut buf = Vec::new();
    for i in 0..50 {
        let conn = if i == 49 { "close" } else { "keep-alive" };
        let head = format!(
            "POST /demo.EchoService/Ping HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/grpc-web+proto\r\nContent-Length: {}\r\nConnection: {conn}\r\n\r\n",
            request.len()
        );
        stream.write_all(head.as_bytes()).expect("ghi head");
        stream.write_all(&request).expect("ghi body");
        let resp = read_one_http_response(&mut stream, &mut buf);
        assert!(resp.starts_with(b"HTTP/1.1 200"), "lần {i}");
    }
    // Đọc tới EOF để chắc chắn server đã hoàn tất `end_trace` trước khi đóng kết nối.
    let mut tail = Vec::new();
    let _ = stream.read_to_end(&mut tail);
    let snapshot = flow_core::obs::snapshot().expect("obs snapshot");
    assert_eq!(
        snapshot.active_spans, 0,
        "không được rò active_spans sau 50 request gRPC"
    );
}
