# Học Go: cú pháp ít, build nhanh, thư viện đủ dùng, một lệnh là chạy

Mục tiêu do chủ dự án chốt 2026-12-25. File này là **thiết kế để thực hiện**: hiện trạng đo được, khoảng cách với
Go, và từng việc đủ chi tiết để giao agent phụ. Hành vi công khai sau khi làm xong nằm ở `specs/`; file này không
thay spec.

Học **trải nghiệm** của Go, không học cú pháp hay runtime: Flow vẫn sinh Rust, không GC, chạy được wasm.

## 1. Hiện trạng (đo 2026-12-25)

Máy: Windows 11 x64, i7-14700K, Rust 1.90.0 (repo dev, MSVC), `target/selfhost-cli/flowc3.exe` ở commit `556065a`.
Máy đang chạy nhiều ứng dụng khác nên số tuyệt đối cao hơn `docs/perf.md`; các cặp so sánh được chạy xen kẽ.

| Tiêu chí | Đang có | Khoảng cách |
|---|---|---|
| Cú pháp ít | 26 từ khoá + `borrow` (Go: 25); không method, không generic tự viết | `?` lúc cần lúc không: 6 chỗ bắt viết dù quy tắc nói "đừng viết" (§2). Lặp theo số phải viết 3 dòng `var`/`while`/`+=` |
| Build nhanh | `hello`: không đổi 0,12 s; sửa một dòng 0,4 s. `todo-cli`: 0,22 s / 0,69 s. `flow check`: 15 ms | Chương trình lớn (compiler, 19 397 dòng): sửa một dòng 8,5–10,5 s riêng phần `cargo` |
| Thư viện chuẩn | 204 API, 20 module | Không đọc được stdin; không có hoa/thường, đầu/cuối chuỗi, tìm vị trí; không base64/hex/SHA-256/URL; không số ngẫu nhiên |
| Một lệnh là chạy | `flow run main.flow`, tự tải bộ dịch | `flow run` trống báo lỗi dù có `Flow.toml`; `hello` in 3 dòng JSON lifecycle ra stderr |

Go hơn hẳn ở một chỗ không đuổi kịp bằng thay đổi nhỏ: bộ dịch Go nặng vài trăm MB và không phải build runtime lần
đầu; Flow tải ~230 MB, chiếm ~1,5 GB (`specs/toolchain.md` §2). Đó là giá của việc dịch qua Rust.

## 2. `?`: một quy tắc, không ngoại lệ

Quy tắc duy nhất sau khi làm xong: **chỗ nào cần `T` mà biểu thức là `result<T, error>` thì tự unwrap; lỗi đi lên.**
Scope không có đường trả lỗi thì `E2003`. `?` vẫn hợp lệ, không đổi nghĩa.

| Viết | Trước | Sau |
|---|---|---|
| `for f in fs.list(".") { }` | `E2003` bắt viết `?` | chạy |
| `if let x = g() { }`, `g` trả `result<option<int>, error>` | `E2003` | chạy |
| `parallel f in fs.list(".") limit 2 { }` | `E2003` | chạy |
| `match g() { 1 => … }`, `g` trả `result<int, error>` | `E2003` | chạy |
| `fs.list(".")[0]` | `E2003` | chạy |
| `process.run("x").stdout` | check sạch, **build hỏng `E5003`** | chạy |
| `list.map(list.slice(xs, 1, 3), f)` | `E2003` | chạy |

Không đổi: gán vào biến đã có (`x = work()`) và `return` result từ hàm thường vẫn `E2003`.

## 3. Không làm, và vì sao

- **Không thêm cú pháp** cho nội suy chuỗi, `if` có giá trị, method. Go cũng không có hai cái đầu; mỗi cái là thêm
  một cách viết thứ hai.
- **Không bỏ từ khoá** (`borrow`, `every`…): phá code đang chạy, trong khi Flow chưa có chính sách ổn định.
- **Không thêm dependency** (AGENTS §3). Vì vậy số ngẫu nhiên ở đây **không dùng cho bảo mật**; `bytes.random` an toàn
  cần crate `getrandom`, chờ chủ dự án duyệt. Regex cũng vậy (`regex`).
- **Không build sẵn runtime vào gói**: `.rlib` buộc chặt với đường dẫn và bản rustc, dễ hỏng âm thầm. Lần build đầu
  vẫn ~13 s sau khi tải xong.

## 4. Việc

