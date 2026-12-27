# api-server

HTTP service nhỏ, chạy tới khi `Ctrl-C` (drain rồi exit 0).

| Route | Việc |
|---|---|
| `GET /health` | `{"status":"ok"}` |
| `GET /time` | thời điểm hiện tại (UTC) |
| `POST /echo` | parse body JSON, trả `{ok, bytes, json}` |
| `POST /blob` | nhận tệp nhị phân bất kỳ, giữ trong bộ nhớ, trả `{bytes}` |
| `GET /blob` | trả lại đúng từng byte đã nhận |
| khác | 404 JSON |

## Chạy

```bash
cargo run -p flow-cli -- run demos/api-server/main.flow
curl http://127.0.0.1:8090/health
curl -X POST -d '{"a":1}' http://127.0.0.1:8090/echo
curl --data-binary @anh.png http://127.0.0.1:8090/blob
curl -o ban-sao.png http://127.0.0.1:8090/blob
```

## API dùng

`http.serve`, `http.response`, `http.request_bytes`, `http.response_bytes`, `shared.get/set`, `lifecycle.ready`, `json.parse`, `json.stringify`,
`time.format`, `now`, `log.info/warn`, `HttpRequest` (`method`/`path`/`body`), `match`.

## Nó dạy gì

- Một handler nhận **mọi** route; phân nhánh bằng `req.path`/`req.method`.
- `http.serve` bind **ngay** tại chỗ gọi nhưng chỉ nhận request sau `lifecycle.ready()`.
- `req.body` là `string`: tự `json.parse` nếu cần; parse lỗi thì trả JSON báo lỗi, không panic.
- `binary: true` cho phép nhận body không phải UTF-8 (không có thì 400): đọc bằng `http.request_bytes`,
  trả bằng `http.response_bytes`.
- State dùng chung giữa các request: module `shared` (bộ nhớ), hoặc file/database nếu cần giữ lại.