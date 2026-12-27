//! Canary cho tham số `secret = true` của registry (docs/astrareview.md §4.1).
//!
//! Mỗi API có tham số `secret` phải có test ở đây, tên chứa id API (dấu `.` thành `_`) —
//! `flow-tools check-m0` kiểm điều đó. Đặt chuỗi canary trong URL rồi chứng minh nó **không** xuất
//! hiện trong `error.message`, `operation` hay `context` của mọi đường lỗi tới được mà không cần
//! server thật. Các sink còn lại (stdout/stderr, span, exporter, chẩn đoán compile, panic) được
//! phủ ở `tests/suite/function/` (E2021 không in lại URL) và `specs/observability.md` §4.
#![cfg(any(feature = "db-postgres", feature = "db-redis"))]

use std::time::Duration;

use flow_core::FlowError;

const CANARY: &str = "canary-9f3a7c";

/// Cấp quyền cho mọi host dùng trong file, để mỗi ca đi tới đúng nhánh lỗi nó muốn phủ thay vì dừng
/// ở E3002. `grants` là `OnceLock`: mọi test dùng cùng chuỗi này.
fn grant() {
    flow_core::grants::init_grants(
        "\"db.postgres\" = [\"db.example.test:5432\", \"127.0.0.1:1\", \"localhost:5432\"]\n\"db.redis\" = [\"cache.example.test:6379\", \"127.0.0.1:1\", \"localhost:6379\"]",
    );
}

fn assert_clean(error: &FlowError) {
    let all = format!(
        "{} {} {} {:?}",
        error.code, error.message, error.operation, error.context
    );
    assert!(!all.contains(CANARY), "canary lọt vào lỗi: {all}");
}

#[cfg(feature = "db-postgres")]
mod pg_canary {
    use super::*;
    use flow_std::pg;

    fn url(host: &str) -> String {
        format!("postgres://app:{CANARY}@{host}/db")
    }

    #[test]
    fn pg_connect_remote_with_tls_disabled_does_not_leak_url() {
        super::grant();
        let e = pg::connect(
            &url("db.example.test"),
            "s1",
            "disable",
            4,
            Duration::from_secs(1),
            Duration::from_secs(1),
            Duration::ZERO,
        )
        .expect_err("tls=disable với host ngoài loopback phải bị từ chối");
        assert_eq!(e.code, "E4005");
        assert_clean(&e);
    }

    #[test]
    fn pg_connect_malformed_url_does_not_leak_url() {
        super::grant();
        let e = pg::connect(
            &format!("postgres://:{CANARY}@@@"),
            "s2",
            "require",
            4,
            Duration::from_secs(1),
            Duration::from_secs(1),
            Duration::ZERO,
        )
        .expect_err("URL sai");
        assert_clean(&e);
    }

    #[test]
    fn pg_connect_unreachable_does_not_leak_url() {
        super::grant();
        let e = pg::connect(
            &url("127.0.0.1:1"),
            "s3",
            "disable",
            4,
            Duration::from_secs(2),
            Duration::from_secs(1),
            Duration::ZERO,
        )
        .expect_err("cổng 1 không có server");
        assert!(e.code == "E4003" || e.code == "E4002", "{}", e.code);
        assert_clean(&e);
    }

    #[test]
    fn pg_connect_bad_tls_mode_does_not_leak_url() {
        super::grant();
        let e = pg::connect(
            &url("localhost"),
            "s4",
            "bogus",
            4,
            Duration::from_secs(1),
            Duration::from_secs(1),
            Duration::ZERO,
        )
        .expect_err("tls sai");
        assert_eq!(e.code, "E4005", "{}", e.message);
        assert_clean(&e);
    }
}

#[cfg(feature = "db-redis")]
mod redis_canary {
    use super::*;
    use flow_std::redis;

    fn url(host: &str) -> String {
        format!("redis://default:{CANARY}@{host}/0")
    }

    #[test]
    fn redis_connect_remote_with_tls_disabled_does_not_leak_url() {
        super::grant();
        let e = redis::connect(
            &url("cache.example.test"),
            "r1",
            "disable",
            Duration::from_secs(1),
            1,
        )
        .expect_err("tls=disable với host ngoài loopback phải bị từ chối");
        assert_eq!(e.code, "E4005");
        assert_clean(&e);
    }

    #[test]
    fn redis_connect_malformed_url_does_not_leak_url() {
        super::grant();
        let e = redis::connect(
            &format!("redis://:{CANARY}@"),
            "r2",
            "require",
            Duration::from_secs(1),
            1,
        )
        .expect_err("URL sai");
        assert_clean(&e);
    }

    #[test]
    fn redis_connect_unreachable_does_not_leak_url() {
        super::grant();
        let e = redis::connect(
            &url("127.0.0.1:1"),
            "r3",
            "disable",
            Duration::from_secs(2),
            1,
        )
        .expect_err("cổng 1 không có server");
        assert!(e.code == "E4003" || e.code == "E4002", "{}", e.code);
        assert_clean(&e);
    }

    #[test]
    fn redis_connect_bad_tls_mode_does_not_leak_url() {
        super::grant();
        let e = redis::connect(&url("localhost"), "r4", "bogus", Duration::from_secs(1), 1)
            .expect_err("tls sai");
        assert_eq!(e.code, "E4005", "{}", e.message);
        assert_clean(&e);
    }
}
