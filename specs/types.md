# Kiểu dữ liệu — Flow v0.1

## 1. Kiểu nguyên thủy

| Kiểu | Giá trị | Ghi chú |
|---|---|---|
| `int` | i64 | tràn là lỗi runtime **E4005**, không wrap ngầm; chia cho 0 và `i64::MIN / -1` cũng là E4005. Biểu thức hằng (`7 / 0`, `9223372036854775807 + 1`) cũng vậy: build được, chạy tới đó mới báo E4005 |
| `float` | f64 | không so sánh `==` trên float trong test; vẫn cho phép trong code |
| `bool` | `true`/`false` | |
| `string` | UTF-8 bất biến | escape: `\"`, `\\`, `\n`, `\t`; không có `s[i]`, dùng `str.char_at` |
| `duration` | i64 nanos | literal: `100ms`, `5s`, `30m`, `2h`, `7d`; không có literal trần |
| `datetime` | i64 millis UTC | tạo bằng `now()` hoặc `time.parse(text, format)?`; định dạng chỉ có ngày là 00:00 UTC, có `%H` mà thiếu `%M` là E4003 |
| `bytes` | dãy byte tuỳ ý (move) | API `bytes.*`: `new`, `from_string`, `to_string`, `len`, `push`, `concat`, `slice`, `equal`, `to_text`. `string` là UTF-8 **hợp lệ** nên payload nhị phân phải dùng `bytes` |

## 2. Kiểu dựng sẵn

| Kiểu | Cú pháp | Ghi chú |
|---|---|---|
| `list<T>` | `[1, 2, 3]` | có thứ tự; `len`, `list.map/filter/sort_by/push` |
| `map<string,V>` | `{"a": 1}` | key string; lặp theo key tăng dần |
| `option<T>` | — | `if let`, `match`; không dùng `?` |
| `result<T, error>` | — | `?`; kiểu lỗi cố định là `error` (`result<T, E>` với `E ≠ error` là `E2003`) |
| `record` | `Device { id: "x", online: true }` | field cố định, không kế thừa |
| `enum` | `enum Token { Ident(value: string), Eof }` | variant có 0..n field có tên |

`unit` là kiểu trả về của hàm không trả gì. Không có generic do người dùng;
`T`, `U`, `same`, `any_printable` chỉ xuất hiện trong **registry**, không xuất
hiện trong source.

## 3. Giá trị opaque của engine

Không tạo được trong script, chỉ nhận từ API, không copy, không so sánh:

`Window`, `WindowInfo`, `Frame`, `Match`, `Point`, `HttpResponse`,
`ProcessResult`, `DeleteReport`, `JsonValue`, `WsConn`, `WsHub`, `WsEvent`.

Field đọc được (chỉ đọc, không gán):

| Kiểu | Field |
|---|---|
| `HttpResponse` | `status: int`, `body: string`, `headers: map<string,string>` |
| `HttpRequest` | `method: string`, `path: string`, `query: string`, `body: string`, `headers: map<string,string>` (khoá chữ thường) |
| `ProcessResult` | `exit_code: int`, `stdout: string`, `stderr: string` |
| `DeleteReport` | `paths: list<string>`, `count: int`, `dry_run: bool` |
| `Window` | `title: string`, `pid: int`, `x: int`, `y: int`, `width: int`, `height: int` |
| `WindowInfo` | `title: string`, `pid: int` |
| `Frame` | `width: int`, `height: int` |
| `Match` | `x: int`, `y: int`, `width: int`, `height: int`, `score: float`, `center: Point` |
| `Point` | `x: int`, `y: int` |
| `JsonValue` | không có field; đọc bằng `json.get_at` + coerce |
| `WsEvent` | `kind: string`, `id: int`, `text: string`, `data: bytes`, `ip: string` (`specs/websocket.md` §1.3) |
| `WsConn`, `WsHub` | không có field, chỉ có method; không `clone` được |

`JsonValue` là cây JSON: `json.parse` trả về nó, `json.get_at` lấy nhánh con,
`json.stringify` in lại. Đọc scalar từ `JsonValue` bằng `str/int/float/bool`
(với coerce `json`); sai kiểu → E4005 lúc chạy. Đọc cả cây vào `record`: `json.decode` (`specs/language.md` §5.1).

`Frame`/`Match`/`Point` (module `vision`, chỉ Windows): `Frame` là ảnh RGBA8 của
window rect; `vision.find`/`vision.pixel_search` nhận `region` dạng
`"x,y,width,height"` (pixel trong Frame), `vision.pixel_search` nhận `color`
dạng `"#RRGGBB"`. `score` của `Match` là điểm NCC đã kẹp về [0,1] — tương quan,
không phải xác suất.

