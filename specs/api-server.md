# API server kiểu FastAPI (`service` + `@app.get`)

Trạng thái: **ổn định từ 0.10.0** (`specs/language.md` §12), trừ `@grpc` còn `experimental`. Cách dùng nhanh: `docs/ai-guide.md` §5.16.

## 1. Cú pháp người dùng

Service khai báo bằng khối có tên, cấu hình bằng cặp `khoá giá_trị` (không dấu `=`):

```flow
service app1 {
    address "127.0.0.1:8080"
    docs true
    threads 8
    max_body "8MiB"
}

service app2 {
    address "127.0.0.1:8081"
    docs false
}
```

Route gắn vào hàm bằng annotation, giống FastAPI:

```flow
@app1.get("/users/{id}")
fn get_user(id: int) -> result<User, error> {
    return ok(User { id: id, name: "an" })
}

@app1.post("/users")
fn create_user(body: User) -> result<User, error> {
    return ok(body)
}
```

Quy tắc:
- `service` là **keyword mới** (không dùng `app1 { }` trần để tránh nhập nhằng với record literal).
- Tối đa **8 service**/chương trình; tên service duy nhất trong một namespace top-level.
- Decorator: `@<service>.<method>("path")`, method ∈ {get, post, put, patch, delete, ws, ws_hub}.
- Chương trình chỉ có **một** service được phép viết `@get(...)` (thiếu tên service).
- Khoá hợp lệ: `address` (bắt buộc), `docs`, `threads`, `max_body`, `ws_origins`, `max_ws_connections`, `max_ws_message`; giá trị là literal.
  Khoá lạ hoặc viết hai lần → `E6014` kèm gợi ý tên gần nhất (trước 0.8.1 bị bỏ qua im lặng).
- `max_body`: trần body một request, kể cả gRPC, viết `"512KiB"`, `"2MiB"` hoặc số byte, trong 1..8MiB (mặc định 8 MiB). Vượt →
  **413**, xét theo `Content-Length` trước khi đọc body. Trước 0.8.1 khoá này không có tác dụng.
- `docs` là `true`/`false`. `docs`, `max_body` sai giá trị hoặc thiếu `address` → `E6013`.
- `threads` ∈ 1..64 và
  `sum(threads) ≤ 64`. Từ 0.8.0 `threads` không còn tác dụng lúc chạy (mọi thứ async), giữ lại để code cũ không hỏng.
- `ws_origins`, `max_ws_connections`, `max_ws_message`: `specs/websocket.md` §1–§2; sai giá trị → `E6013`.
- Trùng `address` giữa hai service là lỗi compile.
- `http.serve` được phép song song với service (khác address).

## 2. Ngữ nghĩa route

- `{name}` là path parameter; kiểu lấy từ tham số hàm trùng tên (`int`, `string`, `float`, `bool`).
  Giá trị path segment được **percent-decode** (`%XX` UTF-8) trước khi parse/truyền cho handler;
  `+` trong path giữ nguyên (chỉ query dùng `+` = space).
- Tham số không có trong path:

  | Kiểu | Lấy từ |
  |---|---|
  | `string`, `int`, `float`, `bool` | query, bắt buộc có |
  | `option<kiểu đơn>` | query, thiếu → `none()` |
  | `record`, `list<T>`, `map<string, T>`, `JsonValue` | body JSON (luật đọc: `specs/language.md` §5.1) |
  | `bytes` | body thô |
  | `HttpRequest` | cả request: `method`, `path`, `query`, `headers` (khoá chữ thường), `body` |

  Tối đa một body và một `HttpRequest`, thêm nữa → `E6003`. `HttpRequest` đi chung với các tham số khác được. Kiểu khác → `E6003`/`E6004`;
  tham số `inout` → `E6003`.
- `bool` ở query và path nhận `true`, `1`, `false`, `0`; giá trị khác → 422 (trước 0.10.0 được coi là `false`).
  Query key và value đều percent-decode (`%XX` UTF-8) sau khi đổi `+` → space; `%` thiếu/sai hex giữ
  nguyên; byte không phải UTF-8 thay bằng U+FFFD (`percent_decode` trong `api.rs`).
