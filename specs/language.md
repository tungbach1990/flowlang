# Flow Language Specification v0.1

Trạng thái: **đã có implementation** (xem `PLAN.md` §16 cho mục còn 🚧/❌);
chỗ nào implementation còn lệch spec được ghi ngay trong mục tương ứng của file
này hoặc trong `specs/types.md`/`README.md`.

## 1. Mục đích

Ngôn ngữ ứng dụng tổng quát, tự host (`PLAN.md` §1, chốt lại): engine Rust thực thi,
script `.flow` → binary native. Một chức năng chỉ có một cách chuẩn: API phẳng, named args, một
đường xử lý lỗi, một cách giới hạn concurrency.

## 2. Mô hình thực thi

- File nguồn `.flow`. Project có `Flow.toml`; `[project] src` (mặc định `src`,
  tính **tương đối với thư mục chứa `Flow.toml`**) là gốc để resolve
  `use a.b` → `<src>/a/b.flow`.
- `flow build main.flow` sinh Rust rồi gọi cargo; binary kết quả tự chứa.
- Top-level statement chạy như thân `main`. `fn` là hàm thuần (không I/O ngoài
  API engine), đệ quy được. Đệ quy quá sâu là lỗi `E4005` (trần stack theo
  thread, xem `specs/runtime.md`), không làm chết process.
- Lỗi ở top-level hoặc trong `fn` không được xử lý → kết thúc tiến trình với
  exit code 1 và in `error` ra stderr.
- Chương trình chạy theo **6 pha** của runtime (init runtime → init application →
  initialized → start services → running → drain/stop). Script không phải viết gì
  cho các pha này; xem `specs/runtime.md`.

## 3. Module

- `core` là prelude: hàm cấp 1 (`print`, `str`, `int`, `float`, `len`, `clone`,
  `now`, `sleep`, `min`, `max`, `abs`, `round`, `fail`) và namespace `list.*`,
  `map.*` gọi trực tiếp, không cần `use core`.
- `use fs` — module dựng sẵn, phải có trong registry (**21 module**: `core`, `fs`, `os`,
  `process`, `json`, `http`, `log`, `clipboard`, `thread`, `desktop`, `vision`, `gui`, `ws`,
  `shared`, `lifecycle`, `web`, `math`, `gfx`, `sql`, `pg`, `redis` — `core` không cần `use`, `web` và `gfx` chỉ có trên wasm, `pg` cần feature `db-postgres`, `redis` cần feature `db-redis`).
- `use compiler.lexer` — file `src/compiler/lexer.flow`; module người dùng phải
  có ít nhất 2 segment, không được trùng tên module dựng sẵn.
- Alias để gọi là segment cuối: `use helpers.text` → gọi `text.shout(...)`.
  `use helpers.text as t` → gọi `t.shout(...)`. Hai module cùng tên gọi trong một file → E2006; tên gọi chỉ có tác
  dụng trong file đó.
- File được `use` là một module đóng: item cấp cao nhất của nó dùng được từ
  nơi khác, không có biến global chia sẻ giữa các module (trạng thái dùng chung: `shared.*`, §6.1).
- File module chứa `fn` + `use` + `enum`/`record` (từ Phase 2 B0): enum/record của
  module dùng tên trần trong **cả app** (hoặc cả package), trùng tên với kiểu của file khác cùng app/package →
  E2006; statement và `job` ở top-level của module vẫn báo E2015.
- Gọi fn cùng module bằng tên trần được tự đổi thành `<alias>__<tên>`; gọi từ file
  khác dùng `alias.tên(...)`. Tên sau mangle phải **duy nhất toàn dự án** (kể cả `job__<tên>`
  sinh từ job): trùng → `E2006`.
- Import vòng bị từ chối (E2008, in chuỗi file). Module không tồn tại → E2007.
- Package: `[dependencies]` trong `Flow.toml` khai thư viện Flow thuần bằng đường dẫn hoặc git; `use <dep>.<mod>`
  resolve vào `<dep>/src/<mod>.flow`. Từ ngoài package chỉ thấy item có `pub`, và kiểu phải viết `mod.Type`
  (`mod.Enum.Variant` cho biến thể); sai → E2019. Tên vừa là dependency vừa là thư mục `src` → E2018.
  Chi tiết và giới hạn: `specs/packages.md`.
- `use` chỉ bật module, không bật capability; capability đến từ `Flow.toml`.

## 4. Câu lệnh

- Mỗi câu lệnh viết một dòng, không có `;` (E1001). Xuống dòng **không** ngắt biểu thức: dòng sau bắt đầu bằng toán tử
  hai ngôi, `.`, `[` hay `(` thì nối tiếp dòng trước, nên `let b = a` rồi dòng dưới `-1` là `a - 1`.
- `let` bất biến, `var` cho phép gán lại. Gán vào `let` → E2002.
- **Tên khai báo** (biến, hàm, tham số, record/field, enum/variant) không được trùng **từ khoá
  Rust** — codegen phát thẳng tên thành định danh Rust, nên `let where = 1` chỉ chết ở `rustc`
  (`E5003`). Nay chặn sớm: `E1001: tên 'where' của biến là từ khoá Rust…`. Đo 2026-12-14 bằng
  `rustc --edition 2021`: 50/51 từ khoá bị từ chối (riêng `gen` thì được). Danh sách đầy đủ ở
  `rust_keyword()` trong `compiler-v3/compiler/checker.flow`. **Không** áp cho segment của lời gọi:
  `desktop.move(...)` hợp lệ vì segment đi qua registry, không thành định danh Rust.
- Gán vào **place** ở mọi độ sâu: `x`, `x.f`, `x.f.g`, `xs[i]`, `xs[i].f`, `g.ents[i].pos.x`.
  Gốc phải là biến `var` (E2002), place phải còn sống (E2004), kiểu phải khớp (E2003).
  `+=` chỉ cho **số cùng kiểu** hoặc `string + string`; `-=` chỉ cho số; khác → `E2003`.
  Field không tồn tại ở bất kỳ cấp nào → E2009. Field trên kiểu nguyên thủy/container
  (`int`/`string`/`list`/`map`/`option`/`result`/`bytes`/`duration`/`datetime`/`fn`) → `E2009`.
  `error` chỉ có `code`/`message`; field khác → `E2009` (rustc E0609). Field trên enum hoặc record rỗng
  (không có field nào) cũng → `E2009`; đường dẫn enum có field (`E.A.foo`, kể cả variant dữ liệu) →
  `E2009`.
  Sửa list đang bị `for` lặp → E2016. Không có cú pháp mới: đây vẫn là `place <op> value`.
- Gán vào **đường dẫn toàn field** (`x`, `x.f`, `x.f.g`) làm place đó sống lại sau khi move;
  gán qua **index** thì không (không biết chắc phần tử nào), nên `v.items[0] = …` sau khi
  move `v.items` là E2004.
- `if`/`else`, `while`, `for x in <list>`, `break`/`continue` chỉ trong vòng lặp — `break`/
  `continue` ngoài vòng lặp là `E1003` (codegen bọc thân hàm trong closure nên Rust báo E0267).
- `?` chỉ dùng cho `result`: đặt lên giá trị `unit` (ví dụ `list.push(xs, v)?`, `print(x)?`) là
  `E2003` (Rust báo E0277). `str(<unit>)` cũng là `E2003`. Trong hàm **không trả `result`** (kể cả
  hàm trả `unit`) thì `?` là `E2003` — trừ **top-level** (closure của runtime trả `FlowResult`) hoặc
  khi đang ở trong `try` (thân try tự bắt lỗi).
- `return ok(...)`/`err(...)` trong hàm **không trả `result`** là `E2003` (Rust báo E0308).
- Hàm trả `result<T, error>` phải `return ok(x)`: Flow tự lấy `T` **ra khỏi** `result`, nhưng không tự bọc `T` **vào**
  `result`. `return x`, `let r: result<T, error> = x` hay `r = x` với `x: T` là `E2003`.
- `err(message)`/`fail(message)` cần `message` kiểu `string` (sau tự unwrap result) → khác là
  `E2003`.
- So sánh `error` (`e == f`, `e < f`) là `E2003` (FlowError không `PartialEq`/`Ord`; rustc
  E0369) — so sánh `e.code`/`e.message` thay vì. Hiển thị bằng `str(e)`/`print(e)` vẫn được (Display).
