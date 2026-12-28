//! `gui` — giao diện của chính chương trình Flow, chỉ Windows x64.
//!
//! Chữ ký khớp `registry/gui.toml`. Khác `desktop`: module này tạo/điều khiển
//! cửa sổ của tiến trình đang chạy, không đụng tới ứng dụng khác.
//!
//! `unsafe` chỉ dùng để gọi Win32; mọi buffer UTF-16 là biến cục bộ sống trong
//! suốt lời gọi. Trạng thái dialog nằm trong thread-local vì WNDPROC không bắt
//! được closure — GUI chỉ chạy trên một thread (xem `specs/capabilities.md`).
//!
//! ponytail: mới có hộp thoại + chọn file. Form/control/event loop đến ở GUI-2;
//! khi đó thêm registry HWND và kiểm owner/thread (E4008).

use std::cell::RefCell;

use flow_core::{FlowError, FlowResult};

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetStockObject, UpdateWindow, DEFAULT_GUI_FONT};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY,
    OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::Shell::{
    SHBrowseForFolderW, SHGetPathFromIDListW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetMessageW, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, IsDialogMessageW,
    MessageBoxW, MsgWaitForMultipleObjects, PeekMessageW, PostQuitMessage, RegisterClassW,
    SendMessageW, SetWindowLongPtrW, ShowWindow, TranslateMessage, BS_DEFPUSHBUTTON, CW_USEDEFAULT,
    ES_AUTOHSCROLL, ES_PASSWORD, GWLP_USERDATA, HMENU, IDCANCEL, IDNO, IDOK, IDRETRY, IDYES,
    MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_OKCANCEL,
    MB_RETRYCANCEL, MB_YESNO, MB_YESNOCANCEL, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE, MSG, PM_REMOVE,
    QS_ALLINPUT, SW_SHOW, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_SETFONT, WNDCLASSW, WS_BORDER,
    WS_CAPTION, WS_CHILD, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_THICKFRAME,
    WS_VISIBLE,
};

/// `text`/`title` là UTF-16 có NUL cuối; giữ sống trong suốt lời gọi Win32.
fn wide(text: &str) -> Vec<u16> {
    let mut buffer: Vec<u16> = text.encode_utf16().collect();
    buffer.push(0);
    buffer
}

fn read_wide(mut buffer: Vec<u16>) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    buffer.truncate(end);
    String::from_utf16_lossy(&buffer)
}

fn buttons_style(name: &str) -> FlowResult<MESSAGEBOX_STYLE> {
    match name {
        "ok" => Ok(MB_OK),
        "ok_cancel" => Ok(MB_OKCANCEL),
        "yes_no" => Ok(MB_YESNO),
        "yes_no_cancel" => Ok(MB_YESNOCANCEL),
        "retry_cancel" => Ok(MB_RETRYCANCEL),
        other => Err(FlowError::new(
            "E4005",
            format!(
                "gui.msgbox: buttons {other:?} không hợp lệ (ok, ok_cancel, yes_no, yes_no_cancel, retry_cancel)"
            ),
        )),
    }
}

fn icon_style(name: &str) -> FlowResult<MESSAGEBOX_STYLE> {
    match name {
        "none" => Ok(MESSAGEBOX_STYLE(0)),
        "info" => Ok(MB_ICONINFORMATION),
        "warning" => Ok(MB_ICONWARNING),
        "error" => Ok(MB_ICONERROR),
        "question" => Ok(MB_ICONQUESTION),
        other => Err(FlowError::new(
            "E4005",
            format!(
                "gui.msgbox: icon {other:?} không hợp lệ (none, info, warning, error, question)"
            ),
        )),
    }
}

fn button_name(result: MESSAGEBOX_RESULT) -> String {
    if result == IDOK {
        return "ok".to_string();
    }
    if result == IDCANCEL {
        return "cancel".to_string();
    }
    if result == IDYES {
        return "yes".to_string();
    }
    if result == IDNO {
        return "no".to_string();
    }
    if result == IDRETRY {
        return "retry".to_string();
    }
    "cancel".to_string()
}

/// Khớp `gui.msgbox` trong registry: trả tên nút đã bấm.
pub fn msgbox(text: &str, title: &str, buttons: &str, icon: &str) -> FlowResult<String> {
    crate::require_grant("ui.show", "gui.msgbox")?;
    let style = buttons_style(buttons)?.0 | icon_style(icon)?.0;
    let text_wide = wide(text);
    let title_wide = wide(title);
    // ponytail: owner = NULL; gắn owner vào cửa sổ Flow khi GUI-2 có HWND.
    let result = unsafe {
        MessageBoxW(
            None,
            PCWSTR(text_wide.as_ptr()),
            PCWSTR(title_wide.as_ptr()),
            MESSAGEBOX_STYLE(style),
        )
    };
    Ok(button_name(result))
}

