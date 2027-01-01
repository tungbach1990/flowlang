//! Runtime trên `wasm32` — bản tối giản, không thread, không supervise.
//!
//! Trình duyệt chạy một event loop duy nhất; `job`, service, shutdown đều không có nghĩa ở đây.
//! Mọi hàm giữ **đúng chữ ký** để codegen phát giống nền khác, nhưng hành vi là no-op hoặc lỗi
//! rõ ràng (`E2015`) thay vì treo im lặng.

use std::time::Duration;

use crate::{FlowError, FlowResult};

pub const RUNTIME_CONTRACT_VERSION: u32 = 14;
pub const EXIT_OK: i32 = 0;
pub const EXIT_FAILURE: i32 = 1;
pub const EXIT_FORCED: i32 = 2;
pub const STARTUP_BUDGET: Duration = Duration::from_secs(10);

fn unsupported(what: &str) -> FlowError {
    FlowError::new(
        "E2015",
        format!("{what}: không hỗ trợ trên wasm (không có thread/tiến trình nền)"),
    )
}

pub fn init(_program: &str) {
    install_panic_hook();
}

/// Thông điệp panic gần nhất (rỗng nếu chưa có).
///
/// Trên wasm, panic thành **trap**: thông điệp gốc biến mất, JS chỉ thấy "unreachable".
/// Hook giữ lại câu của Flow để worker báo đúng lỗi nào.
pub fn last_panic() -> String {
    LAST_PANIC.with(|slot| slot.borrow().clone().unwrap_or_default())
}

thread_local! {
    static LAST_PANIC: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    static HOOK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Cài hook một lần. Worker không chạy `main()` nên phải gọi cả ở lối vào worker.
pub fn install_panic_hook() {
    if HOOK.with(|flag| flag.replace(true)) {
        return;
    }
    std::panic::set_hook(Box::new(|info| {
        let message = match info.payload().downcast_ref::<&str>() {
            Some(text) => (*text).to_string(),
            None => match info.payload().downcast_ref::<String>() {
                Some(text) => text.clone(),
                None => "panic không rõ thông điệp".to_string(),
            },
        };
        LAST_PANIC.with(|slot| *slot.borrow_mut() = Some(message.clone()));
        web_sys::console::error_1(&format!("flow: {message}").into());
    }));
}

pub fn begin_app() {}

pub fn ready() -> FlowResult<()> {
    Ok(())
}

pub fn supervise() -> FlowResult<()> {
    Ok(())
}

pub fn finalize(result: FlowResult<()>) -> i32 {
    match result {
        Ok(()) => EXIT_OK,
        Err(_) => EXIT_FAILURE,
    }
}

pub fn from_panic(_payload: Box<dyn std::any::Any + Send>) -> FlowResult<()> {
    Err(unsupported("chương trình panic"))
}

pub fn checkpoint() {}

/// Checkpoint ở đầu vòng lặp và đầu thân hàm; wasm không có tín hiệu dừng và chưa đo stack nên cả hai rỗng.
#[inline(always)]
pub fn tick() {}

#[inline(always)]
pub fn enter() {}

/// Như bản native, nhưng wasm chưa đo stack nên không giữ gì.
pub struct StackCache;

impl StackCache {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self
    }

    #[inline(always)]
    pub fn enter(&self) -> bool {
        false
    }
}

pub fn stack_fault() {}

/// Như bản native; wasm panic thành trap nên không có nơi nào bắt lại để hỏi dòng.
pub type LineMap = (&'static str, u32, &'static str);

pub fn fault_line(_maps: &[LineMap]) -> Option<u32> {
    None
}

/// Wasm không có thread stack lớn: chạy thẳng `f` (trần stack chưa đo trên wasm, `specs/runtime.md`).
pub fn run_large_stack<F, R>(f: F) -> R
where
    F: FnOnce() -> R,
{
    f()
}

/// Wasm chưa đo stack nên trần không có tác dụng; giữ cùng API với bản native.
pub fn set_stack_budget(_bytes: usize) {}

pub fn cancelled() -> bool {
    false
}

pub fn request_shutdown(_reason: &str) {}

pub fn sleep_interruptible(_duration: Duration) {
    // Không chặn được event loop; game dùng `web.loop` + dt.
}

pub fn fatal_fail(message: String) -> ! {
    panic!("{message}");
}

pub fn phase_name() -> &'static str {
    "running"
}

pub fn ready_state() -> bool {
    true
}

pub fn failed_state() -> bool {
    false
}

pub fn heartbeat_age_ms() -> i64 {
    0
}

pub fn jobs_snapshot() -> Vec<(String, u64, u64, u64)> {
    Vec::new()
}

pub fn services_snapshot() -> Vec<(String, String, bool)> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finalize_maps_result_to_exit_code() {
        assert_eq!(finalize(Ok(())), EXIT_OK);
        assert_eq!(finalize(Err(unsupported("x"))), EXIT_FAILURE);
    }
}
/// Trên wasm không có `process::exit`: chỉ panic nếu mã khác 0 (để JS bắt được), còn mã 0 thì
/// trả về bình thường — `__flow_start()` kết thúc, event loop của trình duyệt tiếp tục.
pub fn finish(code: i32) {
    if code != EXIT_OK {
        panic!("flow: chương trình kết thúc với mã {code}");
    }
}
