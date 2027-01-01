# Mã lỗi — Flow v0.1

Mã lỗi là hợp đồng công khai: không đổi nghĩa của mã đã có; mã bỏ dùng thì đánh
dấu *deprecated* ít nhất một phiên bản. Mọi chẩn đoán đều có đúng một mã.

Khoảng mã:

| Khoảng | Tầng | Ai sinh ra |
|---|---|---|
| `E1xxx` | parse | lexer/parser |
| `E2xxx` | tên, kiểu, ngữ nghĩa | name resolve + type checker |
| `E3xxx` | capability / policy | compiler (compile) và runtime (runtime) |
| `E4xxx` | thực thi | `flow-core` / `flow-std` |
| `E5xxx` | tooling | CLI, toolchain, build |

## E1xxx — parse

| Mã | Nghĩa | Gợi ý sửa |
|---|---|---|
| E1001 | Token không mong đợi — hoặc tên khai báo trùng từ khoá Rust / bắt đầu bằng `__flow_` (tiền tố codegen) / binding hoặc tên hàm trùng variant prelude Rust (`Some`, `None`, `Ok`, `Err`) / nguồn lồng quá 256 tầng ngoặc, quá 256 toán tử một ngôi hay lambda liên tiếp, kiểu lồng quá 64 tầng | In token thực tế + token mong đợi; gợi ý đổi tên |
| E1002 | Hết file giữa chừng | Chỉ vị trí block/token còn thiếu |
| E1003 | Thiếu token bắt buộc (ví dụ `{` sau header `if`) | In vị trí và token mong đợi |
| E1004 | Literal không hợp lệ (escape, số, duration) | In literal gốc |
| E1005 | Dùng từ khóa làm tên | Đề xuất tên thay thế |

## E2xxx — tên, kiểu, ngữ nghĩa