- Không trộn `int` ↔ `float` ở **mọi** so sánh (`1 == 1.0`, `1 < 1.0`) → `E2003` (codegen không
  ép ngầm). `<`/`<=`/`>`/`>=` cần kiểu có thứ tự tự
  nhiên **sau khi tự unwrap result** (number/string/bool/bytes/duration/datetime/list/map/option);
  record/enum/opaque/function/error → `E2003` (rustc E0369). `==`/`!=` trên record/enum vẫn được
  (derive PartialEq) nhưng **mọi field phải có PartialEq** (field opaque không eq hoặc record/enum
  chứa nó → `E2003`; enum đệ quy như `Tree` vẫn hợp lệ); opaque chỉ so sánh bằng khi
  `registry/types.toml` khai `eq = true` (JsonValue/Point/Match/SqlValue/SqlRow), còn lại như
  `ProcessResult`/`HttpResponse` → `E2003` (rustc E0369). Record/enum cũng derive `Clone` (và
  `Debug`): field phải Clone/PartialEq, nên khai record/enum chứa `ProcessResult`/`WsConn` (trực tiếp
  hoặc qua container) bị chặn ngay ở khai báo → `E2003`.
- `&&`/`||` chỉ cho `bool`; `+` chỉ cho số (`int`/`float`) hoặc hai `string`; `-`/`*`/`/`/`%` chỉ cho
  số; `bytes`/`bool`/list/map/record/enum/opaque/function → `E2003`.
- So sánh/nối khác kiểu (`1 == "1"`, `"a" + 1`) là `E2003`; `result` được tự unwrap nên
  `"x" + str.substring(...)` vẫn hợp lệ.
- **Phép bit**: `&` `|` `^` `<<` `>>`, chỉ cho `int` (float/string → `E2003`).
  Độ ưu tiên đúng như Rust: `||` < `&&` < so sánh < `|` < `^` < `&` < dịch < `+ -` < `* / %`, nên
  `1 << 2 + 1` là `1 << 3` = **8**. `<<`/`>>` do parser ghép từ hai token `<`/`>` (lexer không gộp
  `>>` để `list<list<int>>` vẫn đọc được).

  ```flow
  let mask = 0 & 3
  let bits = 1 << 4
  let high = 32 >> 2
  print(str((5 & 3) + (5 | 2) + (5 ^ 1) + bits + high))
  ```

- Chỉ số list `xs[i]` (đọc hoặc gán) phải là `int`; float/string → `E2003` (Rust báo E0605 hoặc
  ép kiểu ngầm). Lấy `xs[i]` làm giá trị là chép phần tử (khi nào bản chép được bỏ: §4.2), nên phần tử phải `Clone`;
  `list<WsConn>` hay list record chứa `WsConn` → `E2003` (rustc E0599). `WsHub` cũng vậy.
- Phần tử của list literal và value của map literal phải **cùng kiểu**; `int`/`float` không trộn
  được (`E2003`, Rust E0308). `result` tự unwrap và `unknown` (ví dụ `some(1)`/`none()`) vẫn được
  phép như `compat`.
- Toán tử một ngôi: `!` chỉ cho `bool`, `-` chỉ cho `int`/`float`; khác → `E2003` (Rust E0308/E0600).
- Hàm trả giá trị (khác `unit`) phải có `return` trên **mọi đường**: quét `return` sớm và `if` cả hai
  nhánh; thiếu → `E2003` (rustc E0308). `fail(...)` là diverging nên được dùng thay `return` (kể cả
  `if` cả hai nhánh `fail`); codegen phát `return flow_core::fail::<RET>(...)` cho hàm trả giá trị.
  `return fail(...)` cũng hợp lệ ở mọi kiểu trả về (checker bỏ kiểm kiểu của nhánh diverging).
- `for` lặp trên `list`/`map`/`string`; `parallel` chỉ lặp trên `list` (map/string → `E2003`); lặp
  trên số là `E2003` (Rust báo E0599/E0277).
- Ngữ nghĩa lặp: `list` → từng phần tử; **`map` → từng key `string`** (không phải cặp
  key/value); **`string` → từng ký tự (scalar Unicode) kiểu `string`**:

  ```flow
  var m: map<string, int> = {}
  map.insert(m, "a", 1)
  for k in m {
      print("key=" + k)
  }
  for ch in "hi" {
      print("ch=" + ch)
  }
  ```
- `list.push(xs, v)` kiểm **kiểu phần tử**: `v` không khớp `T` của `list<T>` là `E2003`
  (Rust báo E0308). `list_elem_scan` quét tới `>` để lấy `T` — đừng dùng `substring(len-1)`
  (đã từng lệch một ký tự với tên record dài và báo oan cả `demos/todo-cli`).
- API sửa tại chỗ (`list.push`, `list.pop`, `list.truncate`, `map.insert`, `map.remove`, `bytes.push`, `bytes.push_u16`/`push_u32`/`push_f32`)
  cần place gốc `var`
  (`x`, `x.f`, `xs[i]`, kể cả chỉ số động từ 0.9.1); `let`/tham số/biểu thức tạm → `E2002`, `for` borrow → `E2016`, biến ngoài
  `parallel` → `E2002`.
- `return`, `break`, `continue` dùng được trong thân `try` và `catch`, kể cả `try` lồng nhau (từ 0.10.0; trước đó `E2015` trong thân
  `try`). `return` rời **hàm**, `break`/`continue` tác động lên vòng lặp chứa khối `try`; `catch` không chạy. `return err(...)` cũng
  rời hàm, không rơi vào `catch` của chính khối đó: muốn vào `catch` thì để `?` hay một lời gọi có thể lỗi phát sinh nó.
  Hàm mà cả thân `try` lẫn `catch` đều `return` là đủ đường trả về. Test: `tests/suite/function/try-exits`.
- Biến `list`/`map`/`record` bị move trong thân `try` thì không dùng lại được sau khối, kể cả khi thân có gán lại: `E2004`
  (`specs/types.md` §4).
- `match` trên `int`/`string`/`float` **phải** có nhánh `_` (`E2005`; Rust báo E0004). `bool` phải
  có **đủ** nhánh `true` và `false` (hoặc `_`/bind); hai nhánh `true` trùng vẫn thiếu `false` →
  `E2005`. `option` phủ bằng hai nhánh/wildcard là đủ.
- Pattern literal phải **cùng kiểu** với giá trị match: `match 1 { "a" => … }`, `match "a" { 1 => … }`
  → `E2003` (Rust E0308); pattern variant chỉ dùng cho enum. **Các nhánh `match` phải trả cùng
  kiểu** (`int`/`string`, `int`/`float` → `E2003`). Không trộn nhánh `result` với nhánh thường
  (codegen match không chèn `?` từng nhánh → rustc E0308); mọi nhánh cùng trả `result` (cùng kiểu)
  vẫn hợp lệ như biểu thức `result` (`return match ...`).
  `option` dùng `if let`, không match literal trực tiếp.
- `if let` chỉ dùng cho `option`; giá trị khác kiểu là `E2003` (Rust báo E0308) — dùng `if` thường.
  `if let` trên `none()` → `E2003` (luôn sai, Rust E0282 vì không suy ra kiểu `option`); muốn nhánh
  else thì bỏ `if let` hoặc dùng option có kiểu cụ thể. `match` trên `none()` cũng → `E2003` (luôn
  chỉ khớp `_`, không suy ra kiểu). Chuỗi `some(...)`/`ok(...)` bọc `none()` (kể cả lồng nhau:
  `ok(some(none()))`) bỏ làm statement → `E2003` (Rust E0282 vì không suy ra kiểu); gán vào biến có
  kiểu thì vẫn được. `if let`/`match` trên `some(none())` (chuỗi bọc none) cũng → `E2003` vì Rust
  không suy ra kiểu.
- `if let x = <option>` bind khi `some`, không bind khi `none`.
- `match` dùng cho `enum` (phải exhaustive, thiếu nhánh → E2005) và cho scalar
  `string`/`int`/`bool` (`string`/`int` bắt buộc nhánh `_`; `bool` cần đủ `true`/`false` hoặc `_`).
  Pattern bind `tên` bind giá trị scrutinee (cùng kiểu) và là wildcard phủ mọi variant/giá trị;
  binding chỉ sống trong arm, không rò ra sau `match` (kể cả arm cuối). Mỗi arm là **một biểu thức**;
  cần nhiều bước thì tách hàm — không có khối có giá trị trả về. `option` dùng
  `if let`; `result` tự propagate (xem §5) hoặc dùng `try/catch`; không có
  pattern `some`/`none`/`ok`/`err` trong v0.1.
