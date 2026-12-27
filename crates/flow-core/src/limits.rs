//! Giới hạn lúc chạy `[limits]` (E3003).
//!
//! Binary nhúng key/value đã parse của `[limits]`/`[runtime]`; lần chạy đầu gọi
//! `init_limits_literal(...)`. Chưa init ⇒ không giới hạn. `flow build`/`flow check`
//! kiểm cú pháp `[limits]` trước khi nhúng (E5004). `init_limits(raw)` giữ cho embedder/test.

use std::sync::OnceLock;
use std::time::Duration;

/// Deadline drain mặc định của pha 6 (specs/runtime.md §8).
pub const DEFAULT_SHUTDOWN_TIMEOUT_MS: i64 = 10_000;
/// Kết nối keep-alive rảnh chờ request kế tiếp (specs/api-server.md §3).
pub const DEFAULT_KEEPALIVE_IDLE_MS: i64 = 30_000;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Limits {
    pub max_delete_entries: Option<i64>,
    pub dry_run_required: bool,
    /// `[runtime] max_concurrency` — trần cứng cho `parallel` (PLAN §4.4).
    pub max_concurrency: Option<i64>,
    /// `[runtime] shutdown_timeout` — deadline chung cho pha 6.
    pub shutdown_timeout_ms: Option<i64>,
    /// `[runtime] keepalive_idle` — thời gian giữ kết nối HTTP rảnh.
    pub keepalive_idle_ms: Option<i64>,
    /// `[runtime] max_workers` — trần số worker cho `thread.*` trên wasm.
    pub max_workers: Option<i64>,
}

impl Limits {
    /// Đọc các dòng `key = value`; key lạ/giá trị sai bị bỏ qua ở runtime —
    /// `flow check`/`flow build` đã chặn bằng E5004 trước khi tới đây.
    pub fn parse(raw: &str) -> Self {
        let mut limits = Limits::default();
        for line in raw.lines() {
            let line = crate::strip_inline_comment(line).trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim().trim_matches('"');
            let value = value.trim();
            apply_entry(&mut limits, key, value);
        }
        limits
    }
}

fn apply_entry(limits: &mut Limits, key: &str, value: &str) {
    match key {
        "max_delete_entries" => {
            if let Ok(number) = value.parse::<i64>() {
                limits.max_delete_entries = Some(number);
            }
        }
        "dry_run_required" => limits.dry_run_required = value == "true",
        "max_concurrency" => {
            if let Ok(number) = value.parse::<i64>() {
                limits.max_concurrency = Some(number);
            }
        }
        "shutdown_timeout" => {
            if let Some(ms) = parse_duration_ms(value) {
                limits.shutdown_timeout_ms = Some(ms);
            }
        }
        "max_workers" => {
            if let Ok(number) = value.parse::<i64>() {
                limits.max_workers = Some(number);
            }
        }
        "keepalive_idle" => {
            if let Some(ms) = parse_duration_ms(value) {
                limits.keepalive_idle_ms = Some(ms);
            }
        }
        _ => {}
    }
}

static LIMITS: OnceLock<Limits> = OnceLock::new();

fn set_limits(next: Limits) {
    if let Err(duplicate) = LIMITS.set(next) {
        debug_assert_eq!(
            LIMITS.get(),
            Some(&duplicate),
            "limits phải được khởi tạo một lần với cùng giá trị"
        );
    }
}

pub fn init_limits(raw: &str) {
    set_limits(Limits::parse(raw));
}

/// Nhận các cặp key/value đã parse từ compiler (`[runtime]` + `[limits]`).
pub fn init_limits_literal(entries: &[(&str, &str)]) {
    let mut limits = Limits::default();
    for (key, value) in entries {
        apply_entry(&mut limits, key, value);
    }
    set_limits(limits);
}

/// `None` = không giới hạn.
pub fn max_delete_entries() -> Option<i64> {
    LIMITS.get().and_then(|limits| limits.max_delete_entries)
}

/// `10s` → 10_000. Chỉ nhận đúng các suffix của duration literal trong ngôn ngữ.
fn parse_duration_ms(text: &str) -> Option<i64> {
    let text = text.trim().trim_matches('"');
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    let number: i64 = digits.parse().ok()?;
    let unit = &text[digits.len()..];
    let factor = match unit {
        "ms" => 1,
        "s" => 1_000,
        "m" => 60_000,
        "h" => 3_600_000,
        "d" => 86_400_000,
        _ => return None,
    };
    number.checked_mul(factor)
}

/// Deadline drain của pha 6; mặc định 10 giây.
pub fn shutdown_timeout() -> Duration {
    let ms = LIMITS
        .get()
        .and_then(|limits| limits.shutdown_timeout_ms)
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_SHUTDOWN_TIMEOUT_MS);
    Duration::from_millis(ms as u64)
}

pub fn dry_run_required() -> bool {
    LIMITS.get().is_some_and(|limits| limits.dry_run_required)
}

/// Thời gian giữ một kết nối HTTP keep-alive đang rảnh; mặc định 30 giây.
pub fn keepalive_idle() -> Duration {
    let ms = LIMITS
        .get()
        .and_then(|limits| limits.keepalive_idle_ms)
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_KEEPALIVE_IDLE_MS);
    Duration::from_millis(ms as u64)
}

/// Trần số worker cho `thread.*`; `0` = chưa khai báo (dùng mặc định của nền).
pub fn max_workers() -> i64 {
    LIMITS
        .get()
        .and_then(|limits| limits.max_workers)
        .filter(|value| *value > 0)
        .unwrap_or(0)
}

/// Trần cứng cho `parallel`; `i64::MAX` khi không khai báo.
pub fn max_concurrency() -> i64 {
    LIMITS
        .get()
        .and_then(|limits| limits.max_concurrency)
        .filter(|value| *value > 0)
        .unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_reads_known_keys_and_ignores_noise() {
        let limits = Limits::parse(
            "# comment\nmax_delete_entries = 5 # inline\ndry_run_required = true # inline\nmax_concurrency = 4\nunknown = 1\n",
        );
        assert_eq!(limits.max_delete_entries, Some(5));
        assert!(limits.dry_run_required);
        assert_eq!(limits.max_concurrency, Some(4));

        let empty = Limits::parse("");
        assert_eq!(empty, Limits::default());
        assert!(!empty.dry_run_required);
    }

    #[test]
    fn parse_reads_keepalive_idle() {
        let limits = Limits::parse("keepalive_idle = \"45s\"\nshutdown_timeout = \"5s\"\n");
        assert_eq!(limits.keepalive_idle_ms, Some(45_000));
        assert_eq!(limits.shutdown_timeout_ms, Some(5_000));
        assert_eq!(
            Limits::parse("keepalive_idle = 30\n").keepalive_idle_ms,
            None
        );
    }
}
