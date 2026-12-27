# api-server

HTTP service nhỏ, chạy tới khi `Ctrl-C` (drain rồi exit 0).

| Route | Việc |
|---|---|
| `GET /health` | `{"status":"ok"}` |
| `GET /time` | thời điểm hiện tại (UTC) |
| `POST /echo` | parse body JSON, trả `{ok, bytes, json}` |
| khác | 404 JSON |

## Chạy

```bash
cargo run -p flow-cli -- run demos/api-server/main.flow
curl http://127.0.0.1:8090/health
curl -X POST -d '{"a":1}' http://127.0.0.1:8090/echo
```

## API dùng

`http.serve`, `http.response`, `lifecycle.ready`, `json.parse`, `json.stringify`,
`time.format`, `now`, `log.info/warn`, `HttpRequest` (`method`/`path`/`body`), `match`.

## Nó dạy gì

- Một handler nhận **mọi** route; phân nhánh bằng `req.path`/`req.method`.
- `http.serve` bind **ngay** tại chỗ gọi nhưng chỉ nhận request sau `lifecycle.ready()`.
- `req.body` là `string`: tự `json.parse` nếu cần; parse lỗi thì trả JSON báo lỗi, không panic.
- Không có biến global ⇒ state dùng chung giữa các request phải ra ngoài (file/db/service).