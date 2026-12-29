//! HTTP keep-alive trên transport async: giữ kết nối giữa nhiều request, tôn trọng
//! `Connection`, giữ đúng thứ tự khi client pipeline, và đóng theo idle timeout
//! (specs/api-server.md §3).
//!
//! Một test duy nhất vì `serve_all` (`ALL`) và `init_limits` đều là `OnceLock`: mỗi
//! process chỉ dựng được một bộ service với một cấu hình `[runtime]`.
#![cfg(all(feature = "http", feature = "async"))]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use flow_std::api::{serve_all, BoundRoute, HandlerFuture, Route, ServiceConfig};
use flow_std::http::HttpRequest;

mod common;

fn ok(request: HttpRequest) -> HandlerFuture {
    Box::pin(async move { Ok(flow_std::api::ok_text(format!("path={}", request.path))) })
}

fn start(port: u16) {
    // Idle timeout ngắn để test được đóng kết nối mà không chờ 30 s.
    flow_core::limits::init_limits("max_concurrency = 8\nkeepalive_idle = \"1s\"\n");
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
            vec![
                Route {
                    service: "app1".to_string(),
                    method: "get".to_string(),
                    path: "/a".to_string(),
                    operation: "{}",
                },
                Route {
                    service: "app1".to_string(),
                    method: "get".to_string(),
                    path: "/b".to_string(),
                    operation: "{}",
                },
            ],
            vec![
                BoundRoute {
                    route_index: 0,
                    handler: ok,
                    binary: false,
                },
                BoundRoute {
                    route_index: 1,
                    handler: ok,
                    binary: false,
                },
            ],
        );
    });
    common::wait_listening(port);
}

fn connect(port: u16) -> TcpStream {
    let stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .expect("set_read_timeout");
    stream
}

/// Đọc đúng một response HTTP (header + body theo Content-Length); giữ phần dư trong
/// `buffer` cho response kế tiếp.
fn read_response(stream: &mut TcpStream, buffer: &mut Vec<u8>) -> String {
    loop {
        if let Some(end) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buffer[..end + 4]).to_string();
            let length = head
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    if name.eq_ignore_ascii_case("content-length") {
                        value.trim().parse::<usize>().ok()
                    } else {
                        None
                    }
                })
                .unwrap_or(0);
            let total = end + 4 + length;
            if buffer.len() >= total {
                let response = String::from_utf8_lossy(&buffer[..total]).to_string();
                buffer.drain(..total);
                return response;
            }
        }
        let mut chunk = [0u8; 4096];
        let count = stream.read(&mut chunk).expect("read response");
        assert!(count > 0, "server đóng kết nối giữa response");
        buffer.extend_from_slice(&chunk[..count]);
    }
}

fn send(stream: &mut TcpStream, request: &str) {
    stream.write_all(request.as_bytes()).expect("write request");
}

#[test]
fn keepalive_behaves_like_http11() {
    let port = 19951u16;
    start(port);

    // 1. HTTP/1.1: giữ kết nối mặc định, hai request trên cùng một socket.
    {
        let mut stream = connect(port);
        let mut buffer = Vec::new();
        send(&mut stream, "GET /a HTTP/1.1\r\nHost: t\r\n\r\n");
        let first = read_response(&mut stream, &mut buffer);
        assert!(first.contains("200"), "request 1: {first}");
        assert!(
            first.contains("Connection: keep-alive"),
            "HTTP/1.1 mặc định phải giữ kết nối: {first}"
        );
        send(&mut stream, "GET /b HTTP/1.1\r\nHost: t\r\n\r\n");
        let second = read_response(&mut stream, &mut buffer);
        assert!(second.contains("200"), "request 2: {second}");
        assert!(second.contains("path=/b"), "request 2: {second}");
    }

    // 2. Client xin `Connection: close`: trả lời rồi đóng.
    {
        let mut stream = connect(port);
        let mut buffer = Vec::new();
        send(
            &mut stream,
            "GET /a HTTP/1.1\r\nHost: t\r\nConnection: close\r\n\r\n",
        );
        let response = read_response(&mut stream, &mut buffer);
        assert!(response.contains("Connection: close"), "{response}");
        let mut rest = Vec::new();
        stream.read_to_end(&mut rest).expect("read to end");
        assert!(rest.is_empty(), "server phải đóng kết nối sau close");
    }

    // 3. HTTP/1.0: đóng mặc định, chỉ giữ khi client xin.
    {
        let mut stream = connect(port);
        let mut buffer = Vec::new();
        send(&mut stream, "GET /a HTTP/1.0\r\n\r\n");
        let response = read_response(&mut stream, &mut buffer);
        assert!(response.contains("Connection: close"), "{response}");
    }
    {
        let mut stream = connect(port);
        let mut buffer = Vec::new();
        send(
            &mut stream,
            "GET /a HTTP/1.0\r\nConnection: keep-alive\r\n\r\n",
        );
        let response = read_response(&mut stream, &mut buffer);
        assert!(
            response.contains("Connection: keep-alive"),
            "HTTP/1.0 xin keep-alive phải được giữ: {response}"
        );
    }

    // 4. Pipeline: hai request trong một lần ghi, trả lời đúng thứ tự.
    {
        let mut stream = connect(port);
        let mut buffer = Vec::new();
        send(
            &mut stream,
            "GET /a HTTP/1.1\r\nHost: t\r\n\r\nGET /b HTTP/1.1\r\nHost: t\r\n\r\n",
        );
        let first = read_response(&mut stream, &mut buffer);
        let second = read_response(&mut stream, &mut buffer);
        assert!(first.contains("path=/a"), "thứ tự sai: {first}");
        assert!(second.contains("path=/b"), "thứ tự sai: {second}");
    }

    // 5. Kết nối rảnh bị đóng sau `keepalive_idle` (đặt 1 s trong test).
    {
        let mut stream = connect(port);
        let mut buffer = Vec::new();
        send(&mut stream, "GET /a HTTP/1.1\r\nHost: t\r\n\r\n");
        let response = read_response(&mut stream, &mut buffer);
        assert!(response.contains("200"), "{response}");

        let started = Instant::now();
        let mut rest = Vec::new();
        stream.read_to_end(&mut rest).expect("read to end");
        let elapsed = started.elapsed();
        assert!(
            elapsed >= Duration::from_millis(500) && elapsed < Duration::from_secs(3),
            "kết nối rảnh phải bị đóng sau keepalive_idle, đo được {elapsed:?}"
        );
    }
}