/// Chuỗi filter của `GetOpenFileNameW`: cặp "nhãn\0mẫu\0", kết thúc bằng NUL.
fn dialog_filter(filter: &str) -> Vec<u16> {
    let mut out: Vec<u16> = Vec::new();
    let trimmed = filter.trim();
    if !trimmed.is_empty() && trimmed != "*.*" {
        out.extend(trimmed.encode_utf16());
        out.push(0);
        out.extend(trimmed.encode_utf16());
        out.push(0);
    }
    for part in ["All files (*.*)", "*.*"] {
        out.extend(part.encode_utf16());
        out.push(0);
    }
    out.push(0);
    out
}

/// Khớp `gui.open_file`: `None` khi người dùng Cancel/đóng hộp thoại.
pub fn open_file(title: &str, filter: &str) -> FlowResult<Option<String>> {
    crate::require_grant("ui.show", "gui.open_file")?;
    file_dialog(title, filter, None, false, true)
}

/// Khớp `gui.save_file`: chỉ chọn đường dẫn, **không** ghi file.
pub fn save_file(title: &str, name: &str, filter: &str) -> FlowResult<Option<String>> {
    crate::require_grant("ui.show", "gui.save_file")?;
    file_dialog(title, filter, Some(name), true, false)
}

fn file_dialog(
    title: &str,
    filter: &str,
    initial: Option<&str>,
    save: bool,
    must_exist: bool,
) -> FlowResult<Option<String>> {
    let filter_wide = dialog_filter(filter);
    let title_wide = wide(title);
    let mut name: Vec<u16> = match initial {
        Some(name) if !name.is_empty() => wide(name),
        _ => vec![0],
    };
    // Đệm cho phép người dùng gõ đường dẫn dài hơn tên ban đầu.
    name.resize(1024, 0);

    let mut flags = OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_HIDEREADONLY | OFN_PATHMUSTEXIST;
    if save {
        flags |= OFN_OVERWRITEPROMPT;
    }
    if must_exist {
        flags |= OFN_FILEMUSTEXIST;
    }

    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: PCWSTR(filter_wide.as_ptr()),
        lpstrFile: PWSTR(name.as_mut_ptr()),
        nMaxFile: name.len() as u32,
        lpstrTitle: PCWSTR(title_wide.as_ptr()),
        Flags: flags,
        ..Default::default()
    };

    let ok = unsafe {
        if save {
            GetSaveFileNameW(&mut ofn)
        } else {
            GetOpenFileNameW(&mut ofn)
        }
    };
    if !ok.as_bool() {
        // Cancel là kết quả bình thường; lỗi thật (bộ nhớ, filter hỏng) rất hiếm.
        return Ok(None);
    }
    Ok(Some(read_wide(name)))
}

/// Khớp `gui.pick_folder`: `None` khi Cancel.
pub fn pick_folder(title: &str) -> FlowResult<Option<String>> {
    crate::require_grant("ui.show", "gui.pick_folder")?;
    let title_wide = wide(title);
    let mut display = vec![0u16; 512];
    let info = BROWSEINFOW {
        hwndOwner: HWND::default(),
        pidlRoot: std::ptr::null_mut(),
        pszDisplayName: PWSTR(display.as_mut_ptr()),
        lpszTitle: PCWSTR(title_wide.as_ptr()),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
        lpfn: None,
        lParam: LPARAM(0),
        iImage: 0,
    };
    let pidl = unsafe { SHBrowseForFolderW(&info) };
    if pidl.is_null() {
        return Ok(None);
    }
    let mut path = [0u16; 260];
    let ok = unsafe { SHGetPathFromIDListW(pidl, &mut path) };
    unsafe { CoTaskMemFree(Some(pidl as *const core::ffi::c_void)) };
    if !ok.as_bool() {
        return Err(FlowError::new(
            "E4001",
            "gui.pick_folder: không lấy được đường dẫn thư mục đã chọn",
        ));
    }
    Ok(Some(read_wide(path.to_vec())))
}

/// Trạng thái của hộp thoại nhập liệu đang mở trên thread hiện tại.
struct InputBox {
    edit: HWND,
    result: Option<String>,
}

thread_local! {
    static INPUT_BOX: RefCell<Option<InputBox>> = const { RefCell::new(None) };
}

