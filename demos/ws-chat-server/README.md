# ws-chat-server

Phòng chat WebSocket thật: ai trong phòng cũng nhận tin của nhau, người mới vào nhận lại 50 tin
gần nhất. Khai báo bằng `service` + `@route`:

| Route | Việc |
|---|---|
| `GET /online` | số người đang trong phòng |
| `ws /room?name=an` | phòng chat; gõ `/quit` để thoát (server đóng bằng mã 1000) |
| `ws /relay` | chuyển tiếp message nhị phân cho những người khác |

## Chạy

```bash
cargo run -p flow-cli -- run demos/ws-chat-server/main.flow
# nối bằng client bất kỳ: ws://127.0.0.1:8091/room?name=an
# hoặc client viết bằng Flow: demos/web-chat-client (trình duyệt), demos/ws-bot (Windows/Linux)
```

## API dùng

`ws.next`, `ws.next_bytes`, `ws.send`, `ws.send_bytes`, `ws.close`, `ws.join`, `ws.leave`, `ws.id`,
`ws.request`, `ws.broadcast`, `ws.broadcast_bytes`, `ws.count`, `shared.read`, `shared.update`,
`lifecycle.ready`, `log.info`, `service` + `@chat.get` / `@chat.ws`.

## Nó dạy gì

- `conn.next()` trả `option<string>`: `none` là client đã đi. (`conn.recv()` trả chuỗi rỗng khi đóng,
  nên không phân biệt được với tin rỗng.)
- Kết nối chờ tin **không giữ thread**: 2.000 người rảnh không cần `threads` 2000.
- `ws.broadcast` không chờ client chậm: client không đọc kịp bị ngắt, phòng không chậm theo.
- Trang web khác gốc bị từ chối `403`, trừ khi có trong `ws_origins`.
- Lịch sử dùng `shared.*` (bộ nhớ, mất khi tắt). Cần giữ lại thì ghi ra file hoặc database.
