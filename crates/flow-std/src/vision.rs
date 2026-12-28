//! `vision` — chụp cửa sổ, tìm ảnh mẫu, tìm pixel (Windows x64). Chữ ký khớp
//! `registry/vision.toml`.
//!
//! `Frame` là ảnh RGBA8 của window rect (cùng toạ độ với `desktop.*`).
//! `region` của `find`/`pixel_search` dạng `"x,y,width,height"` trong Frame;
//! `color` dạng `"#RRGGBB"`. `confidence` là điểm NCC đã kẹp về [0,1] — không
//! phải xác suất.
//!
//! `unsafe` chỉ nằm trong `capture_pixels` (GDI); mọi handle đều được giải phóng
//! trước khi trả về.

use flow_core::{FlowError, FlowResult};

use crate::desktop::Window;

#[derive(Debug, Clone)]
pub struct Frame {
    pub width: i64,
    pub height: i64,
    /// RGBA8, hàng từ trên xuống.
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Match {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    /// Điểm NCC trong [0,1] — tương quan, không phải xác suất.
    pub score: f64,
    pub center: Point,
}

#[cfg(windows)]
pub fn capture(window: &Window) -> FlowResult<Frame> {
    crate::require_grant("screen.capture", "vision.capture")?;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

    let mut rect = RECT::default();
    // SAFETY: `rect` là biến cục bộ; HWND lấy từ Window đã kiểm khi tạo.
    unsafe { GetWindowRect(window.hwnd(), &mut rect) }
        .map_err(|e| FlowError::new("E4001", format!("vision.capture: {e}")))?;

    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return Err(FlowError::new(
            "E4001",
            format!("vision.capture: cửa sổ có kích thước {width}x{height}"),
        ));
    }

    // SAFETY: xem `capture_pixels`.
    let pixels = unsafe { capture_pixels(window.hwnd(), rect, width, height) }?;
    Ok(Frame {
        width: i64::from(width),
        height: i64::from(height),
        pixels,
    })
}

/// Chụp window rect: ưu tiên PrintWindow (chụp được cả cửa sổ bị che), fallback
/// BitBlt từ màn hình. Mọi handle được giải phóng trước khi trả về.
#[cfg(windows)]
unsafe fn capture_pixels(
    hwnd: windows::Win32::Foundation::HWND,
    rect: windows::Win32::Foundation::RECT,
    width: i32,
    height: i32,
) -> FlowResult<Vec<u8>> {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    use windows::Win32::Foundation::{HANDLE, HWND};
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ, SRCCOPY,
    };
    use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};

    // SAFETY: toàn bộ block dựng DC/DIB cục bộ, kiểm từng bước và luôn cleanup.
    unsafe {
        // HWND(std::ptr::null_mut()) = toàn màn hình (GetDC(NULL)).
        let screen = GetDC(HWND(std::ptr::null_mut()));
        if screen.is_invalid() {
            return Err(FlowError::new("E4001", "vision.capture: GetDC thất bại"));
        }
        let memory = CreateCompatibleDC(screen);
        if memory.is_invalid() {
            ReleaseDC(HWND(std::ptr::null_mut()), screen);
            return Err(FlowError::new(
                "E4001",
                "vision.capture: CreateCompatibleDC thất bại",
            ));
        }

        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // Chiều cao âm: DIB top-down, khớp thứ tự hàng của Frame.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut c_void = null_mut();
        let dib = match CreateDIBSection(
            memory,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            HANDLE::default(),
            0,
        ) {
            Ok(dib) if !bits.is_null() => dib,
            _ => {
                let _ = DeleteDC(memory);
                ReleaseDC(HWND(std::ptr::null_mut()), screen);
                return Err(FlowError::new(
                    "E4001",
                    "vision.capture: CreateDIBSection thất bại",
                ));
            }
        };
        let previous = SelectObject(memory, HGDIOBJ(dib.0));

        // PrintWindow chụp được cửa sổ bị che; PW_RENDERFULLCONTENT = 2.
        let printed = PrintWindow(hwnd, memory, PRINT_WINDOW_FLAGS(2)).as_bool();
        let copied = if printed {
            true
        } else {
            BitBlt(
                memory, 0, 0, width, height, screen, rect.left, rect.top, SRCCOPY,
            )
            .is_ok()
        };

        let result = if copied {
            let count = (width as usize) * (height as usize);
            let raw = std::slice::from_raw_parts(bits as *const u8, count * 4);
            let mut pixels = Vec::with_capacity(count * 4);
            for &[blue, green, red, _] in raw.as_chunks::<4>().0 {
                // DIB 32bpp là BGRA; Frame dùng RGBA với alpha = 255.
                pixels.extend_from_slice(&[red, green, blue, 255]);
            }
            Ok(pixels)
        } else {
            Err(FlowError::new(
                "E4001",
                "vision.capture: PrintWindow và BitBlt đều thất bại",
            ))
        };

        SelectObject(memory, previous);
        let _ = DeleteObject(HGDIOBJ(dib.0));
        let _ = DeleteDC(memory);
        ReleaseDC(HWND(std::ptr::null_mut()), screen);

        result
    }
}

