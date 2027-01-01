//! Kiểm thử bảo mật và độ bền vững cho `flow-std`:
//! JSON/protobuf/gRPC/WebSocket độc hại không panic, chặn chèn CRLF vào header HTTP,
//! path traversal qua capability `fs.*`, che bí mật trong phản hồi lỗi, và phạm vi capability.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

fn sandbox_root() -> &'static PathBuf {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| std::env::temp_dir().join(format!("flow-sec-std-{}", std::process::id())))
}

/// Bộ quyền dùng chung cho mọi test trong binary này (`grants` là `OnceLock`).
fn init_std_grants() {
    let root = sandbox_root().to_string_lossy().replace('\\', "/");
    let raw = format!(
        "\"fs.read\" = [\"{root}/allowed/**\"]\n\
         \"fs.write\" = [\"{root}/allowed/**\"]\n\
         \"fs.delete\" = []\n\
         \"network.http\" = [\"api.allowed.test:443/v1/**\", \"127.0.0.1:1/allowed/**\"]\n\
         \"net.listen\" = [\"127.0.0.1:9999\"]\n\
         \"process.spawn\" = false\n\
         \"env.read\" = false\n\
         \"db.redis\" = [\"cache.allowed.test:6379\"]\n"
    );
    flow_core::grants::init_grants(&raw);
}

#[test]
fn json_deeply_nested_and_truncated_never_panic() {
    let deep_array = format!("{}{}", "[".repeat(500), "]".repeat(500));
    let err = flow_std::json::parse(&deep_array).expect_err("JSON mảng lồng sâu phải lỗi");
    assert_eq!(err.code, "E4005");

    let deep_obj = format!("{}1{}", "{\"a\":".repeat(500), "}".repeat(500));
    let err = flow_std::json::parse(&deep_obj).expect_err("JSON object lồng sâu phải lỗi");
    assert_eq!(err.code, "E4005");

    let malformed = [
        "",
        "{",
        "{\"a\":",
        "[1, 2,",
        "\"unterminated",
        "\"\\u12",
        "tru",
        "1e",
        "\"\\ud800\"",
        "\"\\x00\"",
        "[1,]",
    ];
    for text in malformed {
        let Err(err) = flow_std::json::parse(text) else {
            panic!("JSON hỏng phải lỗi: {text:?}");
        };
        assert_eq!(err.code, "E4005", "text={text:?}");
    }

    assert!(flow_std::json::parse("{\"ok\":true}").is_ok());
}

#[test]
fn json_set_depth_limit_and_malformed_paths() {
    let root = flow_std::json::parse("{}").expect("parse root");

    let at_limit = vec!["a"; 128].join(".");
    assert!(flow_std::json::set(&root, &at_limit, serde_json::json!(1)).is_ok());

    let over_limit = vec!["a"; 129].join(".");
    let err = flow_std::json::set(&root, &over_limit, serde_json::json!(1))
        .expect_err("path > 128 bước phải bị chặn");
    assert_eq!(err.code, "E4003");

    for bad_path in ["a[0", "a[abc]", "a[-1]", "a[99999999999999999999999]"] {
        let Err(err) = flow_std::json::set(&root, bad_path, serde_json::json!(1)) else {
            panic!("path sai phải lỗi: {bad_path:?}");
        };
        assert_eq!(err.code, "E4003", "path={bad_path:?}");
        assert!(flow_std::json::get_at(&root, bad_path).is_none());
    }
    assert!(flow_std::json::get_at(&root, "..[[[]]]").is_none());
}

