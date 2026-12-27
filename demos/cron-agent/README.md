# cron-agent

Job định kỳ: mỗi 5 giây gọi một lệnh hệ thống, đọc stdout/exit code, ghi log có cấu trúc và
nối vào file. Thêm một job `cron` lúc 02:00 UTC.

## Chạy

```bash
cargo run -p flow-cli -- run demos/cron-agent/main.flow            # daemon, Ctrl-C để dừng
cargo run -p flow-cli -- run demos/cron-agent/main.flow --job tick  # chạy đúng một lần
```

## API dùng

`process.run`, `os.env.get`, `os.platform`, `now`, `time.format`, `path.dir`,
`fs.mkdir/append_text`, `str.split/trim`, `bool`, `option` (`some`/`none`), `log.info/warn`,
và cú pháp `job ... every`/`cron`.

## Nó dạy gì

- `job` giữ tiến trình sống; `flow run --job <tên>` chạy một lần rồi thoát (hợp với cron/systemd).
- `os.env.get` trả `result`: gói lại thành `option` (`env_or_none`) để chỗ dùng đọc gọn.
- `bool("true")` trả `result<bool>`: so sánh với `ok(true)` thay vì `unwrap`.
- Ghi log **có cấu trúc** (`log.info("tick", fields: {...})`) vì job chạy nhiều lần.