- Handler trả `result<T, error>` (kiểu khác → `E6004`). `T` là `string`/`int`/`float`/`bool` → `text/plain; charset=utf-8`; `unit` → body
  rỗng; `record`, `list`, `map<string, …>`, `option`, enum không dữ liệu, `JsonValue` → `application/json`; `bytes` → `application/octet-stream`; `HttpResponse` → trả nguyên trạng
  (tự đặt status, header, body bằng `http.response`/`http.response_bytes`).
- Body không phải UTF-8 gửi tới route không có tham số `bytes` → **400** (`E4005`).
- Record lồng nhau và record khai trong module đều dùng được. Kiểu không có dạng JSON ở bất kỳ tầng nào → `E6004`.
- Body JSON sai → **422** `{"detail":"body: mon[0].gia: cần float, thấy string"}`: có đường dẫn tới chỗ sai, không chép dữ liệu của client.
  Path hoặc query sai → 422 `{"detail":"<tên> không hợp lệ"}`.
- Handler trả `err(...)` → 500 `{"detail":"lỗi nội bộ","code":"<mã>"}`, không trả `error.message` cho client để tránh lộ
  đường dẫn/payload; lỗi thật nằm ở log JSON phía server. Mọi chuỗi trong body lỗi (422/500/501) được escape JSON hợp lệ.
- Handler panic (tràn số, contract sai…) → 500 `{"error":{"code":"<mã>"}}` và một dòng log `error` (`specs/runtime.md` §5).
- **Chưa có**: middleware, đặt header chung cho mọi response. Đặt status hay header cho một route thì trả `HttpResponse`.
- `GET /health` có sẵn ở mọi service.

## 3. Ánh xạ runtime

- Mỗi service = một listener; HTTP xử lý **async** trên runtime tokio **dùng chung** của Flow
  (`worker = min(available_parallelism, 8)`), mỗi request là một task.
- Handler Flow là `async fn` (async ẩn đã có) chạy trong blocking pool qua `spawn_blocking` +
  `Handle::block_on` để API đồng bộ (`pg.*`, `redis.*`, `fs.*` sync, `process.run`) không chặn worker
  tokio của transport async; async bên trong handler vẫn `.await` bình thường trên runtime.
- Blocking bên trong handler (`fs` async, `process` async) vẫn đi qua `runtime::blocking_call`
  (permit), không chặn worker; lớp `spawn_blocking` là lưới an toàn cho API chưa có bản async.
- Giới hạn đồng thời của service async lấy từ `[runtime] max_concurrency` (mặc định 256).
  Permit tính theo **request** và chỉ lấy khi byte đầu của request tới (không phải khi mở kết
  nối), nên kết nối rảnh/preconnect không chiếm suất của request thật; chờ permit quá 250 ms →
  **503**. Kết nối WebSocket không giữ permit; trần của nó là `max_ws_connections`.
- Mỗi service nhận tối đa `2 × max_concurrency` kết nối cùng lúc; chạm trần thì **ngừng accept**
  (client chờ ở backlog của hệ điều hành) thay vì mở task không giới hạn.
- Đọc header 5 s, đọc body 15 s, **ghi response 5 s** (giống `http.serve`); quá hạn thì đóng kết
  nối và trả permit, để client không đọc không giữ được suất của request khác.
- Accept loop dừng ngoài ý muốn (kể cả panic) → `health` của service là **Failed**, không báo
  Healthy.
- Đăng ký listener chỉ bind socket và đăng ký service (không block): thiếu quyền `net.listen` (`E3002`) hay lỗi bind cổng
  (`E4009`) được in ra stderr và tiến trình thoát mã 1 trước khi chạy script (trước 0.8.0: thoát 101, không in gì).

### 3.1 Keep-alive (HTTP/1.1)

- **Giữ kết nối** khi: request đọc được trọn vẹn, client không gửi `Connection: close`, service chưa
  dừng, và kết nối chưa phục vụ đủ 1000 request. HTTP/1.1 giữ mặc định; HTTP/1.0 chỉ giữ khi client
  gửi `Connection: keep-alive`.
- Response mang `Connection: keep-alive` khi giữ, `Connection: close` khi đóng. Client luôn biết
  trước kết nối còn dùng được hay không.
