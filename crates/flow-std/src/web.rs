//! `web.*` — canvas, vòng lặp frame, phím/chuột. Chỉ có trên nền wasm.
//!
//! Vòng lặp **không chặn**: `web.loop` lưu state + handler rồi trả về ngay; trình duyệt gọi
//! `__flow_loop_frame(dt)` mỗi frame qua `requestAnimationFrame`. Nhờ vậy main thread vẫn xử lý
//! được event, timer và worker.
//!
//! State được **move** vào handler và move ra: giữa hai frame chỉ có đúng một bản, không clone,
//! không biến global trong chương trình Flow.

use flow_core::{FlowError, FlowResult};

/// Handler của một frame: nhận state và `dt`, trả state mới.
pub type FrameHandler<T> = fn(T, f64) -> FlowResult<T>;

/// Closure của vòng lặp đang chạy (giữ state giữa hai frame).
#[cfg(target_arch = "wasm32")]
type FrameSlot = Box<dyn FnMut(f64) -> FlowResult<()>>;

/// Số byte của chữ cái đầu `text`, gồm mọi dấu rời theo sau (Unicode dạng tổ hợp: `O` + U+0302 + U+0300 là một chữ `Ồ`).
/// 0 khi chuỗi rỗng.
#[cfg(any(test, target_arch = "wasm32"))]
fn letter_len(text: &str) -> usize {
    let is_mark = |ch: char| {
        matches!(ch, '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}'
            | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}')
    };
    let Some(first) = text.chars().next().map(char::len_utf8) else {
        return 0;
    };
    text[first..]
        .find(|next: char| !is_mark(next))
        .map_or(text.len(), |marks| first + marks)
}

/// Tách `"#rgb"`, `"#rrggbb"`, `"#rrggbbaa"` thành bốn kênh 0..1.
pub(crate) fn parse_color(color: &str) -> FlowResult<(f64, f64, f64, f64)> {
    let text = color.trim();
    let Some(hex) = text.strip_prefix('#') else {
        return Err(FlowError::new(
            "E4005",
            format!("màu '{color}' không hợp lệ; dùng \"#rgb\", \"#rrggbb\" hoặc \"#rrggbbaa\""),
        ));
    };
    let digits: Vec<u8> = hex
        .chars()
        .map(|c| c.to_digit(16).map(|d| d as u8))
        .collect::<Option<Vec<u8>>>()
        .unwrap_or_default();
    let byte = |pair: &[u8]| (pair[0] * 16 + pair[1]) as f64 / 255.0;
    match digits.len() {
        3 => Ok((
            (digits[0] * 16 + digits[0]) as f64 / 255.0,
            (digits[1] * 16 + digits[1]) as f64 / 255.0,
            (digits[2] * 16 + digits[2]) as f64 / 255.0,
            1.0,
        )),
        6 => Ok((
            byte(&digits[0..2]),
            byte(&digits[2..4]),
            byte(&digits[4..6]),
            1.0,
        )),
        8 => Ok((
            byte(&digits[0..2]),
            byte(&digits[2..4]),
            byte(&digits[4..6]),
            byte(&digits[6..8]),
        )),
        _ => Err(FlowError::new(
            "E4005",
            format!("màu '{color}' không hợp lệ; dùng \"#rgb\", \"#rrggbb\" hoặc \"#rrggbbaa\""),
        )),
    }
}

// ---------------------------------------------------------------- host: không có web
#[cfg(not(target_arch = "wasm32"))]
mod host {
    use super::*;

    fn off_platform() -> FlowError {
        FlowError::new(
            "E2015",
            "web.*: chỉ có trên wasm — nền này dùng `gui` (Windows) hoặc API riêng của nền",
        )
    }