| Mã | Nghĩa | Gợi ý sửa |
|---|---|---|
| E2001 | Tên không tồn tại (biến/hàm/module item) | Gợi ý tên gần đúng trong scope (biến + hàm top-level, Levenshtein ≤ 1 với tên 2–4 ký tự, ≤ 2 với tên ≥ 5 ký tự): `…; có phải ý bạn là 'total'?` |
| E2002 | Gán vào `let` hoặc vào field của biến bất biến | Đề xuất `var` |
| E2003 | Sai kiểu (gồm sai signature của API, `result<T, E>` với `E ≠ error`) hoặc kiểu không tồn tại (`NoSuchType`, `list<NoSuch>`, hoặc kiểu nội bộ `unknown` viết trong source) | In kiểu mong đợi và kiểu thực tế; với kiểu lạ thì nêu tên kiểu chưa khai báo |
| E2004 | Dùng biến đã move | Chỉ chỗ move trước đó; đề xuất `clone` |
| E2005 | `match` không exhaustive | Liệt kê variant còn thiếu |
| E2006 | Khai báo trùng tên — kể cả record/enum trùng tên giữa các file (kiểu toàn cục sau khi merge), trùng tên kiểu dựng sẵn (`int`, `error`, `Point`, `HttpRequest`, …), tên Rust mà codegen phát (`String`, `i64`, `FlowResult`, `std`, `flow_core`, …), hai field cùng tên trong record/variant hoặc field lặp khi khởi tạo record, hoặc hàm người dùng tên `main` | Chỉ tên trùng / đổi tên |
| E2007 | Không tìm thấy module | In đường dẫn file đã thử |
| E2008 | Import vòng | In chu trình |
| E2009 | Field/variant không tồn tại (kể cả variant enum lạ trong path hoặc nhánh `match`) | Liệt kê field/variant hợp lệ |
| E2010 | Lambda đưa vào tham số không phải hàm (`str.trim(x => x)`, `list.push` vào `list<int>`, tham số `string` của hàm người dùng, field enum không phải `fn`) | Nêu tham số, kiểu cần, và chỗ nhận được lambda |
| E2012 | `?` dùng ngoài ngữ cảnh `result` | Đề xuất `if let`/`match` |
| E2015 | Cấu trúc hợp lệ nhưng **chưa được compiler hiện tại hỗ trợ** (M1) — gồm chu trình kiểu record/enum, enum tự trỏ qua `option`/`result`, và API/nền chưa hỗ trợ (`return`/`break`/`continue` trong `try` hợp lệ từ 0.10.0) | Chỉ ra mốc sẽ có trong `PLAN.md` hoặc cách viết gián tiếp (`list<Self>`, arena) |
| E2016 | Sửa/chuyển quyền giá trị đang bị vòng lặp `for` mượn | Chỉ dòng của vòng lặp `for` |
| E2017 | Khai báo/lời gọi `inout` sai: tham số ghi cùng lúc `inout` và `borrow` (cả `inout borrow` lẫn `borrow inout`), thiếu/thừa `inout` ở lời gọi, đối số không phải place, hai `inout` vào cùng một list (`f(inout xs[i], inout xs[j])`), `inout` vào field của kiểu dựng sẵn, hoặc place của đối số `inout` **chồng** place của đối số khác trong cùng lời gọi (`f(inout a, a)`, `f(inout a, inout a)`, `f(inout r.f, r)`); hai field khác nhau (`f(inout r.a, r.b)`) thì hợp lệ | In tên hàm / vị trí lỗi và hai place chồng nhau |
| E2020 | SDF `sql.literal-query`: tham số `literal` (câu SQL của `pg.query`/`pg.execute`) không phải string literal — `specs/rules.md` | Nêu tên API + tham số; không in giá trị |
| E2021 | SDF `db.no-credential-literal`: URL kết nối là literal có `user:password` — `specs/rules.md` | **Không** in lại URL; gợi ý `os.env.get` |
| E2022 | `PgTx` thoát khỏi handler của `pg.transaction` (nằm trong kiểu trả về, field record, list/map, hoặc kiểu khai báo ngoài tham số) — `specs/db.md` §8 | Chỉ dùng `PgTx` làm tham số trực tiếp và truyền xuống hàm con |
| E2023 | Lời gọi API dựng sẵn bỏ sót tham số bắt buộc (registry không có `default`), ví dụ `redis.set` thiếu `ttl` | Nêu tên API + tên tham số thiếu |
| E2024 | Contract `requires`/`ensures` sai: điều kiện không thuần, dùng `result`/`old(...)` sai chỗ, hoặc tham số tên `result` ở hàm có `ensures` — `docs/formal.md` §2 | Chuyển phần không thuần ra khỏi điều kiện; `old(...)` chỉ nhận đúng một tên tham số |
| E2025 | Hàm đưa cho `shared.*` (ô nhớ hoặc callback) không thuần — `specs/language.md` §6.1 | Làm việc đó bên ngoài rồi truyền kết quả qua `arg` |
| E2018 | Tên module mơ hồ: vừa là dependency (`[dependencies]`) vừa là thư mục trong `src` | Chỉ tên và đường dẫn dependency |
| E2019 | Sai ranh giới package: dùng hàm/kiểu không `pub` của package khác, `pub` khai báo để lộ kiểu nội bộ, `pub` trong app, hoặc viết `mod.Type` cho kiểu cùng app/package (`specs/packages.md` §2) | Tên item, module, package |

## E3xxx — capability

| Mã | Nghĩa | Tầng |
|---|---|---|
| E3001 | Thiếu capability trong `[permissions]`, hoặc package gọi API cần capability mà `[package_permissions]` không cho (`specs/packages.md` §4b) | compile |
| E3002 | Host/path ngoài scope được cấp | runtime |
| E3003 | Vượt giới hạn trong `[limits]` | runtime |

## E4xxx — thực thi

Các mã dưới đây là giá trị `error.code` mà API engine trả về; registry khai báo
API nào có thể sinh mã nào.