unsafe extern "system" fn input_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            if id == IDOK.0 {
                let edit = INPUT_BOX.with(|slot| slot.borrow().as_ref().map(|state| state.edit));
                if let Some(edit) = edit {
                    let length = GetWindowTextLengthW(edit).max(0) as usize;
                    let mut buffer = vec![0u16; length + 1];
                    let read = GetWindowTextW(edit, &mut buffer);
                    buffer.truncate(read.max(0) as usize);
                    let text = String::from_utf16_lossy(&buffer);
                    INPUT_BOX.with(|slot| {
                        if let Some(state) = slot.borrow_mut().as_mut() {
                            state.result = Some(text);
                        }
                    });
                }
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            if id == IDCANCEL.0 {
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, message, wparam, lparam)
}

/// Tạo một control con đã đặt font hệ thống.
#[allow(clippy::too_many_arguments)]
unsafe fn child(
    parent: HWND,
    class: PCWSTR,
    text: &[u16],
    style: i32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    id: i32,
) -> HWND {
    let hwnd = CreateWindowExW(
        Default::default(),
        class,
        PCWSTR(text.as_ptr()),
        windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(style as u32),
        x,
        y,
        width,
        height,
        parent,
        HMENU(id as *mut core::ffi::c_void),
        HINSTANCE::default(),
        None,
    )
    .unwrap_or_default();
    let font = GetStockObject(DEFAULT_GUI_FONT);
    if !hwnd.is_invalid() {
        SendMessageW(hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
    }
    hwnd
}

/// Khớp `gui.inputbox`: `None` khi Cancel/đóng; OK với chuỗi rỗng → `Some("")`.
pub fn inputbox(
    prompt: &str,
    title: &str,
    value: &str,
    password: bool,
) -> FlowResult<Option<String>> {
    crate::require_grant("ui.show", "gui.inputbox")?;
    let class_name = wide("FlowInputBox");
    let hinstance = unsafe { GetModuleHandleW(None) }.map_err(|e| {
        FlowError::new(
            "E4001",
            format!("gui.inputbox: không lấy được module handle: {e}"),
        )
    })?;
    let class = WNDCLASSW {
        hInstance: HINSTANCE(hinstance.0),
        lpszClassName: PCWSTR(class_name.as_ptr()),
        lpfnWndProc: Some(input_proc),
        ..Default::default()
    };
    let _ = unsafe { RegisterClassW(&class) };

    let title_wide = wide(title);
    let prompt_wide = wide(prompt);
    let value_wide = wide(value);

    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(title_wide.as_ptr()),
            WS_CAPTION | WS_SYSMENU | WS_OVERLAPPED,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            400,
            150,
            HWND::default(),
            HMENU::default(),
            hinstance,
            None,
        )
    }
    .map_err(|e| FlowError::new("E4001", format!("gui.inputbox: không tạo được cửa sổ: {e}")))?;

    let edit_bits = (WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER).0 as i32 | ES_AUTOHSCROLL;
    let edit_style = if password {
        edit_bits | ES_PASSWORD
    } else {
        edit_bits
    };

    let (_label, edit, _ok, _cancel) = unsafe {
        let label = child(
            hwnd,
            windows::core::w!("STATIC"),
            &prompt_wide,
            (WS_CHILD | WS_VISIBLE).0 as i32,
            12,
            10,
            360,
            20,
            0,
        );
        let edit = child(
            hwnd,
            windows::core::w!("EDIT"),
            &value_wide,
            edit_style,
            12,
            36,
            360,
            24,
            1001,
        );
        let ok = child(
            hwnd,
            windows::core::w!("BUTTON"),
            &wide("OK"),
            (WS_CHILD | WS_VISIBLE | WS_TABSTOP).0 as i32 | BS_DEFPUSHBUTTON,
            200,
            72,
            80,
            26,
            IDOK.0,
        );
        let cancel = child(
            hwnd,
            windows::core::w!("BUTTON"),
            &wide("Cancel"),
            (WS_CHILD | WS_VISIBLE | WS_TABSTOP).0 as i32,
            292,
            72,
            80,
            26,
            IDCANCEL.0,
        );
        (label, edit, ok, cancel)
    };

    if edit.is_invalid() {
        let _ = unsafe { DestroyWindow(hwnd) };
        return Err(FlowError::new(
            "E4001",
            "gui.inputbox: không tạo được ô nhập",
        ));
    }

    INPUT_BOX.with(|slot| {
        *slot.borrow_mut() = Some(InputBox { edit, result: None });
    });

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetFocus(edit);
    }

    // Message pump: IsDialogMessageW cho Tab/Enter/Esc như hộp thoại thật.
    let mut message = MSG::default();
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            if !IsDialogMessageW(hwnd, &message).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }

    let result = INPUT_BOX.with(|slot| slot.borrow_mut().take().and_then(|state| state.result));
    Ok(result)
}

