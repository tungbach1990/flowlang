//! `gui` trên nền chưa có backend — cùng kiểu dữ liệu, mọi hàm trả `E2015`.

use flow_core::{FlowError, FlowResult};

#[derive(Debug, Clone)]
pub struct GuiWindow {
    pub title: String,
}

#[derive(Debug, Clone)]
pub struct GuiControl {
    pub id: String,
}

#[derive(Debug, Clone)]
pub struct GuiEvent {
    pub kind: String,
    pub id: String,
}

fn unsupported(api: &str) -> FlowError {
    FlowError::new(
        "E2015",
        format!(
            "{api}: nền {} chưa có backend gui (xem specs/platform.md)",
            std::env::consts::OS
        ),
    )
}

pub fn msgbox(_text: &str, _title: &str, _buttons: &str, _icon: &str) -> FlowResult<String> {
    crate::require_grant("ui.show", "gui.msgbox")?;
    Err(unsupported("gui.msgbox"))
}

pub fn inputbox(
    _prompt: &str,
    _title: &str,
    _value: &str,
    _password: bool,
) -> FlowResult<Option<String>> {
    crate::require_grant("ui.show", "gui.inputbox")?;
    Err(unsupported("gui.inputbox"))
}

pub fn open_file(_title: &str, _filter: &str) -> FlowResult<Option<String>> {
    crate::require_grant("ui.show", "gui.open_file")?;
    Err(unsupported("gui.open_file"))
}

pub fn save_file(_title: &str, _name: &str, _filter: &str) -> FlowResult<Option<String>> {
    crate::require_grant("ui.show", "gui.save_file")?;
    Err(unsupported("gui.save_file"))
}

pub fn pick_folder(_title: &str) -> FlowResult<Option<String>> {
    crate::require_grant("ui.show", "gui.pick_folder")?;
    Err(unsupported("gui.pick_folder"))
}

pub fn window(_title: &str, _width: i64, _height: i64, _resizable: bool) -> FlowResult<GuiWindow> {
    crate::require_grant("ui.show", "gui.window")?;
    Err(unsupported("gui.window"))
}

pub fn label(
    _window: &GuiWindow,
    _id: &str,
    _text: &str,
    _x: i64,
    _y: i64,
    _width: i64,
    _height: i64,
) -> FlowResult<GuiControl> {
    Err(unsupported("gui.label"))
}

pub fn input(
    _window: &GuiWindow,
    _id: &str,
    _value: &str,
    _x: i64,
    _y: i64,
    _width: i64,
    _height: i64,
) -> FlowResult<GuiControl> {
    Err(unsupported("gui.input"))
}

pub fn button(
    _window: &GuiWindow,
    _id: &str,
    _text: &str,
    _x: i64,
    _y: i64,
    _width: i64,
    _height: i64,
) -> FlowResult<GuiControl> {
    Err(unsupported("gui.button"))
}

pub fn show(_window: &GuiWindow) -> FlowResult<()> {
    Err(unsupported("gui.show"))
}

pub fn close(_window: &GuiWindow) -> FlowResult<()> {
    Err(unsupported("gui.close"))
}

pub fn text(_control: &GuiControl) -> FlowResult<String> {
    Err(unsupported("gui.text"))
}

pub fn set_text(_control: &GuiControl, _value: &str) -> FlowResult<()> {
    Err(unsupported("gui.set_text"))
}

pub fn set_enabled(_control: &GuiControl, _enabled: bool) -> FlowResult<()> {
    Err(unsupported("gui.set_enabled"))
}

pub fn next_event(_window: &GuiWindow, _timeout_ms: i64) -> FlowResult<GuiEvent> {
    Err(unsupported("gui.next_event"))
}