- `try { } catch err { }` bắt `error` phát sinh trong block; không có `catch`
  thì lỗi đi tiếp ra ngoài.
- `return` chỉ trong `fn`.
- **Trần lồng của nguồn**: tối đa 256 tầng ngoặc (`(`, `[`, `{`), 256 toán tử một ngôi (`!`, `-`)
  hay lambda (`=>`) liên tiếp, và kiểu lồng tối đa 64 tầng (`list<list<…>>`); quá trần → `E1001`
  thay vì tràn stack compiler.

### 4.0 Ba luật checker chặn "check sạch mà build hỏng"

| Viết | Kết quả | Vì sao |
|---|---|---|
| `record Node2 { next: Node2 }` — hoặc chu trình record/enum (chéo, enum↔record, `option<Self>`) | `E2015` | Kích thước vô hạn. Riêng **enum** tự trỏ **trực tiếp** được phép (codegen bọc `Box`, `specs/language.md` §4.1c); dùng `list<Self>`/`map<string, Self>` khi cần gián tiếp |
| `map<int, string>` (khoá ≠ `string`) | `E2003` | `map` chỉ nhận khoá `string` (`specs/types.md` §1) |
| `xs.len()` (method trên giá trị) | `E2003` | Không có method resolution; API là hàm phẳng `len(xs)`. Ngoại lệ duy nhất: method của `WsConn` và `WsHub` (`specs/websocket.md` §1.1, §1.3) |

Luật áp cho khai báo `record`/`enum`, `let`, tham số và kiểu trả về của `fn`. Khai báo trùng tên
record/enum (cùng file hoặc giữa các file) → `E2006` (kiểu dùng tên trần trong cả app hoặc cả package). Record/enum
trùng tên **kiểu dựng sẵn** (`int`, `string`, `error`, `Point`, `HttpRequest`, …) hoặc **tên Rust mà
codegen phát không kèm đường dẫn** (`String`, `Vec`, `Option`, `Box`, `FlowResult`, `i64`, `std`,
`flow_core`, `flow_std`, …) cũng → `E2006`: chúng che kiểu/primitive/crate thật trong Rust sinh ra.
Hai field cùng tên trong một record hoặc một variant của enum → `E2006` (rustc báo `E0124`);
khởi tạo record lặp field (`R { x: 1, x: 2 }`) cũng → `E2006` (rustc `E0062`).

Kiểu ghi trong field record/enum, tham số, kiểu trả về, hoặc lồng trong `list<…>`/`option<…>`/
`result<…>`/`map<…>`/`fn(…) -> …` phải tồn tại (kiểu vô hướng, kiểu opaque registry, record/enum
của dự án) → sai là `E2003`. `unknown` là kiểu nội bộ của checker,
không dùng trong source → `E2003`.

**Named args** chỉ dành cho tham số tuỳ chọn của API dựng sẵn. Hàm người dùng và variant enum
truyền đối số theo **vị trí**; đặt tên (`f(a: 1)`, `E.A(x: 1)`) → `E2003`.

**Không ép ngầm `int` ↔ `float`** ở vị trí giá trị: `let`, gán, `return`, tham số hàm người dùng,
tham số API dựng sẵn (`min`/`max`/`round`/`abs`…), field record/enum, `list.push`/`map.insert` (dùng
`int(...)`/`float(...)` tường minh) → `E2003` (rustc E0308/E0599).

`str(x)`/`print(x)`/message của `log.*` chỉ nhận kiểu **in được**: scalar, `duration`, `datetime`,
`JsonValue`, `error` (và `result` tự unwrap). Container/record/enum/`bytes`/giá trị hàm không có
`Display` → `E2003` (rustc E0277); với `bytes` dùng `bytes.to_text`.

**Đối số API** được kiểm theo `registry/*.toml`: thiếu tham số bắt buộc → `E2023`; tên lạ hoặc
trùng tên → `E2003`; sai kiểu tham số → `E2003`, kể cả container generic (`list<string>`,
`map<K, V>`, union). Đối số đầu của `list.*` phải là `list`, của `map.*` phải là `map`;
`map.insert` kiểm value theo value type của map; `list.concat` cần hai list cùng kiểu; `len()` chỉ
nhận `string`/`bytes`/`list`/`map`.

Tên khai báo bắt đầu bằng `__flow_` (tiền tố codegen dùng cho `__flow_span`, `__flow_try`,
`__flow_items`, …) bị `E1001`. Hàm người dùng tên `main` cũng bị `E2006` vì codegen luôn sinh
`fn main()` cho chương trình.

**Phạm vi**: biến `for`/`parallel`, biến khai báo trong thân `while`/`for`/`parallel`, biến `catch`,
biến khai báo trong thân `try`/`catch`, và biến khai báo trong nhánh `if`/`if let` (kể cả `else`) chỉ
sống trong khối đó, không rò ra câu lệnh sau; biến ngoài bị shadow vẫn còn sau khối. Biến khai báo
trong thân `try` là local của closure nên `catch` không thấy.
Field trên tên chưa khai báo (`e.message`) cũng → `E2001`.

**Shadow**: biến trùng tên hàm top-level **che** hàm khi gọi (`f()` gọi biến); biến không phải
`fn` → `E2003`. Tên builtin (`print`/`len`/`str`/…)
luôn là builtin, biến cùng tên không che.

**Binding** (biến `let`/`var`, tham số, biến `for`/`parallel`, binding `if let`, pattern `match`,
biến `catch`) và **tên hàm** người dùng không được đặt tên `Some`, `None`, `Ok`, `Err` → `E1001`:
Rust từ chối `let` shadow variant prelude (`E0530`/`E0308`), và codegen phát `Some(...)`/`None`/
`Ok(...)` cho tham số tuỳ chọn/API nên tên người dùng sẽ che mất chúng.

**Hằng chia 0 / tràn số**: `let b = 0; print(a / b)` hay `let x = 9223372036854775807;
x + 1` không còn bị rustc chặn lúc build (codegen phát `#![allow(unconditional_panic, arithmetic_overflow)]`);
chương trình chạy tới phép tính đó và panic, runtime map thành `E4005` lúc chạy (cùng mã với ca biến thường).
Giới hạn: checker không gấp hằng số, nên chỉ báo lỗi khi chạy tới câu lệnh đó, không báo lúc `check`.

### 4.1 Tham số `inout` (sửa tại chỗ)

Từ 0.3.2, `fn` có thể khai báo tham số **`inout`**: hàm sửa thẳng giá trị của người gọi
(engine phát `&mut T`), không move, không clone.

```flow
fn bump(inout n: int) -> result<unit, error> {
    n += 1
    return ok(())
}

var count = 0
bump(inout count)
print(str(count))     // 1
```

Luật (vi phạm → `E2017`, trừ chỗ ghi khác):

- `inout` đứng trước **tên tham số** khi khai báo, và trước **đối số** khi gọi. Thiếu `inout`
  ở lời gọi hoặc thừa `inout` (hàm không khai báo) đều là `E2017`.
- Đối số của `inout` phải là **place** và gốc phải là biến `var`; biểu thức như
  `f(inout a + 1)` là `E2017`. Place nhận: `x`, `x.f`, `xs[i]` và mọi cách ghép (`w.maps[m].mobs[i].name`);
  chỉ số là biểu thức `int` bất kỳ (từ 0.9.1; trước đó chỉ nhận literal). Chỉ số tính **trước** khi mượn, đúng một lần.
- Hàm sửa thẳng ô nhớ của người gọi, với **mọi kiểu** (`string`, `enum`, `option`, `record`, `list`, `map`, số). Trước 0.9.1
  codegen phát `&mut x.clone()` cho `string`/`enum`/`option` và cho phần tử không phải số của list: `check` và build đều
  sạch nhưng thay đổi bị mất.
- Field của kiểu dựng sẵn (`resp.body`) không truyền `inout` được: `flow build` báo `E2017`; chép ra biến `var` trước.
- Hai `inout` vào **cùng một list** (`f(inout xs[i], inout xs[j])`) là `E2017` dù `i != j`: chỉ số chỉ biết lúc chạy, và Rust
  không mượn hai phần tử cùng lúc. Hai list khác nhau (`f(inout w.a[i], inout w.b)`) thì được.