#[test]
fn protobuf_truncated_and_huge_length_never_panic() {
    let malformed_messages: [&[u8]; 11] = [
        // Varint bị cắt cụt.
        &[0x80],
        &[0x08, 0x80],
        // Varint quá dài (> 10 byte có MSB = 1).
        &[
            0x08, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01,
        ],
        // Wire type không hỗ trợ (3, 4, 6, 7).
        &[0x0b],
        &[0x0c],
        &[0x0e],
        &[0x0f],
        // Field number = 0.
        &[0x00, 0x01],
        // Fixed32 / Fixed64 bị cắt.
        &[0x0d, 1, 2],
        &[0x09, 1, 2, 3, 4],
        // Length-delimited khai báo độ dài khổng lồ (u64::MAX) trên buffer nhỏ.
        &[
            0x0a, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01, 0x41,
        ],
    ];
    for raw in malformed_messages {
        let mut reader = flow_std::protobuf::Reader::new(raw);
        assert!(
            reader.next_field().is_err(),
            "protobuf hỏng phải trả Err: {raw:x?}"
        );
    }

    // Khai báo 1000 byte nhưng chỉ có 3 byte.
    let truncated_len = [0x0a, 0xe8, 0x07, b'a', b'b', b'c'];
    let mut reader = flow_std::protobuf::Reader::new(&truncated_len);
    assert!(reader.next_field().is_err());

    // Packed varint bị cắt cụt / quá dài.
    assert!(flow_std::protobuf::packed_varints(&[0x80]).is_err());
    assert!(flow_std::protobuf::packed_varints(&[
        0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01
    ])
    .is_err());
}

#[test]
fn grpc_malformed_and_huge_frames_never_panic() {
    // Header khung bị cắt (< 5 byte).
    assert!(flow_std::protobuf::parse_frames(&[0, 0, 0]).is_err());
    // Độ dài khung u32::MAX trên buffer ngắn.
    assert!(flow_std::protobuf::parse_frames(&[0, 0xff, 0xff, 0xff, 0xff, 1, 2]).is_err());
    // Payload bị cắt.
    assert!(flow_std::protobuf::parse_frames(&[0, 0, 0, 0, 10, 1, 2, 3]).is_err());

    let truncated = flow_std::grpc::unary("application/grpc", &[0, 0, 0, 0, 5, 1], |_| Ok(vec![]));
    assert_eq!(truncated.status, 200);
    assert_eq!(
        truncated.grpc_status(),
        flow_std::grpc::STATUS_INVALID_ARGUMENT
    );

    let empty = flow_std::grpc::unary("application/grpc", &[], |_| Ok(vec![]));
    assert_eq!(empty.grpc_status(), flow_std::grpc::STATUS_INVALID_ARGUMENT);

    let compressed = flow_std::grpc::unary("application/grpc", &[1, 0, 0, 0, 1, 0], |_| Ok(vec![]));
    assert_eq!(
        compressed.grpc_status(),
        flow_std::grpc::STATUS_UNIMPLEMENTED
    );

    let mut two_frames = flow_std::protobuf::frame(b"a");
    two_frames.extend_from_slice(&flow_std::protobuf::frame(b"b"));
    let multi = flow_std::grpc::unary("application/grpc", &two_frames, |_| Ok(vec![]));
    assert_eq!(multi.grpc_status(), flow_std::grpc::STATUS_INVALID_ARGUMENT);
}

#[cfg(feature = "http")]
#[test]
fn ws_decode_malicious_frames_never_panic() {
    use flow_std::ws::{decode, DecodeError, MAX_MESSAGE};

    assert_eq!(decode(&[], MAX_MESSAGE), Err(DecodeError::Incomplete));
    assert_eq!(decode(&[0x81], MAX_MESSAGE), Err(DecodeError::Incomplete));

    // Frame client không mask -> lỗi giao thức.
    assert_eq!(
        decode(&[0x81, 0x02, b'h', b'i'], MAX_MESSAGE),
        Err(DecodeError::Protocol)
    );

    // RSV bits bật hoặc opcode không hợp lệ hoặc control frame chia mảnh.
    for first in [0xC1, 0xA1, 0x91, 0x83, 0x8B, 0x8F, 0x08, 0x09, 0x0A] {
        let frame = [first, 0x81, 1, 2, 3, 4, b'x' ^ 1];
        assert_eq!(decode(&frame, MAX_MESSAGE), Err(DecodeError::Protocol));
    }

    // Control frame payload > 125 byte.
    let mut big_ping = vec![0x89, 0xFE, 0, 126, 1, 2, 3, 4];
    big_ping.extend_from_slice(&[0u8; 126]);
    assert_eq!(decode(&big_ping, MAX_MESSAGE), Err(DecodeError::Protocol));

    // 64-bit length = u64::MAX không tràn số / không panic.
    let mut huge = vec![0x82, 0xFF];
    huge.extend_from_slice(&u64::MAX.to_be_bytes());
    huge.extend_from_slice(&[1, 2, 3, 4]);
    assert_eq!(decode(&huge, MAX_MESSAGE), Err(DecodeError::TooBig));
}

