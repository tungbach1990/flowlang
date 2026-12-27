# WebSocket V1

Trạng thái: **đã chạy** (`demos/ws-chat-server`), bề mặt còn `experimental`. Khoá `max_ws_connections` trong thiết kế dưới
đây **chưa có tác dụng**: số kết nối đồng thời bị chặn bởi `threads`. `WsConn` chưa có `info()`.

## 1. Cú pháp

```flow
service app1 {
    address "127.0.0.1:8080"
    max_ws_connections 256
}

@app1.ws("/chat")
fn chat(conn: WsConn) -> result<unit, error> {
    while true {
        let msg = conn.recv()?
        if msg == "quit" {
            conn.close(1000)?
            return ok(())
        }
        conn.send("echo: " + msg)?
    }
}
```

- `@<service>.ws("path")`: một route WS trên service; cùng path không được trùng với route HTTP khác method.
- Handler nhận đúng **một** tham số kiểu `WsConn`, trả `result<unit, error>`; sai ⇒ **E6011**.
- `WsConn` là kiểu builtin của registry (`ws.recv`, `ws.send`, `ws.close`), không phải record người dùng.

## 2. Giao thức (RFC 6455, tối thiểu)

- Handshake: kiểm `Upgrade: websocket`, `Connection: Upgrade`, `Sec-WebSocket-Version: 13`,
  `Sec-WebSocket-Key` (16 byte base64); trả `101` + `Sec-WebSocket-Accept` = base64(SHA1(key + GUID)).
- Frame: hỗ trợ **text** (opcode 1), **close** (8), **ping** (9), **pong** (10). Binary (2) trả
  close 1003. Fragmentation (FIN=0) trả close 1003 ở V1.
- Client frame **bắt buộc mask**; server frame không mask. Frame chưa mask ⇒ close 1002.
- Payload tối đa `max_body` (mặc định 8 MiB) ⇒ vượt thì close 1009.
- Close handshake: nhận close → trả close cùng code → đóng TCP; timeout 1 s.

## 3. Runtime

- Mỗi kết nối chiếm một worker của `http::serve` (V1, blocking) ⇒ `max_ws_connections` phải ≤ `threads`;
  mặc định 256, nhưng bị chặn bởi `threads` (ghi rõ trong `/docs`).
- `conn.recv()` chờ frame; có deadline theo `[runtime] timeout` (không đặt thì chờ tới khi đóng).
- Cancellation: runtime huỷ ⇒ gửi close 1001 và đóng.

## 3.1 Tích hợp vào `http::serve` (quyết định kỹ thuật)

`http::serve` hiện trả `HttpResponse` rồi đóng/linger. Để nâng cấp connection mà không nhân đôi
server, thêm **một nhánh upgrade tường minh**:

1. `HttpResponse` thêm field `upgrade: Option<WsUpgrade>` (mặc định `None`). `WsUpgrade` mang
   `accept: String` (đã tính bằng `ws::ws_accept`) — **không** mang socket.
2. `api::dispatch_all` khi gặp route `ws` hợp lệ: trả `HttpResponse { status: 101, upgrade: Some(...) }`
   thay vì body.
3. `http::serve::handle_connection` sau khi ghi 101 (kèm `Upgrade`/`Connection`/`Accept`): thay vì
   `linger_close`, gọi `ws_loop(stream, handler)` — đọc frame (dùng `flow_std::ws::decode`), gọi
   handler WS, ghi frame (`encode`), cho tới close/timeout.
4. Handler WS chạy **cùng thread** với loop (đơn giản, không kênh): `WsConn` bọc `&mut TcpStream`
   + `recv/send/close` gọi codec trực tiếp. Vì vậy mỗi kết nối WS vẫn chiếm 1 worker (đã ghi §3).
5. `threads` phải ≥ `max_ws_connections`; nếu không, `/docs` ghi cảnh báo và kết nối thứ N+1 nhận 503.

Lý do không dùng axum: vendor offline thiếu axum (PLAN §19.4d). Lý do không kênh/thread riêng:
V1 ưu tiên đơn giản; tách sau nếu cần handler chạy song song với loop.

## 4. Mã lỗi

| Mã | Nghĩa |
|---|---|
| E6011 | Handler WS sai chữ ký (đã có) |
| E6020 | Handshake WebSocket không hợp lệ |
| E6021 | Frame vượt `max_body` |
| E6022 | Opcode/bit dự phòng không hỗ trợ |
| E6023 | Vượt `max_ws_connections` |

## 5. Nghiệm thu

1. Bắt tay bằng client chuẩn (ví dụ `websocat` hoặc test Rust tối giản) → 101, `Sec-WebSocket-Accept` đúng vector RFC.
2. Echo text: gửi "hi" → nhận "echo: hi"; gửi "quit" → close 1000.
3. Ping → pong; frame > `max_body` → close 1009; frame không mask → close 1002.
4. 2 client đồng thời nhận/ gửi độc lập; client thứ 257 (khi trần 256) bị từ chối 503.
5. `Ctrl-C` khi đang mở WS → close 1001 trong deadline.

## 6. Không làm trong V1

Binary frame, fragmentation, permessage-deflate, subprotocol negotiation, TLS (`wss`), backpressure
theo byte (chỉ theo frame), nhiều handler WS trên cùng path.
