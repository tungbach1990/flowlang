//! Kiểm thử bảo mật và độ bền vững cho `flow-core`:
//! dữ liệu độc hại không gây panic, giới hạn kích thước, path traversal,
//! so khớp phạm vi capability không theo tiền tố chuỗi, và trần metadata trace.

use std::time::{Duration, Instant};

/// Bộ quyền dùng chung cho mọi test trong binary này (`grants` là `OnceLock`).
fn init_security_grants() {
    flow_core::grants::init_grants(
        r#"
        "fs.read" = ["/data/**", "out/**", "docs/*.md"]
        "fs.write" = ["out/**"]
        "fs.delete" = []
        "network.http" = ["api.example.com:443/v1/**", "127.0.0.1:8080/ok/**"]
        "net.listen" = ["127.0.0.1:9000"]
        "process.spawn" = false
        "env.read" = false
        "#,
    );
}

#[test]
fn malformed_base64_returns_e4005_without_panic() {
    let invalid = [
        "a", "ab", "abc", "Zg=", "Zh==", "Zm9=", "Z===", "====", "Zg==Zg==", "Zg=a", "ab$d",
        "ab\r\n", "ab\0d", "ab-d", "ab_d", "đây!",
    ];
    for input in invalid {
        let Err(err) = flow_core::encoding::from_base64(input) else {
            panic!("base64 hỏng phải lỗi: {input:?}");
        };
        assert_eq!(err.code, "E4005", "input={input:?}: {}", err.message);
    }

    assert_eq!(
        flow_core::encoding::from_base64("Zm9v").expect("base64 hợp lệ"),
        b"foo"
    );
    assert!(flow_core::encoding::from_base64("")
        .expect("base64 rỗng")
        .is_empty());
}

#[test]
fn malformed_hex_returns_e4005_without_panic() {
    let invalid = [
        "0", "abc", "deadbee", "0g", "zz", "-1", "0x01", "00\r\n", "00\0", "đà",
    ];
    for input in invalid {
        let Err(err) = flow_core::encoding::from_hex(input) else {
            panic!("hex hỏng phải lỗi: {input:?}");
        };
        assert_eq!(err.code, "E4005", "input={input:?}: {}", err.message);
    }

    assert!(flow_core::encoding::from_hex("")
        .expect("hex rỗng")
        .is_empty());
    assert_eq!(
        flow_core::encoding::from_hex("0aFF").expect("hex hợp lệ"),
        vec![0x0a, 0xff]
    );
}

#[test]
fn malformed_url_encoding_and_invalid_utf8_return_e4005() {
    let invalid = [
        "%",
        "%2",
        "abc%a",
        "%zz",
        "%2g",
        "%-1",
        "%0\n",
        "%ff",
        "%c0%af",
        "%ed%a0%80",
        "%e2%28%a1",
    ];
    for input in invalid {
        let Err(err) = flow_core::encoding::url_decode(input) else {
            panic!("url_decode hỏng phải lỗi: {input:?}");
        };
        assert_eq!(err.code, "E4005", "input={input:?}: {}", err.message);
    }

    assert_eq!(
        flow_core::encoding::url_decode("a+b%20%C3%A0").expect("url_decode hợp lệ"),
        "a+b à"
    );
}

#[test]
fn bytes_invalid_utf8_and_bounds_return_e4005() {
    let bad_utf8: [&[u8]; 4] = [
        &[0xff, 0xfe],
        &[0xc0, 0xaf],
        &[0xed, 0xa0, 0x80],
        &[0xf4, 0x90, 0x80, 0x80],
    ];
    for raw in bad_utf8 {
        let err = flow_core::bytes::to_string(raw).expect_err("UTF-8 hỏng phải lỗi");
        assert_eq!(err.code, "E4005");
    }

    let sample = b"abcd";
    for (start, end) in [(-1, 1), (3, 2), (0, 5), (0, i64::MAX), (i64::MIN, 0)] {
        let err = flow_core::bytes::slice(sample, start, end).expect_err("biên slice sai");
        assert_eq!(err.code, "E4005", "{start}..{end}");
    }

    let mut buf = flow_core::bytes::new();
    for bad in [-1, 256, i64::MAX, i64::MIN] {
        let err = flow_core::bytes::push(&mut buf, bad).expect_err("byte ngoài 0..=255");
        assert_eq!(err.code, "E4005", "byte={bad}");
    }
    assert!(buf.is_empty());

    for offset in [-1, 3, 4, i64::MAX] {
        assert_eq!(
            flow_core::bytes::u16(sample, offset).unwrap_err().code,
            "E4005"
        );
        assert_eq!(
            flow_core::bytes::u32(sample, offset).unwrap_err().code,
            "E4005"
        );
        assert_eq!(
            flow_core::bytes::f32(sample, offset).unwrap_err().code,
            "E4005"
        );
    }

    assert_eq!(
        flow_core::substring("đường", 0, 3)
            .expect("substring Unicode")
            .as_str(),
        "đườ"
    );
    assert_eq!(
        flow_core::substring("đường", 4, 2).unwrap_err().code,
        "E4005"
    );
    assert_eq!(
        flow_core::substring("đường", 0, 6).unwrap_err().code,
        "E4005"
    );
}