pub fn find(
    frame: &Frame,
    image_path: &str,
    confidence: f64,
    region: Option<&str>,
) -> FlowResult<Option<Match>> {
    crate::require_grant("screen.capture", "vision.find")?;
    if !(0.0..=1.0).contains(&confidence) {
        return Err(FlowError::new(
            "E4001",
            format!("vision.find: confidence phải trong 0..1, thấy {confidence}"),
        ));
    }
    if !flow_core::grants::allows("fs.read", image_path) {
        return Err(FlowError::new(
            "E3002",
            format!("fs.read: '{image_path}' ngoài scope được cấp trong Flow.toml"),
        ));
    }
    let (rx, ry, rw, rh) = region_of(frame, region, "vision.find")?;

    let template = image::open(image_path).map_err(|e| match e {
        image::ImageError::IoError(ref io) if io.kind() == std::io::ErrorKind::NotFound => {
            FlowError::new(
                "E4007",
                format!("vision.find: không thấy ảnh mẫu {image_path:?}"),
            )
        }
        other => FlowError::new(
            "E4001",
            format!("vision.find: không đọc được {image_path:?}: {other}"),
        ),
    })?;
    let template = template.to_luma8();
    let (template_width, template_height) = template.dimensions();

    if i64::from(template_width) > rw || i64::from(template_height) > rh {
        return Ok(None);
    }

    let frame_image = image::DynamicImage::ImageRgba8(frame_image(frame)?);
    let cropped =
        image::imageops::crop_imm(&frame_image, rx as u32, ry as u32, rw as u32, rh as u32)
            .to_image();
    let haystack = image::DynamicImage::ImageRgba8(cropped).to_luma8();

    let scores = imageproc::template_matching::match_template(
        &haystack,
        &template,
        imageproc::template_matching::MatchTemplateMethod::CrossCorrelationNormalized,
    );

    let mut best: Option<(f32, u32, u32)> = None;
    for (x, y, pixel) in scores.enumerate_pixels() {
        let score = pixel[0];
        if !score.is_finite() {
            continue;
        }
        if best.map(|(best, _, _)| score > best).unwrap_or(true) {
            best = Some((score, x, y));
        }
    }

    let Some((raw_score, x, y)) = best else {
        return Ok(None);
    };
    // NCC nằm trong [-1, 1]; confidence của Flow là [0, 1] nên kẹp lại.
    let score = f64::from(raw_score.clamp(0.0, 1.0));
    if score < confidence {
        return Ok(None);
    }

    let x = rx + i64::from(x);
    let y = ry + i64::from(y);
    let width = i64::from(template_width);
    let height = i64::from(template_height);
    Ok(Some(Match {
        x,
        y,
        width,
        height,
        score,
        center: Point {
            x: x + width / 2,
            y: y + height / 2,
        },
    }))
}