| Mã | Nghĩa | `retryable` |
|---|---|---|
| E4001 | Lỗi runtime chung (I/O, decode, thao tác thất bại) | tuỳ API |
| E4002 | Quá thời gian | thường `true` |
| E4003 | Không kết nối được (HTTP/TCP) | `true` |
| E4004 | Hệ điều hành từ chối quyền (file/permission) | `false` |
| E4005 | Giá trị runtime không hợp lệ (sai kiểu JSON, tràn số, chia cho 0, tham số xấu), đệ quy quá sâu (vượt trần stack) | `false` |
| E4006 | Bị hủy (SIGINT, hủy batch) | `false` |
| E4007 | Không tìm thấy đối tượng (file, cửa sổ) | `false` |
| E4008 | Handle GUI không hợp lệ: đã đóng, sai thread, hoặc sai loại control | `false` |
| E4009 | Không mở được cổng (bind address đã dùng, bị từ chối, hoặc thiếu quyền) | `true` |
| E4010 | Lifecycle sai thứ tự: gọi `http.serve`/`pg.connect` sau khi đã `ready()` (không nhận đăng ký muộn), hoặc tên kết nối DB đã tồn tại | `false` |
| E4011 | Startup service thất bại, hoặc quá hạn startup chung 10 giây | `false` |
| E4012 | Handler async nhưng bản build thiếu feature `async` của `flow-std` | `false` |
| E4013 | Panic trong chính transport async (service bị coi là chết). Panic trong **handler** thì chỉ request đó nhận 500 với mã của lỗi (`E4005`, `E4020`…), app chạy tiếp (`specs/runtime.md` §5) | `false` |
| E4014 | Quá tải: request chờ permit quá hạn (đã trả 503) | `true` |
| E4015 | DB: hết suất transaction (`max_transactions`) sau `acquire_timeout` — `specs/db.md` | `true` |
| E4016 | DB: sai xác thực hoặc không đủ quyền (SQLSTATE lớp 28, 42501) — `specs/db.md` | `false` |
| E4017 | DB: vi phạm ràng buộc (SQLSTATE lớp 23); message nêu tên ràng buộc, không nêu giá trị | `false` |
| E4018 | DB: xung đột serialize/deadlock (SQLSTATE 40001, 40P01) | `true` |
| E4019 | DB: kết quả vượt `max_rows` (không trả kết quả cắt cụt) | `false` |
| E4020 | Vi phạm contract: `requires` sai (lỗi ở nơi gọi, thông báo kèm dòng gọi) hoặc `ensures` sai (lỗi ở chính hàm). Là lỗi của người viết code nên `try` không bắt được — `docs/formal.md` §3 | `false` |

Lỗi index ngoài biên (`E4001`) và tràn số/chia 0/đệ quy quá sâu (`E4005`) có hậu tố `(dòng N)` — dòng của câu lệnh Flow gây lỗi trên thread chính, tính trong file chứa nó, gồm cả điều kiện `if`/`while`/`for`. Đệ quy quá sâu thì N là dòng khai báo của hàm chạm trần. Trong thread khác (`parallel`, handler) không có dòng. Chương trình không ghi số dòng lúc chạy: nó tra ngược từ chỗ panic trong Rust đã sinh (`__FLOW_LINES`, chú thích `//#N`). Test: `tests/suite/function/{line-of-panic,line-in-module,line-in-hot-loop,line-of-deep-recursion}`.

## E5xxx — tooling

| Mã | Nghĩa |
|---|---|
| E5001 | Chưa đủ để build: không tải/cài được bộ dịch mã máy hay thư viện (mất mạng, sai SHA-256, đang offline), `FLOW_TOOLCHAIN` sai, hoặc gói Flow thiếu `lib/` (`specs/toolchain.md`) |
| E5002 | Registry và compiler lệch phiên bản |
| E5003 | Build Rust thất bại. Log cargo đầy đủ ở `cargo.log` trong thư mục build; thông báo nêu đường dẫn. |
| E5004 | `Flow.toml` không hợp lệ (gồm: bảng lạ, khoá lạ, khoá đứng trước bảng đầu tiên, tên dependency sai/trùng module dựng sẵn, dependency không phải package, hai đường dẫn cho một tên, capability scoped gán `true` thay vì mảng, `[package_permissions]` ghi sai) |
| E5005 | Build không deterministic (hai lần ra byte khác nhau) |
| E5006 | `runtime_contract_version` của compiler sinh code không khớp runtime |
| E5007 | Package cần compiler mới hơn (`min_flow` > phiên bản compiler) |
| E5008 | Không chọn được phiên bản package: hai major khác nhau, hai commit khác nhau, hoặc tag đã trỏ sang commit khác `Flow.lock` (`specs/packages.md` §3) | Tên package, hai phiên bản/commit |
| E6001 | Route trùng (cùng service, method + path) — xem `specs/api-server.md` |
| E6002 | Path pattern không hợp lệ (`{` không đóng, tên rỗng/trùng) |
| E6003 | Handler signature không khớp path/kiểu |
| E6004 | Kiểu không đổi được với JSON trong body/response (bảng ở `specs/language.md` §5.1); nêu đường dẫn tới field, ví dụ `Cha.con.cho: duration` |
| E6005 | Decorator sai vị trí hoặc sai cú pháp |
| E6006 | Decorator trỏ service không tồn tại |
| E6007 | HTTP method không hỗ trợ |
| E6008 | Trùng `address` giữa các service |
| E6009 | Tổng `threads` vượt trần 64 |
| E6010 | Tên service trùng |
| E6011 | Handler `ws`/`ws_hub` sai chữ ký |
| E6012 | `@grpc` sai hình dạng: handler không có đúng một tham số `record`, không trả `result<record, error>`, hoặc path không dạng `/pkg.Service/Method` |
| E6013 | `ws_origins`, `max_ws_connections`, `max_ws_message`, `max_body`, `docs` của service sai giá trị, hoặc thiếu `address` |
| E6014 | Khoá lạ hoặc viết hai lần trong khối `service` |
| E6020 | Bắt tay WebSocket không hợp lệ (400/426), hoặc `Origin` không được phép (403); `ws.connect`: server không nhận bắt tay (thông báo có mã HTTP) |
| E6021 | Message WebSocket gửi đi vượt 8 MiB |
| E6022 | Không còn phát: opcode/bit dự phòng lạ thì đóng kết nối bằng mã 1002 |
| E6023 | Vượt `max_ws_connections` (503) |

