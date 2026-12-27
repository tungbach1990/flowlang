# log-analyzer

Đọc log dạng `mức|ip|thông điệp`, đếm theo mức và theo IP, ghi báo cáo JSON. Tự tạo log mẫu
nếu chưa có nên chạy được ngay.

## Chạy

```bash
cargo run -p flow-cli -- run demos/log-analyzer/main.flow
cargo run -p flow-cli -- run demos/log-analyzer/main.flow -- duong/dan/file.log
```

## API dùng

`fs.mkdir`, `fs.exists`, `fs.append_text`, `fs.read_text`, `fs.write_text`, `json.stringify`,
`str.split`, `str.trim`, `list.sort`, `map.keys/get/insert/len`, `log.info/warn`, `os.args`,
và lõi `match`, `for`, `while`, `if let`.

## Nó dạy gì

- `str.split` + `str.trim` để đọc định dạng phân tách đơn giản; không cần thư viện.
- Hàm `bump` nhận `map` và trả `map` (move) — cách "sửa" map trong hàm mà không cần global.
- `map.get` trả `option`: `count_of` bọc lại để chỗ khác đọc gọn.
- Báo cáo là `map<string, string>` + `json.stringify` → file JSON hợp lệ, không ghép chuỗi tay.