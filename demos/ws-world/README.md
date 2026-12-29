# ws-world

Server game nhỏ: mọi kết nối WebSocket vào **một** handler (`@world.ws_hub`), handler giữ cả thế giới trong biến cục bộ và chạy nhịp 50 ms.

| Route | Việc |
|---|---|
| `ws_hub /ws?name=an` | vào thế giới; gửi `left`, `right`, `up`, `down`, `who`, `quit` |
| `POST /say/{text}` | thông báo tới mọi người đang chơi, gửi từ ngoài hub |
| `POST /push` | gửi body nhị phân tới mọi người |

## Chạy

```bash
cargo run -p flow-cli -- run demos/ws-world/main.flow
# nối bằng client bất kỳ: ws://127.0.0.1:8092/ws?name=an
```

Ctrl+C: chỗ đứng của mọi người được lưu vào `save/world.json` rồi chương trình mới thoát.

## API dùng

`hub.next`, `hub.send`, `hub.send_bytes`, `hub.send_many`, `hub.send_many_bytes`, `hub.close`, `hub.request`, `ws.send_many`,
`ws.send_many_bytes`, `time.ms`, `shared.get/set`, `json.decode`, `fs.*`, `service` + `@world.ws_hub`.

## Nó dạy gì

- Trạng thái chỉ một nơi sửa: không khoá, không tranh chấp, thứ tự tin rõ ràng. So với `ws-chat-server` (mỗi kết nối một handler).
- `hub.next(time.ms(due - int(now())))` dậy ngay khi có tin hoặc đúng lúc tới nhịp.
- Sự kiện `stop` là chỗ lưu dữ liệu; không cần file cờ hay bắt tín hiệu.
- `api_spans = false` trong `Flow.toml` tắt đo từng lời gọi API, còn log, lỗi và trace mỗi lượt.
- Một lệnh lỗi mà để `?` đi ra khỏi handler thì cả server dừng. Demo này chỉ có lỗi khi gửi quá cỡ hoặc lưu hỏng; game thật nên bọc
  từng lệnh bằng `try` như `docs/ai-guide.md` §5.17.