pub fn pixel_search(
    frame: &Frame,
    color: &str,
    tolerance: i64,
    region: Option<&str>,
) -> FlowResult<Option<Point>> {
    crate::require_grant("screen.capture", "vision.pixel_search")?;
    let (red, green, blue) = parse_color(color)?;
    let tolerance = tolerance.clamp(0, 255) as i32;
    let (rx, ry, rw, rh) = region_of(frame, region, "vision.pixel_search")?;

    for y in ry..ry + rh {
        for x in rx..rx + rw {
            let index = (y * frame.width + x) as usize * 4;
            let close = (i32::from(frame.pixels[index]) - red).abs() <= tolerance
                && (i32::from(frame.pixels[index + 1]) - green).abs() <= tolerance
                && (i32::from(frame.pixels[index + 2]) - blue).abs() <= tolerance;
            if close {
                return Ok(Some(Point { x, y }));
            }
        }
    }
    Ok(None)
}

pub fn save(frame: &Frame, path: &str) -> FlowResult<()> {
    if !flow_core::grants::allows("fs.write", path) {
        return Err(FlowError::new(
            "E3002",
            format!("fs.write: '{path}' ngoài scope được cấp trong Flow.toml"),
        ));
    }
    let image = frame_image(frame)?;
    image
        .save_with_format(path, image::ImageFormat::Png)
        .map_err(|e| {
            let code = match &e {
                image::ImageError::IoError(io)
                    if io.kind() == std::io::ErrorKind::PermissionDenied =>
                {
                    "E4004"
                }
                _ => "E4001",
            };
            FlowError::new(code, format!("vision.save {path}: {e}"))
        })
}

fn frame_image(frame: &Frame) -> FlowResult<image::RgbaImage> {
    image::RgbaImage::from_raw(
        frame.width as u32,
        frame.height as u32,
        frame.pixels.clone(),
    )
    .ok_or_else(|| {
        FlowError::new(
            "E4001",
            format!(
                "vision: Frame {}x{} không khớp {} byte pixel",
                frame.width,
                frame.height,
                frame.pixels.len()
            ),
        )
    })
}

/// `"x,y,width,height"` (bỏ trống = toàn Frame), kiểm biên.
fn region_of(
    frame: &Frame,
    region: Option<&str>,
    operation: &str,
) -> FlowResult<(i64, i64, i64, i64)> {
    let Some(text) = region else {
        return Ok((0, 0, frame.width, frame.height));
    };
    let numbers: Vec<i64> = text
        .split(',')
        .map(|part| part.trim().parse::<i64>())
        .collect::<Result<_, _>>()
        .map_err(|_| {
            FlowError::new(
                "E4001",
                format!("{operation}: region phải là \"x,y,width,height\", thấy {text:?}"),
            )
        })?;
    let [x, y, width, height] = numbers[..] else {
        return Err(FlowError::new(
            "E4001",
            format!("{operation}: region phải có 4 số, thấy {text:?}"),
        ));
    };
    if x < 0
        || y < 0
        || width <= 0
        || height <= 0
        || x.checked_add(width).is_none_or(|end| end > frame.width)
        || y.checked_add(height).is_none_or(|end| end > frame.height)
    {
        return Err(FlowError::new(
            "E4001",
            format!(
                "{operation}: region {text:?} ngoài Frame {}x{}",
                frame.width, frame.height
            ),
        ));
    }
    Ok((x, y, width, height))
}

fn parse_color(color: &str) -> FlowResult<(i32, i32, i32)> {
    let hex = color.trim().strip_prefix('#').unwrap_or(color.trim());
    if hex.len() != 6 || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err(FlowError::new(
            "E4005",
            format!("vision.pixel_search: color phải là \"#RRGGBB\", thấy {color:?}"),
        ));
    }
    let red = i32::from_str_radix(&hex[0..2], 16).unwrap_or(0);
    let green = i32::from_str_radix(&hex[2..4], 16).unwrap_or(0);
    let blue = i32::from_str_radix(&hex[4..6], 16).unwrap_or(0);
    Ok((red, green, blue))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_of_rejects_overflowing_region() {
        let frame = Frame {
            width: 4,
            height: 4,
            pixels: vec![0u8; 4 * 4 * 4],
        };
        let region = "9223372036854775807,0,10,10";
        let error = region_of(&frame, Some(region), "vision.find").unwrap_err();
        assert_eq!(error.code, "E4001");
    }
}
