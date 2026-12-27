//! `jobs` trên `wasm32` — chỉ giữ **kiểu dữ liệu** để codegen biên dịch được; không có
//! scheduler vì trình duyệt không có thread nền. Dùng `job` trên wasm ⇒ `E2015` lúc chạy
//! (xem `register`) và game dùng `web.loop`.

use std::time::Duration;

use crate::FlowResult;

/// Lịch chạy của job (giữ đúng hình dạng của bản native).
#[derive(Debug, Clone)]
pub enum JobSchedule {
    Every(Duration),
    Cron(String),
}

/// Mô tả job do codegen sinh ra.
pub struct JobSpec {
    pub name: &'static str,
    pub schedule: JobSchedule,
    pub run: fn() -> FlowResult<()>,
}

/// Thống kê job (trên wasm luôn rỗng).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JobStats {
    pub runs: u64,
    pub errors: u64,
    pub missed: u64,
}

/// Trên wasm không có scheduler: gọi hàm này chỉ để giữ chữ ký.
pub fn spawn_all(_specs: Vec<JobSpec>) -> FlowResult<()> {
    Err(crate::FlowError::new(
        "E2015",
        "job: không hỗ trợ trên wasm (không có thread nền) — dùng web.loop",
    ))
}

/// Đăng ký toàn bộ job trước statement top-level; chỉ chạy sau `ready()`.
/// Trên wasm luôn trả `E2015` (không có thread/tiến trình nền).
pub fn register(_specs: Vec<JobSpec>) -> FlowResult<()> {
    Err(crate::FlowError::new(
        "E2015",
        "job: không hỗ trợ trên wasm (không có thread/tiến trình nền)",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jobs_are_reported_unsupported() {
        let error = register(Vec::new()).unwrap_err();
        assert_eq!(error.code, "E2015");
    }
}
