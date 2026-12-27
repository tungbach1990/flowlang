# clipboard-helper

Chuyển nội dung clipboard ra file có dấu thời gian, đặt nội dung file trở lại clipboard, và
xem nhanh bằng hộp thoại.

## Chạy

```bash
cargo run -p flow-cli -- run demos/clipboard-helper/main.flow -- save
cargo run -p flow-cli -- run demos/clipboard-helper/main.flow -- load target/demo-clip/latest.txt
cargo run -p flow-cli -- run demos/clipboard-helper/main.flow -- show
```

**Cần Windows x64** (`clipboard.*` và `gui.*` chỉ có trên nền này). `show` mở hộp thoại thật —
dùng khi có người ngồi trước máy.

## API dùng

`clipboard.get`, `clipboard.put`, `gui.msgbox`, `fs.mkdir/write_text/read_text`,
`path.join`, `time.format`, `time.parse`, `now`, `sleep`, `str.contains/substring`,
`min`, `log.info/warn`, `os.args`, `fail`.

## Nó dạy gì

- `clipboard.get()` trả `result<string, error>`; rỗng là chuyện thường, không phải lỗi.
- `time.format`/`time.parse` dùng cùng chuỗi định dạng; `now()` là mili giây UTC.
- `sleep(50ms)` trước khi đọc lại clipboard: chờ hệ điều hành ổn định (một chỗ cần
  "calibration" thật, không phải code cho đẹp).
- Hai capability riêng: `clipboard.read` và `clipboard.write` — cấp đúng cái cần.