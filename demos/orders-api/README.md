# orders-api

Demo dùng **package Flow thuần** qua `[dependencies]` (xem `specs/packages.md`): `retry` (lịch chờ
giữa các lần thử) và `paginate` (tính số trang, `OFFSET`). Không có capability — hai package là
hàm thuần; quyền, nếu cần, thuộc về app.

## Chạy

```bash
cargo run -p flow-cli -- run demos/orders-api/main.flow
```

Kết quả: `trang: 3 x 20`, `offset trang 3: 40`, rồi bốn dòng `lần N chờ M ms` (0, 100, 200, 400).

## API dùng

`str`, `print`, `use <package>.<module>`; package `retry.backoff`, `retry.policy`, `paginate.page`.

## Nó dạy gì

- Khai package bằng đường dẫn trong `Flow.toml`, dùng bằng `use <tên>.<module>`.
- Package không tự cấp quyền: code của nó được gộp vào chương trình rồi checker kiểm như code app.
- `[package_permissions]` trong `Flow.toml` ghi rõ hai package không được quyền nào: bản sau mà đòi quyền thì `flow check` báo `E3001`.
- Hàm package có tên mangle `<package>__<module>__<hàm>` nên không đụng tên của app.
