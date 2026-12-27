# todo-api-pg

Todo trên **PostgreSQL** bằng `pg` + `sql` (`specs/db.md`). Mỗi câu SQL là **string literal** (luật
`E2020`), giá trị đi qua `params` (`sql.text`, `sql.int_list`, …), URL lấy từ `DATABASE_URL` (không có
mật khẩu literal — `E2021`).

## Chạy

```bash
docker run --rm -d --name flow-pg -e POSTGRES_PASSWORD=flow -p 5432:5432 postgres:16
export DATABASE_URL=postgres://postgres:flow@localhost:5432/postgres
cargo run -p flow-cli -- run demos/todo-api-pg/main.flow
```

`tls: "disable"` chỉ được phép với `localhost`/`127.0.0.1`; DB từ xa dùng mặc định `tls = "require"`.
Đã chạy end-to-end trên PostgreSQL 16.15 thật (2026-12-12; in 2 todo rồi `moved 1` từ transaction).

**Chạy lại được nhiều lần, cùng kết quả** (từ 2026-12-13): demo dùng bảng riêng `todo_demo` và
`truncate todo_demo restart identity` lúc `setup()`, nên `serial` luôn về 1 và output không đổi. **Đừng trỏ
demo vào database có dữ liệu thật** — nó xoá sạch bảng `todo_demo`.

Kiểm tự động: `flow-tools db-check --backend demos` (cần `FLOW_TEST_PG_URL`) build demo trong thư mục tạm với
capability sinh từ URL test rồi so stdout với `expected.out` (`specs/db.md` §7).

## API dùng

`pg.connect`, `pg.query`, `pg.execute`, `pg.transaction`, `pg.tx_query`, `pg.tx_execute`, `sql.int`, `sql.float`, `sql.text`, `sql.bool`, `sql.bytes`,
`sql.null`, `sql.int_list`, `sql.text_list`, `sql.get_int`, `sql.get_float`, `sql.get_text`,
`sql.get_bool`, `sql.get_bytes`, `sql.get_opt_int`, `sql.get_opt_text`, `os.env.get`.

## Nó dạy gì

- Kết nối đặt tên ở top-level; câu lệnh gọi theo `conn` (mặc định `"default"`).
- Đọc cột NULL bằng `get_opt_*`; kiểu lạ ép `::text`.
- Danh sách `IN` dùng `= any($n)` với `sql.int_list`/`sql.text_list`, không ghép chuỗi.
