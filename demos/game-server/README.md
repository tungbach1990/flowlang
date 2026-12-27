# game-server

Server trạng thái game: HTTP để đọc/ghi, WebSocket để đẩy cập nhật cho mọi người đang xem.
Trạng thái nằm trong bộ nhớ, dùng chung giữa các request và kết nối bằng module `shared`.

## Chạy

```bash
cargo run -p flow-cli -- run demos/game-server/main.flow
curl http://127.0.0.1:8092/state            # {"bumps":0,"updated":""}
curl http://127.0.0.1:8092/bump             # tăng bộ đếm, trả state mới, đẩy tới /feed
curl -X POST http://127.0.0.1:8092/reset    # về 0, trả số đếm cũ
# ws://127.0.0.1:8092/feed                  # nhận state hiện tại rồi mỗi lần /bump
```

## API dùng

`shared.get`, `shared.set`, `shared.update`, `shared.read`, `ws.broadcast`, `ws.join`, `ws.recv`,
`ws.send`, `ws.close`, `json.stringify`, `now`, `log.info`, `lifecycle.ready`, `service` +
`@game.get`/`@game.post`/`@game.ws`.

## Nó dạy gì

- Ô nhớ dùng chung là một hàm không tham số (`fn world() -> World`); `shared.*` nhận **tên** hàm đó.
- `shared.update` là nguyên tử: 1.000 request `/bump` cùng lúc thì đếm đúng 1.000. Đọc ra bằng
  `shared.get` rồi ghi lại bằng `shared.set` thì mất lần đếm.
- Hàm sửa ô nhớ phải thuần (`E2025`): đọc đồng hồ, gọi mạng ở ngoài rồi truyền kết quả vào.
- State mất khi tắt server. Cần giữ thì ghi thêm ra file/database.
- WS và HTTP dùng **cùng** một service/cổng — một tiến trình, một cổng.
