# Bộ test của Flow (`flow-tools suite`)

Một lệnh, mười tầng. `flow-tools package` tự chạy **tất cả** trước khi đóng gói và từ chối đóng gói khi có một ca đỏ.
Job test của CI bỏ tầng `perf` (máy dùng chung, số đo dao động); job `linux-package` thì chạy đủ, vì nó gọi `flow-tools package`.

```bash
cargo run -q -p flow-tools -- suite                  # mọi tầng, dừng phát hành nếu đỏ
cargo run -q -p flow-tools -- suite unit             # chỉ một tầng
cargo run -q -p flow-tools -- suite selfbuild        # chỉ chuỗi tự build
```

## Tầng

| Tầng | Thư mục | Quy ước | Ý nghĩa |
|---|---|---|---|
| **unit** | `tests/suite/unit/` | `<tên>.flow` + `<tên>.out` hoặc `<tên>.err` | một khái niệm ngôn ngữ mỗi file (số học, chuỗi, list, map, record, enum, option/result, move, `?`) |
| **function** | `tests/suite/function/<tên>/` | `main.flow` (+ `Flow.toml`) + `main.out`/`main.err` | tính năng dùng API thật: fs, json, log, quyền, `?` trong đối số, move từng field |
| **syntax** | `tests/suite/syntax/` | như unit/function | lexer, parser, khai báo, kiểu: từ chối đúng mã lỗi, và ca gần giống phải được nhận |
| **borrow** | `tests/suite/borrow/` | như unit/function | move, `inout`, alias, lambda/`parallel` bắt biến; ca dương kiểm cả giá trị để bắt alias |
| **logic** | `tests/suite/logic/` | như unit/function | số học biên, Unicode, bytes, list/map, json, contract, try/catch, shared, parallel |
| **security** | `tests/suite/security/` | như unit/function | capability thiếu/vượt phạm vi, path traversal, SQL ghép chuỗi, bí mật trong URL. Phần Rust: `crates/flow-core/tests/security_core.rs`, `crates/flow-std/tests/security_std.rs` |
| **migration** | `tests/suite/migration/<phiên bản>/<tên>/` | `main.flow` (+ `Flow.toml`) + `main.out` | chương trình viết cho bản cũ (0.2.0, 0.3.0, 0.3.2) — **phải còn chạy y như xưa** |
| **rust** | `crates/{flow-core,flow-std,flow-cli}` | `cargo test` | test của runtime và CLI. Không gồm `flow-tools`: nó đang chạy nên Windows không cho ghi đè |
| **perf** | `tests/suite/perf/<tên>/` | `main.flow` + `main.rs` | Flow `--release` không chậm hơn `rustc -O` quá **10%** (`calls`: thêm `-C overflow-checks=on`) |
| **selfbuild** | (mã trong `flow-tools`) | `probe.flow` | seed → flowc1 → flowc2 → flowc3 → **flowc4**; `flowc3` và `flowc4` phải phát Rust giống **từng byte** cho source compiler, `flowc3 --version` khớp version crate, `flowc4` build + chạy được `probe.flow` |

`selfbuild` chạy đầu tiên vì nó dựng lại `flowc3`: các tầng sau thử compiler của mã hiện tại. `package --skip-build` thử đúng
file sắp đóng gói. Các ca chạy song song (tối đa 8); `perf` build song song nhưng đo từng ca một.

## Tầng `perf`

- Hai bên cùng thuật toán, cùng cấu trúc dữ liệu, stdout giống hệt; `main.rs` chỉ dùng `std`, viết như lập trình viên Rust bình thường.
- Đo cả tiến trình, chạy xen kẽ, lấy lần nhanh nhất mỗi bên, 3 đến 12 cặp. Rust phải chạy từ 50 ms trở lên.
- Ngưỡng ở `MAX_RATIO` (`crates/flow-tools/src/suite_perf.rs`). Không nâng ngưỡng để code xanh.
- Riêng `calls` so với Rust **có kiểm tràn số** (`OVERFLOW_CHECKED`, chủ dự án chốt 2027-01-01): Flow luôn kiểm tràn (`E4005`), và ở ca này riêng
  phép kiểm đó làm chính bản Rust chậm 1,86×. Các ca khác vẫn so với `rustc -O` thường; không thêm ca vào danh sách để cho xanh.
- Chạy khi máy rảnh: `flow-tools suite perf`.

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