- Đối số **khác** đọc cùng biến gốc trong một biểu thức thì được: `f(inout a, g(a))`, `f(inout xs[i], xs[j].hp)`. Các đối số
  tính theo thứ tự từ trái sang phải, xong hết rồi mới sửa.
- Truyền `inout xs` trong thân `for x in xs` là `E2016`, như gán hay `list.push`.
- Trong **một** lời gọi, place của đối số `inout` **không được chồng** place của **bất kỳ** đối số
  nào khác viết thẳng thành place — `f(inout a, inout a)`, `f(inout a, a)`, `f(inout r.f, r)` đều là `E2017`; còn
  `f(inout r.a, r.b)` (hai field khác nhau) thì **được**. Luật này khớp với Rust: engine phát
  `f(&mut a, a)` sẽ bị borrow checker từ chối (E0502), nên checker phải chặn để giữ bất biến
  "`check` sạch ⇒ `build` được". Chồng nhau tính theo biên: `a` chồng `a`, `a.f`, `a[0]`; `a` và
  `ab` thì không. Chi phí đo được: **+0 ms** trên compiler (1265 ms so với 1279 ms trước luật,
  trong nhiễu — `docs/perf.md`), vì chỉ dò khi lời gọi có ≥ 2 đối số và có `inout`.
- Tham số `inout` **không** được `return`, không được đưa vào record/list (E2003) — nó chỉ
  tồn tại trong thân hàm để sửa tại chỗ.
- `inout` không dùng được với biến cục bộ, với `for`/`parallel` binding, hay với API dựng sẵn
  (registry chỉ nhận đối số thường).
- Không có `inout` thì tham số vẫn là **owned** như trước: muốn truyền mà không mất quyền sở
  hữu thì dùng `inout`, hoặc `clone`.

### 4.1c Kiểu đệ quy — enum

Enum được phép có field trỏ về **chính nó**; codegen bọc `Box<Enum>` ở field đó
(`specs/types.md` §1):

```flow
enum Tree {
    Leaf,
    Node(left: Tree, right: Tree),
}

fn size(t: Tree) -> int {
    return match t {
        Tree.Leaf => 0,
        Tree.Node(l, r) => 1 + size(l) + size(r),
    }
}

print(str(size(Tree.Node(Tree.Node(Tree.Leaf, Tree.Leaf), Tree.Leaf))))   // 2
```

- Dựng: `Tree.Node(a, b)` → `Tree::Node { left: Box::new(a), right: Box::new(b) }` (tự động).
- `match` field đệ quy bind ra **giá trị** đã mở hộp: `Tree.Node(l, r)` → `let l = *l; let r = *r;`
  ở đầu nhánh, nên `size(l)` viết bình thường.
- Dựng variant có field phải **đủ số field, đúng kiểu** (`Tree.Node(a, b)`); dùng trần
  `Tree.Node` khi variant có field → `E2003` (rustc `E0533`), thiếu/thừa field → `E2003`
  (rustc `E0559`/`E0554`). List/map/record truyền vào variant bị **move** như record literal
  (dùng lại → `E2004`).
- `match` chỉ được nhắc variant của **đúng enum** đang xét: variant lạ → `E2009` (rustc `E0599`),
  pattern viết enum khác → `E2003`. Pattern variant phải bind đủ field (thiếu → `E2003`, rustc
  `E0027`) và không bind trùng tên (trừ `_`; rustc `E0416`).
- **Chỉ enum.** Record tự chứa vẫn là `E2015` (cần `list<Self>` + id hoặc arena).
- **Chỉ tự tham chiếu trực tiếp.** Enum trỏ về chính nó qua `option<Self>`/`result<Self, error>`
  cũng bị `E2015` (các wrapper đó vẫn inline trong Rust); muốn gián tiếp thì dùng `list<Self>` hoặc
  `map<string, Self>`. Đệ quy chéo (enum ↔ enum, record ↔ record, enum ↔ record) bị `check` toàn dự
  án từ chối bằng `E2015`.

### 4.1d Hàm-làm-giá-trị

Kiểu hàm một tham số `fn(T) -> U`; lambda và **tên hàm** đều là giá trị:

```flow
fn inc(x: int) -> int {
    return x + 1
}

fn twice(g: fn(int) -> int, x: int) -> int {
    return g(g(x))
}

let add2: fn(int) -> int = x => x + 2
print(str(add2(1)) + "," + str(twice(x => x * 2, 3)) + "," + str(twice(inc, 1)))
```

- Lambda thành giá trị **phải có ngữ cảnh kiểu** (annotation `let f: fn(int) -> int = …` hoặc
  tham số `fn(int) -> int`) vì Rust suy kiểu từ đó; `let f = x => x + 1` không annotation sẽ hỏng.
- Chỉ **một tham số**, không có hàm nhiều tham số/currying.
- Gọi biến hàm: `f(2)`; truyền tên hàm: `twice(inc, 1)`. Tên hàm **một tham số** có kiểu
  `fn(T) -> U` và dùng được như giá trị, kể cả hàm của module (`apply(lib.count, xs)`); hàm nhiều tham số không có kiểu hàm tương ứng nên
  không gán/truyền vào `fn(T) -> U` (`E2003`). Giá trị hàm chỉ nhận đối số **theo vị trí**
  (named arg → `E2003`); sai kiểu/sai số đối số → `E2003`.
- `list.map`/`list.filter`/`list.sort_by` cần **lambda viết tại chỗ**: `list.map(xs, x => inc(x))`. Đưa tên hàm hay biến
  hàm (`list.map(xs, inc)`) → `E2003`.
- Thân lambda được **check với ngữ cảnh**: tham số lấy kiểu phần tử cho `list.map`/`list.filter`/
  `list.sort_by`; kiểu `fn(T) -> U` cho tham số hàm/`let`/field record. Vì vậy tên lạ trong thân →
  `E2001`, sai kiểu phép toán → `E2003`; lambda **trả** phải khớp: `list.filter` cần `bool`,
  `list.sort_by` cần `int`, còn `list.map` nhận mọi kiểu. Lambda **không tự unwrap result**: body trả
  `result<…>` trong HOF/fn đích không trả result → `E2003` (codegen closure không chèn `?`); chỉ fn
  đích trả result mới nhận lambda trả result. Trong thân lambda cũng **không** được dùng `?` hay tự
  unwrap result (closure không có đường trả lỗi) → `E2003`. Lambda **không được move biến ngoài**
  (closure là `FnMut`, codegen không move khỏi capture → rustc E0507); clone biến ngoài nếu cần hoặc
  xử lý ngoài lambda. Đọc `xs[i]`/field trên `xs[i]` là clone nên KHÔNG tính là move biến ngoài.
  Lambda **capture biến ngoài chỉ hợp lệ khi truyền trực tiếp cho HOF** `list.map`/`list.filter`/
  `list.sort_by`; khi dùng làm giá trị `fn(...)` (let, tham số, field record) closure phải không
  capture (Rust không coerce closure capture thành fn pointer → E0308); capture gồm cả gọi method trên
  biến ngoài (`conn.send`/`conn.close`). Lambda làm **giá trị trả về** của hàm trả `fn(...)` cũng được
  kiểm capture/kiểu như mọi giá trị fn (`return x => x + y` khi `y` ngoài → `E2003`). Lambda trong
  list/map literal hoặc field enum kiểu `fn(...)` cũng phải không capture → `E2003`; field fn của enum
  được kiểm kiểu/capture như record field. `let` annotation `list<fn(T)->U>` kiểm kiểu/capture từng
  lambda theo phần tử (lambda trả sai kiểu → `E2003`). Value map literal không nhận lambda trực tiếp
  (`{"f": x => ...}` → `E2003`; gán lambda ra biến fn rồi đưa biến vào map). Mọi lambda truyền làm
  đối số (ví dụ `some(x => ...)`, `list.push(fs, x => ...)`, tham số fn của hàm) cũng phải không
  capture, trừ ba HOF. Pattern binding trong `match` của lambda (ví dụ `match v { x => x }`) che biến
  ngoài cùng tên nên không tính là capture.
- Lambda **ngoài ngữ cảnh** `fn(T) -> U` phải có annotation khi gán (`let f: fn(int)->int = x => …`);
  `let f = x => …` hoặc `str`/`print` lambda → `E2003` (rustc không suy ra kiểu/closure không
  `Display`).
