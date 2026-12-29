//! Observability trên `wasm32` — cùng bề mặt API với bản đầy đủ nhưng **không span**.
//!
//! Lý do: bản thật dùng thread + `Instant` + đồng bộ, không có trên wasm. Codegen vẫn phát
//! `flow_core::obs::call_*`/`span` như mọi nền, nên các hàm ở đây phải tồn tại với đúng chữ ký
//! và chỉ gọi thẳng closure (không đo, không ghi stderr).

use crate::FlowResult;

/// Đánh dấu phạm vi (không làm gì trên wasm).
#[derive(Debug, Default)]
pub struct Guard;

/// Ngữ cảnh trace (không dùng trên wasm).
#[derive(Debug, Clone, Default)]
pub struct TraceCtx;

pub fn begin_trace(_kind: &'static str, _name: &'static str) -> bool {
    false
}

pub fn end_trace(_result: &FlowResult<()>) {}

pub fn current_ctx() -> Option<TraceCtx> {
    None
}

pub fn adopt(_ctx: &TraceCtx) {}

pub fn api_spans(_on: bool) {}

pub fn note_api(_key: &str, _value: impl AsRef<str>) {}

pub fn note_current(_key: &str, _value: impl AsRef<str>) {}

pub fn call_result<T>(_name: &'static str, body: impl FnOnce() -> FlowResult<T>) -> FlowResult<T> {
    body()
}

pub fn call_value<T>(_name: &'static str, body: impl FnOnce() -> T) -> T {
    body()
}

pub fn call_unit(_name: &'static str, body: impl FnOnce()) {
    body()
}

pub fn span(_name: &'static str) -> Guard {
    Guard
}

/// Dòng đã render (`log.*`, lifecycle): trên wasm không có observer thread, ghi thẳng ra
/// console nếu có, bỏ qua lỗi — cùng hợp đồng với `obs::emit_line` bản native.
pub fn emit_line(line: &str) {
    crate::io::print_line(line);
}

pub fn phase(_name: &'static str) -> Guard {
    Guard
}

pub fn end(_guard: Guard) {}

pub fn mark_aborted() {}

pub fn init(_program: &str) {}

pub fn shutdown(_deadline: std::time::Instant) {}

pub fn snapshot() -> Option<()> {
    None
}

pub fn recent_spans(_limit: usize) -> Vec<()> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn call_result_runs_the_closure_and_keeps_the_result() {
        let value = call_result("x", || crate::ok(7)).expect("ok");
        assert_eq!(value, 7);
        let error = call_result("x", || crate::err::<i32>("hỏng")).unwrap_err();
        assert_eq!(error.message, "hỏng");
    }
}
