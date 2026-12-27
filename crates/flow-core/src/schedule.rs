//! Lịch chạy cho `job ... cron` (feature `cron`).
//!
//! Cron 5 field, múi giờ UTC (specs/language.md §6). Codegen gọi `cron_delay`
//! mỗi vòng để biết ngủ bao lâu tới lần chạy kế tiếp.

use crate::{FlowError, FlowResult};
use std::str::FromStr;
use std::time::Duration;

/// Thời gian từ bây giờ tới lần khớp cron kế tiếp.
pub fn cron_delay(expression: &str) -> FlowResult<Duration> {
    let cron = croner::Cron::from_str(expression)
        .map_err(|e| FlowError::new("E4005", format!("cron {expression:?} không hợp lệ: {e}")))?;

    let now = chrono::Utc::now();
    let next = cron.find_next_occurrence(&now, false).map_err(|e| {
        FlowError::new(
            "E4005",
            format!("cron {expression:?}: không tính được lần chạy kế tiếp: {e}"),
        )
    })?;

    let millis = (next - now).num_milliseconds().max(0) as u64;
    Ok(Duration::from_millis(millis))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cron_delay_is_within_a_day_for_daily_expression() {
        let delay = cron_delay("0 2 * * *").expect("cron hợp lệ");
        assert!(delay <= Duration::from_secs(24 * 60 * 60), "{delay:?}");
        assert!(delay > Duration::ZERO, "{delay:?}");
    }

    #[test]
    fn invalid_cron_is_e4005() {
        let err = cron_delay("không phải cron").unwrap_err();
        assert_eq!(err.code, "E4005");
    }
}