/// Hiện lỗi không bắt được của binary `--gui` (không có console để in).
///
/// Không dùng `msgbox` công khai: hàm này chỉ được gọi từ `main` do codegen
/// sinh khi đã cam kết chế độ GUI, nên sai tham số là lỗi lập trình — bỏ qua.
pub fn fatal(message: &str) {
    let text = wide(&format!("Chương trình dừng do lỗi:\n\n{message}"));
    let title = wide("Flow");
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_ICONERROR,
        );
    }
}

// --------------------------------------------------------- form + control + event

pub const KIND_LABEL: u8 = 0;
pub const KIND_INPUT: u8 = 1;
pub const KIND_BUTTON: u8 = 2;

/// Handle cửa sổ do `gui.window` tạo. Clone là cùng cửa sổ, không nhân bản.
#[derive(Debug, Clone)]
pub struct GuiWindow {
    id: u64,
}

/// Handle một control trong cửa sổ. Dùng sau khi cửa sổ đóng → E4008.
#[derive(Debug, Clone)]
pub struct GuiControl {
    window: u64,
    /// Giá trị của HWND, để `GuiControl` đi qua thread được; dùng sai thread thì lời gọi trả E4008.
    hwnd: isize,
}

impl GuiControl {
    fn hwnd(&self) -> HWND {
        HWND(self.hwnd as *mut core::ffi::c_void)
    }
}

/// Sự kiện từ `gui.next_event`: `kind` = click | change | close | timeout.
#[derive(Debug, Clone)]
pub struct GuiEvent {
    pub kind: String,
    pub id: String,
}

struct WindowState {
    hwnd: HWND,
    thread: std::thread::ThreadId,
    controls: Vec<(String, HWND, u8)>,
    next_y: i32,
    content_width: i32,
    events: std::collections::VecDeque<GuiEvent>,
    closed: bool,
}

thread_local! {
    static WINDOWS: RefCell<Vec<Option<WindowState>>> = const { RefCell::new(Vec::new()) };
}

fn push_event(window_id: u64, kind: &str, control_index: Option<usize>) {
    WINDOWS.with(|slot| {
        let mut windows = slot.borrow_mut();
        let Some(entry) = windows.get_mut(window_id.wrapping_sub(1) as usize) else {
            return;
        };
        let Some(state) = entry.as_mut() else {
            return;
        };
        let id = control_index
            .and_then(|index| state.controls.get(index))
            .map(|(key, _, _)| key.clone())
            .unwrap_or_default();
        state.events.push_back(GuiEvent {
            kind: kind.to_string(),
            id,
        });
    });
}

fn with_window<R>(
    window: &GuiWindow,
    action: impl FnOnce(&mut WindowState) -> FlowResult<R>,
) -> FlowResult<R> {
    WINDOWS.with(|slot| {
        let mut windows = slot.borrow_mut();
        let index = window.id.wrapping_sub(1) as usize;
        let state = windows
            .get_mut(index)
            .and_then(|entry| entry.as_mut())
            .ok_or_else(|| FlowError::new("E4008", "gui: cửa sổ đã đóng hoặc không tồn tại"))?;
        if state.closed {
            return Err(FlowError::new("E4008", "gui: cửa sổ đã đóng"));
        }
        if state.thread != std::thread::current().id() {
            return Err(FlowError::new(
                "E4008",
                "gui: cửa sổ chỉ dùng được trên thread đã tạo nó",
            ));
        }
        action(state)
    })
}

