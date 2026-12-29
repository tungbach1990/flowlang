//! Body nhị phân đi nguyên vẹn qua client, `http.serve` và service (specs/api-server.md).
#![cfg(feature = "http")]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Once;
use std::time::Duration;

use flow_std::api::{serve_all, BoundRoute, HandlerFuture, Route, ServiceConfig};
use flow_std::http::{self, Headers, HttpRequest, HttpResponse};

mod common;

const API: u16 = 19893;
const BINARY: u16 = 19892;
const TEXT: u16 = 19891;
/// Không phải UTF-8: phần đầu của một file PNG.
const PNG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

fn echo(request: HttpRequest) -> flow_core::FlowResult<HttpResponse> {
    http::response_bytes(200, &http::request_bytes(&request), &Headers::new())
}

fn upload(request: HttpRequest) -> HandlerFuture {
    Box::pin(async move { Ok(flow_std::api::ok_bytes(http::request_bytes(&request))) })
}

fn text_only(request: HttpRequest) -> HandlerFuture {
    Box::pin(async move { Ok(flow_std::api::ok_text(request.body)) })
}

fn start() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let hosts = [API, BINARY, TEXT].map(|port| format!("\"127.0.0.1:{port}\""));
        let urls = [API, BINARY, TEXT].map(|port| format!("\"127.0.0.1:{port}/**\""));
        flow_core::grants::init_grants(&format!(
            "\"net.listen\" = [{}]\n\"network.http\" = [{}]",
            hosts.join(", "),
            urls.join(", ")
        ));
        http::serve(&format!("127.0.0.1:{BINARY}"), echo, 1, "binary", true).expect("serve");
        http::serve(&format!("127.0.0.1:{TEXT}"), echo, 1, "text", false).expect("serve");
        let route = |path: &str| Route {
            service: "api".to_string(),
            method: "post".to_string(),
            path: path.to_string(),
            operation: "{}",
        };
        serve_all(
            vec![ServiceConfig {
                name: "api".to_string(),
                address: format!("127.0.0.1:{API}"),
                docs: false,
                threads: 1,
                max_body: "8MiB".to_string(),
                ws_origins: Vec::new(),
                max_ws_connections: 1024,
                max_ws_message: "8MiB".to_string(),
                schemas: "{}",
            }],
            vec![route("/upload"), route("/text")],
            vec![
                BoundRoute {
                    route_index: 0,
                    handler: upload,
                    binary: true,
                },
                BoundRoute {
                    route_index: 1,
                    handler: text_only,
                    binary: false,
                },
            ],
        )
        .expect("serve_all");
        for port in [API, BINARY, TEXT] {
            common::wait_listening(port);
        }
    });
}

fn post(port: u16, path: &str, body: &[u8]) -> HttpResponse {
    start();
    http::post_bytes(
        &format!("http://127.0.0.1:{port}{path}"),
        body,
        "image/png",
        Duration::from_secs(5),
        0,
        &Headers::new(),
    )
    .expect("post")
}

#[test]
fn bytes_round_trip_through_serve_and_service() {
    for (port, path) in [(BINARY, "/"), (API, "/upload")] {
        let response = post(port, path, &PNG);
        assert_eq!(response.status, 200);
        assert_eq!(http::body_bytes(&response), PNG);
        assert_eq!(
            response.headers.get("content-type").map(String::as_str),
            Some("application/octet-stream")
        );
        assert_eq!(
            response.headers.get("content-length").map(String::as_str),
            Some("8"),
            "độ dài tính theo byte thật, không theo bản lossy"
        );
    }
}

#[test]
fn utf8_body_is_the_same_as_text() {
    let response = post(BINARY, "/", "tiếng Việt".as_bytes());
    assert_eq!(response.body, "tiếng Việt");
    assert_eq!(http::body_bytes(&response), "tiếng Việt".as_bytes());
}

/// Handler nhận chuỗi không được âm thầm nhận bản lossy.
#[test]
fn text_handlers_still_reject_binary_bodies() {
    assert_eq!(post(TEXT, "/", &PNG).status, 400);
    let refused = post(API, "/text", &PNG);
    assert_eq!(refused.status, 400);
    assert!(refused.body.contains("E4005"), "{}", refused.body);
    assert_eq!(post(API, "/text", b"ok").body, "ok");
}

#[test]
fn raw_bytes_reach_the_socket_unchanged() {
    start();
    let mut stream = TcpStream::connect(("127.0.0.1", BINARY)).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    stream
        .write_all(b"POST / HTTP/1.1\r\nHost: t\r\nContent-Length: 8\r\n\r\n")
        .expect("head");
    stream.write_all(&PNG).expect("body");
    let mut response = Vec::new();
    stream.read_to_end(&mut response).expect("read");
    assert!(response.ends_with(&PNG), "{response:?}");
}

#[test]
fn response_bytes_keeps_explicit_content_type() {
    let mut headers = Headers::new();
    headers.insert("Content-Type".to_string(), "image/png".to_string());
    let response = http::response_bytes(200, &PNG, &headers).expect("response");
    assert_eq!(response.headers.len(), 1);
    assert_eq!(
        http::response_bytes(99, &PNG, &headers).unwrap_err().code,
        "E4005"
    );
}