- **Kết nối rảnh** giữa hai request chờ tối đa `[runtime] keepalive_idle` (mặc định `30s`) rồi đóng.
  Request đầu tiên trên kết nối mới vẫn dùng deadline đọc header 5 s, để preconnect không giữ chỗ lâu.
- **Pipelining tuần tự**: byte thừa sau body được giữ cho request kế tiếp và trả lời đúng thứ tự;
  không chạy song song nhiều handler trên một kết nối. Byte thừa vượt 16 KiB thì đóng kết nối.
- **Framing không hỗ trợ** (`Transfer-Encoding`, request target tuyệt đối, header lỗi) → trả lỗi rồi
  đóng kết nối, không cố đoán ranh giới request kế tiếp.
- **Shutdown**: ngừng accept, kết nối rảnh được đánh thức để đóng, request đang chạy nhận
  `Connection: close`; drain chờ chúng xong trong `shutdown_timeout`.
- `http.serve` (transport blocking) **không** đổi: vẫn `Connection: close` và
  half-close sau mỗi response.
- Cancellation: Ctrl-C → drain trong `shutdown_timeout`, đóng listener trước, huỷ request đang chờ.

## 4. Docs

- `docs true` bật `GET /openapi.json` + `GET /docs` (HTML tối giản, không CDN) **chỉ trên loopback**.
- OpenAPI 3.1 sinh từ chữ ký handler: `parameters` (path, query), `requestBody`, `responses`, và `components.schemas` cho mọi record/enum
  mà route dùng tới. Route WebSocket và gRPC không có trong tài liệu. Handler trả `HttpResponse` hoặc nhận `HttpRequest` thì phần đó không
  mô tả được.
- `docs false` (mặc định khi bind non-loopback) → 404.

## 5. WebSocket

`@app1.ws("/chat")` trên `fn chat(conn: WsConn) -> result<unit, error>`, `@app1.ws_hub("/ws")` trên `fn play(hub: WsHub) ->
result<unit, error>`: `specs/websocket.md`.

## 6. Mã lỗi compile (E6xxx)

| Mã | Nghĩa |
|---|---|
| E6001 | Route trùng (cùng service, method + path) |
| E6002 | Path pattern không hợp lệ (`{` không đóng, tên rỗng, trùng tên) |
| E6003 | Handler signature không khớp path/kiểu |
| E6004 | Kiểu không hỗ trợ cho body/response |
| E6005 | Decorator sai vị trí hoặc sai cú pháp |
| E6006 | Decorator trỏ service không tồn tại |
| E6007 | HTTP method không hỗ trợ |
| E6008 | Trùng `address` giữa các service |
| E6009 | Tổng `threads` vượt trần 64 |
| E6010 | Tên service trùng |
| E6011 | WebSocket signature sai |
| E6013 | `ws_origins`, `max_ws_connections`, `max_ws_message`, `max_body`, `docs` sai giá trị, hoặc thiếu `address` |
| E6014 | Khoá lạ hoặc viết hai lần trong khối `service` |

## 7. Nghiệm thu

1. Hai service, hai cổng, route độc lập; `/docs` bật/tắt đúng theo service.
2. Validation: `GET /users/abc` (path `int`) → 422 JSON có `detail`; thiếu query bắt buộc → 422.
3. `err(...)` → 500, body chỉ có mã, message nằm ở log.
4. 1.000 request đồng thời tới handler `sleep(100ms)` (đặt `max_concurrency` ≥ 1000) → xong trong
   ~150–300 ms, RAM < 30 MB. Đo thực tế (64 client, `max_concurrency = 64`): 585 TPS, p50 108 ms,
   RSS 5,6 MB — xem `docs/api-server-comparison.md`.
5. `Ctrl-C` khi có 1.000 request đang chờ → thoát trong `shutdown_timeout`.
6. 3.000 TPS/8 threads: p95 < 5 ms trên máy dev (đo và ghi `docs/perf.md`).
7. `e2e` + `selfhost` + golden xanh; V2 sinh cùng byte.
8. Body/response lồng, header, query `option`, 422 có đường dẫn, OpenAPI: `tests/suite/function/service-json`.

## 8. Không làm trong V1

TLS, HTTP/2, streaming response, multipart upload, auth built-in, DB/ORM, background task API,
dependency injection, middleware tuỳ biến.