#[cfg(feature = "http")]
#[test]
fn http_response_blocks_crlf_and_framing_header_injection() {
    for bad_value in [
        "ok\r\nX-Injected: evil",
        "ok\nX-Injected: evil",
        "ok\rX-Injected: evil",
    ] {
        let mut headers = BTreeMap::new();
        headers.insert("X-Custom".to_string(), bad_value.to_string());
        let err = flow_std::http::response(200, "ok", &headers)
            .expect_err("giá trị header chứa CR/LF phải bị chặn");
        assert_eq!(err.code, "E4005");
    }

    for bad_name in ["X-A\r\nX-B", "X-A: b", "X A", ""] {
        let mut headers = BTreeMap::new();
        headers.insert(bad_name.to_string(), "v".to_string());
        let err = flow_std::http::response(200, "ok", &headers)
            .expect_err("tên header không hợp lệ phải bị chặn");
        assert_eq!(err.code, "E4005");
    }

    for forbidden in [
        "Content-Length",
        "content-length",
        "Transfer-Encoding",
        "Connection",
    ] {
        let mut headers = BTreeMap::new();
        headers.insert(forbidden.to_string(), "0".to_string());
        let err = flow_std::http::response(200, "ok", &headers)
            .expect_err("header framing do runtime quản lý phải bị chặn");
        assert_eq!(err.code, "E4005");
    }

    for bad_status in [0, 99, 600, -1] {
        let err = flow_std::http::response(bad_status, "", &BTreeMap::new())
            .expect_err("status ngoài 100..=599 phải bị chặn");
        assert_eq!(err.code, "E4005");
    }

    let mut ok_headers = BTreeMap::new();
    ok_headers.insert("X-Trace-Id".to_string(), "abc-123".to_string());
    assert!(flow_std::http::response(200, "ok", &ok_headers).is_ok());
}

#[cfg(feature = "http")]
#[test]
fn http_client_rejects_crlf_headers_and_scope_bypass() {
    init_std_grants();
    let timeout = Duration::from_secs(1);

    // URL trong scope để kiểm bước validate header xảy ra trước mọi kết nối mạng.
    let in_scope = "https://api.allowed.test/v1/items";
    for (name, value) in [
        ("X-Custom", "val\r\nX-Evil: 1"),
        ("X-Custom", "val\nX-Evil: 1"),
        ("X-Custom", "val\0null"),
        ("X-Bad\r\nName", "val"),
    ] {
        let mut headers = BTreeMap::new();
        headers.insert(name.to_string(), value.to_string());
        let err = flow_std::http::get(in_scope, timeout, 0, &headers)
            .expect_err("header CRLF/NUL phải bị từ chối");
        assert_eq!(err.code, "E4001", "{name:?}: {value:?}");
    }

    // Lách scope theo tiền tố chuỗi, đổi cổng, hoặc traversal -> E3002 trước khi nối mạng.
    let empty = BTreeMap::new();
    for blocked in [
        "https://api.allowed.test.evil.com/v1/items",
        "https://api.allowed.test/v10/items",
        "https://api.allowed.test/v1/../v2/items",
        "http://api.allowed.test/v1/items",
    ] {
        let Err(err) = flow_std::http::get(blocked, timeout, 0, &empty) else {
            panic!("URL ngoài scope phải bị chặn: {blocked}");
        };
        assert_eq!(err.code, "E3002", "url={blocked}");
    }

    for malformed in ["not a url", "://missing-scheme"] {
        let err = flow_std::http::get(malformed, timeout, 0, &empty).expect_err("URL hỏng");
        assert_eq!(err.code, "E4001", "url={malformed}");
    }
}

