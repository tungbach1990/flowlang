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
    // Có `%z`/`%Z` thì parse kèm múi giờ; không thì hiểu là UTC.
    if fmt.contains("%z") || fmt.contains("%Z") || fmt.contains("%+") {
        if let Ok(at) = DateTime::parse_from_str(text.trim(), fmt) {
            return Ok(at.timestamp_millis());
        }
    }
    match NaiveDateTime::parse_from_str(text.trim(), fmt) {
        Ok(at) => Ok(at.and_utc().timestamp_millis()),
        Err(_) => Err(FlowError::new(
            "E4003",
            format!("time.parse: {text:?} không khớp định dạng {fmt:?}"),
        )),
    }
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
}
