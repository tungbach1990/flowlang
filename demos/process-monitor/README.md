# process-monitor

Bảng tiến trình: liệt kê, lọc theo tên, kiểm công cụ trên `PATH`, và kill có kiểm tra.

## Chạy

```bash
cargo run -p flow-cli -- run demos/process-monitor/main.flow
cargo run -p flow-cli -- run demos/process-monitor/main.flow -- node
cargo run -p flow-cli -- run demos/process-monitor/main.flow -- node --kill 12345
```

`process.kill` từ chối pid ≤ 4 và pid của chính tiến trình (`E4003`).

## API dùng

`process.list`, `process.which`, `process.exists`, `process.kill`, `os.platform`,
`os.hostname`, `log.debug/info/warn`, `os.args`, và lõi: `map.get`, `str.contains`,
`int`, `match`, `min`, `abs`, `while`.

## Nó dạy gì

- `process.list()` trả `list<map<string, string>>` với khoá `pid`/`name`.
- `int(...)` trả `result` ⇒ phải `match`/`try` trước khi dùng số.
- Kill là thao tác phá huỷ: kiểm `exists` trước, và chỉ chạy khi người dùng gõ `--kill`.