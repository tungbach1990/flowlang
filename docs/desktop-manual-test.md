# Desktop + vision — nghiệm thu thủ công (M3)

Automation desktop chỉ có trên **Windows x64** và có thể đổi trạng thái máy, nên
phần input (click/gõ phím) **không chạy tự động trong CI**. Đây là protocol xác
nhận thủ công cho gate M3; kết quả ghi lại kèm ảnh chụp màn hình.

## Chuẩn bị

- Windows 10/11 x64, đang đăng nhập desktop (không phải phiên headless).
- Mở Notepad, gõ vài dòng, để cửa sổ hiện trên màn hình.
- Chụp một vùng nhỏ (một chữ hoặc một nút) bằng Snipping Tool, lưu thành
  `examples/target.png` (PNG).

## Kiểm tra tự động (không chạm input)

```bash
cargo test -p flow-std --features vision desktop
cargo test -p flow-std --features vision vision
```

Kỳ vọng: các test liệt kê cửa sổ / pixel_search / find trên Frame tổng hợp đều
xanh; test capture chỉ chạy khi đặt biến môi trường (xem dưới).

## Nghiệm thu capture

```bash
FLOW_GUI_CAPTURE_TEST=1 cargo test -p flow-std --features vision capture -- --nocapture
```

Kỳ vọng:
- `frame.width/height` khớp kích thước cửa sổ tiền cảnh.
- Dòng "capture trung bình" ≤ 20 ms/frame ở cửa sổ 1920×1080 (mục tiêu PLAN §12).

## Nghiệm thu click/gõ phím

```bash
cargo run -p flow-cli -- run examples/desktop.flow
```

Kỳ vọng:
- In `frame = <W>x<H>` khớp cửa sổ Notepad.
- Nếu `target.png` khớp: in `click tại x,y` và con trỏ nhảy đúng vị trí ảnh
  (sai số ≤ 2 px).
- Nếu không khớp: gửi `ctrl+s` và Notepad mở hộp thoại Save.
- Không có click nào rơi ra ngoài cửa sổ Notepad.

## Ghi lại

- Ảnh chụp màn hình trước/sau mỗi bước (Snipping Tool), lưu ngoài repo hoặc
  `docs/manual-runs/` (không commit ảnh lớn).
- stdout/stderr của lần chạy, phiên bản Windows, độ phân giải.

## Giới hạn đã biết

- Toạ độ tính từ window rect (gồm viền/title bar); cửa sổ DPI-scaled có thể lệch
  nếu hệ thống đổi scale giữa lúc chụp và lúc click.
- `PrintWindow` thất bại với một số cửa sổ GPU → fallback BitBlt chỉ chụp được
  phần không bị che.
- `SetForegroundWindow` có thể bị Windows từ chối (E4001) khi tiến trình không
  phải ứng dụng đang hoạt động.
