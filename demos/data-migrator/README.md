# data-migrator

Đổi schema một file JSON: tách `full_name` thành họ/tên, chuẩn hoá khoảng trắng, lọc tuổi,
sắp xếp, rồi ghi lại kèm report. Tự tạo dữ liệu mẫu nếu chưa có.

## Chạy

```bash
cargo run -p flow-cli -- run demos/data-migrator/main.flow
cargo run -p flow-cli -- run demos/data-migrator/main.flow -- duong/dan/input.json
```

## API dùng

`fs.mkdir/exists/read_text/write_text`, `json.parse/stringify/get_at/set`,
`list.filter/map/sort_by/slice/concat`, `map.get/insert/has/remove`,
`str.split/trim/replace/join/char_at/chars/substring`, `int`, `abs`, `match`, `log.info`,
`os.args`.

## Nó dạy gì

- Đọc mảng JSON: `json.get_at(doc, "[" + str(i) + "]")` tới khi trả `none`.
- `list.map/filter/sort_by` nhận lambda; biến ngoài là **borrow** nên lambda chỉ đọc.
- `map` là move: hàm nhận `map` thì truyền `clone(...)` nếu còn cần bản gốc.
- `json.set` trả **cây mới** (không sửa `doc`) — phải gán lại.
- `str.char_at` trả `option`, `str.substring` trả `result`: hai kiểu xử lý khác nhau.