Agent phụ chỉ sửa file nêu trong việc của nó. Người điều phối chạy gate, sửa docs dùng chung, sinh lại bảng registry.
**Không dùng API mới trong `compiler-v3/`**: snapshot `bootstrap/flowc` chưa biết chúng.

| Việc | Nội dung | File | Đợt |
|---|---|---|---|
| T1 | Lệnh không cần tên file | `compiler-v3/cli/main.flow`, `crates/flow-cli/tests/default_entry.rs` | 1 |
| T2 | Tự unwrap `result` ở mọi vị trí (§2) | `compiler-v3/compiler/{checker,codegen}.flow`, `checks/negative/ok_*` | 1 |
| T3 | Script không in dòng lifecycle | `crates/flow-core/src/runtime.rs`, `crates/flow-cli/tests/cli.rs` | 1 |
| T4 | `str.*`, `list.range` | `crates/flow-core/src/core.rs`, `registry/core.toml` | 1 |
| T5 | Mã hoá và băm: `bytes.*`, `str.url_*` | `crates/flow-core/src/encoding.rs`, `lib.rs`, `registry/core.toml` | 2 |
| T6 | stdin, số ngẫu nhiên | `crates/flow-std/src/os.rs`, `crates/flow-core/src/math.rs`, `registry/{os,math}.toml` | 1 |
| T7 | Build lại nhanh cho chương trình lớn | `compiler-v3/cli/main.flow` | 2 |
| T8 | `list.contains`, `list.reverse`; `for` trên `list.range` không cấp phát | `checker.flow`, `codegen.flow`, `core.rs`, `registry/core.toml` | 3 |
| T9 | Ví dụ, test hành vi, demo `text-tools` | `docs/api-examples.md`, `tests/suite/`, `demos/text-tools/` | 4 |

### T1. Lệnh không cần tên file

`check`, `build`, `run`, `inspect`, `grants`, `emit` khi không có tên file thì dùng **file chính của project**:

1. Tìm `Flow.toml` từ thư mục hiện tại đi lên. Có thì file chính là `<thư mục Flow.toml>/<src>/main.flow`.
2. Không có `Flow.toml` nhưng có `main.flow` ở thư mục hiện tại thì dùng nó.
3. Không có cả hai: `E4001`, nói rõ cần `flow init` hoặc đưa tên file.

`flow fmt` không tên file: format mọi `.flow` trong `src` và `tests` của project. Cờ đứng ở đâu cũng được
(`flow run --release`, `flow run -- a b`). `flow init` in `chạy: flow run`.

### T3. Script không in dòng lifecycle

Dòng `{"flow":"lifecycle",…}` chỉ có ích cho tiến trình chạy lâu. Từ nay chỉ chương trình có **service đăng ký**
(HTTP, job, WebSocket, cổng giám sát) in chúng; hai dòng `init_*` được giữ lại tới khi service đầu tiên đăng ký.
Script thường im lặng. `FLOW_OBS=stderr` hoặc `flow run --trace` in đủ như trước. Dòng `forced` (bị dừng cưỡng bức)
và `degraded` luôn in. `log.*` và lỗi top-level không đổi.

### T4, T5, T6, T8. API mới

| API | Trả về | Lỗi |
|---|---|---|
| `str.upper(text)`, `str.lower(text)` | `string` | |
| `str.starts_with(text, prefix)`, `str.ends_with(text, suffix)` | `bool` | |
| `str.index_of(text, needle)` | `option<int>` (vị trí theo ký tự, như `len`) | |
| `str.lines(text)` | `list<string>` (nhận `\n` và `\r\n`) | |
| `str.repeat(text, count)` | `result<string, error>` | `E4005` khi `count < 0` hoặc kết quả > 64 MB |
| `list.range(start, end)` | `list<int>` (`end` không gồm) | |
| `list.contains(list, value)` | `bool` | |
| `list.reverse(list)` | `list<T>` | |
| `bytes.to_hex(value)`, `bytes.to_base64(value)` | `string` | |
| `bytes.from_hex(text)`, `bytes.from_base64(text)` | `result<bytes, error>` | `E4005` |
| `bytes.sha256(value)`, `bytes.hmac_sha256(key, value)` | `bytes` | |
| `str.url_encode(text)` | `string` (RFC 3986, giữ `A-Za-z0-9-._~`) | |
| `str.url_decode(text)` | `result<string, error>` | `E4005` |
| `os.read_line()` | `result<option<string>, error>` (`none` khi hết) | `E4001` |
| `os.read_all()` | `result<string, error>` | `E4001` |
| `math.random_int(min, max)` | `result<int, error>` (gồm cả hai đầu) | `E4005` khi `min > max` |

