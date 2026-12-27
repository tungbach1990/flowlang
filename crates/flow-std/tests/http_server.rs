//! HTTP server (`http.serve`) — parser, giới hạn, framing, lỗi handler.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

use flow_core::FlowError;
use flow_std::http::{serve, Headers, HttpRequest, HttpResponse};

mod common;

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind tạm");
    let port = listener.local_addr().expect("local_addr").port();
    drop(listener);
    port
}

fn start(handler: fn(HttpRequest) -> flow_core::FlowResult<HttpResponse>) -> u16 {
    flow_core::grants::init_grants("\"net.listen\" = [\"**\"]");
    let port = free_port();
    serve(&format!("127.0.0.1:{port}"), handler, 1, "test", false).expect("serve");
    // Chờ worker vào accept (không có runtime ⇒ start ngay khi serve()).
    common::wait_listening(port);
    port
}

fn send(port: u16, raw: &[u8]) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream.write_all(raw).expect("write");
    let mut out = Vec::new();
    let _ = stream.read_to_end(&mut out);
    String::from_utf8_lossy(&out).to_string()
}

fn echo(req: HttpRequest) -> flow_core::FlowResult<HttpResponse> {
    let body = format!("{}{}|{}", req.method, req.path, req.body);
    flow_std::http::response(200, &body, &Headers::new())
}

fn boom(_req: HttpRequest) -> flow_core::FlowResult<HttpResponse> {
    Err(FlowError::new("E4007", "không thấy"))
}

#[test]
fn get_returns_handler_body_and_closes() {
    let port = start(echo);
    let response = send(port, b"GET /x?q=1 HTTP/1.1\r\nHost: test\r\n\r\n");
    assert!(response.starts_with("HTTP/1.1 200 OK\r\n"), "{response}");
    assert!(response.contains("Connection: close"), "{response}");
    assert!(response.contains("Content-Length: 6"), "{response}");
    assert!(response.ends_with("GET/x|"), "{response}");
}

#[test]
fn post_body_reaches_handler() {
    let port = start(echo);
    let response = send(
        port,
        b"POST /a HTTP/1.1\r\nHost: test\r\nContent-Length: 3\r\n\r\nabc",
    );
    assert!(response.starts_with("HTTP/1.1 200 OK\r\n"), "{response}");
    assert!(response.ends_with("POST/a|abc"), "{response}");
}

#[test]
fn handler_error_becomes_500_without_raw_message() {
    let port = start(boom);
    let response = send(port, b"GET / HTTP/1.1\r\nHost: test\r\n\r\n");
    assert!(response.starts_with("HTTP/1.1 500"), "{response}");
    assert!(response.contains("E4007"), "{response}");
    assert!(
        !response.contains("không thấy"),
        "không được trả message thô: {response}"
    );
}

#[test]
fn oversized_body_is_413() {
    let port = start(echo);
    let response = send(
        port,
        b"POST / HTTP/1.1\r\nHost: test\r\nContent-Length: 9000000\r\n\r\n",
    );
    assert!(response.starts_with("HTTP/1.1 413"), "{response}");
}

#[test]
fn duplicate_content_length_is_rejected() {
    let port = start(echo);
    let response = send(
        port,
        b"POST / HTTP/1.1\r\nHost: test\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nx",
    );
    assert!(response.starts_with("HTTP/1.1 400"), "{response}");
}

#[test]
fn transfer_encoding_is_rejected() {
    let port = start(echo);
    let response = send(
        port,
        b"POST / HTTP/1.1\r\nHost: test\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
    );
    assert!(response.starts_with("HTTP/1.1 400"), "{response}");
}

#[test]
fn http11_requires_host() {
    let port = start(echo);
    let response = send(port, b"GET / HTTP/1.1\r\n\r\n");
    assert!(response.starts_with("HTTP/1.1 400"), "{response}");
}

#[test]
fn response_guards_status_and_framing_headers() {
    let mut headers = BTreeMap::new();
    assert_eq!(
        flow_std::http::response(999, "", &headers)
            .unwrap_err()
            .code,
        "E4005"
    );
    headers.insert("Content-Length".to_string(), "5".to_string());
    assert_eq!(
        flow_std::http::response(200, "", &headers)
            .unwrap_err()
            .code,
        "E4005"
    );
    let mut bad = BTreeMap::new();
    bad.insert("X-Test".to_string(), "a\r\nInjected: 1".to_string());
    assert_eq!(
        flow_std::http::response(200, "", &bad).unwrap_err().code,
        "E4005"
    );
}

#[test]
fn response_survives_client_pipelining_extra_bytes() {
    // Client gửi request + byte thừa (pipeline). Nếu server đóng ngay khi còn dữ liệu chưa
    // đọc, kernel có thể gửi RST làm client mất response; lingering close phải giữ response.
    let port = start(echo);
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .expect("timeout");
    stream
        .write_all(
            b"POST /x HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 0\r\n\r\nGET /second HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        )
        .expect("write");
    let mut out = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut error: Option<std::io::Error> = None;
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => out.extend_from_slice(&chunk[..count]),
            Err(e) => {
                error = Some(e);
                break;
            }
        }
    }
    let text = String::from_utf8_lossy(&out).to_string();
    assert!(
        text.contains("POST/x|"),
        "phải nhận được response: {text:?} ({error:?})"
    );
    assert!(
        error.is_none(),
        "không được RST khi client còn byte chưa đọc: {error:?}"
    );
}
