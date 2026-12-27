# Hợp đồng API và registry — Flow v0.1

Registry là **source of truth**. Compiler không biết một API nào ngoài registry.
Muốn thêm hàm mới vào engine: thêm entry vào registry trước, code sau.

## 1. Định dạng file

Mỗi module một file `registry/<module>.toml`:

```toml
module = "fs"
crate = "flow_std"          # flow_core cho module core
version = "1.0.0"           # phiên bản module; đổi breaking thì tăng major

[[api]]
id = "fs.read_text"         # bắt buộc: "<module>.<tên>"
rust = "flow_std::fs::read_text"
description = "Đọc toàn bộ file thành string UTF-8"
capabilities = ["fs.read"]
params = [{ name = "path", type = "string" }]
returns = "result<string, error>"
errors = ["E4001", "E4004", "E4007"]
```

`id` của API = `<module>.<tên>`, có thể có namespace con (`core.list.map`).
`rust` = `<crate>::<module>::<tên_hàm>`, trong đó phần sau `<module>.` của `id`
đổi `.` thành `_` (`core.list.map` → `flow_core::core::list_map`). Checker kiểm
tra cả ba: tiền tố crate, tiền tố module, và tên hàm cuối.

## 2. Trường của `[[api]]`

| Trường | Bắt buộc | Ý nghĩa |
|---|---|---|
| `id` | có | định danh ổn định, dùng trong IR, inspect, diff |
| `rust` | có | đường dẫn hàm engine; là hợp đồng chống lệch |
| `description` | có | một câu, dùng cho `flow ai context` và docs |
| `capabilities` | có, có thể `[]` | tên trong `registry/capabilities.toml` |
| `params` | có, có thể `[]` | danh sách tham số, thứ tự cố định |
| `returns` | có | `unit`, kiểu cụ thể, `result<T, error>`, `option<T>`, `list<T>` |
| `errors` | có nếu `returns` là `result` | tập mã API có thể sinh: `E4xxx`, `E3002`/`E3003` khi lỗi policy xảy ra lúc chạy, `E6020`/`E6021` của WebSocket |
| `destructive` | không, mặc định `false` | xóa/ghi/tiến trình con — `flow inspect` dùng để cảnh báo |
| `pure` | không, mặc định `false` | cùng đầu vào cho cùng kết quả, không đọc/ghi gì bên ngoài: dùng được trong `requires`/`ensures` (`docs/formal.md` §2). Ghi `pure = true` ở **đầu file** (cấp module) để đặt mặc định cho cả module, rồi `pure = false` ở từng API ngoại lệ. API có `capabilities` hoặc `destructive` không được `pure` (`check-m0`) |
| `mutates` | không | `"arg0"` cho hàm sửa tham số tại chỗ (`list.push`, `map.insert`) |
| `higher_order` | không, mặc định `false` | API nhận lambda; chỉ 3 API được bật |
| `deprecated` | không | chuỗi lý do; vẫn chạy, cảnh báo khi dùng |

### Tham số

| Trường | Bắt buộc | Ý nghĩa |
|---|---|---|
| `name` | có | tên dùng được làm named arg |
| `type` | có | kiểu; cho phép union `a \| b` với tham số |
| `required` | không, mặc định `true` | |
| `default` | không | literal TOML; nếu có thì `required = false` |
| `min`, `max` | không | cho `int`/`float`; kiểm tra lúc runtime (E4005) |
| `coerce` | không | `printable` (str/print) hoặc `json` (int/float/bool/str) |

Kiểu hợp lệ trong `type` (và `returns`): `unit`, `int`, `float`, `bool`,
`string`, `bytes`, `duration`, `datetime`, `list<T>`, `map<string,T>`,
`option<T>`, `result<T, error>`, `same`, `fn(T) -> U`, và các kiểu opaque ở
`specs/types.md`.

### `mutates`

API có `mutates = "arg0"` yêu cầu đối số 0 là biến `var`; checker phải từ chối
`list.push([], x)` (E2002). Không có mutation nào khác trong ngôn ngữ: không có
method, không có `&mut`.

## 3. Quy tắc đặt tên

- Phẳng, `<động từ>_<đối tượng>` hoặc danh từ quen: `read_text`, `find`,
  `key_press`. Không viết tắt mới.
- Không có method, không có getter/setter. Đọc field bằng `.field`.
- Không overload. Cần hai hành vi khác nhau → hai tên.
- Không API nào nhận tham số tuỳ biến kiểu `any` trừ các coerce đã khai báo.

## 4. Sinh ra từ registry

1. Descriptor cho type checker (`flow-registry` sinh code Rust lúc build).
2. `flow api list`, `flow api show <id>`.
3. Văn bản cho `flow ai context` (signature rút gọn + luật ngôn ngữ).
4. Skeleton test hợp đồng cho API mới.
5. Docs API.

## 5. Chống lệch (bắt buộc)

- Test sinh tự động tham chiếu **mọi** giá trị `rust` trong registry; hàm bị
  đổi tên/chữ ký thì build fail. Compile chính là phép kiểm tra.
- Mỗi API có ít nhất một test hành vi (thành công + một lỗi đại diện).
- Metadata không phải bằng chứng an toàn: hành vi chỉ được chứng minh bằng test.

## 6. Thêm một API — checklist

1. Chọn capability từ `registry/capabilities.toml` (không tạo tên mới).
2. Điền entry đầy đủ; `errors` chỉ ghi mã mà implementation thật sự sinh.
3. Cài đặt hàm Rust đúng tên trong `flow_core`/`flow_std`.
4. Thêm 1 test hành vi + 1 ca lỗi.
5. Cập nhật `specs/capabilities.md` nếu API dùng capability.
6. Chạy `cargo run -p flow-tools -- check-m0` và `cargo test`.
7. Khai báo quan sát: `observability = "traced" | "pure"` và `fields` được phép
   ghi. Không có giá trị tắt. API `traced` mà thiếu wrapper instrumentation là
   lỗi conformance (xem `specs/observability.md` §3).
8. API thuộc bề mặt runtime (đổi cách generated code gọi runtime) phải cập nhật
   `runtime_contract_version` trong `specs/runtime.md` §9 và cả compiler seed lẫn
   compiler self-host trong cùng một milestone.

## 7. Phiên bản

- Module có `version`. Thêm API = minor; đổi `id`, bỏ parameter, đổi `returns`
  = major; chỉ thêm parameter optional = minor.
- Compiler ghi phiên bản registry vào binary; `flow check` báo E5002 nếu
  registry khác phiên bản mà compiler biết.
