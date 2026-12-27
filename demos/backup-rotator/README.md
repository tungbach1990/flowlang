# backup-rotator

Sao lưu file nguồn sang thư mục đích, rồi dọn bản cũ. **Mặc định là mô phỏng**; chỉ xoá khi
có `--apply`.

## Chạy

```bash
cargo run -p flow-cli -- run demos/backup-rotator/main.flow
cargo run -p flow-cli -- run demos/backup-rotator/main.flow -- --apply
```

Dữ liệu nằm trong `target/demo-backup/` (tự tạo file mẫu nếu chưa có).

## API dùng

`fs.mkdir`, `fs.exists`, `fs.write_text`, `fs.find`, `fs.copy`, `fs.delete`, `path.join`,
`path.base`, `log.info/warn`, `os.args`, và lõi `for`, `while`, `str`.

## Nó dạy gì

- `fs.find(root, glob, older_than:, limit:)` lọc theo tuổi file — `0ms` = mọi file.
- `fs.delete(paths, limit:, dry_run:)` trả `DeleteReport` (`paths`, `count`, `dry_run`);
  luôn chạy `dry_run: true` trước khi xoá thật.
- Manifest đặt `dry_run_required = true` để chương trình không thể xoá mà quên cờ.
- Tách hàm `seed`/`rotate`: chỗ nào ghi file, chỗ nào chỉ tính toán, đọc là thấy.