//! Test vision (Windows x64) trên Frame tổng hợp — không đọc màn hình thật.
//! `capture` chỉ chạy khi đặt `FLOW_GUI_CAPTURE_TEST=1` (nghiệm thu thủ công).

#![cfg(all(windows, feature = "vision"))]

use flow_std::vision::{self, Frame, Point};

/// Test cần quyền fs (ghi/đọc PNG ở thư mục tạm) và `screen.capture`; bản chụp thật cần thêm `window.manage`. `grants` là `OnceLock`: mọi test dùng cùng chuỗi.
fn grant() {
    flow_core::grants::init_grants(
        "\"fs.read\" = true\n\"fs.write\" = true\n\"screen.capture\" = true\n\"window.manage\" = true",
    );
}

fn frame(width: i64, height: i64, fill: [u8; 4]) -> Frame {
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for _ in 0..(width * height) {
        pixels.extend_from_slice(&fill);
    }
    Frame {
        width,
        height,
        pixels,
    }
}

fn put(frame: &mut Frame, x: i64, y: i64, color: [u8; 4]) {
    let index = ((y * frame.width + x) * 4) as usize;
    frame.pixels[index..index + 4].copy_from_slice(&color);
}

#[test]
fn pixel_search_finds_color_and_respects_region() {
    grant();
    let mut image = frame(6, 4, [0, 0, 0, 255]);
    put(&mut image, 4, 3, [255, 0, 0, 255]);

    let hit = vision::pixel_search(&image, "#FF0000", 0, None)
        .expect("tìm pixel phải thành công")
        .expect("phải thấy pixel đỏ");
    assert_eq!(hit, Point { x: 4, y: 3 });

    // Region không chứa pixel đỏ → none.
    let miss = vision::pixel_search(&image, "#FF0000", 0, Some("0,0,4,4")).expect("region hợp lệ");
    assert!(miss.is_none(), "{miss:?}");

    // Tolerance 8 chấp nhận màu gần.
    put(&mut image, 0, 0, [250, 5, 5, 255]);
    assert!(vision::pixel_search(&image, "#FF0000", 8, Some("0,0,1,1"))
        .expect("tolerance")
        .is_some());
    assert!(vision::pixel_search(&image, "#FF0000", 0, Some("0,0,1,1"))
        .expect("tolerance 0")
        .is_none());
}

#[test]
fn pixel_search_rejects_bad_input() {
    grant();
    let image = frame(2, 2, [0, 0, 0, 255]);

    let err = vision::pixel_search(&image, "do", 0, None).unwrap_err();
    assert_eq!(err.code, "E4005");

    let err = vision::pixel_search(&image, "#FFFFFF", 0, Some("0,0,5,5")).unwrap_err();
    assert_eq!(err.code, "E4001");
}

#[test]
fn find_locates_template_in_synthetic_frame() {
    grant();
    let dir = std::env::temp_dir().join(format!("flow-std-vision-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tạo thư mục tạm");

    // Template 6x4: nửa trái trắng, nửa phải đen — đủ đặc trưng cho NCC.
    let mut template = frame(6, 4, [0, 0, 0, 255]);
    for y in 0..4 {
        for x in 0..3 {
            put(&mut template, x, y, [255, 255, 255, 255]);
        }
    }
    let template_path = dir.join("template.png").to_string_lossy().to_string();
    vision::save(&template, &template_path).expect("ghi template PNG");

    // Frame 40x30 nền xám, dán template tại (12, 7).
    let mut haystack = frame(40, 30, [90, 90, 90, 255]);
    for y in 0..4 {
        for x in 0..6 {
            let index = (((y + 7) * haystack.width) + (x + 12)) as usize * 4;
            let source = ((y * template.width) + x) as usize * 4;
            haystack.pixels[index..index + 4].copy_from_slice(&template.pixels[source..source + 4]);
        }
    }

    let found = vision::find(&haystack, &template_path, 0.9, None)
        .expect("find phải thành công")
        .expect("phải thấy template");
    assert_eq!((found.x, found.y), (12, 7), "{found:?}");
    assert_eq!((found.width, found.height), (6, 4));
    assert!(found.score > 0.9, "score = {}", found.score);
    assert_eq!(found.center, Point { x: 15, y: 9 });

    // Region không chứa template → none.
    let miss =
        vision::find(&haystack, &template_path, 0.9, Some("0,0,10,10")).expect("region hợp lệ");
    assert!(miss.is_none(), "{miss:?}");

    // Template lớn hơn Frame → none.
    let small = frame(4, 3, [0, 0, 0, 255]);
    assert!(vision::find(&small, &template_path, 0.9, None)
        .expect("frame nhỏ")
        .is_none());

    // Ảnh mẫu không tồn tại.
    let missing =
        vision::find(&haystack, &format!("{template_path}.missing"), 0.9, None).unwrap_err();
    assert_eq!(missing.code, "E4007");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn save_writes_png() {
    grant();
    let dir = std::env::temp_dir().join(format!("flow-std-vision-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tạo thư mục tạm");
    let path = dir.join("frame.png");

    vision::save(&frame(2, 2, [1, 2, 3, 255]), &path.to_string_lossy()).expect("save PNG");

    let bytes = std::fs::read(&path).expect("đọc PNG");
    assert!(
        bytes.starts_with(&[0x89, b'P', b'N', b'G']),
        "không phải PNG"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// Chạy tay: `FLOW_GUI_CAPTURE_TEST=1 cargo test -p flow-std --features vision capture`
/// — cần phiên desktop thật; không chạy trong CI (và không đọc màn hình mặc định).
#[test]
fn capture_foreground_window_when_enabled() {
    grant();
    if std::env::var_os("FLOW_GUI_CAPTURE_TEST").is_none() {
        return;
    }
    let Ok(window) = flow_std::desktop::foreground() else {
        return;
    };
    let frame = vision::capture(&window).expect("capture phải thành công");
    assert!(frame.width > 0 && frame.height > 0);
    assert_eq!(
        frame.pixels.len(),
        (frame.width * frame.height * 4) as usize,
        "số byte pixel phải khớp kích thước"
    );
}

/// Đo throughput capture (mục tiêu PLAN §12: ≤ 20 ms/frame 1080p).
#[test]
fn capture_throughput_when_enabled() {
    grant();
    if std::env::var_os("FLOW_GUI_CAPTURE_TEST").is_none() {
        return;
    }
    let Ok(window) = flow_std::desktop::foreground() else {
        return;
    };

    const FRAMES: u32 = 20;
    let start = std::time::Instant::now();
    for _ in 0..FRAMES {
        let _ = vision::capture(&window).expect("capture phải thành công");
    }
    let per_frame = start.elapsed() / FRAMES;
    println!("capture trung bình: {per_frame:?}/frame");
}