## 4. Ngữ nghĩa gán (quan trọng)

- `int`, `float`, `bool`, `duration`, `datetime`: **copy**.
- `string`: bất biến, ngữ nghĩa value; engine dùng `flow_core::FlowString`: hằng trong mã nguồn trỏ vào vùng
  dữ liệu tĩnh (không cấp phát, từ 0.9.1), chuỗi tính lúc chạy bọc `Arc<String>` (clone O(1); `push_str` copy-on-write nên tích luỹ chuỗi không bậc hai). Codegen bật feature
  `arc-strings` cho project sinh ra; biên API/field opaque chuyển đổi bằng `.to_rust()`/`.to_flow()`
  (field opaque vẫn cấp phát khi đọc vì struct flow-std giữ `String`).
- `record`, `list`, `map`, `bytes`: **move** khi gán, truyền tham số, trả về.
  Dùng lại biến đã move → E2004. `clone(x)` để copy.
- Opaque: move; không dùng sau khi engine đã đóng tài nguyên.
- Không có `&`, `&mut`, lifetime, RC lộ ra ngoài.

**Tham số `inout`** (0.3.2) là ngoại lệ **có tên**, không phải reference ngầm: hàm khai báo
`inout` thì engine truyền `&mut T` và thân hàm sửa thẳng giá trị của người gọi. Đây là cách
duy nhất để sửa tại chỗ mà không clone; người gọi phải viết `inout` ở lời gọi nên luôn thấy
tác động. Không có `inout` cho return, cho biến cục bộ hay cho field của record bị move; một
tham số cũng không thể vừa là `inout` vừa là `borrow` (cả hai thứ tự đều báo `E2017`).
Chi tiết cú pháp + mã lỗi `E2017`: `specs/language.md` §4.1.

Lý do: copy ngầm một list 100k phần tử là lỗi hiệu năng không nhìn thấy trong
code; move cho kết quả dự đoán được và checker chỉ cần kiểm tra "biến còn sống
hay đã move".

> **Move-check (E2004) — luật đang thi hành:**
>
> - Theo dõi theo **place** (đường dẫn), không chỉ theo tên biến: `x`, `x.f`, `x.f.g`.
>   Move `r.items` chỉ khoá field đó; `r.other` vẫn dùng được. Ngược lại, đã move
>   `r.items` thì **không dùng được cả `r`** nữa (partial move — đúng như Rust).
> - Đọc `xs[i]` **không** phải move (giống Rust: không move ra khỏi index) — nên đọc phần tử
>   hai lần không bị E2004, và codegen **copy** phần tử khi kiểu của nó không phải kiểu copy.
>   Đọc `r.f` thì là move được (partial move): `let x = r.items` khoá `r.items`.
> - Ghi vào place đã move là E2004, kể cả khi ghi qua index (`v.items[0] = …`) hay ghi vào
>   field của một field đã move (`e.p.x = …` khi `e.p` đã move).
> - Gán lại (`xs = ...`, `r.items = ...`, `a.b.c = ...`) làm place đó sống lại; khai báo mới cùng tên
>   (shadow) xoá trạng thái move của tên đó; `if let` binding và biến vòng lặp `for`
>   là binding mới mỗi lần, cũng reset.
> - Nhánh `if/else`, `if let/else`: place bị move ở **bất kỳ** nhánh còn đi tiếp đều coi
>   là đã move sau khối; nhánh luôn `return`/`break`/`continue` không tính. Vòng lặp
>   `while`/`for`/`every` tính điểm bất động, rồi hợp nhất với trạng thái trước vòng lặp
>   (vòng lặp có thể không chạy lần nào).
> - Khối `try`: place của biến ngoài bị move trong thân `try`, kể cả đã gán lại sau đó, coi là đã move từ `catch` trở đi (từ
>   0.12.1; trước đó `check` sạch rồi build hỏng). Thân có thể lỗi ngay sau chỗ move nên không chắc còn giá trị. Move trong
>   khối con rời khỏi `try` bằng `return`/`break`/`continue` không tính. Viết thay cho `try { s = step(s)? } catch e {…}`: `s = step(clone(s))?`, hoặc hàm nhận
>   `inout s`, hoặc `return step(s)?` trong một hàm riêng. Test: `checks/negative/try_reassign_moved.flow`, `ok_try_reassign.flow`.
> - Biểu thức `match`: nhánh trả place kiểu move hoặc pattern bind (`ys => …`, khác `_`)
>   trên scrutinee kiểu move đều tính là move (báo `E2004` nếu dùng lại sau `match`, hoặc
>   `E2016` nếu place đang được mượn). Hai nhánh khác nhau cùng dùng một biến move là hợp lệ
>   vì mỗi lần chạy chỉ thực thi một nhánh; kiểu không phải kiểu move (`int`, `string`, enum…)
>   không bị ảnh hưởng.
> - `for x in xs` là **borrow** (`xs` vẫn dùng được sau vòng lặp); codegen lặp qua
>   `.iter().cloned()` để giữ ngữ nghĩa đó — mỗi phần tử là một giá trị, không move list.
> - Kiểu move: `list`, `map`, `record` người dùng, và kiểu **dựng sẵn opaque** (`JsonValue`,
>   `HttpResponse`, `DeleteReport`, `Window`, …) — spec §4 nói opaque move. `string`/enum có
>   ngữ nghĩa value (codegen clone khi đọc); `int`/`float`/`bool`/`duration`/`datetime` copy;
>   `error` chỉ bind trong `catch`.
> - Trong thân `for` đang lặp trên `xs`, sửa hoặc chuyển quyền `xs` là **E2016** (Rust: E0502
>   "cannot borrow as mutable because it is also borrowed as immutable").
> - `clone(x)` là **borrow + copy tường minh**, không move; dùng khi thật cần hai bản.
> - Chẩn đoán kèm vị trí move: `'xs' đã move ở dòng N; dùng clone(xs) nếu cần bản sao`.

