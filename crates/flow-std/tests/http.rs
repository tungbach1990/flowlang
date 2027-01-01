//! Test hành vi của `http` với HTTP server local (không ra mạng ngoài).

#![cfg(feature = "http")]

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use flow_std::http;

struct Server {
    base: String,
    requests: Arc<Mutex<Vec<String>>>,
    hits: Arc<Mutex<usize>>,
}

/// Server một luồng: mỗi request đọc xong header/body, trả response theo `handler`.
fn serve<F>(handler: F) -> Server
where
    F: Fn(usize, &str) -> String + Send + 'static,
{
    flow_core::grants::init_grants("\"network.http\" = [\"**\"]\n\"fs.write\" = [\"**\"]");
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("địa chỉ"));
    let requests = Arc::new(Mutex::new(Vec::new()));
    let hits = Arc::new(Mutex::new(0usize));

    let seen = Arc::clone(&requests);
    let count = Arc::clone(&hits);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut buffer = [0u8; 8192];
            let read = stream.read(&mut buffer).unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();

            let index = {
                let mut count = count.lock().expect("hits");
                *count += 1;
                *count
            };
            seen.lock().expect("requests").push(request.clone());

            let response = handler(index, &request);
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.flush();
        }
    });

    Server {
        base,
        requests,
        hits,
    }
}

