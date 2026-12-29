# web-chat-client

Client chat trên wasm: nối WebSocket tới `demos/ws-chat-server`, gõ chữ để soạn, Enter để gửi. Lịch sử
lưu vào `localStorage` (còn nguyên sau reload), có tiếng báo, và chấm độ dài tin bằng worker. Không nối
được server thì vẫn dùng như sổ chat cục bộ.

## Chạy

```bash
cargo run -p flow-cli -- run demos/ws-chat-server/main.flow     # cửa sổ 1
cargo run -p flow-cli -- build demos/web-chat-client/main.flow --target web --out target/web-chat
npx serve -l 8080 target/web-chat     # cửa sổ 2, rồi mở http://localhost:8080
```

Dùng cổng khác 8080 thì thêm gốc đó vào `ws_origins` của server, nếu không server trả 403.

## API dùng

`web.ws_open`, `web.ws_state`, `web.ws_send`, `web.ws_send_bytes`, `web.ws_next`, `web.ws_next_bytes`,
`web.ws_close`, `web.loop`, `web.clear`, `web.text`, `web.rect`, `web.loaded`, `web.pressed`, `web.text_field`, `web.focus`, `web.focused`, `web.save`,
`web.load`, `web.sound`, `web.play`, `thread.submit`, `thread.poll`, `str.chars`,
`str.split/join/substring`, `list.slice`, `log.info`.

## Nó dạy gì

- `web.ws_open` trả handle ngay; kết nối mở sau. Hỏi `web.ws_state` mỗi frame.
- `web.ws_next` không chờ: gọi tới khi `none` để lấy hết message của frame này.
- Mất kết nối thì `ws_state` là `closed`; tự gọi lại `ws_open` nếu muốn nối lại.
- Gõ chữ dùng `web.text_field`, đừng ghép từ `web.pressed`: bộ gõ tiếng Việt và bàn phím điện thoại không gửi từng phím.
- `web.pressed(name)` chỉ đúng trong **một** frame; đang gõ thì chỉ thấy `Enter`, `Escape`, `Tab`.
- `web.save`/`web.load` là của trang (theo origin); đổi origin là mất lịch sử.
- Worker trả kết quả ở frame sau: `submit` rồi `poll`, không chặn frame hiện tại.
- Âm thanh chỉ phát sau lần click/phím đầu tiên (chính sách của trình duyệt).