    pub fn width() -> i64 {
        0
    }
    pub fn height() -> i64 {
        0
    }
    pub fn clear(color: &str) -> FlowResult<()> {
        // Màu sai là E4005 trên mọi nền; hết lỗi tham số mới báo nền không hỗ trợ.
        parse_color(color)?;
        Err(off_platform())
    }
    pub fn key(_name: &str) -> bool {
        false
    }
    pub fn pressed(_name: &str) -> bool {
        false
    }
    pub fn mouse_x() -> f64 {
        0.0
    }
    pub fn mouse_y() -> f64 {
        0.0
    }
    pub fn mouse_down(_button: &str) -> bool {
        false
    }
    pub fn clicked(_button: &str) -> bool {
        false
    }
    pub fn double_clicked() -> bool {
        false
    }
    pub fn wheel() -> f64 {
        0.0
    }
    #[allow(clippy::too_many_arguments)]
    pub fn text_field(
        _id: &str,
        _value: &str,
        _x: f64,
        _y: f64,
        _width: f64,
        _size: f64,
        _color: &str,
        _max: i64,
        _secret: bool,
    ) -> FlowResult<String> {
        Err(off_platform())
    }
    pub fn focus(_id: &str) {}
    pub fn focused(_id: &str) -> bool {
        false
    }
    pub fn file_open(_path: &str) -> FlowResult<i64> {
        Err(off_platform())
    }
    pub fn file_text(_file: i64) -> FlowResult<Option<String>> {
        Err(off_platform())
    }
    pub fn file_bytes(_file: i64) -> FlowResult<Option<Vec<u8>>> {
        Err(off_platform())
    }
    pub fn r#loop<T: 'static>(_state: T, _update: FrameHandler<T>) -> FlowResult<()> {
        Err(off_platform())
    }
    pub fn rect(_x: f64, _y: f64, _w: f64, _h: f64, _color: &str) -> FlowResult<()> {
        Err(off_platform())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sprite(
        _image: i64,
        _x: f64,
        _y: f64,
        _frame: i64,
        _scale: f64,
        _rotate: f64,
        _alpha: f64,
        _flip: bool,
    ) -> FlowResult<()> {
        Err(off_platform())
    }

    pub fn text(_text: &str, _x: f64, _y: f64, _size: f64, _color: &str) -> FlowResult<()> {
        Err(off_platform())
    }

    pub fn image(_path: &str, _cols: i64, _rows: i64, _own: bool) -> FlowResult<i64> {
        Err(off_platform())
    }

    pub fn free_image(_image: i64) -> FlowResult<()> {
        Err(off_platform())
    }

    pub fn loaded() -> bool {
        false
    }

    pub fn sound(_path: &str) -> FlowResult<i64> {
        Err(off_platform())
    }

    pub fn play(_sound: i64, _volume: f64, _repeat: bool) -> FlowResult<()> {
        Err(off_platform())
    }

    pub fn save(_key: &str, _value: &str) -> FlowResult<()> {
        Err(off_platform())
    }

    pub fn load(_key: &str) -> Option<String> {
        None
    }
    pub fn ws_open(_url: &str) -> FlowResult<i64> {
        Err(off_platform())
    }

    pub fn ws_state(_socket: i64) -> String {
        "closed".to_string()
    }

    pub fn ws_send(_socket: i64, _message: &str) -> FlowResult<()> {
        Err(off_platform())
    }

    pub fn ws_send_bytes(_socket: i64, _data: &[u8]) -> FlowResult<()> {
        Err(off_platform())
    }

    pub fn ws_next(_socket: i64) -> Option<String> {
        None
    }

    pub fn ws_next_bytes(_socket: i64) -> Option<Vec<u8>> {
        None
    }

    pub fn ws_close(_socket: i64) {}
    /// Khung hình không tồn tại trên host.
    pub fn frame(_dt: f64) -> FlowResult<()> {
        Err(off_platform())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use host::*;

// ---------------------------------------------------------------- wasm

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::*;
    use std::cell::RefCell;

    // JS đã bắt phím/chuột và vẽ canvas; Rust chỉ đọc snapshot và màu đã tách kênh.
    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = __flowWebSize)]
        fn js_size() -> Vec<f64>;
        #[wasm_bindgen(js_name = __flowWebClear)]
        fn js_clear(red: f64, green: f64, blue: f64, alpha: f64);
        #[wasm_bindgen(js_name = __flowWebKey)]
        fn js_key(name: &str) -> bool;
        #[wasm_bindgen(js_name = __flowWebPressed)]
        fn js_pressed(name: &str) -> bool;
        #[wasm_bindgen(js_name = __flowWebMouse)]
        fn js_mouse() -> Vec<f64>;
        /// `[bit nút vừa bấm, bấm hai lần, bánh xe]` của frame này.
        #[wasm_bindgen(js_name = __flowWebEdge)]
        fn js_edge() -> Vec<f64>;
        #[wasm_bindgen(js_name = __flowWebStartLoop)]
        fn js_start_loop();
    }

    thread_local! {
        /// Handler của frame hiện tại. `None` = chưa gọi `web.loop` hoặc vòng lặp đã dừng.
        static FRAME: RefCell<Option<FrameSlot>> =
            const { RefCell::new(None) };
    }

    pub fn width() -> i64 {
        js_size().first().copied().unwrap_or(0.0) as i64
    }

    pub fn height() -> i64 {
        js_size().get(1).copied().unwrap_or(0.0) as i64
    }

    pub fn clear(color: &str) -> FlowResult<()> {
        let (red, green, blue, alpha) = parse_color(color)?;
        js_clear(red, green, blue, alpha);
        Ok(())
    }

    pub fn key(name: &str) -> bool {
        js_key(name)
    }

    pub fn pressed(name: &str) -> bool {
        js_pressed(name)
    }

    pub fn mouse_x() -> f64 {
        js_mouse().first().copied().unwrap_or(0.0)
    }

    pub fn mouse_y() -> f64 {
        js_mouse().get(1).copied().unwrap_or(0.0)
    }

    /// Bit của nút trong `PointerEvent.buttons`. API trả `bool` nên tên sai phải dừng hẳn, không lặng lẽ `false`.
    fn button_bit(operation: &str, button: &str) -> u32 {
        match button.to_ascii_lowercase().as_str() {
            "left" => 1,
            "right" => 2,
            "middle" => 4,
            other => flow_core::runtime::fatal_fail(format!(
                "{operation}: button phải là left/right/middle, thấy {other:?}"
            )),
        }
    }

    pub fn mouse_down(button: &str) -> bool {
        let held = js_mouse().get(2).copied().unwrap_or(0.0) as u32;
        held & button_bit("web.mouse_down", button) != 0
    }

    /// Vừa bấm/nhấn một lần trong frame này (edge-triggered).
    pub fn clicked(button: &str) -> bool {
        let clicked = js_edge().first().copied().unwrap_or(0.0) as u32;
        clicked & button_bit("web.clicked", button) != 0
    }

    pub fn double_clicked() -> bool {
        js_edge().get(1).copied().unwrap_or(0.0) != 0.0
    }

    pub fn wheel() -> f64 {
        js_edge().get(2).copied().unwrap_or(0.0)
    }

    // ------------------------------------------------------------ ô nhập chữ

    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = __flowWebField)]
        #[allow(clippy::too_many_arguments)]
        fn js_field(
            id: &str,
            value: &str,
            x: f64,
            y: f64,
            width: f64,
            size: f64,
            color: &str,
            max: f64,
            secret: bool,
        ) -> String;
        #[wasm_bindgen(js_name = __flowWebFocus)]
        fn js_focus(id: &str);
        #[wasm_bindgen(js_name = __flowWebFocused)]
        fn js_focused(id: &str) -> bool;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text_field(
        id: &str,
        value: &str,
        x: f64,
        y: f64,
        width: f64,
        size: f64,
        color: &str,
        max: i64,
        secret: bool,
    ) -> FlowResult<String> {
        parse_color(color)?;
        let bad = |reason: String| FlowError::new("E4005", format!("web.text_field: {reason}"));
        if id.is_empty() {
            return Err(bad("id rỗng".to_string()));
        }
        if !(1..=100_000).contains(&max) {
            return Err(bad(format!("max phải trong 1..100000, thấy {max}")));
        }
        if ![x, y, width, size].iter().all(|n| n.is_finite()) || width <= 0.0 || size <= 0.0 {
            return Err(bad("vị trí và cỡ phải là số dương hữu hạn".to_string()));
        }
        Ok(js_field(
            id, value, x, y, width, size, color, max as f64, secret,
        ))
    }

    pub fn focus(id: &str) {
        js_focus(id);
    }

    pub fn focused(id: &str) -> bool {
        js_focused(id)
    }

    // ------------------------------------------------------------ file

    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        /// `[khoá quyền, URL chuẩn hoá]`; rỗng khi không phải đường dẫn hay URL http(s).
        #[wasm_bindgen(js_name = __flowWebFileResolve)]
        fn js_file_resolve(path: &str) -> Vec<String>;
        #[wasm_bindgen(js_name = __flowWebFileOpen)]
        fn js_file_open(url: &str) -> f64;
        /// `[trạng thái, chữ hoặc lý do lỗi]`; chữ chỉ lấy được một lần.
        #[wasm_bindgen(js_name = __flowWebFileText)]
        fn js_file_text(id: f64) -> Vec<String>;
        /// `[trạng thái, lý do lỗi]`, không lấy nội dung.
        #[wasm_bindgen(js_name = __flowWebFileState)]
        fn js_file_state(id: f64) -> Vec<String>;
        /// Lấy nội dung (một lần); chỉ gọi khi trạng thái là `ready`.
        #[wasm_bindgen(js_name = __flowWebFileBytes)]
        fn js_file_bytes(id: f64) -> Vec<u8>;
    }

    fn need_http(key: &str) -> FlowResult<()> {
        if flow_core::grants::allows("network.http", key) {
            return Ok(());
        }
        Err(FlowError::new(
            "E3002",
            format!("network.http: '{key}' ngoài scope được cấp trong Flow.toml"),
        ))
    }

    fn resolve(what: &str, path: &str) -> FlowResult<(String, String)> {
        match <[String; 2]>::try_from(js_file_resolve(path)) {
            Ok([key, target]) => Ok((key, target)),
            Err(_) => Err(FlowError::new(
                "E4005",
                format!("{what}: '{path}' không phải đường dẫn hay URL http(s)"),
            )),
        }
    }

    /// Bắt đầu tải rồi trả về ngay. Quyền xét trên URL trình duyệt đã chuẩn hoá, như `ws_open`.
    pub fn file_open(path: &str) -> FlowResult<i64> {
        let (key, target) = resolve("web.file_open", path)?;
        need_http(&key)?;
        Ok(js_file_open(&target) as i64)
    }

    /// URL để tải ảnh của `gfx.texture`. Ảnh của chính trang và `data:image/…` đi theo quyền vẽ; máy chủ khác là gọi mạng
    /// ra ngoài nên phải có `network.http`.
    pub(crate) fn image_url(what: &str, path: &str) -> FlowResult<String> {
        if path.starts_with("data:image/") {
            return Ok(path.to_string());
        }
        let (key, target) = resolve(what, path)?;
        if !key.starts_with("self/") {
            need_http(&key)?;
        }
        Ok(target)
    }

    /// `true` = tải xong, `false` = chưa; hỏng hoặc đã lấy thì là lỗi.
    fn file_ready(what: &str, file: i64, state: &str, reason: &str) -> FlowResult<bool> {
        match state {
            "loading" => Ok(false),
            "ready" => Ok(true),
            "offline" => {
                let mut error = FlowError::new("E4003", format!("{what}: {reason}"));
                error.retryable = true;
                Err(error)
            }
            "failed" => Err(FlowError::new("E4001", format!("{what}: {reason}"))),
            _ => Err(FlowError::new(
                "E4001",
                format!("{what}: file {file} đã đọc xong hoặc không tồn tại"),
            )),
        }
    }

    pub fn file_text(file: i64) -> FlowResult<Option<String>> {
        let mut answer = js_file_text(file as f64).into_iter();
        let state = answer.next().unwrap_or_default();
        let text = answer.next().unwrap_or_default();
        Ok(file_ready("web.file_text", file, &state, &text)?.then_some(text))
    }

    pub fn file_bytes(file: i64) -> FlowResult<Option<Vec<u8>>> {
        let mut answer = js_file_state(file as f64).into_iter();
        let state = answer.next().unwrap_or_default();
        let reason = answer.next().unwrap_or_default();
        let ready = file_ready("web.file_bytes", file, &state, &reason)?;
        Ok(ready.then(|| js_file_bytes(file as f64)))
    }

    /// Lưu state + handler rồi nhờ trình duyệt gọi `frame(dt)` mỗi frame.
    pub fn r#loop<T: 'static>(state: T, update: FrameHandler<T>) -> FlowResult<()> {
        if FRAME.with(|slot| slot.borrow().is_some()) {
            return Err(FlowError::new("E4001", "web.loop: vòng lặp đã chạy rồi"));
        }
        // State chỉ tồn tại trong closure này: giữa hai frame có đúng một bản.
        let mut state = Some(state);
        FRAME.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move |dt: f64| {
                let Some(current) = state.take() else {
                    return Err(FlowError::new(
                        "E4001",
                        "web.loop: mất state giữa hai frame",
                    ));
                };
                let next = update(current, dt)?;
                state = Some(next);
                Ok(())
            }));
        });
        js_start_loop();
        Ok(())
    }

    // ------------------------------------------------------------ WebSocket

    // Trình duyệt giữ socket và hàng đợi message; Rust hỏi theo từng frame. Handle đi qua ranh giới
    // dạng `f64` như các handle khác (`i64` sẽ thành BigInt).
    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        /// `[khoá quyền, URL chuẩn hoá]`; rỗng khi URL không dùng được cho WebSocket.
        #[wasm_bindgen(js_name = __flowWebWsResolve)]
        fn js_ws_resolve(url: &str) -> Vec<String>;
        /// Trả id (>= 1); 0 = trình duyệt từ chối.
        #[wasm_bindgen(js_name = __flowWebWsOpen)]
        fn js_ws_open(url: &str) -> f64;
        #[wasm_bindgen(js_name = __flowWebWsState)]
        fn js_ws_state(id: f64) -> String;
        #[wasm_bindgen(js_name = __flowWebWsSend)]
        fn js_ws_send(id: f64, message: &str) -> bool;
        #[wasm_bindgen(js_name = __flowWebWsSendBytes)]
        fn js_ws_send_bytes(id: f64, data: &[u8]) -> bool;
        #[wasm_bindgen(js_name = __flowWebWsNext)]
        fn js_ws_next(id: f64) -> Option<String>;
        #[wasm_bindgen(js_name = __flowWebWsNextBytes)]
        fn js_ws_next_bytes(id: f64) -> Option<Vec<u8>>;
        #[wasm_bindgen(js_name = __flowWebWsClose)]
        fn js_ws_close(id: f64);
    }

    /// Mở kết nối rồi trả về ngay; `ws_state` cho biết lúc nào dùng được.
    ///
    /// Quyền xét trên URL **đã chuẩn hoá bởi trình duyệt** (`..`, `%2e`, `\` đã xử lý), nên thứ được
    /// xét đúng là thứ được mở.
    pub fn ws_open(url: &str) -> FlowResult<i64> {
        let resolved = js_ws_resolve(url);
        let [key, target] = resolved.as_slice() else {
            return Err(FlowError::new(
                "E4005",
                format!("web.ws_open: '{url}' không phải URL WebSocket (ws://, wss:// hoặc /path)"),
            ));
        };
        if !flow_core::grants::allows("network.http", key) {
            return Err(FlowError::new(
                "E3002",
                format!("network.http: '{key}' ngoài scope được cấp trong Flow.toml"),
            ));
        }
        let id = js_ws_open(target);
        if id < 1.0 {
            // Trang https mở `ws://` là ca hay gặp nhất.
            return Err(FlowError::new(
                "E4003",
                format!("web.ws_open: trình duyệt từ chối mở '{target}'"),
            ));
        }
        Ok(id as i64)
    }

    pub fn ws_state(socket: i64) -> String {
        js_ws_state(socket as f64)
    }

    fn sent(accepted: bool, operation: &str) -> FlowResult<()> {
        if accepted {
            return Ok(());
        }
        Err(FlowError::new(
            "E4001",
            format!("{operation}: kết nối đã đóng"),
        ))
    }

    pub fn ws_send(socket: i64, message: &str) -> FlowResult<()> {
        sent(js_ws_send(socket as f64, message), "web.ws_send")
    }

    pub fn ws_send_bytes(socket: i64, data: &[u8]) -> FlowResult<()> {
        sent(js_ws_send_bytes(socket as f64, data), "web.ws_send_bytes")
    }

    pub fn ws_next(socket: i64) -> Option<String> {
        js_ws_next(socket as f64)
    }

    pub fn ws_next_bytes(socket: i64) -> Option<Vec<u8>> {
        js_ws_next_bytes(socket as f64)
    }

    pub fn ws_close(socket: i64) {
        js_ws_close(socket as f64);
    }

    // ------------------------------------------------------------ vẽ (batch)

    use std::collections::BTreeMap;

    // Một atlas duy nhất (trắng đặc + glyph + ảnh) ⇒ khung hình chỉ còn **một** draw call.
    const ATLAS: i64 = 0;

    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        /// Đầu khung hình: dọn ảnh đã xoá, đưa texture tải xong lên GPU, dựng lại atlas nếu khung trước đầy.
        /// `true` = atlas vừa dựng lại, mọi uv đã nhớ đều sai.
        #[wasm_bindgen(js_name = __flowWebFrameBegin)]
        fn js_frame_begin() -> bool;
        /// `[u0, v0, u1, v1, advance, width, left, top, height]` của một chữ cái (kèm dấu rời nếu có) ở cỡ chữ; ô trống có
        /// width 0. `left` tính bằng điểm ảnh, `top` và `height` tính theo cỡ chữ: nét tràn khỏi ô thường thì left/top âm,
        /// height > 1. Có số thứ mười = atlas đầy, khung sau hỏi lại.
        #[wasm_bindgen(js_name = __flowWebGlyph)]
        fn js_glyph(text: &str, size: f64) -> Vec<f64>;
        /// Bắt đầu tải ảnh, trả id (>= 2).
        #[wasm_bindgen(js_name = __flowWebImage)]
        fn js_image(path: &str, own: bool) -> f64;
        #[wasm_bindgen(js_name = __flowWebFreeImage)]
        fn js_free_image(id: f64);
        /// `[tex, u0, v0, u1, v1, w, h]`; toàn số 0 khi chưa tải xong.
        #[wasm_bindgen(js_name = __flowWebImageInfo)]
        fn js_image_info(id: f64) -> Vec<f64>;
        #[wasm_bindgen(js_name = __flowWebImageReady)]
        fn js_image_ready(id: f64) -> bool;
        /// Bắt đầu tải âm thanh, trả id.
        #[wasm_bindgen(js_name = __flowWebSound)]
        fn js_sound(path: &str) -> f64;
        #[wasm_bindgen(js_name = __flowWebPlay)]
        fn js_play(sound: f64, volume: f64, repeat: bool);
        #[wasm_bindgen(js_name = __flowWebSave)]
        fn js_save(key: &str, value: &str) -> bool;
        /// Chuỗi rỗng = không có giá trị (localStorage trả `null`).
        #[wasm_bindgen(js_name = __flowWebLoad)]
        fn js_load(key: &str) -> String;
        /// Đẩy cả khung hình: `verts` 8 float/đỉnh, `batches` bộ ba (texture, bắt đầu, số đỉnh).
        #[wasm_bindgen(js_name = __flowWebFlush)]
        fn js_flush(verts: &[f32], batches: &[f32]);
    }

    thread_local! {
        /// Toạ độ đỉnh của khung hình hiện tại: `[x, y, u, v, r, g, b, a]` mỗi đỉnh.
        static VERTS: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
        /// `[texture, first_vertex, vertex_count]` cho từng lần vẽ.
        static BATCHES: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
        /// `[tex, u0, v0, u1, v1, w, h]` theo id ảnh; w = 0 khi chưa tải xong.
        static IMAGES: RefCell<BTreeMap<i64, [f64; 7]>> = const { RefCell::new(BTreeMap::new()) };
        /// Số cột/hàng của sprite sheet theo id.
        static SHEETS: RefCell<BTreeMap<i64, (i64, i64)>> = const { RefCell::new(BTreeMap::new()) };
        /// Cache số đo glyph theo (ký tự, cỡ chữ).
        static GLYPH_CACHE: RefCell<BTreeMap<(u32, i64), Glyph>> =
            const { RefCell::new(BTreeMap::new()) };
        /// Như trên cho chữ cái viết kèm dấu rời (Unicode dạng tổ hợp).
        static CLUSTER_CACHE: RefCell<BTreeMap<(String, i64), Glyph>> =
            const { RefCell::new(BTreeMap::new()) };
    }

    /// Thêm một quad (4 góc + 4 uv) vào lô của `texture`.
    fn push_quad(
        texture: i64,
        corners: [(f64, f64); 4],
        uv: [(f64, f64); 4],
        color: (f64, f64, f64, f64),
    ) {
        let (r, g, b, a) = color;
        // Hai tam giác: 0-1-2, 0-2-3.
        let order = [0usize, 1, 2, 0, 2, 3];
        VERTS.with(|verts| {
            let mut verts = verts.borrow_mut();
            BATCHES.with(|batches| {
                let mut batches = batches.borrow_mut();
                let last = batches.len();
                let start = verts.len() / 8;
                let continues = last >= 3
                    && (batches[last - 3] as i64) == texture
                    && (batches[last - 2] as usize + batches[last - 1] as usize) == start;
                if continues {
                    let count = batches[last - 1] + 6.0;
                    batches[last - 1] = count;
                } else {
                    batches.extend_from_slice(&[texture as f32, start as f32, 6.0]);
                }
                for index in order {
                    let (x, y) = corners[index];
                    let (u, v) = uv[index];
                    verts.extend_from_slice(&[
                        x as f32, y as f32, u as f32, v as f32, r as f32, g as f32, b as f32,
                        a as f32,
                    ]);
                }
            });
        });
    }

    fn axis_rect(x: f64, y: f64, w: f64, h: f64) -> [(f64, f64); 4] {
        [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
    }

    fn unit_uv(u0: f64, v0: f64, u1: f64, v1: f64) -> [(f64, f64); 4] {
        [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]
    }

    pub fn rect(x: f64, y: f64, w: f64, h: f64, color: &str) -> FlowResult<()> {
        let (r, g, b, a) = parse_color(color)?;
        // Bốn góc cùng một uv = pixel trắng ở góc atlas (mọi texture đều nằm trong atlas).
        let white = 0.5 / 2048.0;
        push_quad(
            ATLAS,
            axis_rect(x, y, w, h),
            unit_uv(white, white, white, white),
            (r, g, b, a),
        );
        Ok(())
    }

    pub fn image(path: &str, cols: i64, rows: i64, own: bool) -> FlowResult<i64> {
        let id = js_image(path, own) as i64;
        if id < 2 {
            return Err(FlowError::new(
                "E4005",
                format!("không nạp được ảnh '{path}'"),
            ));
        }
        SHEETS.with(|sheets| sheets.borrow_mut().insert(id, (cols.max(1), rows.max(1))));
        IMAGES.with(|images| {
            images.borrow_mut().entry(id).or_insert([0.0; 7]);
        });
        Ok(id)
    }

    pub fn free_image(image: i64) -> FlowResult<()> {
        if SHEETS
            .with(|sheets| sheets.borrow_mut().remove(&image))
            .is_none()
        {
            return Err(unknown_image("web.free_image", image));
        }
        IMAGES.with(|images| images.borrow_mut().remove(&image));
        js_free_image(image as f64);
        Ok(())
    }

    fn unknown_image(what: &str, image: i64) -> FlowError {
        FlowError::new(
            "E4005",
            format!("{what}: ảnh {image} chưa được nạp bằng web.image hoặc đã xoá"),
        )
    }

    /// `[tex, u0, v0, u1, v1, w, h]` của ảnh, cache tới khi tải xong.
    ///
    /// Ảnh nằm trong atlas chung nên `tex` = 0 và uv là một phần của atlas.
    fn image_info(id: i64) -> Option<[f64; 7]> {
        if let Some(info) = IMAGES.with(|images| images.borrow().get(&id).copied()) {
            if info[5] > 0.0 {
                return Some(info);
            }
        }
        let raw = js_image_info(id as f64);
        if raw.len() < 7 || raw[5] <= 0.0 {
            return None;
        }
        let mut info = [0.0; 7];
        info.copy_from_slice(&raw[..7]);
        IMAGES.with(|images| images.borrow_mut().insert(id, info));
        Some(info)
    }

    pub fn loaded() -> bool {
        let ids: Vec<i64> = IMAGES.with(|images| images.borrow().keys().copied().collect());
        ids.iter().all(|id| js_image_ready(*id as f64))
    }

    /// Một ô của sprite sheet: texture, uv bốn góc (từ trên trái, theo chiều kim đồng hồ) và cỡ theo điểm ảnh.
    pub(crate) struct Cell {
        pub texture: i64,
        pub uv: [(f64, f64); 4],
        pub width: f64,
        pub height: f64,
    }

    /// Ô `frame` của ảnh; `None` khi ảnh chưa tải xong (bỏ qua khung này, không phải lỗi).
    pub(crate) fn sheet_cell(
        what: &str,
        image: i64,
        frame: i64,
        flip: bool,
    ) -> FlowResult<Option<Cell>> {
        let (cols, rows) = SHEETS
            .with(|sheets| sheets.borrow().get(&image).copied())
            .ok_or_else(|| unknown_image(what, image))?;
        let Some([texture, au0, av0, au1, av1, w, h]) = image_info(image) else {
            return Ok(None);
        };
        let frame = frame.rem_euclid(cols * rows);
        let col = frame % cols;
        let row = frame / cols;
        // uv của ô nằm **trong** vùng ảnh của atlas.
        let span_u = au1 - au0;
        let span_v = av1 - av0;
        let u0 = au0 + span_u * col as f64 / cols as f64;
        let u1 = au0 + span_u * (col + 1) as f64 / cols as f64;
        let v0 = av0 + span_v * row as f64 / rows as f64;
        let v1 = av0 + span_v * (row + 1) as f64 / rows as f64;
        let (u0, u1) = if flip { (u1, u0) } else { (u0, u1) };
        Ok(Some(Cell {
            texture: texture as i64,
            uv: unit_uv(u0, v0, u1, v1),
            width: w / cols as f64,
            height: h / rows as f64,
        }))
    }

    /// Bốn góc của ô đặt tại `(x, y)`, quay quanh tâm ô.
    pub(crate) fn cell_corners(x: f64, y: f64, w: f64, h: f64, rotate: f64) -> [(f64, f64); 4] {
        if rotate == 0.0 {
            return axis_rect(x, y, w, h);
        }
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let (sin, cos) = rotate.sin_cos();
        axis_rect(-w / 2.0, -h / 2.0, w, h)
            .map(|(px, py)| (cx + px * cos - py * sin, cy + px * sin + py * cos))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sprite(
        image: i64,
        x: f64,
        y: f64,
        frame: i64,
        scale: f64,
        rotate: f64,
        alpha: f64,
        flip: bool,
    ) -> FlowResult<()> {
        let Some(cell) = sheet_cell("web.sprite", image, frame, flip)? else {
            return Ok(());
        };
        push_quad(
            cell.texture,
            cell_corners(x, y, cell.width * scale, cell.height * scale, rotate),
            cell.uv,
            (1.0, 1.0, 1.0, alpha.clamp(0.0, 1.0)),
        );
        Ok(())
    }

    /// Số đo một glyph, thứ tự như `js_glyph` trả.
    type Glyph = [f64; 9];

    /// Hỏi JS số đo một glyph; `false` = atlas đầy, chưa được nhớ.
    fn ask_glyph(text: &str, size: f64) -> (Glyph, bool) {
        let raw = js_glyph(text, size);
        let mut out = [0.0; 9];
        for (slot, value) in out.iter_mut().zip(&raw) {
            *slot = *value;
        }
        (out, raw.len() == 9)
    }

    fn char_glyph(ch: char, size: f64) -> Glyph {
        let key = (ch as u32, size as i64);
        if let Some(known) = GLYPH_CACHE.with(|cache| cache.borrow().get(&key).copied()) {
            return known;
        }
        let (glyph, keep) = ask_glyph(ch.encode_utf8(&mut [0; 4]), size);
        if keep {
            GLYPH_CACHE.with(|cache| cache.borrow_mut().insert(key, glyph));
        }
        glyph
    }

    fn cluster_glyph(cluster: &str, size: f64) -> Glyph {
        let key = (cluster.to_owned(), size as i64);
        if let Some(known) = CLUSTER_CACHE.with(|cache| cache.borrow().get(&key).copied()) {
            return known;
        }
        let (glyph, keep) = ask_glyph(cluster, size);
        if keep {
            CLUSTER_CACHE.with(|cache| cache.borrow_mut().insert(key, glyph));
        }
        glyph
    }

    pub fn text(text: &str, x: f64, y: f64, size: f64, color: &str) -> FlowResult<()> {
        let (r, g, b, a) = parse_color(color)?;
        let size = size.max(1.0);
        let mut pen = x;
        let mut rest = text;
        while let Some(ch) = rest.chars().next() {
            // Dấu rời phải vẽ cùng chữ cái đứng trước: đứng một mình thì nó không biết đặt vào đâu.
            let end = super::letter_len(rest);
            let glyph = if end == ch.len_utf8() {
                char_glyph(ch, size)
            } else {
                cluster_glyph(&rest[..end], size)
            };
            rest = &rest[end..];
            let [u0, v0, u1, v1, advance, width, left, top, height] = glyph;
            if width > 0.0 {
                push_quad(
                    ATLAS,
                    axis_rect(pen + left, y + top * size, width, height * size),
                    unit_uv(u0, v0, u1, v1),
                    (r, g, b, a),
                );
            }
            pen += advance;
        }
        Ok(())
    }

    pub fn sound(path: &str) -> FlowResult<i64> {
        let id = js_sound(path) as i64;
        if id < 0 {
            return Err(FlowError::new(
                "E4005",
                format!("không nạp được âm thanh '{path}'"),
            ));
        }
        Ok(id)
    }

    /// Phát âm thanh. Trước lần click/phím đầu tiên của người dùng, trình duyệt chặn audio:
    /// khi đó lệnh bị **bỏ qua**, không phải lỗi (đúng như hành vi của trình duyệt).
    pub fn play(sound: i64, volume: f64, repeat: bool) -> FlowResult<()> {
        js_play(sound as f64, volume.clamp(0.0, 1.0), repeat);
        Ok(())
    }

    pub fn save(key: &str, value: &str) -> FlowResult<()> {
        if js_save(key, value) {
            Ok(())
        } else {
            Err(FlowError::new(
                "E4001",
                format!("không lưu được '{key}' (localStorage đầy hoặc bị chặn)"),
            ))
        }
    }

    pub fn load(key: &str) -> Option<String> {
        let value = js_load(key);
        if value.is_empty() {
            None
        } else {
            Some(value)
        }
    }
    /// Đẩy khung hình đã gom xuống WebGL2. JS gọi sau mỗi frame, Flow không phải gọi.
    pub fn flush() {
        let verts = VERTS.with(|verts| std::mem::take(&mut *verts.borrow_mut()));
        let batches = BATCHES.with(|batches| std::mem::take(&mut *batches.borrow_mut()));
        js_flush(&verts, &batches);
    }
    /// Atlas vừa dựng lại: quên mọi uv đã nhớ, kể cả của đỉnh gom từ trước mà chưa vẽ.
    fn forget_atlas() {
        GLYPH_CACHE.with(|cache| cache.borrow_mut().clear());
        CLUSTER_CACHE.with(|cache| cache.borrow_mut().clear());
        IMAGES.with(|images| {
            images
                .borrow_mut()
                .values_mut()
                .for_each(|info| *info = [0.0; 7])
        });
        VERTS.with(|verts| verts.borrow_mut().clear());
        BATCHES.with(|batches| batches.borrow_mut().clear());
        crate::gfx::forget_sprites();
    }

    /// Gọi một frame. Trả `Err` thì vòng lặp dừng (JS in lỗi ra console).
    pub fn frame(dt: f64) -> FlowResult<()> {
        if js_frame_begin() {
            forget_atlas();
        }
        // Tab bị ẩn rồi quay lại: `dt` có thể là vài giây, nhân vật sẽ nhảy cóc.
        let dt = if dt.is_finite() {
            dt.clamp(0.0, 0.1)
        } else {
            0.0
        };
        FRAME.with(|slot| match slot.borrow_mut().as_mut() {
            Some(handler) => handler(dt),
            None => Err(FlowError::new("E4001", "web.loop: vòng lặp chưa chạy")),
        })
    }
}

#[cfg(target_arch = "wasm32")]
pub use wasm::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combining_marks_stay_with_their_letter() {
        assert_eq!(letter_len(""), 0);
        assert_eq!(letter_len("OK"), 1);
        assert_eq!(letter_len("Ồi"), "Ồ".len());
        assert_eq!(letter_len("O\u{302}\u{300}I"), 5);
        assert_eq!(letter_len("A\u{323}"), 3);
        // Dấu không có chữ cái đứng trước vẫn là một phần tử, vòng lặp luôn tiến.
        assert_eq!(letter_len("\u{301}a"), 2);
    }

    /// Bốn dạng màu hợp lệ và các dạng sai đều bị từ chối bằng E4005.
    #[test]
    fn color_parsing_accepts_three_six_and_eight_digits() {
        assert_eq!(parse_color("#fff").unwrap(), (1.0, 1.0, 1.0, 1.0));
        assert_eq!(parse_color("#000000").unwrap(), (0.0, 0.0, 0.0, 1.0));
        assert_eq!(
            parse_color("#ff000080").unwrap(),
            (1.0, 0.0, 0.0, 128.0 / 255.0)
        );
        for bad in ["fff", "#ff", "#fffff", "#gggggg", ""] {
            assert_eq!(parse_color(bad).unwrap_err().code, "E4005", "{bad}");
        }
    }

    /// Host không có canvas: mọi API trả E2015, không im lặng trả giá trị giả.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn clicked_is_false_on_host() {
        // Trên host không có canvas/pointer: `web.clicked()` trả `false` (không lỗi), giống
        // `web.key`/`web.mouse_down`.
        assert!(!super::clicked("left"));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn host_reports_unsupported() {
        assert_eq!(clear("#fff").unwrap_err().code, "E2015");
        assert_eq!(r#loop(0i64, |n, _| Ok(n)).unwrap_err().code, "E2015");
        assert_eq!(frame(0.016).unwrap_err().code, "E2015");
        assert_eq!(file_bytes(1).unwrap_err().code, "E2015");
        assert_eq!(image("a.png", 1, 1, true).unwrap_err().code, "E2015");
        assert_eq!(free_image(2).unwrap_err().code, "E2015");
        assert!(!key("a"));
        assert_eq!(width(), 0);
    }
}
