# Bộ test của Flow (`flow-tools suite`)

Một lệnh, bốn tầng. Chạy **sau mỗi lần đổi version** (`flow-tools package` tự gọi nó trước khi
đóng gói), và trong CI.

```bash
cargo run -q -p flow-tools -- suite                  # cả bốn tầng
cargo run -q -p flow-tools -- suite unit             # chỉ một tầng
cargo run -q -p flow-tools -- suite selfbuild        # chỉ chuỗi tự build
```

## Tầng

| Tầng | Thư mục | Quy ước | Ý nghĩa |
|---|---|---|---|
| **unit** | `tests/suite/unit/` | `<tên>.flow` + `<tên>.out` hoặc `<tên>.err` | một khái niệm ngôn ngữ mỗi file (số học, chuỗi, list, map, record, enum, option/result, move, `?`) |
| **function** | `tests/suite/function/<tên>/` | `main.flow` (+ `Flow.toml`) + `main.out`/`main.err` | tính năng dùng API thật: fs, json, log, quyền, `?` trong đối số, move từng field |
| **migration** | `tests/suite/migration/<phiên bản>/<tên>/` | `main.flow` (+ `Flow.toml`) + `main.out` | chương trình viết cho bản cũ (0.2.0, 0.3.0, 0.3.2) — **phải còn chạy y như xưa** |
| **selfbuild** | (mã trong `flow-tools`) | `probe.flow` | seed → flowc1 → flowc2 → flowc3 → **flowc4**; `flowc3` và `flowc4` phải phát Rust giống **từng byte** cho source compiler, `flowc3 --version` khớp version crate, `flowc4` build + chạy được `probe.flow` |

## Quy tắc

- Mỗi ca build trong `target/suite/work/<tầng>/<tên>/` (runner tạo sẵn `build/`), nên **không** có
  file rác trong thư mục ca và không phụ thuộc cwd của người chạy.
- `main.err` (hoặc `<tên>.err`) = chuỗi phải xuất hiện trong stderr khi **build hoặc chạy** lỗi. Dùng
  cho cả lỗi lúc check (thiếu capability → `E3001`) và lỗi lúc chạy (`E4005`).
- Ca phải **deterministic**: không in đường dẫn tuyệt đối, không in thời gian, không phụ thuộc
  `PATH`/máy. Nếu cần API chỉ có trên một nền, tách thư mục riêng và ghi rõ trong README của ca.
- **Migration: không sửa ca để code xanh.** Ca không qua được vì thay đổi cố ý thì chuyển sang
  `migration/known-break/<tên>/` kèm `reason.md` và mã lỗi mong đợi.

## Thêm ca

- Unit: thêm `tests/suite/unit/<số>-<tên>.flow` và file `.out`/`.err` cùng tên.
- Function: thêm thư mục, `main.flow` + `Flow.toml` (khai `[permissions]` tối thiểu cần dùng) +
  `main.out`.
- Migration: chép example từ gói cũ (`dist/flow-<phiên bản>/examples/<tên>.flow`), đặt
  `main.flow`, thêm `Flow.toml` tối giản, chạy một lần để lấy `main.out` rồi **đóng băng**.