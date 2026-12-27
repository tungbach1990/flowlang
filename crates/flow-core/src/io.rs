//! Xuất văn bản ra ngoài — chỗ duy nhất codegen gọi cho `print`.
//!
//! Trên nền host là stdout; trên wasm stdout không tồn tại nên đi qua `console.log`.

/// In một dòng.
pub fn print_line(text: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        println!("{text}");
    }
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::console::log_1(&text.into());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn print_line_accepts_any_text() {
        // Không assert stdout (bị nuốt trong test runner); chỉ kiểm không panic.
        super::print_line("flow-io-test");
    }
}
