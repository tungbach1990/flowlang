# todo-cli

Quản lý việc bằng **một file JSON**: thêm, liệt kê, đánh dấu xong. Dữ liệu ở
`target/demo-todo/todos.json` nên chạy thử không làm bẩn repo.

## Chạy

```bash
cargo run -p flow-cli -- run demos/todo-cli/main.flow -- add "viết docs API"
cargo run -p flow-cli -- run demos/todo-cli/main.flow -- list
cargo run -p flow-cli -- run demos/todo-cli/main.flow -- done 1
```

## API dùng

`fs.exists`, `fs.read_text`, `fs.write_text`, `fs.mkdir`, `json.decode`, `json.stringify`,
`os.args`, `log.info`, `str.join`, `str.trim`, `list.push`,
`int`, `match`, `while`.

## Nó dạy gì

- Đọc/ghi dữ liệu có cấu trúc bằng `json` + `fs`, không cần database: `json.stringify(items)` và
  `return json.decode(text)` là đủ, không đọc từng field bằng tay.
- `record` + `list<record>` làm model; `save`/`load` là hai hàm thuần nhận/trả list.
- Manifest chỉ cấp đúng thư mục dữ liệu — chạy ra ngoài là `E3002`.