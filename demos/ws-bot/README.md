# ws-bot

Bot chat chạy trên Windows/Linux: tự nối tới server WebSocket bằng `ws.connect`, trả lời lệnh, và tự nối lại khi mất
kết nối.

| Gõ trong phòng | Bot trả lời |
|---|---|
| `!ping` | `pong` |
| `!online` | số người trong phòng (hỏi `GET /online`) |

## Chạy

```bash
cargo run -p flow-cli -- run demos/ws-chat-server/main.flow     # cửa sổ 1
cargo run -p flow-cli -- run demos/ws-bot/main.flow             # cửa sổ 2
# vào phòng bằng demos/web-chat-client hoặc client bất kỳ: ws://127.0.0.1:8091/room?name=an
```

Server khác thì đổi địa chỉ trong `main.flow` và quyền `network.http` trong `Flow.toml` (`wss://` là cổng 443).

## API dùng

`ws.connect`, `ws.next`, `ws.send`, `ws.join`, `ws.broadcast`, `http.get`, `sleep`, `log.info`, `log.warn`, `lifecycle.ready`, `job`.

## Nó dạy gì

- `ws.connect` trả `WsConn`, dùng y như trong handler của server.
- `conn.next()` trả `none` khi kết nối đã đóng, dù server đóng hay mất mạng. Muốn sống lâu thì tự nối lại, chờ lâu dần.
- Vòng đọc đang chờ mà vẫn cần gửi định kỳ: cho kết nối `join` một phòng rồi gửi bằng `ws.broadcast` từ `job`. `job` chỉ chạy
  sau `lifecycle.ready()`.
- Không cần gọi `close`: biến `conn` ra khỏi phạm vi thì tin đã `send` đi hết rồi mới đóng.