#[cfg(feature = "http")]
#[test]
fn ws_connect_rejects_crlf_headers_reserved_headers_and_scope_bypass() {
    init_std_grants();
    let timeout = Duration::from_secs(1);
    let in_scope = "wss://api.allowed.test/v1/chat";

    for reserved in [
        "Sec-WebSocket-Key",
        "Upgrade",
        "Connection",
        "Transfer-Encoding",
    ] {
        let mut headers = BTreeMap::new();
        headers.insert(reserved.to_string(), "x".to_string());
        let err = flow_std::ws::connect_blocking(in_scope, timeout, &headers)
            .err()
            .expect("header bắt tay phải bị chặn");
        assert_eq!(err.code, "E4005", "header={reserved}");
    }

    let mut crlf = BTreeMap::new();
    crlf.insert(
        "Authorization".to_string(),
        "Bearer tok\r\nX-Evil: 1".to_string(),
    );
    let err = flow_std::ws::connect_blocking(in_scope, timeout, &crlf)
        .err()
        .expect("header CRLF trong ws.connect phải bị chặn");
    assert_eq!(err.code, "E4001");

    let empty = BTreeMap::new();
    for out_of_scope in [
        "wss://api.allowed.test.evil.com/v1/chat",
        "ws://api.allowed.test/v1/chat",
        "wss://api.allowed.test/v1/../admin",
    ] {
        let err = flow_std::ws::connect_blocking(out_of_scope, timeout, &empty)
            .err()
            .expect("URL WS ngoài scope phải bị chặn");
        assert_eq!(err.code, "E3002", "url={out_of_scope}");
    }

    for wrong_scheme in ["https://api.allowed.test/v1/chat", "/relative"] {
        let err = flow_std::ws::connect_blocking(wrong_scheme, timeout, &empty)
            .err()
            .expect("scheme không phải ws/wss phải bị chặn");
        assert_eq!(err.code, "E4005", "url={wrong_scheme}");
    }
}

