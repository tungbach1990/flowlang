# game-server

Server trạng thái game: HTTP để đọc/ghi, WebSocket để đẩy cập nhật. State lưu ở
`target/demo-game/state.json` — vì Flow **không có biến global**, và nhiều worker phải thấy
cùng một state.

## Chạy

```bash
cargo run -p flow-cli -- run demos/game-server/main.flow
curl http://127.0.0.1:8092/state     # {"bump":"0","updated":"0"}
curl http://127.0.0.1:8092/bump      # tăng bộ đếm, trả state mới
# ws://127.0.0.1:8092/feed           # gửi "feed: {...}" rồi echo từng message
```

## API dùng

`http.response` (qua service), `service` + `@game.get`/`@game.ws`, `ws.send`, `ws.recv`,
`ws.close`, `json.parse/stringify/get_at`, `fs.exists/read_text/write_text/mkdir`,
`now`, `map.*`, `list.sort`, `int`, `log.info`, `lifecycle.ready`.

## Nó dạy gì

- Route khai báo: `@game.get("/state")`, `@game.ws("/feed")`; handler không tham số cho GET.
- Không có global ⇒ state ra file; đây là mẫu đúng cho service nhiều thread.
- `json.stringify(map<string, string>)` cho JSON hợp lệ; tự ghép chuỗi thì dễ sai dấu phẩy.
- WS và HTTP dùng **cùng** một service/cổng — một tiến trình, một cổng.