fn response(status: u16, reason: &str, content_type: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[test]
fn get_post_download_roundtrip() {
    let server = serve(|index, _request| match index {
        1 => response(200, "OK", "text/plain", "healthy"),
        2 => response(201, "Created", "text/plain", "created"),
        _ => response(200, "OK", "application/octet-stream", "file-bytes"),
    });

    let got = http::get(
        &format!("{}/health", server.base),
        Duration::from_secs(5),
        0,
        &BTreeMap::new(),
    )
    .expect("GET phải thành công");
    assert_eq!(got.status, 200);
    assert_eq!(got.body, "healthy");
    assert_eq!(
        got.headers.get("content-type").map(String::as_str),
        Some("text/plain")
    );

    let posted = http::post(
        &format!("{}/submit", server.base),
        "{\"a\":1}",
        "application/json",
        Duration::from_secs(5),
        0,
        &BTreeMap::new(),
    )
    .expect("POST phải thành công");
    assert_eq!(posted.status, 201);
    assert_eq!(posted.body, "created");

    let dir = std::env::temp_dir().join(format!("flow-std-http-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tạo thư mục tạm");
    let dest = dir.join("file.bin");
    let dest = dest.to_string_lossy().to_string();

    http::download(
        &format!("{}/file", server.base),
        &dest,
        Duration::from_secs(5),
        false,
    )
    .expect("download phải thành công");
    assert_eq!(std::fs::read_to_string(&dest).unwrap(), "file-bytes");

    // overwrite = false từ chối đích đã tồn tại; true thì ghi đè.
    let refused = http::download(
        &format!("{}/file", server.base),
        &dest,
        Duration::from_secs(5),
        false,
    )
    .unwrap_err();
    assert_eq!(refused.code, "E4001");
    http::download(
        &format!("{}/file", server.base),
        &dest,
        Duration::from_secs(5),
        true,
    )
    .expect("download overwrite phải thành công");

    let requests = server.requests.lock().expect("requests");
    assert!(requests[0].starts_with("GET /health"), "{:?}", requests[0]);
    assert!(requests[1].starts_with("POST /submit"), "{:?}", requests[1]);
    assert!(
        requests[1].contains("{\"a\":1}"),
        "POST phải gửi body: {:?}",
        requests[1]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn timeout_is_e4002_and_refused_connection_is_e4003() {
    let server = serve(|_index, _request| {
        thread::sleep(Duration::from_millis(300));
        response(200, "OK", "text/plain", "slow")
    });
    let err = http::get(
        &format!("{}/slow", server.base),
        Duration::from_millis(30),
        0,
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(err.code, "E4002", "{}", err.message);
    assert!(err.retryable);

    // Cổng đã đóng: không kết nối được. OS quyết định refused hay bị drop SYN,
    // nên mã có thể là E4003 (refused) hoặc E4002 (timeout); cả hai đều retryable.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("địa chỉ");
    drop(listener);
    let err = http::get(
        &format!("http://{addr}/x"),
        Duration::from_millis(500),
        0,
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert!(
        matches!(err.code.as_str(), "E4002" | "E4003"),
        "{}",
        err.message
    );
    assert!(err.retryable);
}

#[test]
fn retries_retry_transport_errors() {
    let server = serve(|index, _request| {
        if index == 1 {
            // Đóng kết nối mà không trả lời: lỗi transport, phải thử lại.
            String::new()
        } else {
            response(200, "OK", "text/plain", "second")
        }
    });

    let got = http::get(
        &format!("{}/flaky", server.base),
        Duration::from_secs(2),
        1,
        &BTreeMap::new(),
    )
    .expect("lần thử thứ hai phải thành công");
    assert_eq!(got.body, "second");
    assert_eq!(*server.hits.lock().expect("hits"), 2);
}

#[test]
fn error_messages_redact_url_userinfo_query_and_fragment() {
    flow_core::grants::init_grants("\"network.http\" = [\"**\"]\n\"fs.write\" = [\"**\"]");
    let invalid = http::get(
        "http://alice:mysecretpass@bad host:99999/x?api_key=TOPSECRET#fragsecret",
        Duration::from_secs(1),
        0,
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(invalid.code, "E4001");
    for secret in ["mysecretpass", "TOPSECRET", "fragsecret"] {
        assert!(
            !invalid.message.contains(secret),
            "rò '{secret}': {}",
            invalid.message
        );
    }

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    drop(listener);
    let refused = http::get(
        &format!("http://alice:mysecretpass@{addr}/x?api_key=TOPSECRET#fragsecret"),
        Duration::from_millis(500),
        0,
        &BTreeMap::new(),
    )
    .unwrap_err();
    for secret in ["mysecretpass", "TOPSECRET", "fragsecret"] {
        assert!(
            !refused.message.contains(secret),
            "rò '{secret}': {}",
            refused.message
        );
    }
}

#[test]
fn redirect_over_ten_in_scope_is_e4001() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    flow_core::grants::init_grants("\"network.http\" = [\"**\"]\n\"fs.write\" = [\"**\"]");
    let base_clone = base.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut buffer = [0u8; 4096];
            let _ = stream.read(&mut buffer);
            let reply = format!(
                "HTTP/1.1 302 Found\r\nLocation: {base_clone}/loop?token=SECRET\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.write_all(reply.as_bytes());
            let _ = stream.flush();
        }
    });

    let err = http::get(
        &format!("{base}/start?token=SECRET"),
        Duration::from_secs(5),
        0,
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert_eq!(err.code, "E4001", "{}", err.message);
    assert!(!err.message.contains("SECRET"), "{}", err.message);
}

#[test]
fn download_part_overwrite_race_and_cleanup() {
    let dir = std::env::temp_dir().join(format!("flow-std-http-part-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tạo thư mục tạm");

    // 1. overwrite = false với `.part` đã tồn tại → E4001 nêu tên tệp, không xoá `.part`.
    let server = serve(|_index, _req| response(200, "OK", "application/octet-stream", "fresh"));
    let dest1 = dir.join("one.bin").to_string_lossy().to_string();
    let part1 = format!("{dest1}.part");
    std::fs::write(&part1, "existing-part").expect("ghi .part có sẵn");

    let err = http::download(
        &format!("{}/one", server.base),
        &dest1,
        Duration::from_secs(5),
        false,
    )
    .unwrap_err();
    assert_eq!(err.code, "E4001", "{}", err.message);
    assert!(err.message.contains(&part1), "{}", err.message);
    assert_eq!(
        std::fs::read_to_string(&part1).expect(".part của người khác phải còn nguyên"),
        "existing-part"
    );

    // 2. overwrite = true được thay `.part` cũ còn sót.
    http::download(
        &format!("{}/one", server.base),
        &dest1,
        Duration::from_secs(5),
        true,
    )
    .expect("overwrite = true phải thay .part cũ");
    assert_eq!(std::fs::read_to_string(&dest1).unwrap(), "fresh");
    assert!(!std::path::Path::new(&part1).exists());

    // 3. overwrite = false khi `dest` bất ngờ xuất hiện trong lúc tải: không đè `dest`, xoá `.part`.
    let dest2 = dir.join("race.bin").to_string_lossy().to_string();
    let part2 = format!("{dest2}.part");
    let dest2_for_server = dest2.clone();
    let race_server = serve(move |_index, _req| {
        std::fs::write(&dest2_for_server, "appeared-mid-download").expect("tạo dest giữa chừng");
        response(200, "OK", "application/octet-stream", "from-server")
    });
    let err = http::download(
        &format!("{}/race", race_server.base),
        &dest2,
        Duration::from_secs(5),
        false,
    )
    .unwrap_err();
    assert_eq!(err.code, "E4001", "{}", err.message);
    assert_eq!(
        std::fs::read_to_string(&dest2).unwrap(),
        "appeared-mid-download"
    );
    assert!(
        !std::path::Path::new(&part2).exists(),
        ".part do ta tạo phải được xoá khi hoàn tất thất bại"
    );

    // 4. Lỗi giữa luồng tải phải xoá `.part` do ta tạo.
    let dest3 = dir.join("cut.bin").to_string_lossy().to_string();
    let part3 = format!("{dest3}.part");
    let cut_server = serve(|_index, _req| {
        "HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: close\r\n\r\nshort".to_string()
    });
    let err = http::download(
        &format!("{}/cut", cut_server.base),
        &dest3,
        Duration::from_secs(5),
        false,
    )
    .unwrap_err();
    assert!(!err.code.is_empty());
    assert!(
        !std::path::Path::new(&part3).exists(),
        ".part do ta tạo phải được xoá khi tải đứt giữa chừng"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
