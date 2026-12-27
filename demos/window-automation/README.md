# window-automation

Điều khiển cửa sổ của **ứng dụng khác**: tìm theo tiêu đề, đưa lên trước, dời, click, gõ, gửi
tổ hợp phím, đọc cửa sổ đang ở trước.

## Chạy (Windows x64)

```bash
cargo run -p flow-cli -- run demos/window-automation/main.flow              # liệt kê 10 cửa sổ
cargo run -p flow-cli -- run demos/window-automation/main.flow -- "Untitled - Notepad"
```

Thao tác **thật** lên ứng dụng khác — chỉ chạy khi bạn biết mình đang nhắm cửa sổ nào.

## API dùng

`desktop.window`, `desktop.windows`, `desktop.foreground`, `desktop.focus`, `desktop.move`,
`desktop.click`, `desktop.type_text`, `desktop.key_press`, `os.platform`, `os.args`, `log.info`.

## Nó dạy gì

- `desktop.window(title)` tìm theo **tiêu đề**; không thấy là lỗi (`E4001`), nên dùng
  `desktop.windows()` để xem có gì trước.
- `Window` là handle move: truyền lại thì `clone(win)`; đọc `title`/`pid` như field thường.
- Ba capability riêng: `window.manage`, `input.mouse`, `input.keyboard` — cấp đúng cái dùng.
- Không có cơ chế "chờ cửa sổ sẵn sàng": tự kiểm bằng `desktop.windows()` nếu cần.