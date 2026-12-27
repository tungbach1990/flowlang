# file-organizer

Phân loại file trong một thư mục theo đuôi (`images`/`docs`/`data`/`code`/`other`), in báo cáo,
rồi **chỉ khi có `--apply`** mới copy vào `target/demo-organizer/<nhóm>/`.

## Chạy

```bash
cargo run -p flow-cli -- run demos/file-organizer/main.flow -- demos
cargo run -p flow-cli -- run demos/file-organizer/main.flow -- demos --apply
```

Mặc định là **mô phỏng**: không sửa, không xoá gì.

## API dùng

`fs.list`, `fs.mkdir`, `fs.copy`, `path.join`, `path.base`, `path.ext`, `str.contains`,
`str.trim`, `map.get/insert/keys/len`, `list.push`, `round`, `float`, `max`, `log.info/warn`,
`os.args`, và lõi `match`/`while`/`for`.

## Nó dạy gì

- `map<string, int>` làm bộ đếm; `map.get` trả `option` nên phải `match`/`if let`.
- `path.*` ghép/tách đường dẫn theo nền đang chạy — đừng cộng chuỗi `"/"`.
- Tách "tính kế hoạch" khỏi "áp dụng": cùng một vòng lặp, chỉ khác cờ `--apply`.