- Lambda đưa vào tham số **không phải hàm** → `E2010`: tham số API, hàm người dùng, biến hàm, field enum, phần tử `list.push`/`map.insert`.
  Nhận được lambda: tham số kiểu `fn(T) -> U`, ba HOF, `some`/`ok`/`clone`, và `list.push`/`map.insert` vào container chứa `fn(...)`.
  `str`/`print` lambda giữ mã `E2003`.
- Suy luận kiểu kết quả: `list.map` trả `list<kiểu trả của lambda>`; `map.get`/`map.remove` trả
  `option<kiểu value của map>` (map literal có kiểu `map<string, T>`); `list.sort`/`list.concat`
  trả `list<T>`; `list.pop` trả `option<T>`; `list.slice` trả `result<list<T>, error>`. Nhờ vậy `let xs = list.map([1], x =>
  "s"); let y: string = xs[0]` check đúng, còn gán `xs[0]`/`map.get` vào `int` → `E2003`.
- `list.sort` cần phần tử có **thứ tự tự nhiên** (`int`/`float`/`string`/`bool`/`bytes`/`duration`/
  `datetime`, hoặc `list`/`map`/`option` của chúng); `float` sắp xếp theo IEEE 754 `total_cmp`,
  tất định với `-0.0` và `NaN`. Record/enum/opaque/function → `E2003` (Rust `list_sort<T: FlowOrd>`
  báo E0277).
- Kiểu hàm lồng được trong container: `let fs: list<fn(int)->int> = [inc]; let f = fs[0]; f(1)`.
  Gọi trực tiếp phần tử `fs[0]` rồi thêm `(` liền sau chưa parse được — phải bind ra biến trước.

### 4.1b Tham số được mượn tự động và luật move/clone

Luật suy ra `borrow` tự động (phạm vi kiểu, ngoại lệ, ví dụ) gộp về một nguồn duy nhất ở **§4.4**.

Luật move và `Clone` chung cho container/literal:

- `list.push(xs, v)`/`map.insert(m, k, v)` **move** giá trị `v` (dùng `v` sau đó → `E2004`; list/map
  đích chỉ bị mutate, không move). `some(v)`/`ok(v)`/`err(v)` cũng **move** `v`.
- Phần tử list literal `[v]` và value map literal `{"k": v}` **move** `v` (giống record literal).
- Các thao tác clone phần tử ngầm — `xs[i]`, `for`/`parallel`
  trên list, `list.map`/`list.filter`/`list.sort`/`list.sort_by`/`list.concat`/`list.slice`, `map.get`
  value — cần phần tử/value `Clone` → `E2003` (`WsConn` hoặc record chứa nó).
- Thân `parallel` **dùng** một biến ngoài non-Clone (`WsConn` hoặc record chứa nó) → `E2003`; có trong scope mà không dùng thì không
  sao (từ 0.9.2; trước đó chỉ cần có trong scope là lỗi).
- `clone(x)` cần kiểu `Clone`: opaque khai `clone_ok = false` trong `registry/types.toml` (`WsConn`, `WsHub`),
  hoặc record/enum/container chứa nó → `E2003`.

### 4.2 `borrow` — tham số chỉ đọc

`fn f(borrow x: T)` phát `&T` ở chữ ký và `&arg` ở lời gọi: hàm **không** lấy quyền sở hữu, nên
người gọi dùng lại giá trị bao nhiêu lần cũng được (ngược với tham số thường, xem §4).

```flow
record Crate { items: list<int> }

fn total(borrow c: Crate) -> int { return len(c.items) }

let boxed = Crate { items: [1, 2, 3] }
print(str(total(boxed)))
print(str(total(boxed)))   // OK — không move
```

- `borrow` là **định danh**, không phải từ khoá: vẫn đặt được field/biến tên `borrow`.
- Không viết `borrow` ở lời gọi — chỉ ở khai báo hàm.
- Trong thân hàm `x` là `&T` trong Rust: đọc field/gọi hàm nhận `borrow` thì được, còn **move**
  (trả về, đưa vào record/list) là `E2016` (§4.3).
- `borrow` trên `int`/`float`/`bool`/`duration`/`datetime`/`unit` hợp lệ nhưng không có tác dụng: giá trị được truyền thẳng.
- Test thường trực: `tests/suite/function/borrow-params`, `borrow-shapes`.

**Khi nào có bản chép** (từ 0.9.1). Chỉ đọc thì không chép, kể cả khi đi qua chỉ số. `total(w.maps[m])` phát
`total(&w.maps[m])`; `map.get(w.a[i].m, k)`, `map.has`, `map.keys`, `len`, `str.join`, `list.sort`, `for x in w.a[i].items`,
`list.map(w.a[i].items, …)` mượn thẳng container và khoá. Compiler giữ bản chép ở ba chỗ:

- Đối số khác trong **cùng lời gọi** sửa hoặc move cùng vùng nhớ: `total(w.maps[m], grow(inout w))`.
- Thân `for` sửa hoặc move chính place đang lặp: `for x in w.a[i].items { list.push(w.a[i].items, x) }` lặp trên bản lúc vào vòng.
- Bạn cần giá trị: gán, `return`, đưa vào record/list, `clone(x)`. `clone` của một giá trị vừa tính ra không chép thêm.

**Biến chỉ đọc lấy từ list/map** (từ 0.10.0) cũng mượn thay vì chép, khi phần tử là list, map, record hoặc enum:

- `let row = rows[i]`, `if let row = map.get(m, k)`, `for row in rows`, và tham số của lambda trong `list.map`, `list.filter`,
  `list.sort_by`.
- Điều kiện: từ chỗ khai tới hết khối, `row` chỉ được đọc (field, chỉ số, so sánh, đối số của hàm chỉ đọc), và list/map gốc không bị
  sửa hay move. Có một chỗ sửa, `return`, đưa `row` vào record/list, hoặc dùng `row` trong `parallel` hay lambda khác thì `row` là bản
  chép như trước.
- Kết quả chương trình không đổi, chỉ đổi số bản chép. Test: `tests/suite/function/read-borrow`, `read-borrow-edges`.

Đối số tính theo thứ tự viết: `f(g, h(g))` với `f` lấy hẳn `g` thì `h(g)` đọc xong rồi `g` mới bị move
(`tests/suite/function/arg-order`). Toán hạng cũng vậy: `p.name + str(take(p))` đọc `p.name` trước (`operand-order`).

Số `.clone()` của mã sinh ra được ghim ở `tests/golden-v3/clones.txt` (gate `golden`).

`WsConn`: method sửa trạng thái kết nối (mọi method trừ `id`/`request`) gọi trên tham số `borrow` là `E2016`. Nhận theo
giá trị hoặc `inout`. `WsHub` chỉ là tay cầm nên `borrow` gọi được mọi method, trừ `next`. Dùng sau khi đã truyền theo giá trị vào
hàm khác là `E2004`, kể cả gọi method (từ 0.11.0; trước đó `check` sạch rồi build hỏng). Test: `checks/negative/ws_borrow_send.flow`, `ok_ws_handle_params.flow`.

### 4.3 Kiểm move của tham số `borrow`

`check_return` gọi `apply_move`, và tham số `borrow` được đánh dấu ở **cả hai** chỗ bind tham số
(`check_fns` cho hàm module, `check_program` cho unit chính). Vì vậy:

```flow
fn steal(borrow c: Crate) -> Crate { return c }        // E2016
fn steal2(borrow c: Crate) -> int { return take(c) }   // E2016 (take nhận Crate owned)
```

`E2016: <tên> đang được mượn (tham số `borrow` hoặc vòng `for`) — không move được`.
Test thường trực: `tests/suite/function/borrow-move`.

### 4.4 Suy ra `borrow` tự động

Compiler tự đổi tham số thành `borrow` (`&T` ở chữ ký, `&arg` ở lời gọi) khi thân hàm không move nó.
Luật **không phụ thuộc kích thước chương trình** (trước 0.5.0 nó tắt khi quá 200 hàm hoặc 20 000 biểu thức,
nên thêm một hàm có thể làm code cũ báo `E2004`). Suy luận chạy điểm bất động trên toàn project, kể cả hàm
ở module khác.

**Phạm vi kiểu** (khớp `borrowable_ty` trong `compiler-v3/compiler/load.flow`):

