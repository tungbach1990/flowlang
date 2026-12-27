# ws-chat-server

Phòng chat WebSocket khai báo bằng `service` + `@route`: một route HTTP `/health` và một route
WS `/room` echo lại từng message.

## Chạy

```bash
cargo run -p flow-cli -- run demos/ws-chat-server/main.flow
# nối bằng client bất kỳ: ws://127.0.0.1:8091/room
```

Gõ `/quit` trong phiên để server đóng bằng mã 1000.

## API dùng

`ws.recv`, `ws.send`, `ws.close`, `http.response` (qua service), `lifecycle.ready`,
`log.info`, `service` + `@chat.get` / `@chat.ws` (khai báo route).

## Nó dạy gì

- Handler WS nhận **đúng một** `WsConn` và trả `result<unit, error>`; sai chữ ký là `E6011`.
- `conn.recv()` trả `result<string>`; **chuỗi rỗng nghĩa là kết nối đã đóng**.
- Service tự mở cổng và giữ tiến trình; `lifecycle.ready()` chỉ để báo "đã sẵn sàng".
- Không có state chia sẻ giữa các kết nối: phòng chat thật cần state ở ngoài.