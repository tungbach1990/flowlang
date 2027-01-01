//! `time.*` — đổi `datetime` (mili giây Unix UTC) sang/from chuỗi.
//!
//! Chỉ UTC, không múi giờ địa phương: job chạy trên server nhiều nơi cần một mốc thống nhất.
//! Định dạng dùng cú pháp `strftime` của `chrono` (`%Y %m %d %H %M %S %z %s %%`).

use crate::{FlowError, FlowResult};

#[cfg(feature = "time")]
pub fn format(millis: i64, fmt: &str) -> String {
    use chrono::format::{Item, StrftimeItems};
    use chrono::{DateTime, Utc};
    // Mẫu sai làm `Display` của chrono trả lỗi và `to_string` panic với câu không nói gì về mẫu.
    // API trả `string` nên không có đường `err`: dừng bằng lỗi fatal có mã (như E4005 của tràn stack).
    if StrftimeItems::new(fmt).any(|item| matches!(item, Item::Error)) {
        panic!("E4005: time.format: mẫu {fmt:?} không phải strftime hợp lệ");
    }
    match DateTime::<Utc>::from_timestamp_millis(millis) {
        Some(at) => at.format(fmt).to_string(),
        // Ngoài khoảng biểu diễn: trả chuỗi rỗng thay vì panic — observability/format không
        // được làm hỏng chương trình.
        None => String::new(),
    }
}

#[cfg(feature = "time")]
pub fn parse(text: &str, fmt: &str) -> FlowResult<i64> {
    use chrono::{DateTime, NaiveDateTime};
    let trimmed = text.trim();
    // Có `%z`/`%Z` thì parse kèm múi giờ; không thì hiểu là UTC.
    if fmt.contains("%z") || fmt.contains("%Z") || fmt.contains("%+") {
        if let Ok(at) = DateTime::parse_from_str(trimmed, fmt) {
            return Ok(at.timestamp_millis());
        }
    }
    if let Ok(at) = NaiveDateTime::parse_from_str(trimmed, fmt) {
        return Ok(at.and_utc().timestamp_millis());
    }
    if let Some(ms) = parse_date_only(trimmed, fmt) {
        return Ok(ms);
    }
    Err(FlowError::new(
        "E4003",
        format!("time.parse: {text:?} không khớp định dạng {fmt:?}"),
    ))
}

/// Định dạng chỉ có ngày → 00:00 UTC. Có bất kỳ trường giờ nào thì trả `None`: thiếu phút hay dư `%p` là lỗi của người
/// viết, không được lặng lẽ thành nửa đêm (`NaiveDate::parse_from_str` bỏ qua các trường đó nên không dùng).
#[cfg(feature = "time")]
fn parse_date_only(text: &str, fmt: &str) -> Option<i64> {
    use chrono::format::{parse, Parsed, StrftimeItems};
    let mut parsed = Parsed::new();
    parse(&mut parsed, text, StrftimeItems::new(fmt)).ok()?;
    let has_time = parsed.hour_div_12().is_some()
        || parsed.hour_mod_12().is_some()
        || parsed.minute().is_some()
        || parsed.second().is_some()
        || parsed.nanosecond().is_some()
        || parsed.timestamp().is_some()
        || parsed.offset().is_some();
    if has_time {
        return None;
    }
    let date = parsed.to_naive_date().ok()?;
    Some(
        date.and_time(chrono::NaiveTime::MIN)
            .and_utc()
            .timestamp_millis(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_utc() {
        // 2026-12-06T00:00:00Z
        assert_eq!(format(1_796_515_200_000, "%Y-%m-%d"), "2026-12-06");
        assert_eq!(format(1_796_515_200_000, "%H:%M:%S"), "00:00:00");
    }

    #[test]
    fn bad_format_is_fatal_e4005() {
        let payload = std::panic::catch_unwind(|| format(0, "%Q")).unwrap_err();
        let message = payload.downcast_ref::<String>().expect("message");
        assert!(message.starts_with("E4005: time.format"), "{message}");
    }

    #[test]
    fn round_trips_through_parse() {
        let text = format(1_796_515_200_000, "%Y-%m-%d %H:%M:%S");
        assert_eq!(
            parse(&text, "%Y-%m-%d %H:%M:%S").expect("parse"),
            1_796_515_200_000
        );
    }

    #[test]
    fn parse_rejects_bad_input_with_e4003() {
        let error = parse("không phải ngày", "%Y-%m-%d").unwrap_err();
        assert_eq!(error.code, "E4003");
    }

    #[test]
    fn date_only_format_is_midnight_utc() {
        for (text, fmt) in [
            ("2026-12-06", "%Y-%m-%d"),
            (" 2026-12-06 ", "%Y-%m-%d"),
            ("06/12/2026", "%d/%m/%Y"),
            ("2026-340", "%Y-%j"),
        ] {
            assert_eq!(
                parse(text, fmt).expect(fmt),
                1_796_515_200_000,
                "{text} {fmt}"
            );
        }
        assert_eq!(parse("1969-12-31", "%Y-%m-%d").expect("parse"), -86_400_000);
    }

    #[test]
    fn partial_time_or_partial_date_stays_e4003() {
        for (text, fmt) in [
            ("2026-12-06 09", "%Y-%m-%d %H"),
            ("2026-12-06 PM", "%Y-%m-%d %p"),
            ("2026-12-06 +0700", "%Y-%m-%d %z"),
            ("2026-12-06 09:30", "%Y-%m-%d"),
            ("2026-02-30", "%Y-%m-%d"),
            ("2026-12", "%Y-%m"),
            ("09:30", "%H:%M"),
            ("", "%Y-%m-%d"),
            ("2026-12-06", "%Q"),
        ] {
            assert_eq!(
                parse(text, fmt).expect_err(fmt).code,
                "E4003",
                "{text} {fmt}"
            );
        }
    }
}