## 5. Ép kiểu — chỉ những chỗ được khai báo

Không có ép kiểu ngầm giữa số:

- `int(x)` với `x: float` cắt phần lẻ; với `x: string` parse, trả `result`.
- `int(x)` với `x: datetime` là mili giây Unix (đo thời gian: `int(now())`).
- `float(x)` với `x: int`; với string parse, trả `result`.
- `str(x)` và `print(x)` nhận **printable**: `int`, `float`, `bool`, `string`,
  `duration`, `datetime`, `JsonValue`, `error`. Enum (kể cả variant không có dữ
  liệu), record và container → E2003. Đây là
  ngoại lệ duy nhất của luật "không ép kiểu ngầm", và nó được khai báo bằng
  `coerce` trong registry, không phải đặc quyền của compiler.
- `int/float/bool/str` nhận thêm `JsonValue` (coerce `json`), lỗi lúc chạy
  (E4005) nếu JsonValue không phải scalar đúng kiểu.

## 6. Tham số kiểu trong registry (không dùng trong source)

| Ký hiệu | Nghĩa |
|---|---|
| `T`, `U` | biến kiểu của API dựng sẵn (list.map, list.filter) |
| `same` | cùng kiểu với đối số (clone) |
| `any_printable` | tập printable ở §5 |
| `fn(T) -> U` | tham số là lambda, chỉ ở API `higher_order = true` |
| `a \| b` | union cho **tham số**; không dùng cho kiểu trả về |

## 7. Quy tắc kiểm tra kiểu

1. Mọi biến phải có kiểu xác định sau khi suy luận; không suy được → E2003.
2. Không có union trong source, không có `any`.
3. `match` trên `enum` phải exhaustive (E2005); trên `string`, `int`,
   `float` bắt buộc có nhánh `_`; trên `bool` cần đủ `true` và `false`, hoặc `_`. Arm là biểu thức, không phải khối lệnh.
   `option` xử lý bằng `if let`; `result` bằng `?`/`try/catch`. Không có
   pattern `ok(...)`/`err(...)`/`some(...)`/`none(...)` trong v0.1.
4. Gọi API sai số lượng/kiểu tham số → E2003; thiếu tham số bắt buộc → E2003.
5. Lambda là đối số của `list.map`, `list.filter`, `list.sort_by`, hoặc là giá trị ở
   chỗ có kiểu `fn(T) -> U` (`specs/language.md` §4.1d).
6. Sử dụng biến đã move → E2004 (phạm vi `list`/`map`/`record`, xem §4).
7. `==`/`!=` cho scalar, `string`, record và enum, kể cả enum có dữ liệu (so cả
   dữ liệu); `<`/`>` trên record/enum → E2003. Luật đủ: `specs/language.md` §4. So sánh string theo thứ tự
   byte/Unicode scalar.
8. `some(x)`/`none()` tạo option; `ok(x)`/`err(msg)` tạo result. Không có
   constructor nào khác cho các kiểu này.

## 8. Kiểu của literal

