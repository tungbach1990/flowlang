# web-chat-client

Sổ chat **cục bộ** trên wasm: gõ chữ để soạn, Enter để gửi, lịch sử lưu vào `localStorage`
(còn nguyên sau reload), phát tiếng báo, và chấm độ dài tin bằng worker.

Chưa có WebSocket client trên wasm (P6) nên đây không phải chat qua mạng — nhưng mọi thứ khác
(bàn phím, vẽ, lưu, âm thanh, worker) là thật.

## Chạy

```bash
cargo run -p flow-cli -- build demos/web-chat-client/main.flow --target web --out target/web-chat
npx serve target/web-chat     # rồi mở index.html
```

## API dùng

`web.loop`, `web.clear`, `web.text`, `web.rect`, `web.loaded`, `web.pressed`, `web.save`,
`web.load`, `web.sound`, `web.play`, `thread.submit`, `thread.poll`, `str.chars`,
`str.split/join/substring`, `list.slice`, `log.info`.

## Nó dạy gì

- `web.pressed(name)` chỉ đúng trong **một** frame — dùng cho gõ phím, không dùng `web.key`.
- `web.save`/`web.load` là của trang (theo origin); đổi origin là mất lịch sử.
- Worker trả kết quả ở frame sau: `submit` rồi `poll`, không chặn frame hiện tại.
- Âm thanh chỉ phát sau lần click/phím đầu tiên (chính sách của trình duyệt).