| Nhóm kiểu | Suy ra `borrow` tự động? | Ghi chú |
|---|---|---|
| `list<…>`, `map<…>`, `bytes` | **Có** | phát `&Vec<T>`, `&BTreeMap<…>`, `&Vec<u8>` |
| `record` | **Có** | `fn total(c: Crate)` chỉ đọc → `&Crate` |
| `option<…>`, `result<…>` | **Có** | mọi kiểu generic có `<…>` (kể cả `option<list<T>>` → `&Option<Vec<T>>`) |
| `int`, `float`, `bool`, `duration`, `datetime`, `unit` | Không | kiểu copy vô hướng, truyền thẳng giá trị |
| `string` | Không | `FlowString` clone O(1) |
| `enum` | **Có** nếu có variant mang payload | `&Enum`; `match` trên biến/field mượn payload, chỉ chép field nào nhánh lấy hẳn giá trị; enum không payload truyền thẳng giá trị |
| Kiểu opaque (`WsConn`, `WsHub`, `HttpRequest`, `PgTx`, …) | Không | quản lý tài nguyên / tay cầm riêng |
| `fn(…) -> …` | Không | function pointer |
| Tham số `inout` hoặc hàm dùng như giá trị `fn(...)` | Không | kể cả `mod.f` truyền từ module khác |

**Khi nào một tham số bị tính là move (giữ owned, không suy ra `borrow`):**

- `let`/gán/`return`/phần tử list literal `[v]`/value map literal `{"k": v}`/field record literal/`some(v)`, `ok(v)`, `err(v)`.
- Truyền tham số trần hoặc field kiểu move vào:
  - hàm người dùng nhận tham số đó theo giá trị;
  - biến cục bộ/tham số kiểu `fn(...)` (kể cả khi trùng tên hàm top-level);
  - API nhận theo giá trị hoặc sửa tại chỗ (`list.push`, `map.insert`, `shared.*`, `json.set` vị trí `new_value`, `pg.transaction`/`web.loop` vị trí `state`, các API có `pass != "ref"` trong registry, và các API không thuộc nhóm chỉ đọc).
- Move **field** kiểu move (`s.items`) cũng là move `s`. Ngược lại, truyền tham số trần hay field vào hàm chỉ đọc hoặc API chỉ đọc (`len`, `map.len`, `map.get`, `map.has`, `list.contains`, `list.sort`, `bytes.len`, `bytes.u32`, `json.stringify`, …) thì **không** move; suy luận lặp tới khi ổn định nên đúng qua cả chuỗi hàm gọi nhau.
- Đọc qua index (`xs[i]`, `ps[0].name`) **không** move container (`param_path` không đi qua `ExprKind.Index`; codegen mượn phần tử khi chỉ đọc và chép khi cần giá trị, §4.2), nhưng biểu thức chỉ số (kể cả ở vế trái phép gán `xs[take(p)] = 1`) vẫn được quét.
- `if let`/`match` lấy payload kiểu move, và mọi chỗ dùng tham số hoặc field kiểu `result<…>` (trừ `clone(...)` hoặc truyền vào tham số khai `result<…>`).
- Hàm có `ensures` được suy ra như hàm cùng thân không có contract: thêm contract không làm nơi gọi báo `E2004`.

Ví dụ chỉ đọc — được suy ra `borrow`, gọi nhiều lần không bị `E2004`:

```flow
fn total(xs: list<int>) -> int {
    var n = 0
    for x in xs {
        n += x
    }
    return n
}

let nums = [1, 2, 3]
print(str(total(nums) + total(nums)))
```

Ví dụ có move trong thân — giữ owned, truyền lại biến lần hai là `E2004` (cần dùng lại thì `clone(o)`):

```flow
fn first(o: option<list<string>>) -> int {
    if let v = o {              // `if let` lấy list ra khỏi `o`: `first` nhận `o` theo giá trị
        return len(v)
    }
    return 0
}

print(str(first(some(["a"]))))
```

`E2016` chỉ xảy ra khi tham số ghi `borrow` **tường minh** mà thân hàm move nó (§4.3), hoặc move trong vòng `for` đang mượn.
Vì sao: Flow không có reference cho người dùng, nên nếu container/record chỉ đọc cũng move thì mọi lời gọi đọc sẽ phải `clone` — chậm và dài. Đây là **khác biệt có chủ ý** so với Rust (`Vec<T>` mặc định move); đừng so trực tiếp với Rust khi viết test move (`docs/borrow-check.md` §4).

Nhật ký 20 lượt thử (vì sao có ngưỡng, chỗ nào panic, hướng bỏ ngưỡng):
`docs/borrow-check.md` §"Nhật ký suy ra borrow".

### 4.5 Đổi số là **không lỗi**

`int(x)` và `float(x)` khi `x` là số (`int`/`float`/`bool`) trả **thẳng** kiểu đích, **không** bọc
`result` — nên không cần `?` và dùng được trong mọi hàm:

```flow
fn half(i: int) -> float {
    // không cần `?`, và hàm không phải `result`
    return float(i) / 2.0
}
```

Đổi từ `string`/`JsonValue` **vẫn** là `result` (có thể lỗi):

```flow
print(str(int("42")?))       // ok
print(str(int("abc")?))      // E4005 lúc chạy
```

`bool(string)` vẫn là `result`. `int`/`float`/`bool` chỉ nhận `int`/`float`/`bool`/`string`/`JsonValue`
(sau khi tự unwrap `result`); `int`/`float` nhận thêm `datetime`/`duration` (giá trị ms). list/map/
record/enum/bytes/opaque/function → `E2003`.

Vì sao đổi: `float(i)` trong hàm trả `float` sinh `?` và rustc báo `E0277` — đã gặp ở
`demos/game-3d`, `demos/game-web`, `demos/web-chat-client`. Sửa ở hai chỗ: `builtin_ty` (checker) và
nhánh `int/float/bool` (codegen) phát `(expr as f64)` / `(expr as i64)`.

Call site phải bỏ `?` sau khi đổi số: `tests/suite/unit/{04-float,14-conversions}` đã cập nhật.

### 4.6 Contract: `requires` / `ensures`

```flow
fn rut_tien(so_du: int, so_tien: int) -> int
    requires so_tien > 0 && so_tien <= so_du
    ensures result == so_du - so_tien
{
    return so_du - so_tien
}
```

- Đứng sau kiểu trả về, trước `{`; mọi `requires` trước mọi `ensures` (sai → `E1001`). Từ khoá theo ngữ cảnh.
- Điều kiện là `bool` (`E2003`) và **thuần** (`E2024`). Trong `ensures`: `result` là giá trị trả về, `old(x)` là tham số
  `x` lúc vào hàm.
- Kiểm mỗi lần gọi, cả `--release`; sai → `E4020`, `try` không bắt được. `flow test` sinh property test từ contract.

Luật đầy đủ, property test và giới hạn: [`docs/formal.md`](../docs/formal.md).

## 5. Xử lý lỗi

- Mọi giá trị `result<T, error>` **tự propagate** khi scope có đường trả lỗi (top-level, trong
  `try`, hoặc hàm trả `result`): dùng ở chỗ cần `T` (`let` khi biến không khai báo `result`, đối số (API, hàm
  người dùng, variant của enum), vế phải phép gán, điều kiện, phần tử list/map, field record, toán hạng) thì chèn `?` và `err` đi lên ngay tại đó.
- Trong **hàm không trả `result`** (kể cả `unit`), dùng result ở các vị trí trên → `E2003` (không
  có đường trả lỗi); `return` result từ hàm không trả result cũng vậy.
- Phép gán theo cùng luật: `x = f()`, `x += f()`, `xs[f()] = v`, `s = s + f()` tự propagate khi đích cần `T`;
  đích khai `result<T, error>` thì nhận nguyên giá trị (`r = f()` không unwrap).
- Tự propagate áp dụng ở **mọi** chỗ cần giá trị, kể cả `for`/`if let`/`parallel`/`match`, gốc của `x[i]` và `x.f`,
  và đối số generic: `for f in fs.list(".")`, `fs.list(".")[0]`, `process.run("x").stdout`,
  `list.map(list.slice(xs, 1, 3), f)`. **Không cần viết `?` ở đâu cả.** Nếu giá trị là một **biến** khai kiểu
  `result` thì dùng nó ở các chỗ này là move biến (như `r?`); dùng lại là `E2004`.
- `?` vẫn hợp lệ trên `result` và không đổi nghĩa (có cũng như không). `?` trên
  kiểu khác → E2003.
- Lỗi đi lên được tới `fn` trả `result`, `try`, hoặc closure của `parallel`;
  dùng API có thể lỗi trong scope không có đường trả lỗi → E2003.
- Muốn giữ nguyên giá trị `result` thay vì unwrap: khai báo kiểu tường minh
  `let r: result<T, error> = ...`, hoặc `return` trong `fn` trả `result`.