| Literal | Kiểu |
|---|---|
| `1`, `-2` | `int` |
| `1.5` | `float` |
| `"a"` | `string` |
| `true` | `bool` |
| `100ms` | `duration` |
| `[1, 2]` | `list<int>` |
| `{"a": 1}` | `map<string, int>` |
| `X { id: 1 }` | `X` (record) |
| `Token.Eof` | `Token` (variant không dữ liệu) |
## Nguồn sự thật của kiểu opaque

Danh sách kiểu opaque (tên Flow, đường dẫn Rust, có chuyển quyền hay không) nằm ở
`registry/types.toml`:

```toml
[[type]]
name = "Window"
rust = "flow_std::desktop::Window"
module = "desktop"
move = true
```

`flow-tools emit-registry` sinh `types()` cho `compiler-v3` (`rust_ty`, `is_move_ty`) từ file này.
Vì vậy thêm một kiểu opaque mới **không** phải sửa `codegen.flow`, `checker.flow` hay `m0.rs` — chỉ
thêm khối `[[type]]`, chạy `emit-registry`, rồi cập nhật bảng ở §3 và chạy lại gate. `check-m0` kiểm mỗi
`rust` phải trỏ tới `pub struct|enum|type <Tên>` có thật trong `crates/flow-core|flow-std`.
## 3. `bytes` — dãy byte tuỳ ý (2026-12-11)

`string` của Flow là UTF-8 **hợp lệ**, nên payload nhị phân (protobuf, hash, file nén) không đi
qua `string` được. `bytes` là kiểu **move** (như `list`/`map`), engine giữ `Vec<u8>`.

| API | Việc |
|---|---|
| `bytes.new()` | buffer rỗng |
| `bytes.from_string(text)` | byte UTF-8 của string |
| `bytes.to_string(value)` | string; không phải UTF-8 hợp lệ → `E4005` |
| `bytes.len(value)` | số **byte** (khác `len(string)` — đếm ký tự) |
| `bytes.push(value, byte)` | thêm byte `0..255` tại chỗ; ngoài khoảng → `E4005` |
| `bytes.push_u16(value, n)`, `push_u32`, `push_f32` | thêm số little-endian tại chỗ; ngoài khoảng của kiểu → `E4005`. `push_f32` làm tròn về f32 |
| `bytes.u16(value, at)`, `u32`, `f32` | đọc số little-endian tại byte thứ `at` (không cần thẳng hàng); ra ngoài → `E4005` |
| `bytes.concat(a, b)` | buffer mới, không sửa tham số |
| `bytes.slice(value, start, end)` | `[start, end)`; biên sai → `E4005` |
| `bytes.equal(a, b)` | so nội dung |
| `bytes.to_text(value)` | `<bytes N>` cho `print`/`str` |

Đọc `bytes` **không** clone ngầm (khác `string`): `let b = a` là move, dùng lại `a` → `E2004`.

Đã có ở compiler: `flow_core::core::bytes_*` (runtime), `rust_ty("bytes") = Vec<u8>`
(`compiler-v3/compiler/codegen.flow`), `is_move_ty` (`compiler-v3/compiler/checker.flow`).
Kiểm: `cargo test -p flow-core bytes` (5 ca), `tests/suite/function/bytes-roundtrip` và
`bytes-move`, demo `demos/bytes-checksum/`.

Còn thiếu (bước 4.6 của `specs/grpc.md`): encode/decode protobuf theo field number — cần codegen
sinh lời gọi `flow_std::protobuf::Writer/Reader` từ field number trong `.proto`.
## 4. Truyền giá trị vào tham số (bắt buộc từ 2026-12-11)

Tham số **không** `inout`/`borrow` là **owned** khi thân hàm move nó (hoặc kiểu không thuộc phạm vi
suy ra `borrow` — xem `specs/language.md` §4.4): truyền một record/list/map/bytes vào đó là
**move**, dùng lại sau lời gọi là `E2004`. Nếu thân hàm chỉ đọc thì compiler tự suy ra `borrow`
nên gọi nhiều lần vẫn hợp lệ.

```flow
fn take(b: Box) -> Box { return b }

let box = Box { n: 1 }
let kept = take(box)
print(str(kept.n))
print(str(take(box).n))   // E2004: 'box' đã move ở dòng …
```

Kiểu copy (`int`, `float`, `bool`, `string`, `duration`, `time`, `path`) truyền bao nhiêu lần cũng
được. Test thường trực: `tests/suite/function/move-on-arg`.

Trước 2026-12-11 luật này **không** được checker thi hành (chỉ rustc bắt), nên một số chương
trình "chạy được" thực ra đang dựa vào codegen clone ngầm; xem `docs/borrow-check.md` §5.