# Benchmark (PLAN §11, §13)

Apparatus cho 4 KPI của PLAN §13. **Đây không phải kết quả KPI**: 2 KPI cần
model/người (token, thời gian review) và 1 KPI cần bộ đối chứng Rust SDK
(overhead) — harness chỉ đo phần đo được trên máy, phần còn lại ghi "chưa đo"
trong [docs/kpi.md](../../docs/kpi.md).

## Chạy

```bash
cargo build                                     # cần target/debug/flow
cargo run -p flow-tools -- benchmark            # 50 task: build + chạy + so output
cargo run -p flow-tools -- benchmark --filter json   # lọc theo tên
cargo run -p flow-tools -- benchmark --limit 5       # thử nhanh
cargo run -p flow-tools -- benchmark --write-kpi     # ghi docs/kpi.md
```

Kết quả JSON: `target/benchmark/results.json`. Task build vào
`target/benchmark/tasks/<tên>/` (mỗi task có Flow.toml riêng với quyền fs trong
thư mục task), nên lần chạy sau được cargo cache.

## Nội dung

- `tasks.toml` — 50 task nhỏ, mỗi task có `prompt` (đề bài cho model), reference
  solution Flow (`main` hoặc `src` nhiều file), `out` mong đợi; một số task có
  `args`, `env`, `exit`, `stderr_has`.
- Phủ: core/string/list/map/record/enum/option, json, fs, os/process, xử lý lỗi,
  parallel/sleep/every, module nhiều file, ép kiểu.
- Chạy được cả Windows và Linux; không ra mạng; không chạm desktop/vision.

## Task mới

Thêm `[[task]]` vào `tasks.toml` với `name` duy nhất, `prompt`, `main`/`src`,
`out` (stdout chính xác, không tính newline cuối). Task phải deterministic và
không phụ thuộc máy (đường dẫn lấy từ `os.args()[0]`, không hard-code).

## Ghi chú

- Task dùng `<dir>` trong `args` được thay bằng thư mục `data/` của task.
- `str(duration)` in dạng `5s`; `now()` trả mili giây.
- Harness đã bắt được 4 lỗi compiler thật (xem lịch sử commit): tham số int của
  `str.char_at`/`str.substring`, đọc index move khỏi Vec, predicate
  `list.filter` nhận `&T`, `fs.delete` với đường dẫn string move biến.
