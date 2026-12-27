//! `vision` trên nền chưa có backend — cùng kiểu dữ liệu, mọi hàm trả `E2015`.

use flow_core::{FlowError, FlowResult};

use crate::desktop::Window;

#[derive(Debug, Clone)]
pub struct Frame {
    pub width: i64,
    pub height: i64,
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

#[derive(Debug, Clone)]
pub struct Match {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    pub score: f64,
    pub center: Point,
}

fn unsupported(api: &str) -> FlowError {
    FlowError::new(
        "E2015",
        format!(
            "{api}: nền {} chưa có backend vision (xem specs/platform.md)",
            std::env::consts::OS
        ),
    )
}

pub fn capture(_window: &Window) -> FlowResult<Frame> {
    crate::require_grant("screen.capture", "vision.capture")?;
    Err(unsupported("vision.capture"))
}

pub fn find(
    _frame: &Frame,
    _image: &str,
    _confidence: f64,
    _region: Option<&str>,
) -> FlowResult<Option<Match>> {
    crate::require_grant("screen.capture", "vision.find")?;
    Err(unsupported("vision.find"))
}

pub fn pixel_search(
    _frame: &Frame,
    _color: &str,
    _tolerance: i64,
    _region: Option<&str>,
) -> FlowResult<Option<Point>> {
    crate::require_grant("screen.capture", "vision.pixel_search")?;
    Err(unsupported("vision.pixel_search"))
}

pub fn save(_frame: &Frame, _path: &str) -> FlowResult<()> {
    Err(unsupported("vision.save"))
}
