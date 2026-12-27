# http-client-tool

Gọi API ra ngoài: `GET` có retry, `POST` JSON, tải file, rồi ghi báo cáo. **Cần mạng** (đây là
demo duy nhất trong bộ cần internet).

## Chạy

```bash
cargo run -p flow-cli -- run demos/http-client-tool/main.flow
cargo run -p flow-cli -- run demos/http-client-tool/main.flow -- https://example.com
DEMO_URL=https://example.org cargo run -p flow-cli -- run demos/http-client-tool/main.flow
```

Thứ tự lấy địa chỉ: tham số → `DEMO_URL` → `https://example.com`.

## API dùng

`http.get`, `http.post`, `http.download`, `json.parse`, `json.set`, `json.stringify`,
`fs.mkdir/read_text/write_text`, `os.args`, `os.env.get`, `os.hostname`, `os.platform`,
`log.info/error`.

## Nó dạy gì

- `http.get(url, timeout:, retries:)` — retry chỉ áp cho lỗi transport, không retry 4xx/5xx.
- Dựng payload bằng `json.set` (cây bất biến, trả cây mới) thay vì ghép chuỗi.
- `HttpResponse` đọc được `status`/`body`/`headers` như field thường.
- Mọi lời gọi mạng đều cần capability `network.http` với glob `host:port/**`.