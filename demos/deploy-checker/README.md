# deploy-checker

Checklist trước khi phát hành: công cụ trên `PATH`, biến môi trường, file cấu hình, và một
lần gọi healthcheck. Có mục không đạt ⇒ exit 1 (dùng được làm gate CI).

## Chạy

```bash
cargo run -p flow-cli -- run demos/deploy-checker/main.flow
cargo run -p flow-cli -- run demos/deploy-checker/main.flow -- http://127.0.0.1:8090/health
```

## API dùng

`process.which`, `os.env.get`, `os.hostname`, `os.platform`, `os.args`,
`fs.exists`, `http.get`, `log.info/warn`, `match`, `err`.

## Nó dạy gì

- `process.which` trả `option`: `if let` để phân biệt "có" và "không có".
- `os.env.get` trả `result`: biến chưa đặt là **lỗi**, phải `try`/`catch`.
- Mỗi mục kiểm là một hàm nhỏ trả `bool`; tổng hợp rồi `return err(...)` nếu có mục hỏng.
- Cùng một file vừa là công cụ tay vừa là gate CI (exit code là hợp đồng).