- `option` không unwrap: `some`/`none` vẫn là giá trị thường, dùng `if let`.
- `fail(message)` phát **fatal signal**: không return, không statement nào sau
  `fail()` được thực thi, `try/catch` không bắt được, và ứng dụng drain rồi kết
  thúc với exit code 1. Ở profile `panic=abort` có giới hạn được ghi trong
  `specs/runtime.md` §6.1.
- Không có exception ẩn, không có giá trị "null".

### 5.1 JSON và kiểu Flow

`json.stringify(x)` nhận mọi kiểu đổi được sang JSON; `json.decode(nguồn)` đọc ngược lại, nguồn là `string` hoặc `JsonValue`.

| Kiểu Flow | JSON |
|---|---|
| `string`, `int`, `float`, `bool` | string, số, số, true/false. `float` nhận cả số nguyên; `int` không nhận số có phần lẻ |
| `list<T>`, `map<string, T>` | mảng, object. Map khoá khác `string` → `E2003` |
| `option<T>` | `null` khi `none()`. Đọc: thiếu khoá hoặc `null` → `none()` |
| `record` | object, khoá theo thứ tự khai field. Field tên `type_` ứng với khoá `type` (bỏ một dấu `_` cuối), để dùng khoá trùng từ khoá |
| `enum` không dữ liệu | tên variant; chuỗi khác → lỗi |
| `JsonValue` | giữ nguyên |
| còn lại (`bytes`, `duration`, `datetime`, enum có dữ liệu, `fn`, opaque) | `E2003`, nêu đường dẫn tới field, ví dụ `Don.con.cho: duration` |

- Kiểu đích của `json.decode` lấy từ chỗ nhận: `let x: T = json.decode(s)`, `x = json.decode(s)` với `x` đã có kiểu, hoặc
  `return json.decode(s)`. Chỗ khác (kể cả làm đối số) → `E2003`.
- Đọc nghiêm: sai kiểu, thiếu field không phải `option` → `E4005` nêu đường dẫn, ví dụ
  `json.decode: items[2].gia: cần int, thấy string`; thông báo không chép dữ liệu. Khoá thừa bị bỏ qua;
  khoá lặp thì giá trị sau thắng.
- Nguồn là `string` thì đọc thẳng vào kiểu đích, không dựng cây `JsonValue`. Text có lỗi thì đọc lại qua cây để viết thông báo, nên
  kết quả và thông báo giống hệt đọc từ `JsonValue`.
- Test: `tests/suite/function/json-record`.

## 6. Concurrency và lập lịch

- `parallel x in <list> limit N { }`: tối đa `min(N, [runtime] max_concurrency)`
  task chạy đồng thời. Lỗi của từng item được gom theo thứ tự item; item lỗi
  hủy các item chưa chạy, và lỗi đầu tiên được trả ra ngoài nếu scope gọi trả
  `result` (top-level, `fn` trả `result`, `try`). `parallel` trong hàm `unit`/không trả
  `result` → `E2003` (codegen sinh `return Err`).
- `parallel` dùng biến ngoài thế nào (từ 0.9.2). Các nhánh **mượn chung** biến ngoài, list đang lặp cũng được mượn và chỉ chép từng
  phần tử lúc mở nhánh. Biến không nhắc tới trong thân thì không tốn gì. Compiler chỉ chép một bản cho mỗi nhánh khi thân lấy hẳn
  giá trị (`var mine = xs`, đưa vào record, truyền cho hàm nhận theo giá trị). Số đo: `docs/perf.md`.
- Lấy hẳn một field của `w` rồi mới mở `parallel` có dùng `w` → `E2004`, dù thân chỉ đọc field khác: viết `clone(w.a)` ở chỗ lấy.
- Trong thân `parallel`: biến ngoài chỉ đọc —
  gán/sửa biến ngoài → E2002 (kể cả gán field/index, API sửa tại chỗ như `list.push`/`map.insert`,
  hoặc truyền `inout`); `return`/`break`/`continue` → E2003 (mỗi item là một closure). `break`/`continue`
  của vòng lặp khai báo **bên trong** thân parallel vẫn hợp lệ.
- `every D { }`: vòng lặp không điều kiện, kiểm tra cancellation token mỗi vòng.
- `job name every D { }` / `job name cron "0 2 * * *" { }`: chạy bên trong tiến
  trình khi chạy binary. Mỗi job một thread tuần tự nên **không chồng lấn**; job
  lỗi thì ghi log `error` và tiếp tục lần sau. `flow run --job name` chạy đúng
  một lần job đó rồi thoát (không chạy main). Script có `job` chạy như daemon.
- **Thân job được check** trong scope riêng (không thấy biến top-level); job fn codegen trả
  `FlowResult<()>` nên `?` hợp lệ. Job chỉ ở file entry (module có job → `E2015`), tên job trùng
  → `E2006`.
- Job chỉ bắt đầu sau khi runtime chuyển sang pha `RUNNING` (sau `ready()`), không
  chạy trong lúc top-level còn đang init. Mốc bị lỡ thì **skip**, không bù dồn;
  xem `specs/runtime.md` §10.
- Múi giờ của `cron` là UTC trong v0.1.
- Không có scheduler phân tán; production HA dùng cron/K8s gọi binary.

> **Trạng thái implementation**: `parallel`, `every`, `job every/cron` đều đã
> chạy thật; không còn khác biệt spec/implementation ở mục này.

### 6.1 Trạng thái dùng chung: `shared.*`

Flow không có biến global. Dữ liệu mà nhiều request, kết nối, job hay nhánh `parallel` cùng đọc và ghi nằm trong một **ô nhớ**:
hàm top-level không tham số trả giá trị đầu. `shared.*` nhận **tên** hàm đó.

```flow
use shared

fn hits() -> int {
    return 0
}

fn add(inout n: int, by: int) -> int {
    n += by
    return n
}

let total = shared.update(hits, add, 2)
```

| Lời gọi | Nghĩa |
|---|---|
| `shared.get(cell) -> T` | bản sao giá trị |
| `shared.set(cell, value)` | thay cả giá trị |
| `shared.update(cell, change[, arg]) -> R` | gọi `change(inout T[, A]) -> R` khi giữ khoá ghi; trả `R` |
| `shared.read(cell, view[, arg]) -> R` | gọi `view(borrow T[, A]) -> R` khi giữ khoá đọc, không chép `T`; trả `R` |

- Hàm ô nhớ chạy đúng một lần, ở lần dùng đầu tiên. Mỗi hàm là một ô; hai hàm cùng kiểu là hai ô.
- `update` nguyên tử: hai lời gọi trên một ô không xen kẽ. `get` rồi `set` thì **không** nguyên tử, mất cập nhật.
- `T` phải là giá trị Clone, không phải `unit`, `result` hay kiểu hàm → `E2003`. `cell`, `change`, `view` là tên hàm
  top-level, không nhận lambda → `E2003`; không tồn tại → `E2001`.
- Hàm ô nhớ và callback phải **thuần** (định nghĩa như §4.6): không I/O, không `now()`, không `shared.*`, không chờ →
  `E2025`. Chúng chạy lúc giữ khoá; việc ngoài làm trước rồi truyền qua `arg`.
- `view` phải khai `borrow` ở tham số đầu; riêng `T` là số/bool thì có hay không cũng được (§4.2).
- `arg` truyền theo giá trị là bị move; tham số khai `borrow` thì chỉ mượn. Cần nhiều giá trị thì gói vào `record`.
- Callback trả `err` hay panic giữa chừng thì phần đã sửa **vẫn giữ**, không hoàn tác: kiểm điều kiện trước khi sửa.
- Chỉ trong một tiến trình, mất khi tắt. Trên wasm, `thread.submit` chạy ở worker có bộ nhớ riêng nên thấy ô riêng của nó.
- Test: `checks/negative/shared_*.flow`, `ok_shared.flow`; `flow-tools ws-check`.

## 7. Quyền và tác động

- Mọi API khai báo capability trong registry. Manifest cấp quyền theo scope.
- Compile-time: gọi API không có capability → E3001.
- Runtime: host/path/limit phải khớp scope → E3002, E3003.
- Quyền được nhúng vào binary lúc build; sửa `Flow.toml` phải build lại.
- Flow policy **không phải** sandbox hệ điều hành. Binary vẫn có quyền của tiến
  trình chạy nó.