#[test]
fn size_limits_str_repeat_bytes_random_and_list_range_bounds() {
    // str.repeat: trần 64 MiB và từ chối số âm / tràn nhân.
    for count in [-1, i64::MIN, 64 * 1024 * 1024 + 1, i64::MAX] {
        let err = flow_core::core::str_repeat("a", count).expect_err("str.repeat vượt trần");
        assert_eq!(err.code, "E4005", "count={count}");
    }
    assert_eq!(
        flow_core::core::str_repeat("ab", i64::MAX)
            .unwrap_err()
            .code,
        "E4005"
    );
    assert_eq!(flow_core::core::str_repeat("x", 0).expect("repeat 0"), "");
    assert_eq!(
        flow_core::core::str_repeat("", i64::MAX).expect("repeat rỗng"),
        ""
    );

    // bytes.random: trần 1 MiB và từ chối số âm.
    for count in [-1, i64::MIN, 1024 * 1024 + 1, i64::MAX] {
        let err = flow_core::encoding::random(count).expect_err("bytes.random vượt trần");
        assert_eq!(err.code, "E4005", "count={count}");
    }
    assert!(flow_core::encoding::random(0).expect("random 0").is_empty());
    assert_eq!(
        flow_core::encoding::random(32).expect("random 32").len(),
        32
    );

    // list.range: khoảng đảo chiều hoặc biên cực trị không panic/tràn.
    assert!(flow_core::core::list_range(5, 5).is_empty());
    assert!(flow_core::core::list_range(10, -10).is_empty());
    assert!(flow_core::core::list_range(i64::MAX, i64::MIN).is_empty());
    assert_eq!(flow_core::core::list_range(-2, 2), vec![-2, -1, 0, 1]);
}

#[test]
fn capability_path_traversal_is_blocked() {
    init_security_grants();

    let escapes = [
        ("fs.read", "/data/../etc/passwd"),
        ("fs.read", "/data/a/../../etc/passwd"),
        ("fs.read", "out/../secret.txt"),
        ("fs.read", r"out\..\secret.txt"),
        ("fs.read", "out/sub/../../secret.txt"),
        ("fs.read", "../out/ok.txt"),
        ("fs.read", "docs/../secret.md"),
        ("fs.write", "out/../escape.txt"),
        ("fs.write", r"out\sub\..\..\escape.txt"),
    ];
    for (cap, path) in escapes {
        assert!(
            !flow_core::grants::allows(cap, path),
            "{cap} không được phép lọt traversal: {path}"
        );
    }

    // Chuẩn hoá vẫn nằm trong scope thì được phép (chống báo oan).
    assert!(flow_core::grants::allows(
        "fs.read",
        "/data/sub/../file.txt"
    ));
    assert!(flow_core::grants::allows("fs.read", "out/./a/../b.txt"));
    assert!(flow_core::grants::allows("fs.write", r"out\sub\..\ok.txt"));
}

#[test]
fn capability_windows_ambiguous_segments_rejected() {
    init_security_grants();

    let rejected = [
        "out/file.",
        "out/file ",
        "out/.. /secret.txt",
        "out/CON",
        "out/nul.txt",
        "out/COM1",
        "out/lpt9.log",
        "out/AUX/file.txt",
        "out/NUL/../ok.txt",
    ];
    for path in rejected {
        assert!(
            !flow_core::grants::allows("fs.read", path),
            "segment mơ hồ trên Windows phải bị chặn: {path}"
        );
        assert!(
            !flow_core::grants::allows("fs.write", path),
            "segment mơ hồ trên Windows phải bị chặn: {path}"
        );
    }

    // Tên bình thường có tiền tố giống thiết bị vẫn hợp lệ.
    assert!(flow_core::grants::allows("fs.read", "out/console.txt"));
    assert!(flow_core::grants::allows("fs.read", "out/com10.log"));
    assert!(flow_core::grants::allows("fs.write", "out/normal.txt"));
}

#[test]
fn capability_scope_matching_not_naive_string_prefix() {
    init_security_grants();

    let fs_rejected = [
        "/data2/a.txt",
        "/data-secret/a.txt",
        "out2/a.txt",
        "out_evil/a.txt",
        "docs/sub/a.md",
        "docs/a.md.bak",
    ];
    for path in fs_rejected {
        assert!(
            !flow_core::grants::allows("fs.read", path),
            "không được khớp theo tiền tố chuỗi: {path}"
        );
    }

    let net_rejected = [
        "api.example.com.evil.com:443/v1/x",
        "api.example.com:4430/v1/x",
        "api.example.com:443/v10/x",
        "api.example.com:443/v1/../v2/x",
        "127.0.0.1:8080/ok2/x",
    ];
    for target in net_rejected {
        assert!(
            !flow_core::grants::allows("network.http", target),
            "scope network.http không được khớp tiền tố thô: {target}"
        );
    }

    for addr in ["127.0.0.1:90001", "127.0.0.1:900", "0.0.0.0:9000"] {
        assert!(
            !flow_core::grants::allows("net.listen", addr),
            "scope net.listen không được khớp tiền tố thô: {addr}"
        );
    }

    assert!(flow_core::grants::allows(
        "network.http",
        "api.example.com:443/v1/users"
    ));
    assert!(flow_core::grants::allows("net.listen", "127.0.0.1:9000"));
}