stdin không cần capability, giống `os.args`: dữ liệu do chính người chạy đưa vào. Trần 64 MB cho cả hai API đọc.

### T7. Build lại nhanh cho chương trình lớn

Đo trên project Rust của compiler, sửa một hằng chuỗi rồi `cargo build`, bốn cấu hình chạy xen kẽ (ms):

| Profile dev | Lượt 1 | Lượt 2 |
|---|---:|---:|
| hiện tại (`incremental = false`, `line-tables-only`) | 10 548 | 8 483 |
| `incremental = true` | 9 142 | 4 863 |
| `debug = false` | 7 492 | 7 516 |
| **cả hai** | **4 297** | **4 280** |

Cùng phép đo với `todo-cli` (14,7 KB Rust), bốn lượt: 1 086–1 117 ms so với 1 108–1 160 ms, tức **không lợi gì** mà
tốn thêm đĩa. Vì vậy: `debug = false` cho mọi build dev (số dòng Flow trong thông báo lỗi do codegen phát, không lấy từ
debug info), `incremental = true` chỉ khi Rust sinh ra dài hơn 200 000 ký tự.

## 5. Nghiệm thu

- Bảng §2: bảy dòng đều chạy; ba ca âm cũ `for_result_iterable`, `iflet_result_scrutinee`,
  `parallel_result_iterable` vẫn `E2003` (hàm của chúng không có đường trả lỗi).
- `flow init --name x && flow run` in đúng `Hello, Flow`, stderr trống.
- Mỗi API mới có test giá trị đúng và biên; SHA-256/HMAC so với vector chuẩn (FIPS 180-4, RFC 4231).
- Mọi gate ở `AGENTS.md` xanh; compiler tự build ra Rust giống từng byte.

## 6. Kết quả (2026-12-25)

Cả 9 việc xong, mọi mục ở §5 đạt. Cùng máy với §1; "trước" là `556065a`, hai bản chạy xen kẽ, ba lượt mỗi ô.

| Đo | Trước | Sau |
|---|---:|---:|
| `flow build` compiler (1,7 MB Rust), sửa một dòng | 14,5–18,5 s | 10,6–11,5 s |
| — phần `cargo` | 8,7–11,3 s | 4,6–4,8 s |
| — phần Flow (check + sinh Rust) | 5,8–7,2 s | 5,9–6,8 s |
| `todo-cli`, sửa một dòng | 0,70–0,84 s | 0,69–0,70 s |
| `hello`, sửa một dòng | 0,31–0,33 s | 0,30–0,32 s |
| Lặp 200 triệu lượt, `--release` | `while` 296 ms | `for … in list.range` 293 ms |

Phần chậm nhất với chương trình lớn nay là chính compiler Flow (~6 s), không còn là `cargo`. Chưa làm.

Lỗi có sẵn, lộ ra nhờ test mới: `parallel` đứng sau `for`/`if let`/`try` qua `check` sạch rồi build hỏng (`E5003`), vì
codegen giữ biến của khối đã đóng. Đã sửa (`checks/negative/ok_parallel_after_scopes.flow`).

Agent phụ (`agy`, `gemini-helium-high`) làm 9 phiên, không phiên nào phải chạy lại. Người điều phối sửa sau đó:

| Việc | Phải sửa |
|---|---|
| T1 | Còn một `fail(...)` chặn trước nhánh mặc định của `inspect` |
| T2 | Biến kiểu `result` dùng hai lần qua `check` rồi hỏng ở rustc; `r.f` trên biến chưa xử lý |
| T3 | Khe đua có thể làm mất dòng `init_*` khi service đăng ký từ thread khác |
| T4 | Thiết kế thiếu: checker bắt mọi `list.*` nhận list, nên `list.range` bị từ chối |
| T5 | Hai cảnh báo clippy; đường dẫn Rust trong registry không đúng quy ước của `check-m0` |
| T6 | Mô tả `os.read_line` dài quá 140 ký tự |
| T9 | Test đặt tên record `Box`, là tên dành riêng |

Token agy: in 1 211 250 · out 234 568 (thinking 171 083) · cache đọc 5 359 028.