unsafe extern "system" fn form_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let window_id = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as u64;
    match message {
        WM_COMMAND => {
            // wParam: low word = control id (index+1), high word = notification.
            let control = wparam.0 & 0xFFFF;
            let notification = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if control > 0 {
                if notification == 0 {
                    push_event(window_id, "click", Some(control - 1));
                } else if notification == 0x0300 {
                    // EN_CHANGE: nội dung ô nhập đổi.
                    push_event(window_id, "change", Some(control - 1));
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            // Không tự đóng: script quyết định qua `gui.close`.
            push_event(window_id, "close", None);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn ensure_class() -> FlowResult<HINSTANCE> {
    let hinstance = unsafe { GetModuleHandleW(None) }.map_err(|e| {
        FlowError::new(
            "E4001",
            format!("gui.window: không lấy được module handle: {e}"),
        )
    })?;
    let name = wide("FlowForm");
    let class = WNDCLASSW {
        hInstance: HINSTANCE(hinstance.0),
        lpszClassName: PCWSTR(name.as_ptr()),
        lpfnWndProc: Some(form_proc),
        ..Default::default()
    };
    // Đăng ký lại trả 0 (đã có) — không phải lỗi.
    let _ = unsafe { RegisterClassW(&class) };
    Ok(HINSTANCE(hinstance.0))
}

/// Khớp `gui.window`: cửa sổ chưa hiện cho tới `gui.show`.
pub fn window(title: &str, width: i64, height: i64, resizable: bool) -> FlowResult<GuiWindow> {
    crate::require_grant("ui.show", "gui.window")?;
    let hinstance = ensure_class()?;
    let width = width.clamp(120, 8000) as i32;
    let height = height.clamp(80, 8000) as i32;
    let mut style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    if resizable {
        style |= WS_THICKFRAME;
    }
    let mut rect = windows::Win32::Foundation::RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    unsafe {
        let _ = AdjustWindowRectEx(&mut rect, style, false, Default::default());
    }

    let title_wide = wide(title);
    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            windows::core::w!("FlowForm"),
            PCWSTR(title_wide.as_ptr()),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rect.right - rect.left,
            rect.bottom - rect.top,
            HWND::default(),
            HMENU::default(),
            HINSTANCE(hinstance.0),
            None,
        )
    }
    .map_err(|e| FlowError::new("E4001", format!("gui.window: không tạo được cửa sổ: {e}")))?;

    let id = WINDOWS.with(|slot| {
        let mut windows = slot.borrow_mut();
        windows.push(Some(WindowState {
            hwnd,
            thread: std::thread::current().id(),
            controls: Vec::new(),
            next_y: 12,
            content_width: width,
            events: std::collections::VecDeque::new(),
            closed: false,
        }));
        windows.len() as u64
    });
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, id as isize) };
    Ok(GuiWindow { id })
}

#[allow(clippy::too_many_arguments)]
fn create_control(
    window: &GuiWindow,
    key: &str,
    kind: u8,
    class: PCWSTR,
    style: i32,
    text: &str,
    x: i64,
    y: i64,
    width: i64,
    height: i64,
    default_height: i32,
) -> FlowResult<GuiControl> {
    if key.is_empty() {
        return Err(FlowError::new(
            "E4005",
            "gui: id của control không được rỗng",
        ));
    }
    let text_wide = wide(text);
    // Không giữ borrow qua CreateWindowExW: control mới có thể gửi EN_CHANGE
    // về parent ngay khi tạo, và WndProc cần borrow lại WINDOWS.
    let plan = with_window(window, |state| {
        if state.controls.iter().any(|(name, _, _)| name == key) {
            return Err(FlowError::new(
                "E4005",
                format!("gui: id {key:?} đã dùng trong cửa sổ này"),
            ));
        }
        let numeric_id = state.controls.len() as i32 + 1;
        // Giữ chỗ TRƯỚC khi tạo: EDIT gửi EN_CHANGE ngay trong CreateWindowExW,
        // lúc đó WndProc phải tra được id → tên control.
        state
            .controls
            .push((key.to_string(), HWND::default(), kind));
        // x/y âm = xếp dọc tự động; cùng công thức cho mọi control.
        let auto = x < 0 || y < 0;
        let left = if auto { 12 } else { x as i32 };
        let top = if auto { state.next_y } else { y as i32 };
        let wide_px = if width > 0 {
            width as i32
        } else {
            state.content_width - 24
        };
        let tall = if height > 0 {
            height as i32
        } else {
            default_height
        };
        if auto {
            state.next_y = top + tall + 8;
        }
        Ok((state.hwnd, numeric_id, left, top, wide_px, tall))
    })?;
    let (parent, numeric_id, left, top, wide_px, tall) = plan;

    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            class,
            PCWSTR(text_wide.as_ptr()),
            windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(style as u32),
            left,
            top,
            wide_px,
            tall,
            parent,
            HMENU(numeric_id as *mut core::ffi::c_void),
            HINSTANCE::default(),
            None,
        )
    };
    let hwnd = match hwnd {
        Ok(hwnd) => hwnd,
        Err(e) => {
            return Err(FlowError::new(
                "E4001",
                format!("gui: không tạo được control {key:?}: {e}"),
            ))
        }
    };
    let font = unsafe { GetStockObject(DEFAULT_GUI_FONT) };
    unsafe {
        SendMessageW(hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
    }
    with_window(window, |state| {
        // Chỗ giữ đã được push trước khi tạo; chỉ điền HWND thật.
        let index = numeric_id.wrapping_sub(1) as usize;
        if let Some(slot) = state.controls.get_mut(index) {
            slot.1 = hwnd;
        }
        Ok(())
    })?;
    Ok(GuiControl {
        window: window.id,
        hwnd: hwnd.0 as isize,
    })
}

