//! Runtime của Flow: lỗi có cấu trúc, các constructor `ok`/`err`/`some`/`none`,
//! runtime lifecycle/cancellation/service, capability grants, observability và
//! các kiểu core (`bytes`, `json`, `math`, `parallel`…) mà codegen sinh ra gọi.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
// Lý do: panic trong thư viện là lỗi của thư viện, không phải của người dùng.
// Chỗ nào buộc phải panic thì ghi `#[allow(clippy::expect_used)]` + giải thích ngay đó.
use std::fmt;

pub mod alloc;
#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod alloc_cache;
pub mod bytes;
pub mod core;
pub mod cpu;
pub mod encoding;
pub mod flow_string;
mod flow_string_arc;
pub use flow_string::{concat, show, FlowString};
pub mod grants;
pub mod hot;
pub mod io;
pub mod io_target;
#[cfg(not(target_arch = "wasm32"))]
pub mod jobs;
#[cfg(target_arch = "wasm32")]
#[path = "jobs_wasm.rs"]
pub mod jobs;
pub mod limits;
/// math.* — vector 3 và ma trận 4×4 (column-major) cho game 3D.
pub mod math;
#[cfg(not(target_arch = "wasm32"))]
pub mod obs;
#[cfg(target_arch = "wasm32")]
#[path = "obs_wasm.rs"]
pub mod obs;
pub mod parallel;
#[cfg(not(target_arch = "wasm32"))]
pub mod property;
#[cfg(not(target_arch = "wasm32"))]
pub mod runtime;
#[cfg(target_arch = "wasm32")]
#[path = "runtime_wasm.rs"]
pub mod runtime;
#[cfg(feature = "cron")]
pub mod schedule;
pub mod shared;
#[cfg(feature = "time")]
pub mod time;

/// Bỏ comment `# …` ngoài chuỗi (TOML cho phép comment cuối dòng); runtime đọc text manifest
/// thô do codegen nhúng nên phải khớp parser lúc build.
pub(crate) fn strip_inline_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_string && ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_string = !in_string;
            continue;
        }
        if ch == '#' && !in_string {
            return line[..index].trim_end();
        }
    }
    line.trim_end()
}

/// Lỗi runtime có mã ổn định. Mã nằm trong `specs/errors.md` (E4xxx/E3xxx).
#[derive(Debug, Clone)]
pub struct FlowError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
    pub operation: String,
    pub context: Vec<(String, String)>,
}

impl FlowError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            retryable: false,
            operation: String::new(),
            context: Vec::new(),
        }
    }
}

impl fmt::Display for FlowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for FlowError {}

pub type FlowResult<T> = Result<T, FlowError>;

pub fn ok<T>(value: T) -> FlowResult<T> {
    Ok(value)
}

pub fn err<T>(message: impl Into<String>) -> FlowResult<T> {
    Err(FlowError::new("E4001", message))
}

pub fn some<T>(value: T) -> Option<T> {
    Some(value)
}

pub fn none<T>() -> Option<T> {
    None
}

/// Thân `try` là closure, nên `return`/`break`/`continue` trong thân trả giá trị này ra ngoài để code sinh ra
/// làm tiếp ở đúng chỗ. `N`/`J` là `Infallible` khi thân không bao giờ chạy hết / không có `break`, `continue`.
pub enum TryExit<R, N, J> {
    Next(N),
    Return(R),
    Break(J),
    Continue(J),
}

/// Dừng chương trình với lỗi do script chọn (exit code 1).
/// Dùng cho `fail(message)`; không trả về và không statement nào sau đó được chạy
/// (specs/runtime.md §6).
pub fn fail<T>(message: impl Into<String>) -> T {
    runtime::fatal_fail(message.into())
}

/// `now()` — mili giây từ Unix epoch UTC (kiểu `datetime` trong spec).
pub fn now_millis() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};

    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

pub fn to_int(text: &str) -> FlowResult<i64> {
    text.trim()
        .parse::<i64>()
        .map_err(|e| FlowError::new("E4005", format!("không parse được int từ {text:?}: {e}")))
}

pub fn to_float(text: &str) -> FlowResult<f64> {
    text.trim()
        .parse::<f64>()
        .map_err(|e| FlowError::new("E4005", format!("không parse được float từ {text:?}: {e}")))
}

/// Chuỗi con theo scalar Unicode; khớp `str.substring` trong registry.
pub fn substring(text: &str, start: usize, end: usize) -> FlowResult<FlowString> {
    // Chữ ASCII thì vị trí ký tự là vị trí byte: không phải đếm từng ký tự.
    let ascii = text.is_ascii();
    let count = if ascii {
        text.len()
    } else {
        text.chars().count()
    };
    if start > end || end > count {
        return Err(FlowError::new(
            "E4005",
            format!("substring {start}..{end} vượt độ dài {count}"),
        ));
    }
    if ascii {
        return Ok(FlowString::new(&text[start..end]));
    }
    let mut places = text
        .char_indices()
        .map(|(at, _)| at)
        .chain(std::iter::once(text.len()));
    let from = places.nth(start).unwrap_or(text.len());
    let to = match end - start {
        0 => from,
        count => places.nth(count - 1).unwrap_or(text.len()),
    };
    Ok(FlowString::new(&text[from..to]))
}

pub fn to_bool(text: &str) -> FlowResult<bool> {
    match text.trim() {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(FlowError::new(
            "E4005",
            format!("bool phải là \"true\"/\"false\", thấy {other:?}"),
        )),
    }
}

/// Ghi một dòng log JSON ra stderr (module `log`).
pub fn log_event(level: &str, message: &str, fields: &std::collections::BTreeMap<String, String>) {
    let mut line = format!(
        "{{\"level\":{},\"message\":{}",
        json_string(level),
        json_string(message)
    );
    for (key, value) in fields {
        line.push_str(&format!(",{}:{}", json_string(key), json_string(value)));
    }
    line.push('}');
    // Qua hàng đợi của observer: main thread không được chặn (stderr là pipe không ai
    // đọc) và không được panic (GUI không console) vì một dòng log.
    crate::obs::emit_line(&line);
}

/// Escape một chuỗi thành JSON string literal (dùng chung cho log JSON).
pub(crate) fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn err_uses_stable_code() {
        let e: FlowResult<()> = err("boom");
        assert_eq!(e.unwrap_err().code, "E4001");
    }

    #[test]
    fn ok_wraps_value() {
        assert_eq!(ok(7).unwrap(), 7);
    }
}
