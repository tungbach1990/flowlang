# Nền tảng — cùng source, runtime tự chọn backend

Người viết **không** chọn nền, không đánh dấu, không truyền flag. Một file `.flow`, cùng lệnh
`flow build` / `flow run`; runtime quyết định backend theo nền đang chạy.

## 1. Backend theo nền

| Module | Windows | Linux |
|---|---|---|
| `desktop` | Win32 (`SetForegroundWindow`, `SendInput`, …) | X11: `wmctrl` (liệt kê/focus), `xdotool` (click/gõ), `xprop` |
| `vision` | `PrintWindow` + `image`/`imageproc` | **chưa có**: mọi hàm trả `E2015` |
| `gui` hộp thoại, cửa sổ | Win32 | **chưa có**: mọi hàm trả `E2015` |
| `fs`, `process`, `os`, `json`, `log`, `http`, `ws`, `core`, `lifecycle` | như nhau | như nhau |

Toạ độ `desktop.*` tính theo **window rect** ở cả hai nền, nên cùng một script cho cùng kết quả.

`os.platform()` trả `windows-x64`, `linux-x64`, `linux-arm64`, `macos-arm64` hoặc `macos-x64`. macOS chưa được hỗ trợ chính
thức: `desktop`, `vision`, `gui` trả `E2015`, và Flow chưa tự tải bộ dịch cho macOS/arm64 (`E5001`: cài Rust đúng phiên bản rồi
đặt `FLOW_TOOLCHAIN`).

## 2. Khi máy thiếu công cụ

`E2015`, kèm tên gói cần cài:

```
desktop.click cần 'xdotool' trên Linux — cài rồi chạy lại
```

Đây là lỗi **môi trường**, không phải "nền không hỗ trợ". Không cài gì thêm cho Windows.

## 3. Cài trên Linux

```bash
sudo apt install xdotool wmctrl x11-utils
```

(`x11-utils` cho `xprop`.)

## 4. Giới hạn

- Chỉ **X11**. Wayland thuần (không có XWayland) chưa hỗ trợ: `desktop.*` trả
  `E2015` nêu rõ cần X server.
- `vision` và `gui` chưa có backend Linux. `flow check` và `flow build` vẫn qua, lúc chạy mới trả `E2015`.
- CI kiểm ở mức **Xvfb**, không thay được kiểm trên desktop Linux thật.

## 5. Vì sao không thêm dependency Rust cho X11

Backend Linux gọi công cụ hệ thống qua `std::process`. Đổi lại: binary vẫn nhẹ, không kéo
GTK/Xlib, không phải xin phép dependency. Muốn native (`x11`, `gtk`) là quyết định riêng.