/// Nhãn tĩnh.
pub fn label(
    window: &GuiWindow,
    id: &str,
    text: &str,
    x: i64,
    y: i64,
    width: i64,
    height: i64,
) -> FlowResult<GuiControl> {
    create_control(
        window,
        id,
        KIND_LABEL,
        windows::core::w!("STATIC"),
        (WS_CHILD | WS_VISIBLE).0 as i32,
        text,
        x,
        y,
        width,
        height,
        20,
    )
}

/// Ô nhập một dòng.
pub fn input(
    window: &GuiWindow,
    id: &str,
    value: &str,
    x: i64,
    y: i64,
    width: i64,
    height: i64,
) -> FlowResult<GuiControl> {
    let style = (WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER).0 as i32 | ES_AUTOHSCROLL;
    create_control(
        window,
        id,
        KIND_INPUT,
        windows::core::w!("EDIT"),
        style,
        value,
        x,
        y,
        width,
        height,
        24,
    )
}

/// Nút bấm; phát sự kiện `click` với `id` này.
pub fn button(
    window: &GuiWindow,
    id: &str,
    text: &str,
    x: i64,
    y: i64,
    width: i64,
    height: i64,
) -> FlowResult<GuiControl> {
    let style = (WS_CHILD | WS_VISIBLE | WS_TABSTOP).0 as i32 | BS_DEFPUSHBUTTON;
    create_control(
        window,
        id,
        KIND_BUTTON,
        windows::core::w!("BUTTON"),
        style,
        text,
        x,
        y,
        width,
        height,
        28,
    )
}

/// Hiện cửa sổ.
pub fn show(window: &GuiWindow) -> FlowResult<()> {
    let hwnd = window_hwnd(window)?;
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);
    }
    Ok(())
}

/// Đóng cửa sổ và giải phóng handle của nó. Đóng lại là no-op.
pub fn close(window: &GuiWindow) -> FlowResult<()> {
    // Lấy HWND rồi nhả borrow: DestroyWindow gửi thông điệp, WndProc có thể
    // cần borrow lại WINDOWS.
    let hwnd = WINDOWS.with(|slot| {
        let mut windows = slot.borrow_mut();
        let index = window.id.wrapping_sub(1) as usize;
        match windows.get_mut(index).and_then(|entry| entry.as_mut()) {
            None => Ok(None),
            Some(state) if state.closed => Ok(None),
            Some(state) => {
                if state.thread != std::thread::current().id() {
                    return Err(FlowError::new(
                        "E4008",
                        "gui.close: cửa sổ thuộc thread khác",
                    ));
                }
                state.closed = true;
                Ok(Some(state.hwnd))
            }
        }
    })?;
    if let Some(hwnd) = hwnd {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
    Ok(())
}

fn with_control<R>(
    control: &GuiControl,
    action: impl FnOnce(&WindowState) -> FlowResult<R>,
) -> FlowResult<R> {
    let window = GuiWindow { id: control.window };
    with_window(&window, |state| {
        if !state
            .controls
            .iter()
            .any(|(_, hwnd, _)| *hwnd == control.hwnd())
        {
            return Err(FlowError::new(
                "E4008",
                "gui: control không thuộc cửa sổ này",
            ));
        }
        action(state)
    })
}

/// HWND của control sau khi kiểm owner/thread/lifetime.
///
/// Quy tắc: **không** giữ borrow `WINDOWS` qua lời gọi Win32 — set_text phát
/// EN_CHANGE đồng bộ về WndProc, mà WndProc cần borrow lại.
fn control_hwnd(control: &GuiControl) -> FlowResult<HWND> {
    with_control(control, |_| Ok(control.hwnd()))
}

/// Nội dung hiện tại (ô nhập, nút, nhãn).
pub fn text(control: &GuiControl) -> FlowResult<String> {
    let hwnd = control_hwnd(control)?;
    let length = unsafe { GetWindowTextLengthW(hwnd) }.max(0) as usize;
    let mut buffer = vec![0u16; length + 1];
    let read = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    buffer.truncate(read.max(0) as usize);
    Ok(String::from_utf16_lossy(&buffer))
}

/// Đổi nội dung control.
pub fn set_text(control: &GuiControl, value: &str) -> FlowResult<()> {
    let hwnd = control_hwnd(control)?;
    let wide_value = wide(value);
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(
            hwnd,
            PCWSTR(wide_value.as_ptr()),
        );
    }
    Ok(())
}

