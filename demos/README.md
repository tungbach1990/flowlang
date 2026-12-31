# Demo sản phẩm Flow

Mỗi thư mục con là **một sản phẩm chạy được**, không phải snippet:

```
demos/<tên>/
  main.flow     chương trình (entry point)
  Flow.toml     manifest: capability + limit
  README.md     nó làm gì, chạy sao, dùng API nào
```

Gate `flow-tools check-demos` kiểm hai điều:

1. mỗi thư mục có đủ 3 file trên và `main.flow` phải `flow check` sạch;
2. **hợp** tất cả demo phải dùng **mọi API** trong `registry/*.toml` — thêm API mới
   mà không demo nào dùng là gate đỏ.

Chạy một demo:

```bash
cargo run -p flow-cli -- run demos/<tên>/main.flow
```

> Trạng thái: chạy `flow-tools check-demos` để kiểm số demo và độ phủ API hiện tại.

## Danh sách

| # | Demo | Sản phẩm | API chính |
|---|---|---|---|
| 1 | `todo-cli` | quản lý việc bằng file JSON | `fs.*`, `json.*`, `os.args`, `log.*` |
| 2 | `file-organizer` | phân loại thư mục theo đuôi/tuổi file | `fs.find/list/copy/mkdir/delete`, `path.*` |
| 3 | `log-analyzer` | đọc log, thống kê, xuất báo cáo | `str.*`, `map.*`, `list.sort_by`, `time.format` |
| 4 | `http-client-tool` | gọi API, gửi và lưu dữ liệu nhị phân | `http.get/post/post_bytes/download`, `fs.read_bytes/write_bytes` |
| 5 | `api-server` | HTTP service có route, nhận và trả tệp nhị phân | `http.serve/response/response_bytes`, `shared.*` |
| 6 | `ws-chat-server` | phòng chat WebSocket nhiều người, lịch sử trong bộ nhớ | `ws.next/join/broadcast`, `shared.*` |
| 6b | `ws-bot` | bot chat Windows/Linux, tự nối lại | `ws.connect`, `ws.broadcast`, `job` |
| 6c | `ws-world` | thế giới nhiều người chơi, một handler giữ mọi trạng thái, lưu khi tắt | `@svc.ws_hub`, `hub.*`, `ws.send_many`, `time.ms` |
| 7 | `process-monitor` | bảng tiến trình + kill có xác nhận | `process.*`, `os.platform` |
| 8 | `backup-rotator` | sao lưu và dọn bản cũ theo tuổi | `fs.find`, `fs.delete(dry_run)`, `path.*` |
| 9 | `data-migrator` | đổi schema JSON hàng loạt | `json.set/get_at/stringify`, `list.*` |
| 10 | `clipboard-helper` | biến clipboard thành file / ngược lại | `clipboard.get/put`, `gui.msgbox` |
| 11 | `cron-agent` | job định kỳ + log có cấu trúc | `job every/cron`, `lifecycle.ready` |
| 12 | `gui-form-app` | form đầy đủ control + event loop | `gui.*` (15 API) |
| 13 | `window-automation` | điều khiển cửa sổ ứng dụng khác | `desktop.*` (8 API) |
| 14 | `screenshot-monitor` | chụp và dò điểm ảnh theo màu | `vision.*` (4 API) |
| 15 | `game-web` | game 200 nhân vật trên wasm | `web.*` (19 API) |
| 16 | `thread-pipeline` | xử lý song song có đo | `thread.*` (7 API) |
| 17 | `web-chat-client` | client chat trên wasm nối tới `ws-chat-server` | `web.ws_*`, `web.*`, `thread.submit` |
| 17b | `web-map` | bản đồ tải từ file, phóng to bằng bánh xe, kéo chuột phải, đặt tên ô | `web.file_open/file_text`, `web.wheel`, `web.double_clicked`, `web.text_field` |
| 17c | `3d-scene` | cảnh 3D có texture, bóng nắng, nhà từ file lưới, nhân vật 2D bị nhà che | `gfx.*` (19 API), `web.file_bytes`, `web.free_image`, `bytes.push_*` |
| 18 | `game-server` | server trạng thái game (HTTP + ws) trong bộ nhớ | `shared.*`, `ws.broadcast`, `service` |
| 19 | `bench-harness` | đo hiệu năng bằng chính Flow | `now`, `sleep`, `thread.*`, `fs` |
| 20 | `deploy-checker` | kiểm môi trường trước khi phát hành | `os.*`, `process.*`, `fs.*`, `http.get` |
| 21 | `text-tools` | công cụ xử lý chuỗi, băm, mã hoá và rút số | `str.*`, `bytes.*`, `list.range/contains/reverse`, `os.read_line/read_all`, `math.random_int` |