#[test]
fn capability_empty_scoped_and_false_boolean_deny_all() {
    init_security_grants();

    assert!(!flow_core::grants::allows("fs.delete", "out/a.txt"));
    assert!(!flow_core::grants::allows("fs.delete", ""));
    assert!(!flow_core::grants::allows("process.spawn", "echo"));
    assert!(!flow_core::grants::allows("env.read", "PATH"));
    assert!(!flow_core::grants::allows("clipboard.read", "any"));
    assert!(!flow_core::grants::allows("db.postgres", "localhost:5432"));
    assert!(!flow_core::grants::allows("db.redis", "localhost:6379"));
}

#[test]
fn obs_notes_cap_field_count_and_truncate_long_values() {
    flow_core::obs::init("security-core-test");
    assert!(flow_core::obs::begin_trace("run", "sec-note-cap"));
    let oversized = "S".repeat(flow_core::obs::FIELD_MAX_CHARS + 100);
    flow_core::obs::note_current("long_secret", &oversized);
    for idx in 0..12 {
        flow_core::obs::note_current(&format!("k{idx}"), "v");
    }
    flow_core::obs::end_trace(&Ok(()));

    // Observer cộng dồn trên thread nền; chờ tối đa 1 giây cho span xuất hiện trong ring.
    let deadline = Instant::now() + Duration::from_secs(1);
    let span = loop {
        if let Some(found) = flow_core::obs::recent_spans(100)
            .into_iter()
            .rev()
            .find(|s| s.name == "sec-note-cap")
        {
            break found;
        }
        assert!(
            Instant::now() < deadline,
            "không thấy span sec-note-cap trong ring"
        );
        std::thread::sleep(Duration::from_millis(5));
    };

    assert!(
        span.fields.len() <= flow_core::obs::MAX_FIELDS,
        "số field vượt trần: {}",
        span.fields.len()
    );
    for (_, value) in &span.fields {
        assert!(
            value.chars().count() <= flow_core::obs::FIELD_MAX_CHARS + 1,
            "field không bị cắt ngắn đúng trần"
        );
    }
    let long_val = span
        .fields
        .iter()
        .find(|(k, _)| k == "long_secret")
        .map(|(_, v)| v.as_str())
        .expect("phải có field long_secret");
    assert!(long_val.ends_with('…'));
}

#[test]
fn math_invalid_vector_and_matrix_lengths_return_e4005() {
    assert_eq!(
        flow_core::math::add(&[], &[1.0, 2.0, 3.0])
            .unwrap_err()
            .code,
        "E4005"
    );
    assert_eq!(
        flow_core::math::dot(&[1.0, 2.0], &[1.0, 2.0, 3.0])
            .unwrap_err()
            .code,
        "E4005"
    );
    assert_eq!(
        flow_core::math::cross(&[1.0, 2.0, 3.0, 4.0], &[1.0, 2.0, 3.0])
            .unwrap_err()
            .code,
        "E4005"
    );
    assert_eq!(
        flow_core::math::mat4_mul(&[1.0; 15], &[1.0; 16])
            .unwrap_err()
            .code,
        "E4005"
    );
    assert_eq!(
        flow_core::math::normalize(&[0.0, 0.0, 0.0]).expect("vector 0 không NaN"),
        vec![0.0, 0.0, 0.0]
    );
}

#[test]
fn runtime_from_panic_sanitizes_arithmetic_and_non_string_payloads() {
    let div_zero =
        flow_core::runtime::from_panic(Box::new("attempt to divide by zero")).unwrap_err();
    assert_eq!(div_zero.code, "E4005");
    assert_eq!(div_zero.message, "chia cho 0");

    let overflow =
        flow_core::runtime::from_panic(Box::new("attempt to add with overflow")).unwrap_err();
    assert_eq!(overflow.code, "E4005");
    assert_eq!(overflow.message, "tràn số");

    let stack =
        flow_core::runtime::from_panic(Box::new("E4005: đệ quy quá sâu".to_string())).unwrap_err();
    assert_eq!(stack.code, "E4005");

    let opaque = flow_core::runtime::from_panic(Box::new(42_i32)).unwrap_err();
    assert_eq!(opaque.code, "E4001");
    assert_eq!(opaque.message, "panic không rõ nguồn");
}
