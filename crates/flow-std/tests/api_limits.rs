//! Giới hạn tài nguyên của transport async: permit tính theo request, trần kết nối,
//! và deadline khi ghi response (specs/api-server.md §3).
//!
//! Một test duy nhất vì `serve_all` chỉ nhận lần gọi đầu (`ALL` là `OnceLock`) và
//! `init_limits` cũng là `OnceLock`: mỗi process chỉ dựng được một bộ service.
#![cfg(all(feature = "http", feature = "async"))]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use flow_std::api::{serve_all, BoundRoute, HandlerFuture, Route, ServiceConfig};
use flow_std::http::HttpRequest;

mod common;

/// Dưới trần `MAX_BODY_BYTES` (8 MiB) nhưng lớn hơn buffer socket, để client không
/// đọc thì server phải chờ.
const BIG: usize = 8 * 1024 * 1024 - 64;

fn ok(_request: HttpRequest) -> HandlerFuture {
    Box::pin(async move { Ok(flow_std::api::ok_text("ok".to_string())) })
}

fn big(_request: HttpRequest) -> HandlerFuture {
    Box::pin(async move { Ok(flow_std::api::ok_text("x".repeat(BIG))) })
}

fn start(port: u16) {
    // 2 request đồng thời ⇒ trần kết nối 4.
    flow_core::limits::init_limits("max_concurrency = 2\n");
    flow_core::grants::init_grants(&format!("\"net.listen\" = [\"127.0.0.1:{port}\"]"));
    std::thread::spawn(move || {
        let _ = serve_all(
            vec![ServiceConfig {
                name: "app1".to_string(),
                address: format!("127.0.0.1:{port}"),
                docs: false,
                threads: 1,
                max_body: "1KiB".to_string(),
                ws_origins: Vec::new(),
                max_ws_connections: 1024,
                max_ws_message: "8MiB".to_string(),
                schemas: "{}",
            }],
            vec![
                Route {
                    service: "app1".to_string(),
                    method: "get".to_string(),
                    path: "/ok".to_string(),
                    operation: "{}",
                },
                Route {
                    service: "app1".to_string(),
                    method: "get".to_string(),
                    path: "/big".to_string(),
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
                    handler: big,
                    binary: false,
                },
            ],
        );
    });
    common::wait_listening(port);
}

fn connect(port: u16) -> TcpStream {
    TcpStream::connect(("127.0.0.1", port)).expect("connect")
}

fn request(port: u16, path: &str) -> TcpStream {
    let mut stream = connect(port);
    stream
        .write_all(
            format!("GET {path} HTTP/1.1\r\nHost: t\r\nConnection: close\r\n\r\n").as_bytes(),
        )
        .expect("write");
    stream
}

fn read_status(stream: &mut TcpStream) -> String {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("set_read_timeout");
    let mut response = String::new();
    stream.read_to_string(&mut response).expect("read");
    response
}

#[test]
fn transport_limits_hold_under_idle_and_slow_clients() {
    let port = 19941u16;
    start(port);

    // 1. Kết nối rảnh (preconnect) không được giữ permit request.
    {
        let _idle_a = connect(port);
        let _idle_b = connect(port);
        let mut real = request(port, "/ok");
        let response = read_status(&mut real);
        assert!(
            response.contains("200"),
            "request thật phải được phục vụ dù có kết nối rảnh: {response}"
        );
    }

    // 1b. `max_body` của service: đúng trần thì qua, quá một byte là 413 và không chờ body tới.
    for (length, expected) in [(1024usize, "405"), (1025, "413")] {
        let mut stream = connect(port);
        write!(
            stream,
            "POST /ok HTTP/1.1\r\nHost: t\r\nConnection: close\r\nContent-Length: {length}\r\n\r\n"
        )
        .expect("write");
        if length <= 1024 {
            stream.write_all(&vec![b'x'; length]).expect("body");
        }
        let response = read_status(&mut stream);
        assert!(response.contains(expected), "{length} byte: {response}");
    }

    // 2. Vượt trần kết nối thì ngừng accept; đóng một kết nối rảnh thì phục vụ lại.
    {
        let idle: Vec<TcpStream> = (0..4).map(|_| connect(port)).collect();
        let mut extra = request(port, "/ok");
        extra
            .set_read_timeout(Some(Duration::from_millis(500)))
            .expect("set_read_timeout");
        let mut buffer = [0u8; 64];
        assert!(
            extra.read(&mut buffer).is_err(),
            "kết nối thứ năm không được phục vụ khi đã chạm trần"
        );
        drop(idle);
        let response = read_status(&mut extra);
        assert!(
            response.contains("200"),
            "đóng kết nối rảnh thì phải phục vụ lại: {response}"
        );
    }

    // 3. Client không đọc response lớn bị cắt sau deadline ghi và trả permit.
    {
        let _stuck = request(port, "/big");
        std::thread::sleep(Duration::from_secs(7));

        let mut first = request(port, "/big");
        let mut second = request(port, "/big");
        let started = Instant::now();
        let a = read_status(&mut first);
        let b = read_status(&mut second);
        assert!(a.contains("200"), "request sau deadline phải chạy: {a}");
        assert!(b.contains("200"), "request sau deadline phải chạy: {b}");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "hai request phải chạy song song, không bị treo sau client chậm"
        );
    }
}