/// Bật/tắt control.
pub fn set_enabled(control: &GuiControl, enabled: bool) -> FlowResult<()> {
    let hwnd = control_hwnd(control)?;
    unsafe {
        let _ = EnableWindow(hwnd, enabled);
    }
    Ok(())
}

fn window_hwnd(window: &GuiWindow) -> FlowResult<HWND> {
    with_window(window, |state| Ok(state.hwnd))
}

fn pop_event(window: &GuiWindow) -> FlowResult<Option<GuiEvent>> {
    with_window(window, |state| Ok(state.events.pop_front()))
}

/// Chờ sự kiện kế tiếp. `timeout_ms` âm = chờ tới khi có sự kiện.
///
/// Không giữ borrow nào qua lời gọi Win32: WndProc sẽ chèn sự kiện trong lúc
/// `DispatchMessageW` chạy, nên mượn RefCell suốt vòng lặp là tự khoá chết.
pub fn next_event(window: &GuiWindow, timeout_ms: i64) -> FlowResult<GuiEvent> {
    // Trace GUI (specs/observability.md §1): mỗi click của người dùng là một trace;
    // đóng trace của handler trước khi chờ event kế tiếp.
    GUI_TRACE.with(|open| {
        if open.get() {
            flow_core::obs::end_trace(&Ok(()));
            open.set(false);
        }
    });
    let hwnd = window_hwnd(window)?;
    if let Some(event) = pop_event(window)? {
        return Ok(event);
    }
    // Chờ theo slice để nhận cancellation của runtime; `timeout_ms` chỉ chốt
    // deadline tuyệt đối nên tổng thời gian chờ không đổi.
    let deadline = if timeout_ms < 0 {
        None
    } else {
        Some(std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms as u64))
    };
    loop {
        flow_core::runtime::checkpoint();
        let wait = match deadline {
            None => NEXT_EVENT_SLICE_MS,
            Some(deadline) => {
                let now = std::time::Instant::now();
                if now >= deadline {
                    return Ok(GuiEvent {
                        kind: "timeout".to_string(),
                        id: String::new(),
                    });
                }
                (deadline - now)
                    .as_millis()
                    .min(u128::from(NEXT_EVENT_SLICE_MS)) as u32
            }
        };
        let status = unsafe { MsgWaitForMultipleObjects(None, false, wait, QS_ALLINPUT) };
        if status == windows::Win32::Foundation::WAIT_TIMEOUT {
            // Hết một slice: checkpoint ở đầu vòng sẽ quyết định dừng hay chờ tiếp.
            continue;
        }
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, HWND::default(), 0, 0, PM_REMOVE).as_bool() } {
            unsafe {
                if !IsDialogMessageW(hwnd, &message).as_bool() {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
        // Cửa sổ có thể đã bị đóng từ WndProc.
        if let Some(event) = pop_event(window)? {
            if event.kind == "click" {
                flow_core::obs::begin_trace("gui", "click");
                flow_core::obs::note_current("control", &event.id);
                GUI_TRACE.with(|open| open.set(true));
            }
            if event.kind == "close" {
                // Đóng cửa sổ chính: shutdown normal (drain service rồi exit 0).
                flow_core::runtime::request_shutdown("gui-close");
            }
            return Ok(event);
        }
        window_hwnd(window)?;
    }
}

thread_local! {
    /// Đang có trace GUI mở (từ click tới khi handler xong).
    static GUI_TRACE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Độ dài một slice chờ event; đủ nhỏ để shutdown phản hồi nhanh.
const NEXT_EVENT_SLICE_MS: u32 = 100;
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unknown_buttons_and_icon() {
        assert_eq!(buttons_style("yes_no").unwrap(), MB_YESNO);
        assert_eq!(icon_style("none").unwrap().0, 0);
        assert_eq!(icon_style("info").unwrap(), MB_ICONINFORMATION);
        assert_eq!(buttons_style("yes").unwrap_err().code, "E4005");
        assert_eq!(icon_style("fatal").unwrap_err().code, "E4005");
    }

    #[test]
    fn wide_is_nul_terminated_utf16() {
        let buffer = wide("hé");
        assert_eq!(buffer, vec![b'h' as u16, 0x00E9, 0]);
    }

    /// Tự tạo cửa sổ rồi đẩy thông điệp Win32 để kiểm event loop — không cần
    /// người bấm, không đụng cửa sổ của người dùng.
    #[test]
    fn form_reports_click_change_close_and_timeout() {
        crate::init_test_grants();
        use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

        let window = window("flow test", 320, 180, false).expect("tạo cửa sổ");
        let button = button(&window, "go", "Go", -1, -1, -1, -1).expect("tạo nút");
        let input = input(&window, "name", "abc", -1, -1, -1, -1).expect("tạo ô nhập");

        // Tạo ô nhập có text ban đầu phát EN_CHANGE — đó là hành vi đúng, nên
        // xả hết sự kiện đang chờ rồi mới kiểm timeout.
        let mut saw_change = false;
        loop {
            let event = next_event(&window, 20).expect("xả sự kiện khởi tạo");
            if event.kind == "timeout" {
                break;
            }
            if event.kind == "change" && event.id == "name" {
                saw_change = true;
            }
        }
        assert!(saw_change, "phải có change của ô nhập khi tạo với text");

        let (hwnd, first_id, second_id) = WINDOWS.with(|slot| {
            let windows = slot.borrow();
            let state = windows[0].as_ref().expect("cửa sổ còn sống");
            (state.hwnd, 1i32, 2i32)
        });

        // Bấm nút: WM_COMMAND với BN_CLICKED (0) và lParam = HWND của control.
        unsafe {
            PostMessageW(
                hwnd,
                WM_COMMAND,
                WPARAM(first_id as usize),
                LPARAM(button.hwnd),
            )
            .expect("post click");
        }
        let clicked = next_event(&window, 500).expect("chờ click");
        assert_eq!(clicked.kind, "click");
        assert_eq!(clicked.id, "go");

        // Sửa nội dung ô nhập: EN_CHANGE = 0x0300.
        unsafe {
            PostMessageW(
                hwnd,
                WM_COMMAND,
                WPARAM(second_id as usize | (0x0300usize << 16)),
                LPARAM(input.hwnd),
            )
            .expect("post change");
        }
        let changed = next_event(&window, 500).expect("chờ change");
        assert_eq!(changed.kind, "change");
        assert_eq!(changed.id, "name");

        // Nút X chỉ phát `close`; cửa sổ vẫn sống cho tới khi script gọi close.
        unsafe {
            PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)).expect("post close");
        }
        let closed = next_event(&window, 500).expect("chờ close");
        assert_eq!(closed.kind, "close");

        assert_eq!(text(&input).expect("đọc text"), "abc");
        set_text(&input, "xin chào").expect("đặt text");
        assert_eq!(text(&input).expect("đọc lại"), "xin chào");

        close(&window).expect("đóng cửa sổ");
        // Handle đã đóng: mọi thao tác khác trả E4008, đóng lại là no-op.
        assert_eq!(text(&input).unwrap_err().code, "E4008");
        assert_eq!(show(&window).unwrap_err().code, "E4008");
        close(&window).expect("đóng lần hai là no-op");
    }

    #[test]
    fn duplicate_control_id_is_rejected() {
        crate::init_test_grants();
        let window = window("flow test dup", 240, 120, false).expect("tạo cửa sổ");
        button(&window, "same", "A", -1, -1, -1, -1).expect("nút đầu");
        let err = button(&window, "same", "B", -1, -1, -1, -1).unwrap_err();
        assert_eq!(err.code, "E4005");
        close(&window).expect("đóng");
    }
    #[test]
    fn filter_ends_with_double_nul_and_keeps_patterns() {
        let filter = dialog_filter("*.txt;*.md");
        let text = String::from_utf16_lossy(&filter[..filter.len() - 1]);
        assert!(text.starts_with("*.txt;*.md\0*.txt;*.md\0"), "{text:?}");
        assert!(text.contains("All files (*.*)"), "{text:?}");
        assert_eq!(filter.last(), Some(&0));
        assert_eq!(filter[filter.len() - 2], 0, "phải kết thúc bằng hai NUL");

        let all = dialog_filter("*.*");
        let all_text = String::from_utf16_lossy(&all[..all.len() - 1]);
        assert!(all_text.starts_with("All files"), "{all_text:?}");
    }

    #[test]
    fn read_wide_stops_at_first_nul() {
        assert_eq!(read_wide(vec![b'h' as u16, 0, b'x' as u16, 0]), "h");
        assert_eq!(read_wide(vec![0]), "");
    }
}