## Định dạng chẩn đoán

`flow check --json`:

```json
{"valid": false, "diagnostics": [
  {"code": "E3001", "severity": "error",
   "message": "Thiếu quyền fs.delete",
   "file": "cleanup.flow", "line": 2, "column": 7, "span": 8,
   "hints": ["Thêm fs.delete = [\"/tmp/**\"] vào [permissions]"],
   "related": [{"file": "Flow.toml", "line": 11, "message": "tại đây"}]}
]}
```

`severity` ∈ `error` | `warning`. Chỉ `error` làm `flow check` thất bại.

**Trạng thái thực tế (2026-12-13/14, `flowc` self-host).** `flow check --json` hiện in
`{"valid":…,"diagnostics":[{"code","severity","file","line","column","message"}]}`:

- `code` là mã ổn định; lỗi **parse** cũng có mã (`E1001` token lạ, `E1002` hết file, `E1003` thiếu
  token, `E1004` literal/escape sai).
- `line`/`column` lấy từ chính chẩn đoán. Hợp đồng nội bộ: message của compiler **mở đầu bằng
  `<mã>: `** và **kết thúc bằng ` tại dòng L:C`**; `flowc` tách lại hai phần đó cho JSON. Lỗi không
  có vị trí (ví dụ `E2007` không tìm thấy module) trả `line: 0, column: 0`.
- **Lỗi cú pháp** (từ 0.10.0): `flow check` báo tới 10 lỗi trong file hỏng, mỗi dòng một lỗi (`compiler-v3/compiler/recover.flow`).
  Nó sửa tạm dòng vừa báo rồi đọc tiếp, và dừng khi không chắc: chuỗi chưa đóng, hết file giữa chừng, hoặc lỗi có thể do chính bước sửa
  tạm. Vì vậy có thể báo thiếu, sửa xong nên chạy lại. Kiểu và tên chưa được kiểm khi còn lỗi cú pháp.
- **Gom nhiều lỗi**: một lần `check` trả tới **10** chẩn đoán. File sạch đi **một lượt nhanh**
  (không clone state). File có lỗi: sau lỗi đầu, checker chạy lượt `check_project_collect` — clone
  state ngay trước **mỗi statement** (cả thân hàm/job) để lỗi không làm mất state câu trước và gom
  mọi chẩn đoán trong một lượt (`check_block`/`check_stmt_collect`). Text mode in lỗi đầu trước
  (runtime in cả message nhiều dòng), `--json` trả mảng. Statement `let` đã báo lỗi vẫn khai báo tên
  với kiểu đã ghi (hoặc `unknown`) để câu sau không báo thêm `E2001` giả. Kiểm tra thiếu `return`
  của hàm bị bỏ qua nếu thân đã có lỗi được gom (giữ lỗi gốc, không nuốt bằng E2003 phụ).
- **Chưa có** `span`, `hints`, `related` (JSON ở trên là đích, không phải hiện trạng).
- Text mode (`flow check`, `flow build`, `flow run`, `flow emit`, `flow inspect`) in dòng đầu
  `E2003: file:line:col: <nội dung>`; mã dẫn đầu được `fail()` giữ nguyên (không bọc trong `E4001`).
  Khi có số dòng, đọc được file nguồn và dòng nguồn không dài quá 200 ký tự thì in thêm hai dòng:
  trích đoạn nguồn và mũi tên `^` (cột tính theo ký tự, `\t` thành khoảng trắng; cột chỉ vào
  biểu thức sai từ 0.10.0: đối số, field, vế phải, toán tử; lỗi của cả câu lệnh thì chỉ đầu câu lệnh).