#[test]
fn fs_path_traversal_and_prefix_confusion_blocked_end_to_end() {
    init_std_grants();
    let root = sandbox_root();
    let allowed = root.join("allowed");
    let sub = allowed.join("sub");
    let sibling = root.join("allowed_evil");
    std::fs::create_dir_all(&sub).expect("tạo thư mục allowed/sub");
    std::fs::create_dir_all(&sibling).expect("tạo thư mục allowed_evil");

    let secret = root.join("secret.txt");
    let sibling_secret = sibling.join("secret.txt");
    std::fs::write(&secret, "TOP_SECRET").expect("ghi secret");
    std::fs::write(&sibling_secret, "SIBLING_SECRET").expect("ghi sibling secret");

    let base = root.to_string_lossy().replace('\\', "/");
    let blocked_paths = [
        format!("{base}/allowed/../secret.txt"),
        format!("{base}/allowed/sub/../../secret.txt"),
        format!("{base}/allowed_evil/secret.txt"),
        format!("{base}/allowed/NUL"),
        format!("{base}/allowed/file."),
    ];
    for path in &blocked_paths {
        assert_eq!(
            flow_std::fs::read_text(path).unwrap_err().code,
            "E3002",
            "{path}"
        );
        assert_eq!(
            flow_std::fs::read_bytes(path).unwrap_err().code,
            "E3002",
            "{path}"
        );
        assert_eq!(
            flow_std::fs::exists(path).unwrap_err().code,
            "E3002",
            "{path}"
        );
        assert_eq!(
            flow_std::fs::write_text(path, "x", true).unwrap_err().code,
            "E3002",
            "{path}"
        );
        assert_eq!(
            flow_std::fs::append_text(path, "x").unwrap_err().code,
            "E3002",
            "{path}"
        );
        assert_eq!(
            flow_std::fs::mkdir(path, true).unwrap_err().code,
            "E3002",
            "{path}"
        );
    }

    // fs.delete = [] nên từ chối cả đường dẫn nằm trong allowed.
    let ok_path = format!("{base}/allowed/sub/../ok.txt");
    flow_std::fs::write_text(&ok_path, "xin chao", true).expect("ghi hợp lệ trong scope");
    assert_eq!(
        flow_std::fs::read_text(&ok_path).expect("đọc hợp lệ trong scope"),
        "xin chao"
    );
    assert_eq!(
        flow_std::fs::delete(&[ok_path], 10, true).unwrap_err().code,
        "E3002"
    );

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn process_which_blocks_path_traversal_and_spawn_denied() {
    init_std_grants();

    for probe in ["", "../cmd", "a/b", r"a\b", ".."] {
        assert!(
            flow_std::process::which(probe).is_none(),
            "which không được dò ra ngoài PATH: {probe:?}"
        );
    }

    let err = flow_std::process::run(
        "echo",
        &["hi".to_string()],
        None,
        Duration::from_secs(1),
        &BTreeMap::new(),
        false,
    )
    .expect_err("process.spawn = false phải chặn process.run");
    assert_eq!(err.code, "E3002");

    assert_eq!(flow_std::process::kill(1).unwrap_err().code, "E3002");
    assert_eq!(
        flow_std::process::kill(std::process::id() as i64)
            .unwrap_err()
            .code,
        "E3002"
    );
}

#[test]
fn os_env_get_enforces_capability() {
    init_std_grants();
    let err = flow_std::os::env_get("PATH").expect_err("env.read = false phải chặn os.env.get");
    assert_eq!(err.code, "E3002");
}

#[cfg(feature = "http")]
#[test]
fn api_error_response_redacts_internal_secrets() {
    let err = flow_core::FlowError::new(
        "E4001",
        "postgres://admin:SUPER_SECRET_PASSWORD@db.internal/prod failed",
    );
    let resp = flow_std::api::error_response(err);
    assert_eq!(resp.status, 500);
    assert!(resp.body.contains("E4001"), "{}", resp.body);
    for leaked in [
        "SUPER_SECRET_PASSWORD",
        "postgres://",
        "admin",
        "db.internal",
    ] {
        assert!(
            !resp.body.contains(leaked),
            "HTTP 500 không được làm lộ {leaked:?}: {}",
            resp.body
        );
    }
    assert!(
        flow_std::json::parse(&resp.body).is_ok(),
        "body 500 phải là JSON hợp lệ: {}",
        resp.body
    );
}

#[test]
fn web_clear_rejects_malformed_colors_without_panic() {
    for bad in ["", "red", "#12", "#12345", "#1234567", "#gggggg", "#đây"] {
        let Err(err) = flow_std::web::clear(bad) else {
            panic!("màu sai phải lỗi: {bad:?}");
        };
        assert_eq!(err.code, "E4005", "color={bad:?}");
    }

    // Màu hợp lệ trên host trả E2015 (sai nền), không phải E4005.
    let err = flow_std::web::clear("#112233").expect_err("web.* trên host là E2015");
    assert_eq!(err.code, "E2015");
}

#[cfg(feature = "db-redis")]
#[test]
fn redis_connect_redacts_credentials_and_blocks_insecure_tls() {
    init_std_grants();
    let timeout = Duration::from_secs(1);

    let denied = flow_std::redis::connect(
        "redis://default:MY_TOP_SECRET@evil.test:6379/0",
        "sec-denied",
        "require",
        timeout,
        1,
    )
    .expect_err("host ngoài scope phải bị chặn");
    assert_eq!(denied.code, "E3002");
    assert!(
        !denied.message.contains("MY_TOP_SECRET"),
        "thông điệp lỗi không được lộ mật khẩu: {}",
        denied.message
    );

    let prefix = flow_std::redis::connect(
        "redis://cache.allowed.test.evil.com:6379/0",
        "sec-prefix",
        "require",
        timeout,
        1,
    )
    .expect_err("không khớp tiền tố host");
    assert_eq!(prefix.code, "E3002");

    let crlf = flow_std::redis::connect(
        "redis://cache.allowed.test:6379/0\r\nSET x 1",
        "sec-crlf",
        "require",
        timeout,
        1,
    )
    .expect_err("URL chứa CRLF phải bị từ chối");
    assert_eq!(crlf.code, "E4005");
    assert!(!crlf.message.contains("SET"));

    let no_tls = flow_std::redis::connect(
        "redis://default:MY_TOP_SECRET@cache.allowed.test:6379/0",
        "sec-notls",
        "disable",
        timeout,
        1,
    )
    .expect_err("tls=disable ngoài loopback phải bị từ chối");
    assert_eq!(no_tls.code, "E4005");
    assert!(
        !no_tls.message.contains("MY_TOP_SECRET"),
        "lỗi TLS không được lộ mật khẩu: {}",
        no_tls.message
    );

    let bad_tls = flow_std::redis::connect(
        "redis://cache.allowed.test:6379/0",
        "sec-badtls",
        "insecure",
        timeout,
        1,
    )
    .expect_err("giá trị tls lạ phải bị từ chối");
    assert_eq!(bad_tls.code, "E4005");
}