## 8. Kiểm tra tĩnh và review

- `flow inspect` báo cáo capability, thao tác phá hủy, giới hạn, và `unknowns`
  cho mọi giá trị không resolve được. Không được khẳng định "đã phân tích đầy
  đủ" khi còn unknown.
- `flow diff` so hai IR theo `api id`, gắn nhãn risk; delta không so được →
  `unknown`.

## 9. Thứ tự đánh giá

- Argument đánh giá từ trái sang phải.
- `&&`/`||` short-circuit.
- Thứ tự lặp trên `map` là thứ tự key tăng dần (BTreeMap), để kết quả
  deterministic.
- Không có side effect ẩn trong biểu thức; mọi I/O là lời gọi API rõ ràng.
- `a.b` là variant nếu `a` là tên enum; là field nếu `a` là biến. Hai trường hợp
  không thể trùng tên trong CÙNG file vì enum không có biến cùng tên; nếu có,
  compiler báo E2001/E2009 chứ không đoán.

## 10. Lifecycle, service và quan sát

- `lifecycle.ready()` chốt pha init và cho service bắt đầu nhận việc. Idempotent;
  compiler **luôn** emit một lời gọi ở cuối top-level nên script không cần gọi.
  Gọi lại sau ready là no-op; đăng ký service mới sau ready → E4010.
- `http.serve(address, handler, threads, name, binary)` **bind ngay** tại chỗ gọi (lỗi
  bind là `err` bắt được bằng `?`/propagate) nhưng chỉ nhận request sau khi
  runtime ở pha `RUNNING`. Không blocking `main`.
  - Body không phải UTF-8 → 400. `binary: true` thì nhận mọi byte: đọc bằng `http.request_bytes(req)`; `req.body` lúc đó
    thay byte không hợp lệ bằng U+FFFD.
  - Worker dùng `accept` **blocking** (0 % CPU khi rỗng). Khi shutdown, runtime tự kết nối
    loopback cùng cổng để đánh thức worker; bind `0.0.0.0`/`::` được map sang
    `127.0.0.1`/`::1`. Nếu wake thất bại, một cảnh báo được ghi ra stderr.
  - Mỗi response ghi `Connection: close`, sau đó server **half-close** và đọc nốt tối đa
    100 ms (lingering close) trước khi đóng — tránh RST làm mất response khi client
    pipeline hoặc gửi byte thừa.
  - Transport của `service` (`@app.get(...)`) là async và **có keep-alive** HTTP/1.1;
    xem `specs/api-server.md` §3.1.
- Handler là **tên hàm** top-level/module đã resolve, chữ ký
  `fn(HttpRequest) -> result<HttpResponse, error>`; không capture biến và không
  có function value tổng quát.
- `http.response(status, body, headers)` tạo `HttpResponse`, kiểm status và
  header; runtime giữ `Content-Length`/`Connection`.
- Instrumentation, span và metrics là **bắt buộc**; chỉ tắt được span của từng lời gọi API (`api_spans = false`). Chi tiết
  định dạng và redaction ở `specs/observability.md`.
- Cổng giám sát là tùy chọn (`[observability]`), chỉ loopback ở V1.

## 10.1 Async ẩn (M1)

Flow **không có** `async`/`await` trong source. Compiler tự suy ra hàm nào cần bất đồng bộ
(fixpoint theo call graph) và sinh `async fn`/`.await`; entrypoint chạy trong tokio runtime.
Người viết code vẫn viết như cũ:

```flow
fn doi() {
    sleep(10ms)          // không cần await
}
doi()
```

Danh sách API async hiện tại: xem mục "Async ẩn — danh sách API" ngay dưới (nguồn duy nhất, tránh
hai danh sách lệch nhau).

Hệ quả codegen:

- chương trình **không** dùng `sleep` sinh code y như trước (không kéo tokio);
- `parallel` và `job` **hỗ trợ** hàm async: mỗi nhánh/ mỗi job bọc `block_on` trên runtime
  dùng chung (scheduler và nhánh vẫn là thread riêng, nên `sleep` không chặn cả chương trình);
- `panic=unwind` bắt buộc cho chương trình async (finalizer cần unwind);
- chi tiết quyết định + bằng chứng: `docs/adr/0001-async-core.md`,
  tiến độ: `docs/async-core-progress.md`.

### Async ẩn — danh sách API (0.3.3)

Người viết Flow không có `async`/`await`. Compiler suy ra: hàm là `async fn` nếu thân gọi API async
hoặc gọi hàm async khác (lan theo call graph). API async **duy nhất** hiện tại:

`sleep`, `http.get`, `http.post`, `http.post_bytes`, `ws.connect`, `process.run`, và `next`/`next_bytes`/`recv` của `WsConn` — cộng các hàm
`*_async` khi có.

`fs.read_text`, `fs.write_text`, `fs.append_text`, `fs.exists`, `fs.mkdir`, `fs.list`, `fs.delete`,
`fs.copy` là **đồng bộ**. Lý do: handler của `http.serve` bắt buộc là `fn` đồng bộ, nên nếu fs là
async thì không viết được web app có lưu trữ (`demos/pm-web`). Chi tiết + bằng chứng:
`docs/async-core-progress.md`.

## 11. Những gì không có trong v0.1

Generic do người dùng, trait/impl, inheritance, con trỏ, reference, lifetime,
`unsafe`, FFI, `eval`, async/await, or-pattern, pattern guard, operator
overloading, string builder primitive, arena primitive, `bytes` chưa có API nào
dùng (giữ chỗ cho crypto/net sau này), package manager.

`gui` (hộp thoại + form Windows) **đã có** ở mức hộp thoại và form cơ bản; xem
`specs/capabilities.md` và `docs/ai-guide.md` §5.7. Giao diện đa nền tảng,
designer kéo-thả, tray/menu vẫn chưa có.
**Nguồn sự thật của danh sách module** là `registry/*.toml` (mỗi file một module, có `module`,
`crate`, `version`). `flow-tools emit-registry` sinh `compiler-v3/compiler/registry_data.flow`, nên
thêm module mới chỉ cần thêm file registry (kèm docs theo AGENTS §11) — không sửa mã compiler.

## 12. Chính sách ổn định (từ 0.5.0)

Trước 1.0, bản phụ (`0.N` → `0.N+1`) được phép phá vỡ, nhưng phải theo luật dưới đây. Bản vá (`0.N.x`) chỉ sửa lỗi.

| Thứ | Được đổi ở bản phụ không |
|---|---|
| Cú pháp, ngữ nghĩa đã ghi trong spec | Được, nếu ghi ở `CHANGELOG.md` mục "Đổi hành vi" kèm cách sửa code cũ |
| Chương trình `flow check` sạch nhưng `flow build` hỏng hoặc chạy sai | Được chặn bằng mã lỗi mới ở **mọi** bản: đó là lỗi compiler, không phải hợp đồng |
| API trong `registry/` | Thêm: tự do. Bỏ hoặc đổi chữ ký: ghi "deprecated" trong mô tả registry **một bản phụ** trước khi bỏ |
| Mã lỗi (`specs/errors.md`) | Không dùng lại số cũ cho nghĩa khác; mã bỏ đi giữ dòng "không còn phát" |
| Nội dung chữ của thông báo lỗi, Rust do compiler sinh, bố cục cache | Không cam kết. Công cụ phải dựa vào **mã lỗi** và `--json` |
| Runtime contract giữa code sinh ra và `flow-core`/`flow-std` | Theo `RUNTIME_CONTRACT_VERSION` (`specs/runtime.md` §9); không dành cho người dùng gọi trực tiếp |

**Thử nghiệm (`experimental`)** — được đổi hoặc bỏ ở bất kỳ bản phụ nào, không cần báo trước một bản:

- `@grpc` (`specs/api-server.md`).
- `@<service>.ws_hub`, `WsHub`, `WsEvent` (`specs/websocket.md` §1.3), từ 0.11.0.

`service` và `@app.<method>`/`@get`/`@ws` rời danh sách này từ 0.10.0: cú pháp, luật chọn tham số, mã trạng thái, dạng JSON của
record và dạng body lỗi 422/500 trong `specs/api-server.md` theo chính sách chung ở bảng trên. Nội dung chữ của `detail` và phần mô tả
trong OpenAPI thì không cam kết.

Ranh giới package (`pub`, `mod.Type`, `Flow.lock`; `specs/packages.md`) có từ 0.6.0 và theo chính sách chung ở bảng trên.
