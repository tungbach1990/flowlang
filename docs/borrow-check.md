# Move checker của Flow (E2004) — thiết kế và đối chiếu với Rust

Tài liệu này ghi **luật đang chạy** trong `compiler-v3/compiler/checker.flow` và kế hoạch đối
chiếu với borrow checker của Rust. Số đo đối chiếu ở §4 sẽ được điền khi chạy xong bộ so sánh
(mỗi ca viết bằng cả Flow và Rust, compile cả hai, ghi nhận chấp nhận/từ chối).

## 1. Flow có gì

Flow **không có** `&`, `&mut`, lifetime hay reference. Vì vậy "borrow checker" ở đây là
**ownership/affine checker**: mỗi giá trị heap có đúng một chủ, chuyển quyền là move, không có
bản sao ngầm. Câu hỏi nó trả lời: *place này còn dùng được không?*

- Kiểu move: `list`, `map`, `record`. Kiểu copy: `int`, `float`, `bool`, `duration`, `datetime`.
  `string`/enum có ngữ nghĩa value (codegen clone khi đọc). Opaque: chưa move-check.
- Move xảy ra khi: gán sang biến mới (`let y = x`), truyền vào tham số `fn` người dùng, `return`,
  đưa vào record literal (`R { f: x }`), `x?` (chuyển quyền cả `x`).
- Borrow (không move): đối số của API dựng sẵn (`len`, `print`, `list.map`, ...), `clone(x)`,
  `for x in xs` (lặp trên bản sao từng phần tử).

## 2. Trạng thái move theo place

```text
Moves { moved: BTreeMap<Place, Span> }      Place = "x" | "x.f" | "x.f.g"
```

- `mark(place)`: đánh dấu move, bỏ các place con (tổ tiên đã bao).
- `init(place)`: gán lại → place và con sống lại.
- `forget_root(name)`: khai báo mới/shadow hoặc binding mới → quên cả cây tên đó.
- `is_moved(place)` đúng khi: place bị move, **tổ tiên** bị move (`r` move ⇒ `r.f` mất), hoặc có
  **con** bị move (move `r.f` ⇒ dùng cả `r` là lỗi — partial move).

Chẩn đoán mang vị trí move: `'xs' đã move ở dòng 3; dùng clone(xs) nếu cần bản sao`.

## 3. Luồng điều khiển

| Cấu trúc | Luật |
|---|---|
| `if/else`, `if let/else` | chạy từng nhánh từ cùng trạng thái; hợp nhất = hợp các place bị move của những nhánh **còn đi tiếp**; nhánh luôn thoát (`return`/`break`/`continue`) không đóng góp |
| `while`, `for`, `every` | lặp tới điểm bất động (8 lượt, lượt tính toán im lặng), rồi hợp nhất với trạng thái trước vòng lặp (vòng lặp có thể chạy 0 lần); lượt cuối phát chẩn đoán từ trạng thái bất động |
| biến vòng lặp `for`, binding `if let` | là binding mới mỗi vòng ⇒ reset trạng thái move của tên đó |
| `parallel`, lambda | "đảo": move bên trong không ảnh hưởng biến ngoài |

## 4. Đối chiếu với Rust — số đo 2026-12-05

Bộ ca ở `bench/borrow/` (mỗi ca một file `.flow` và một `.rs` tương đương). Chạy:

```powershell
powershell -File bench/borrow/compare.ps1
```

`rustc 1.90.0` (Windows), `rustc --emit=metadata`; Flow dùng `flow check` bản build hiện tại.
"REJECT" = từ chối; mã lỗi là mã đầu tiên gặp.

| # | Ca | Flow | Rust | Kết luận |
|---|---|---|---|---|
| 01 | dùng biến sau khi move | E2004 | E0382 | khớp |
| 02 | gán lại rồi dùng | OK | OK | khớp |
| 03 | move ở một nhánh, dùng sau `if` | E2004 | E0382 | khớp (maybe-moved) |
| 04 | move `r.f` rồi dùng cả `r` | E2004 | E0382 | khớp (partial move) |
| 05 | move `r.f` rồi dùng `r.g` | OK | OK | khớp |
| 06 | move vào record literal rồi dùng lại | E2004 | E0382 | khớp |
| 07 | `clone` rồi dùng cả hai | OK | OK | khớp |
| 08 | move ở cuối thân vòng lặp, dùng ở đầu vòng sau | E2004 | E0382 | khớp (điểm bất động) |
| 09 | `for x in v` rồi dùng `v` | OK | E0382 | **khác có chủ ý**: Flow không có `&v`, spec chọn borrow để khỏi clone cả list |
| 10 | `if let v = o` (option chứa list) rồi dùng `o` | E2004 | E0382 | khớp sau lượt 2 |
| 11 | kiểu copy (`int`) gán rồi dùng | OK | OK | khớp |
| 12 | `option<int>` dùng hai lần | OK | OK | khớp (payload copy thì không move) |
| 13 | `match e` bind payload của enum, match lần hai | OK | E0382 | **khác có chủ ý**: enum của Flow có ngữ nghĩa value (`match e.clone()`) |
| 14 | `f(xs, xs)` — cùng biến hai lần | E2004 | E0382 | khớp sau lượt 2 |
| 15 | partial move lồng `o.inner.items` | E2004 | E0382 | khớp |
| 16 | move ở cả hai nhánh rồi dùng sau `if` | E2004 | E0382 | khớp |
| 17 | `let v = r?` rồi dùng `r?` lần nữa | E2004 | E0382 | khớp (`?` chuyển quyền result) |
| 18 | lambda gọi hàm làm move biến ngoài | E2004 | E0507 | khớp về kết luận (closure mượn, không move) |
| 19 | `let b = a` (result) rồi dùng `a` | E2004 | E0382 | khớp |

**Số đo lại 2026-12-14: `01`…`20` chỉ còn `04` khớp — nhưng KHÔNG phải move checker hỏng.**

Đã truy tới nguyên nhân: **Flow tự động mượn (`&`) tham số là container** (`list`, `map`, `string`)
khi hàm không ghi vào nó. Bằng chứng từ `flow emit`:

```rust
fn take(a: &Vec<i64>) -> i64 { ... }        // Flow: tham số list -> &Vec
let n: i64 = take(&xs);                      // lời gọi: &xs
```

Còn record thì **move** như thường (`fn take_p(p: P)` + `take_p(p)`), và move qua `let` vẫn bị bắt
(`let ys = xs` rồi dùng `xs` → E2004).

Vì bộ ca `bench/borrow/*.rs` viết theo Rust **truyền bằng giá trị** (`fn take(a: Vec<i64>)`), hai bên
so **hai quy ước khác nhau**, nên 19 ca "lệch" phần lớn là **khác biệt có chủ ý**, không phải lỗi:
`take(xs)` hai lần, `len(xs)` sau `take(xs)`, move ở một nhánh… đều hợp lệ vì Flow chỉ mượn.

**Đã sửa một phần (cùng ngày):**

| Ca | Trước | Sau | Cách sửa |
|---|---|---|---|
| `for x in xs { list.push(xs, x) }` (20) | OK → build `E0502` | **E2016** | checker đọc `mutates = "arg0"` (danh sách `mutates_arg0`, `check-m0` canh khớp registry) |
| `let b = a` (`result<list>`) rồi `a?` (19) | OK → build `E0382` | **E2004** | `is_move_ty` coi `result<X>`/`option<X>` là move khi payload là kiểu move (payload copy như `option<int>` vẫn copy) |
| 01, 03, 08, 14, 16, 18 | mismatch vì quy ước | **khớp** | sửa `.rs` twins sang `&Vec` cho đúng quy ước auto-borrow của Flow |

`compare.ps1`: **12 mismatch → 2** sau khi vá thêm (2026-12-14):

| Ca | Trước | Sau | Cách sửa |
|---|---|---|---|
| `06` `R { items: xs }` rồi dùng `xs` | OK → build `E0382` | **E2004** | `check_record_lit` gọi `apply_move` cho từng field |
| `17` `let v = r?` rồi dùng `r` | OK → build `E0382` | **E2004** | `check_try_expr` gọi `apply_move` trên toán tử |
| `15` place 3 cấp (`o.inner.items`) | OK → build `E0382` | một phần | `path_place` nối được ≥ 2 thành phần; `check_path` suy kiểu theo từng field cho đường dẫn > 2 thành phần |

**Không còn ca lọt (2026-12-14, cuối lượt):** `compare.ps1` **PASS** — 20 ca:
**18/20 khớp** với Rust, 2 ca khác **có chủ ý** (`09` `for` borrow list, `13` enum value-semantics).
Hai ca cuối được vá nốt: `10` (`check_if_let` gọi `apply_move` trên scrutinee) và `15`
(`path_place` nối được ≥ 2 thành phần — trước đó chỉ 1–2 nên `o.inner.items` không có place).

**Đính chính (2026-12-14, kiểm lại bằng thực nghiệm)**: bản trước của mục này nói
"`flow build` không tạo lại Rust khi chỉ **module** đổi" — **SAI**. Đo bằng chương trình 2 file
(`main.flow` + `helpers/util.flow`): `flow run` in `v1`, sửa module thành `v2`, chạy lại in **`v2`**
⇒ build **có** biên dịch lại module, không có lỗi cache.

Cái quan sát được chỉ là **artefact debug**: `target/flow-build/main-<hash>/src/main.rs` chỉ ghi khi
hash của **file entry** đổi, nên nó hay cũ. **Đừng** copy thư mục đó để làm snapshot; muốn lấy Rust
ứng với nguồn hiện tại thì `flowc3 emit compiler-v3/cli/main.flow` rồi copy `build/main.rs`.

Còn chênh **1 byte** giữa snapshot (836 846) và Rust do `bootstrap-check` sinh (836 847) là **đã ghi
trong `crates/flow-tools/src/bootstrap_check.rs` (đầu file)**: hai codegen còn lệch nhau vài chỗ
(`specs/bootstrap-gaps.md` nhóm C), nên gate chỉ so `S1` với `S2`, **không** so snapshot với `S1`.
Không phải lỗi mới.

**Còn 4 ca lọt** (đều là move mà checker chưa đánh dấu, build hỏng thật — đã xác nhận bằng
`flow build`): `06` record literal `R { items: xs }` rồi dùng `xs`; `10` `if let Some(v) = o` hai
lần; `15` `let taken = o.inner.items` rồi đọc `o.inner.items` lần nữa; `17` `let v = r?` rồi dùng
`r`. Bốn chỗ cần `apply_move`: `check_record_lit`, `check_if_let` (scrutinee), `check_field` đi qua
`let`, `check_try_expr`.

**Bài học**: kết luận "move checker mất tác dụng" ở bản trước của mục này là **SAI** — nguyên nhân
là quy ước truyền tham số, không phải checker. Đã sửa lại đúng ở đây.

## 5. Khoảng trống đã biết (chưa làm)

1. `string` và `enum` theo ngữ nghĩa value (spec §4) nên **không** move-check; codegen clone
   khi đọc. Đây là khác biệt có chủ ý so với Rust (`String`/enum không Copy đều move).
2. `list[i]` không phải place: move ra khỏi index bị cấm, đọc coi là borrow.
3. Không có borrow thật (không reference, không lifetime) nên không có ca `&v`/`&mut v`/NLL.
4. Không có phân tích vùng sống như NLL: Flow chỉ biết "đã move hay chưa", nên không có ca
   "borrow kết thúc trước khi move".
5. Giá trị move nằm bên trong `JsonValue` (opaque) không được đào vào.

## 6. Cách kiểm

```powershell
cargo test -p flow-compiler --lib move_checker    # 10 ca của checker
cargo run -p flow-cli -- test                     # bộ conformance 20 chương trình
cargo run -p flow-tools -- e2e                    # build + chạy ví dụ, gồm compiler-src
powershell -File bench/borrow/compare.ps1         # đối chiếu Flow vs rustc trên 19 ca
```

`compiler-src/**` (compiler V2) là chương trình Flow lớn nhất trong repo và **đã được sửa để qua
checker mới**: 15 chẩn đoán move field và 18 chẩn đoán partial move (một phần trùng nhau) trước đây chỉ chạy
được nhờ codegen clone ngầm, nay clone tường minh.

## 7. Mượn suy ra + `inout` — **bước 1–4 đã xong, bước 5–6 còn nợ**

Trạng thái 2026-12-11: `inout` **đã chạy** trong `compiler-v3` (parser → checker → codegen),
có spec, có mã lỗi, có test. **Mượn suy ra (suy chế độ tham số tự động) thì chưa** — đó là
bước 5, và nó là thứ sẽ xoá phần lớn `clone(`.

| Bước | Nội dung | Trạng thái |
|---|---|---|
| 1 | Spec: `language.md` §4.1, `types.md` §4, `errors.md` (`E2017`) | ✅ |
| 2 | Lexer/parser/AST: `TokenKind.KwInout`, `Param.ref_mut`, `Arg.ref_mut` | ✅ |
| 3 | Checker: 6 luật §7.4 | ✅ |
| 4 | Codegen: `&mut T` ở chữ ký, `&mut place` ở lời gọi, deref khi đọc/ghi | ✅ |
| 5 | Mượn suy ra + điểm bất động | ⬜ chưa |
| 6 | Sửa `compiler-v3` dùng `inout` để bỏ `Walk { found, a }` | ⬜ chưa |

Bằng chứng bước 1–4: `flowc3 check` trả `E2017` cho cả 5 ca sai (thiếu `inout`, đối số không
phải place, place trùng, `inout` lên API dựng sẵn, biến `let`); chương trình dùng `inout` chạy
đúng (`n = 2`, `hits = 5`); test thường trực `tests/suite/function/inout-params` và
`tests/suite/function/inout-missing-marker`; `selfhost-cli` PASS (ba stage phát Rust giống nhau
566 903 byte); `bootstrap-check` PASS.

Ghi chú thiết kế đã đổi so với bản nháp: trường AST tên `ref_mut` (không phải `inout`) vì
`inout` là **từ khoá** — dùng nó làm tên field thì chính compiler mới không parse nổi source
của nó. Đây là bài học cho mọi lần thêm keyword sau này.

### 7.0 Thiết kế gốc (giữ để tham chiếu)


Trạng thái: **thiết kế gốc** (bước 1–4 của nó đã implement, xem bảng ở §7; bước 5–6 còn nợ).
Phần này giữ lại để lượt implement sau không phải quyết định lại.

### 7.1 Vấn đề

`compiler-v3` có ~470 lời gọi `clone(`. Nguyên nhân không phải người viết lười, mà là ngôn ngữ
**không có cách nào nói "hàm này chỉ đọc tham số"**: mọi tham số đều là owned, nên muốn truyền
một `Arena`/`St` lớn mà không mất quyền sở hữu thì chỉ còn `clone`. Các đợt sửa hiệu năng gần
nhất (`docs/perf.md` §Compiler: 30,3 s → 0,20 s; move-check 1,65 s → 0,40 s) đều là "bỏ clone cả
trạng thái" — tức là vá hệ quả, không sửa nguyên nhân.

### 7.2 Nguyên tắc: không lộ lifetime

Giữ nguyên cam kết "AI viết đúng lần đầu" (`docs/ai-eval.md` 50/50): **không** có `&`, không có
lifetime, không có `&mut` trong source. Thay vào đó:

1. **Mượn suy ra (inferred)** — người viết không phải khai báo gì. Checker phân tích thân hàm:
   tham số mà thân hàm **không** move, không trả về, không đưa vào record/list, không chuyển sang
   hàm cần owned ⇒ phát `&T` trong Rust; ngược lại ⇒ owned như hiện nay.
2. **`inout`** — một từ khoá duy nhất cho "sửa tại chỗ", phát `&mut T`. Đây là *ý định*, không
   suy ra được, nên phải viết.

### 7.3 Cú pháp

```text
fn walk(inout a: Arena, id: int) -> result<unit, error> { ... }   // khai báo
walk(inout g.arena, id)                                          // gọi: bắt buộc có `inout`
```

- `inout` đứng trước **tên** tham số, sau dấu `(` hoặc dấu `,`.
- Chỉ áp dụng cho tham số. Không có `inout` cho biến cục bộ (đã là owned) hay return.
- Tại chỗ gọi **phải** viết `inout` — để review thấy ngay "lời gọi này sửa biến của tôi".
  Thiếu `inout` ⇒ `E2017`; thừa `inout` ⇒ `E2017`.
- Đối số của `inout` phải là **place** (`x`, `x.f`, `x.f.g`), không phải biểu thức.

### 7.4 Luật checker

| Luật | Mã lỗi | Ghi chú |
|---|---|---|
| Đối số `inout` phải là place, gốc phải là `var` | `E2017` | `walk(inout foo(), id)` sai; `walk(inout let_var, id)` sai vì không gán được |
| Cùng một place không được truyền `inout` **hai lần** trong một lời gọi | `E2017` | `f(inout a, inout a)` |
| Không được vừa `inout` vừa đọc cùng place trong **cùng** lời gọi | `E2017` | `f(inout a, a)` — thứ tự đánh giá §9 của `specs/language.md` không cứu được |
| Trong thân hàm, place `inout` còn sống thì không được move nó | `E2004` (giữ mã cũ) | đã có luật move; chỉ cần coi tham số `inout` là place sống suốt thân hàm |
| Hàm `inout` không được `return` chính tham số đó | `E2003` | tránh alias sau khi trả về |
| `inout` trên tham số của `parallel`/lambda | `E2003` | closure chỉ clone biến ngoài, không có `&mut` |

### 7.5 Codegen

| Vị trí | Hiện tại | Sau |
|---|---|---|
| Chữ ký | `fn f(a: T)` | `inout` → `fn f(a: &mut T)`; mượn suy ra → `fn f(a: &T)` |
| Gọi | `f(x)` | `f(&mut x)` / `f(&x)` |
| Đọc field của tham số `inout` | `a.x` | `a.x` (Rust tự deref) |
| Gán field của tham số `inout` | `a.x = v` | `a.x = v` |

Rust sinh ra phải giữ nguyên **deterministic** (AGENTS #7): chữ ký suy ra là hàm thuần của thân
hàm, không phụ thuộc thứ tự duyệt `HashMap`.

### 7.6 Điểm khó đã biết (phải xử lý khi implement)

1. **Đệ quy và gọi tương hỗ**: chế độ tham số là điểm bất động trên đồ thị gọi. Thuật toán: khởi
   tạo mọi tham số là `owned`, lặp: nếu thân hàm không move tham số ⇒ chuyển `borrow`; dừng khi
   không đổi (đơn điệu: chỉ chuyển một chiều owned → borrow). Giới hạn số vòng để không treo.
2. **Đổi chế độ làm đổi chữ ký** ⇒ đổi Rust sinh ra ⇒ golden phải sinh lại **một lần** trong
   cùng commit, và `checker-parity` phải so trên cùng chế độ.
3. **`sig_cache`** (đã có trong checker) là chỗ lưu chế độ suy ra; cache phải tính **sau** khi
   chạy xong điểm bất động, không phải trong lúc chạy.
4. **API dựng sẵn** (registry) đã nhận `&`/`&mut` sẵn ở tầng Rust: không đổi gì, chúng không đi
   qua suy luận.
5. **Chuỗi**: `string` vẫn theo ngữ nghĩa value (clone khi đọc) — **không** đưa vào phạm vi lượt
   đầu (xem §5.1). Muốn `&str` là một thay đổi riêng, có số đo riêng.

### 7.7 Thứ tự thực hiện đề xuất

| Bước | Việc | Cửa kiểm |
|---|---|---|
| 1 | Sửa spec: `language.md` §4 (cú pháp + luật), `types.md` (chế độ tham số), `errors.md` (`E2017`) | `check-m0` |
| 2 | Lexer/parser `inout` ở `compiler-v3` + AST | `flowc check` trên file có `inout`; test parser |
| 3 | Checker: luật §7.4 (chưa suy luận) | `bench/borrow/` ca mới |
| 4 | Codegen: chữ ký + lời gọi `&mut` | chương trình có `inout` chạy đúng |
| 5 | Mượn suy ra (§7.2.1) + điểm bất động §7.6.1 | số `clone(` trong Rust sinh ra giảm; `perf-check` xanh |
| 6 | Sửa `compiler-v3` dùng `inout` để bỏ pattern `Walk { found, a }` | `selfhost` PASS, `clone(` giảm |

Bước 1–4 độc lập với bước 5–6: có thể dừng ở bước 4 và vẫn có giá trị (người viết chủ động).
## 5b. Khoảng trống checker phát hiện khi viết parser proto (2026-12-11)

Khi tự viết `compiler-v3/proto/pb.flow`, `flowc` cho qua một chương trình mà `rustc` từ chối:

```flow
fn at(tok: PbTok, message: string) -> string { ... }

// `tok` bị move vào tham số 1, rồi `tok.text` được đọc ở tham số 2 → rustc E0382.
return err(at(tok, "... " + tok.text))
```

- **Hiện tượng**: Flow coi `at(tok, ...)` là borrow (không đánh dấu move) nên không báo
  `E2004`; rustc báo `E0382: borrow of moved value`.
- **Vì sao**: `check_call` chỉ kiểm kiểu từng đối số, không `apply_move` cho đối số là record/
  list/map khi hàm nhận owned. Đây là khoảng trống **đã biết** (§5.1 nói về string/enum, đây
  là trường hợp record), không phải hồi quy mới.
- **Cách tránh (đang dùng)**: viết `at(clone(tok), ...)` trong parser.
- **Sửa gốc (chưa làm)**: trong `check_call`, sau khi kiểm mỗi đối số, nếu kiểu là move-type và
  tham số tương ứng là owned thì `apply_move` — làm cùng lúc với P2 bước 5 (mượn suy ra), vì
  cùng đụng `sig_cache` và chế độ tham số.

Ngoài ra, `muts` từng **rò giữa các hàm** (`let c` ở hàm trước làm tham số `c` của hàm sau bị
coi là không gán được). Đã sửa 2026-12-11: `check_fns`/`check_project` reset `st.muts` mỗi hàm,
và tham số được ghi vào `muts` với `ref_mut` (tham số `inout` gán được, tham số thường thì
không — đúng `specs/language.md` §4).
### 5c. Bài học lượt 21: bật luật move cho đối số thì phải dọn source compiler trước

Đã thử bật luật "truyền giá trị vào tham số **owned** là move" (đúng `specs/types.md` §4, và
đóng khoảng trống §5b). Kết quả: **seed báo `E2004` khi biên dịch chính `compiler-v3`** —
`'callee' đã move ở dòng 140` — vì source compiler hiện dựa vào việc checker bỏ qua move ở đối
số (codegen clone ngầm ở một số chỗ).

Vì vậy luật này **chưa bật**. Muốn bật (và muốn có mượn suy ra) thì thứ tự phải là:

1. Dọn `compiler-v3/**` để không còn chỗ nào truyền rồi dùng lại (thêm `clone(...)` tường minh) —
   làm được ngay, độc lập, và có gate `selfhost-cli` canh.
2. Bật luật move cho đối số; `checker-parity` và `suite` phải xanh.
3. Chỉ sau đó mới suy ra `&T` (nếu bật trước, mỗi lần sửa lại vướng cùng lỗi này).

Ghi lại để lượt sau không lặp lại việc thử rồi revert.
### 5d. Lượt 22: dừng đúng lúc, và cách tìm chỗ vi phạm cho lượt sau

Đã thử bật lại luật move cho đối số và **revert** sau khi thấy không thể hoàn thành an toàn trong
một lượt. Ghi lại đúng những gì đã học, để lượt sau không mất thời gian:

1. **Không thể tìm chỗ vi phạm bằng cách đọc lỗi hiện tại.** `ensure_alive` chỉ in dòng **move**,
   không in dòng **dùng**, và `flowc check` chỉ trả một lỗi mỗi lần. Cả `flowc` lẫn seed đều không
   tự tìm ra hết chỗ vi phạm.
2. **Cách đúng**: sửa `ensure_alive` nhận thêm `use_line` **và** truyền đúng biến tại từng chỗ gọi
   (ba chỗ: `check_expr` Path, Path 2 phần, `emit_field`/place). Lần thử vừa rồi truyền `st.exprs[id].line`
   nhưng một trong ba chỗ không có `id` trong scope (`E2001: tên chưa khai báo: id`) — phải xem từng
   chỗ gọi rồi chọn biểu thức dòng phù hợp.
3. **Đừng sửa file Flow bằng cắt dòng theo chỉ số.** Lượt này đã làm hỏng cân bằng ngoặc hai lần
   (mất `i += 1`, mất `}` của `if`), mỗi lần tốn một vòng build + soi lại. Dùng `edit` với ngữ cảnh
   là an toàn hơn nhiều.
4. Trạng thái cuối lượt: **đã revert sạch**, toàn bộ gate xanh (`selfhost-cli`, `e2e`, `golden`,
   `checker-parity`, `perf-check`, `suite`, `check-m0`, `check-docs`, `fmt`, `clippy`, `test`).

Thứ tự cho lượt sau (đã ghi ở §5c): (1) sửa `ensure_alive` in cả dòng dùng, (2) chạy scanner để
liệt kê **hết** chỗ vi phạm trong `compiler-v3`, (3) thêm `clone(...)` tường minh, (4) bật luật,
(5) rebuild + gate.
### 5e. Lượt 23: đã tìm được cách liệt kê hết chỗ vi phạm

Sửa `ensure_alive` in **cả hai** dòng (`đã move ở dòng N (dùng ở dòng M)`) và truyền `expr_id`
thay vì dòng (để không phải clone `St`) đã cho kết quả: khi bật luật move cho đối số, danh sách vi
phạm trong `compiler-v3` **hữu hạn và liệt kê được**:

| File | Biến | Ghi chú |
|---|---|---|
| `load.flow` dòng 140 | `callee`, `args` | `ExprKind.Call(callee, args) => scoped_call(node, clone(callee), clone(args), …)` — **đã sửa** |
| `ir.flow` dòng 70 | `decl.body` | `stmt_lines(clone(program.stmt_nodes), decl.body, 1)` |
| `codegen.flow` dòng 1653 | `g` | `render_args(g, args)` — `G` mang arena, **không** clone được (bậc hai) |

Chỗ `codegen.flow:1653` là bài toán thật: `G` vừa bị move vừa được trả lại trong `Rendered { g }`.
Cách đúng là đổi `render_args` (và các hàm cùng dạng) sang **`inout g: G`** — chính là P2 bước 6,
và cũng là lý do tồn tại của `inout`. Không được "sửa" bằng `clone(g)`.

Trạng thái: luật move **vẫn tắt** (đã revert), `ensure_alive` giữ bản in hai dòng (vô hại, hữu ích),
`load.flow` giữ hai `clone(...)` tường minh. Toàn bộ gate xanh.

Việc còn lại để bật luật: (a) `ir.flow:70` thêm `clone(decl.body)`, (b) đổi `render_args` + vài hàm
cùng dạng ở `codegen.flow` sang `inout`, (c) bật luật, (d) rebuild + gate. (b) là việc lớn nhất
nhưng nó cũng chính là P2 bước 6 — làm một lần, được cả hai.
### 5f. Lượt 24: hai cải thiện checker thật, và hai false positive còn lại

Khi bật luật move cho đối số, hai lỗi **giả** lộ ra trong checker (không phải lỗi của source):

1. **`if let … { return … }` không tôn trọng nhánh luôn thoát.** `check_if_let` cũ chạy
   `check_block(then)` rồi `check_block(else)` tuần tự, nên move trong nhánh `then` (dù nhánh đó
   `return`) vẫn lan ra sau `if let`. Đã sửa: `check_if_let` dùng `Snap`/`block_diverges`/
   `merge_moved` **giống `check_if`**. Đây là sửa lỗi thật, giữ lại.
2. **Move trong thân vòng `for` không được "sống lại" ở đầu vòng sau.** Ở
   `codegen.flow:1723` (`for arg in args { let resolved = unwrap_value(emit_expr(current, …)?)?; … }`)
   `current` bị move mỗi vòng nhưng được gán lại ở cuối vòng; checker vẫn báo E2004 ở vòng sau.
   **Chưa sửa** — `loop_state_skip` cần mô hình hoá việc gán lại place trong thân vòng.

Ngoài ra đã dọn source compiler (giữ lại, vô hại): `load.flow:140` (`clone(callee)`, `clone(args)`),
`ir.flow:70/74` (`clone(decl.body)`), `codegen.flow` đọc `g.in_async`/`g.async_fns`/`g.fns`
**trước** khi `render_args(g, …)` move `g` (đổi thứ tự, không clone).

Trạng thái: luật move **vẫn tắt**; gate xanh. Việc còn lại để bật: sửa `loop_state_skip` (điểm 2),
rồi bật luật + gate.
### 5g. Lượt 25: test hồi quy cho `if let` + trạng thái `loop_state_skip`

Đã thêm test thường trực `tests/suite/function/if-let-diverges`: move một record trong nhánh
`if let … { return … }` rồi dùng lại **sau** `if let`. Trước khi sửa `check_if_let` (§5f) test này
đỏ với `E2004` oan; nay xanh (`function` 12 → 13 ca).

Còn lại đúng một điểm chặn luật move cho đối số: **move trong thân `for` không sống lại ở vòng
sau**. Ca tối giản để debug (khi bật luật):

```flow
record Box { n: int }

fn take(b: Box) -> int { return b.n }

fn f(args: list<int>) -> int {
    var cur = Box { n: 0 }
    var total = 0
    for a in args {
        total += take(cur)      // move `cur`
        cur = Box { n: a }      // gán lại ⇒ phải sống lại
    }
    return total
}
```

Nếu ca này báo `E2004`, lỗi nằm ở `loop_state_skip` (state cuối thân vòng không được `revive_place`
trước khi dùng làm state đầu vòng sau). Nếu ca này **không** lỗi thì nguyên nhân nằm chỗ khác trong
`emit_call` (ví dụ nhánh `if index == 0` gán `current` ở hai chỗ khác nhau).

Trạng thái: luật move tắt, gate xanh (suite 13 ca).
### 5h. Lượt 26: thu hẹp được nguyên nhân — không phải `loop_state_skip`

Ca tối giản ở §5g **chạy sạch** khi bật luật (`E:/tmp/loopmv.flow: ok`). Vậy false positive
**không** nằm ở `loop_state_skip`; nó nằm trong `emit_call` của `codegen.flow` — chỗ này khác ca
tối giản ở ba điểm:

1. `current` được gán lại trong **nhánh lồng nhau** (`if index == 0 { if borrow0 { … } else { … } } else { … }`),
   tức 3 chỗ gán ở 2 tầng `if`.
2. Ở nhánh `borrow0`, `resolved.g` bị **move** bởi `emit_ref(resolved.g, …)` trước khi `current`
   được gán từ `borrowed.g`.
3. `resolved` được dùng lại (`list.push(rendered, resolved.text)`) **sau** khi `resolved.g` bị move
   — đó là **partial move của field**, không phải move cả `resolved`.

Nghi phạm chính là (2)+(3): checker coi `resolved.g` move là move cả `resolved`, rồi báo ở vòng sau
khi `resolved` mới lại được khởi tạo… hoặc `merge_moved` của hai tầng `if` không thấy cả ba nhánh
đều gán `current`.

Việc còn lại (đủ nhỏ để làm gọn): hoist việc gán `current` ra khỏi hai tầng `if` (gán đúng một chỗ
sau khi tính `resolved`/`borrowed`), rồi bật luật lại. Nếu vẫn đỏ thì lỗi ở `merge_moved` với nhánh
lồng, và cần test nhỏ tương ứng.

Trạng thái: luật tắt, gate xanh (suite 13 ca, golden 16/16, selfhost-cli PASS).
### 5i. Lượt 27: ĐÃ BẬT luật move cho đối số

Kết quả sau 7 lượt (21–27): luật "truyền giá trị vào tham số owned là move" **đã bật** và toàn bộ
gate xanh. Ba thay đổi làm nó khả thi:

1. **`emit_call` (codegen.flow)**: gán `current` **đúng một chỗ** (biến `next_g`) thay vì ba nhánh
   lồng nhau — move-analysis thấy mọi nhánh đều gán lại.
2. **`check_for`**: biến vòng lặp là **binding mới** ⇒ `map.insert(current.moved, name, 0)`.
   Thiếu bước này thì `for decl in a {…}` rồi `for decl in b {…}` bị báo oan E2004.
3. **`check_if_let`**: tôn trọng nhánh luôn thoát (§5f) — sửa ở lượt 24.

Bằng chứng: `selfhost-cli` PASS (seed → flowc1 → flowc2 → flowc3, 638 968 byte Rust giống nhau),
`suite` **48 ca** (function 14, gồm test mới `move-on-arg`), `checker-parity` 18/18,
`perf-check` 0,51 s (trước 0,46 s — chi phí của luật), `e2e` + `golden` + `check-demos` xanh.

Spec: `specs/types.md` §4 ghi luật + ví dụ + mã lỗi; test thường trực `tests/suite/function/move-on-arg`.

Khoảng trống §5b coi như **đóng**. Việc tiếp theo của P2: mượn suy ra (`&T`) — nền đã sẵn (mode
mã hoá trong chữ ký, `inout` đã có), gồm: (a) chọn `borrow` cho tham số không bị move trong thân,
(b) codegen phát `&T` và `&x`, (c) `check_call` không `apply_move` cho tham số borrow.

## Nhật ký suy ra `borrow` (lượt 31–51, 2026-12-11)

> **Đóng 2026-12-25 (0.5.0):** ngưỡng 200 hàm đã bỏ. Chi phí không nằm ở luật mà ở `clone(program)` tại mỗi nút khi quét;
> `load.flow` nay truyền `borrow` và lặp tới điểm bất động. Phần dưới là nhật ký cũ, giữ để biết các hướng đã thử.


Chuyển nguyên văn từ `specs/language.md` §4.4–§4.20 (2026-12-13): spec chỉ giữ **luật hiện hành**
(`specs/language.md` §4.2–§4.4), còn đây là lịch sử thử nghiệm — giữ lại vì mỗi lượt ghi một chỗ
chặn thật (panic `inout`, giới hạn codegen, false positive) để lượt sau không mò lại.

### 4.4 Suy ra `borrow` tự động — hiện trạng và đường đi (2026-12-11)

Đã thử dựng chẩn đoán `flowc borrow` (in ra tham số **không** bị move trong thân hàm, tức ứng viên
`borrow`) bằng cách chạy lại move-analysis có sẵn (`st.moved`) trong một hàm báo cáo riêng.

Kết quả: **chưa land**. Hai lý do cụ thể, ghi lại để lượt sau khỏi mò:

1. `report_unit` chạy `check_block` lần hai cho mỗi hàm — nhưng `check_block` **có side effect lên
   arena** (`st.exprs`) theo cách mà đường check chính đã giả định; chạy lần hai trong cùng một
   process làm compiler panic `index out of bounds ... index is 18446744073709551615` khi tự build
   chính nó. Cần hoặc (a) chỉ đọc, không chạy lại checker, hoặc (b) lấy kết quả ngay trong lượt
   check duy nhất (thêm `report` vào `check_project`).
2. Đường (a) cần một **walker AST chỉ đọc** (chỉ cần nhận ra `Path([p])` ở vị trí move: return,
   giá trị let/assign, phần tử list/map/record, đối số của hàm có tham số owned) — chưa viết.

Đường đi đúng cho lượt sau: viết walker chỉ đọc trong `load.flow` (nơi đã có tiền lệ
`rename_expr`), suy ra tập "owned" bằng điểm bất động 2–3 vòng, rồi đặt `Param.borrow = true` cho
phần còn lại **trước khi** check — không đụng checker, không chạy lại gì.

Phần đã làm xong và giữ: `borrow` khai báo tay (§4.2) và bắt move của nó (§4.3).
### 4.6 Lượt 32: walker đã viết xong nhưng bị chặn ở codegen

Đã viết **đầy đủ** phần đọc-only trong `load.flow`: `BorrowScan`/`BorrowUse`, `scan_expr`/
`scan_stmt` cho **mọi** `ExprKind` và `StmtKind`, `is_copy_ty`, điểm bất động 3 vòng
(`infer_borrow`), và luật "callee lạ ⇒ coi như owned" với danh sách an toàn cho
`print/str/len/clone/int/float/bool/string/ok/err/some/none/fail`.

Chặn ở bước **ghi lại AST**: khi dựng `Param { name, ty, ref_mut, borrow }` cho tham số suy ra,
codegen báo `B3: place không hỗ trợ ở đây`. Nghi phạm: truy cập field lồng trên **biến vòng lặp**
(`param.ref_mut` với `param` lấy từ `for param in decl.params`, rồi `owned[index]`), tức giới hạn
của codegen cho place chứ không phải của thuật toán.

Đã **gỡ** toàn bộ (giữ cây xanh). Lượt sau nên:
1. Tách phần "đọc" (đã viết, chạy được) khỏi phần "ghi": tính xong tập `owned` rồi **in ra**
   bằng `print` trước — không sửa AST, không bị codegen chặn.
2. Khi ghi: dựng `Param` mới trong một **hàm riêng** nhận `Param` đã tách thành biến cục bộ
   (tránh field lồng trên biến vòng lặp).

Số đo: không có (chưa chạy được), nên không ghi vào `docs/perf.md`.
### 4.7 Lượt 33: hai giới hạn codegen chặn đường (đã ghi thành tài liệu)

Khi viết walker chỉ-đọc (không sửa AST) tôi gặp hai giới hạn **của codegen**, không phải của thuật
toán. **Nay không còn:** API sửa tại chỗ nhận place ở mọi độ sâu (`specs/language.md` §4); bảng dưới là hành vi lúc đó.

| Viết | Kết quả | Ghi chú |
|---|---|---|
| `list.push(x.f, v)` / `map.insert(x.f, k, v)` | `B3: place không hỗ trợ ở đây` | đối số đầu chỉ nhận **place đơn giản** (một `Path`), xem `place_arg` trong `codegen.flow` |
| `list.push(xs[i], v)` | như trên | phải tách ra biến cục bộ rồi gán lại |
| `p.fns[i].params` (field → index → field) | như trên khi dùng làm place | đọc thì được; tách `let fn = p.fns[i]` rồi `fn.params` |

Đã **gỡ** walker (giữ cây xanh). Nếu tiếp tục suy ra `borrow`, phải viết theo kiểu **không dùng
place lồng**: mỗi `BorrowScan` giữ hai list cục bộ, hoặc đổi sang hàm nhận/trả từng list riêng
(`moved`, `uses`) thay vì record.

Việc này cũng nên đưa vào `docs/ai-guide.md` mục "lỗi hay mắc" — người viết Flow sẽ gặp.
### 4.8 Lượt 34: báo cáo chạy được, nhưng **seed** không hiểu → phải gỡ

Viết lại walker đúng kiểu "chỉ place đơn giản" (§4.7) và **chạy được**: `flowc borrow <file>` in ra
**112 hàm** trong compiler có tham số có thể thành `borrow` (ví dụ `json_array: items`,
`lexer__dump: token`, `parser__token_at: ctx`). Đây là số đo thật đầu tiên cho P2 bước 5c.

Nhưng `selfhost-cli` đỏ ở **stage 1** (seed build flowc1):

| Lỗi seed báo | Nguyên nhân |
|---|---|
| `E2015: module … có statement ở top-level` | `pub fn` không hợp lệ trong module — Flow không có `pub` |
| `E2003: không truy cập field trên giá trị của 'item'` | seed **không suy ra** kiểu phần tử khi `for item in <biến record>.field` (flowc3 thì suy ra được) |

Vì stage 1 dùng seed, mọi cú pháp/suy luận mà **seed** không làm được đều chặn. Đã gỡ toàn bộ.

**Kết luận cho lượt sau**: muốn dùng suy luận kiểu này trong `compiler-v3`, phải hoặc
(a) viết theo cú pháp seed hiểu được (không `pub`, vòng `for` trên list cục bộ có kiểu rõ), hoặc
(b) làm P1.2 trước — sinh lại `bootstrap/flowc` rồi bỏ stage B của `bootstrap-check`.

Số đo ghi ở đây (112 hàm) là mục tiêu thật khi (a)/(b) xong: nếu biến tất cả thành `borrow` thì
đó là số chỗ `clone(...)`/move không cần thiết trong compiler.
### 4.9 Lượt 36: suy ra `borrow` chạy được trên demo, còn false positive khi tự build

Đã land phần **suy ra** (walker chỉ đọc + điểm bất động, `owned_params`/`infer_report`/`apply_borrow`
trong `load.flow`). Kết quả:

- **Bật inference**: `demos/3d-math`, `demos/game-web` (wasm), `demos/grpc-echo` build + chạy **đúng**
  — tức cơ chế hoạt động trên chương trình thật.
- **Tự build compiler thì đỏ**: `E2016: project.entry đang được mượn … không move được`, kể cả sau
  khi (a) coi move của `p.f`/`p.f[0]` là move của `p`, và (b) bảo thủ coi **mọi** đối số là tham số
  của hàm lạ là owned.

Vì vậy lần gọi `apply_borrow` trong `finalize` **đã tắt** (một dòng, có comment trỏ về đây);
`apply_borrow` vẫn còn trong code để lượt sau bật lại sau khi tìm ra chỗ move còn sót.

Nghi phạm chính (chưa xác minh): move xảy ra ở chỗ **không phải** đối số/return/list/record — ví dụ
`match` binding, `for` header, hoặc `if let` — hoặc move qua **đường gọi API dựng sẵn** mà
`borrow_safe_builtin` xếp nhầm là an toàn.

Cách tìm nhanh ở lượt sau: tạm cho `apply_borrow` chỉ áp cho **một hàm** (in ra tên hàm đang xét
trước khi áp) — chương trình sẽ dừng ở đúng hàm gây lỗi, không phải dò 9000 dòng Rust.
### 4.10 Lượt 37: tìm ra nguyên nhân `E2016` khi bật suy ra `borrow`

Ba thử nghiệm trong lượt, kết quả âm nhưng **xác định đúng nguyên nhân**:

1. `if let x = p.f` **move** giá trị option ⇒ scrutinee phải là vị trí move. Đã sửa
   (`scan_let_scrutinee`) — vẫn đúng là cần, nhưng chưa phải nguyên nhân.
2. `enters_borrowed` so theo **gốc** ⇒ `for u in p.units { … move p.entry … }` báo oan. Đã đổi sang so
   **theo đường dẫn** (`place == item`, `place` bắt đầu `item + "."`, hoặc ngược lại) — đúng về
   ngữ nghĩa, giữ lại.
3. **Nguyên nhân thật**: `for unit in project.units` làm `project` (gốc) bị đánh dấu mượn, nên mọi
   partial move của field khác (`project.entry`, rồi `project.units` truyền vào hàm owned) đều ra
   `E2016`. Đây là **hệ quả của luật move-đối-số bật ở lượt 27**, không phải của inference.

Hai cách xử lý, đều chưa làm:
- (a) Thêm `clone(...)` ở chỗ move (`unit_state(project.entry, …)` → `clone(project.entry)`): đã thử
  một chỗ, lỗi chuyển sang `project.units` — tức còn nhiều chỗ, và về bản chất là **Rust cũng cấm**
  move field khi đang mượn field khác cùng gốc trong vài trường hợp.
- (b) Cho `check_for` ghi **đường dẫn đầy đủ** vào `borrowed` thay vì gốc. Đây là sửa đúng gốc:
  `for u in p.units` chỉ mượn `p.units`.

Số đo: khi bật inference, `apply_borrow` đánh dấu **46 tham số** trong compiler (đã in ra trong lúc
thử). Con số này là mục tiêu khi (b) xong.

Trạng thái: application **tắt** (một dòng trong `finalize`, có comment trỏ về đây); `apply_borrow`/
`infer_report`/`owned_params` còn nguyên trong `load.flow`; `scan_let_scrutinee` và so-đường-dẫn
được giữ (đều là sửa đúng). Gate xanh, snapshot fixed point **659 470 byte**.
### 4.11 Lượt 38: suy ra `borrow` **tự build được compiler**, còn một demo false positive

Bước ngoặt: giới hạn suy luận cho kiểu **có tham số** (`list<…>`, `map<…>`, `option<…>`) — record
trần bị move từng field ở chỗ phân tích tĩnh chưa thấy. Với luật đó:

- Bật suy luận cho **unit module**: compiler **tự build được** (`flowc` do chính nó sinh, 660 087 byte).
- Bật cho **cả entry**: vẫn build được compiler (659 975 byte) nhưng **`demos/todo-cli` đỏ**:
  `save(items)` → `E2016: items đang bị vòng for mượn`. Đây là false positive của suy luận, không
  phải của chương trình.

Vì vậy trạng thái chốt: **entry chưa bật** (một dòng trong `finalize`, có comment trỏ về đây);
`apply_borrow`/`infer_report`/`owned_params` vẫn còn nguyên, bật lại chỉ là bỏ comment.

Bài học thao tác (lần thứ 12): sửa `finalize` bằng cắt dòng đã ăn mất `return` → `E0308` trong Rust
sinh ra; phải dựng lại đúng 3 dòng. Không có ngoại lệ cho luật "file `.flow` chỉ sửa bằng `edit`".

Số đo: snapshot fixed point **659 559 byte**; `selfhost-cli` PASS; toàn bộ gate xanh.
### 4.12 Lượt 39: chưa tái hiện được false positive của `todo-cli`

Thử tái hiện tối giản với bản compiler **có bật suy luận cho entry**:

| Ca thử | Kết quả |
|---|---|
| `save(items: list<Todo>)` chỉ `for item in items { list.push(rows, item.text) }` | **ok** |
| thêm `load()` với `while` + `if let` + `list.push(items, Todo {…})` | **ok** |

Cả hai đều sạch, nên false positive của `demos/todo-cli` nằm ở hình dạng khác — nhiều khả năng ở
chuỗi gọi `list.push(items, …)` → `save(items)` → `print_list(clone(items))` trong **entry** (nơi
`items` vừa bị move vừa bị mượn trong cùng một luồng).

Trạng thái: entry **vẫn tắt** suy luận (một dòng trong `finalize`); unit module bật (compiler tự
build được). Muốn tìm nốt: chạy `flowc` bật entry trên `demos/todo-cli`, rồi **xoá dần từng dòng**
của `main.flow` cho tới khi hết lỗi — mất khoảng 5 vòng build, nên để lượt riêng.
### 4.13 Lượt 40: thu hẹp thêm — lỗi **không** nằm trong `save`

Bisect trên bản sao `demos/todo-cli` (giữ nguyên repo):

| Thử | Kết quả |
|---|---|
| `save(clone(items))` thay vì `save(items)` | **vẫn lỗi** → không phải move ở lời gọi |
| `save` thay bằng `return ok(())` (thân rỗng) | **vẫn lỗi** → không phải thân `save` |

Vậy `E2016` phát sinh ở `next_id` / `print_list` / `done_count` hoặc ở chính entry — ba hàm này đều
`for item in items`, và mọi lời gọi trong entry đều đã `clone(...)`. Điều đó có nghĩa: **`check_for`
đánh dấu `items` là "đang mượn" và một phép gán nào đó trong cùng hàm/entry bị coi là ghi vào
`items`**.

Nghi phạm mạnh nhất còn lại: `list.push(items, …)` trong entry bị `check_assign`/`place_target`
xử lý như **ghi vào `items`**, và trạng thái `borrowed` của `items` còn sót từ một vòng `for` **đã
kết thúc** trong hàm trước (state không được reset giữa các hàm — đúng loại lỗi đã gặp với
`moved`/`muts` ở §5f).

Cách kiểm nhanh ở lượt sau (1 vòng build): trong `check_for`, sau khi chạy thân, **khôi phục**
`borrowed` về trạng thái trước vòng (giống `muts`/`moved` được reset mỗi hàm) — hiện chỉ khôi phục
`borrowed` bằng `saved_borrowed` một lần, cần xem lại biến đó có bao trùm đường `loop_state_skip`
không.

Bisect bị dừng giữa chừng vì thao tác cắt chuỗi làm hỏng file tạm (`cần { tại dòng 49`); repo
không bị ảnh hưởng — `check-demos` 25/25 và `selfhost-cli` PASS sau đó.
### 4.14 Lượt 41: kế hoạch dò có tên hàm, và một bài học về công cụ

Kế hoạch dò (chưa chạy được vì lỗi quoting của PowerShell): thêm `print("FN " + decl.name)` ngay
trước khi check thân hàm, bật suy luận cho entry, chạy trên bản sao `demos/todo-cli`, rồi đọc **dòng
`FN` cuối cùng** trước lỗi — tức biết chính xác hàm nào gây `E2016`, thay vì đoán.

Bài học công cụ (lần thứ 3 trong 3 lượt): **không** nhồi thao tác nhiều dòng vào một lệnh PowerShell.
Chuỗi nhiều dòng + dấu nháy lồng làm PowerShell báo lỗi cú pháp *trước khi* chạy, nhưng tôi lại đọc
kết quả như thể lệnh đã chạy. Cách đúng: dùng công cụ `edit` (như đã làm nhiều lần thành công) hoặc
ghi một file script nhỏ rồi chạy.

Trạng thái: repo **không** bị thay đổi bởi lần thử này (đã kiểm `print("FN` = 0, `apply_borrow(entry_program)`
= 0); toàn bộ gate xanh.
### 4.15 Lượt 42: tìm ra **lỗi checker thật** (rò `borrowed`), nhưng suy luận vẫn phải tắt vì hiệu năng

**Lỗi thật đã tìm ra và sửa**: `borrowed` rò từ hàm này sang thân entry.

- Dò bằng `print("FN " + decl.name)` trước mỗi thân hàm: dòng `FN` cuối trước lỗi là `done_count`.
- Nhưng `E2016` lại ở **entry**: `items[index].done = true` (todo-cli dòng 149) — `check_assign` gọi
  `ensure_not_borrowed(st.borrowed, "items")`, mà `borrowed` còn `"items"` sót từ vòng `for` của
  `done_count`.
- Sửa: reset `st.borrowed = []` và `st.moved = {}` trước `check_block(st, entry_stmts)` — cùng chỗ
  đã reset `st.env`/`st.ret`.

Sau khi sửa: **toàn bộ 25 demo + tự build compiler + suite 51 ca + checker-parity 18/18 đều xanh**
với suy luận bật cho cả entry.

**Nhưng**: `perf-check` đỏ — `check` CLI **0,53 s → 2,65 s**, tỉ lệ 800/1600 hàm 4,24 (ngân sách
2,6). Nguyên nhân đã ghi trong code từ đầu: walker clone hai list ở **mỗi bước đệ quy** (O(n²)).

Vì vậy suy luận **tắt mặc định** (`finalize` không gọi `apply_borrow`; hai dòng, có comment). Điều
kiện bật lại: đổi `scan_*` sang `inout` (đúng thứ `inout` sinh ra để làm) rồi đo lại; nếu vẫn quá
1,0 s thì chỉ bật cho chế độ `--release`/tuỳ chọn `flow build --infer-borrow`.

Trạng thái cuối: snapshot **659 634 B**, fixed point 659 635 byte, `perf-check` xanh (0,53 s),
gate khác xanh.
### 4.16 Lượt 43: bản `inout` của walker **panic** — đã gỡ, giữ trạng thái xanh

Viết lại walker theo kiểu tích luỹ bằng `inout` (đúng hướng tối ưu đã ghi ở §4.15) nhưng compiler
panic khi biên dịch chính nó:

```
E4001: index out of bounds: the len is 1175 but the index is 18446744073709551615
```

Đã loại trừ hai nghi phạm thường gặp: `list.push(moved_all[i], …)` (place lồng → thay bằng biến
`slot` rồi dựng lại list) và `no_ids()` trả list rỗng cho nhánh `While`/`For` (thay bằng helper
`scan_head_body`). Vẫn panic ⇒ nghi phạm còn lại là **đệ quy qua tham số `inout`** trong
`scan_expr` ↔ `scan_call`/`scan_branch` (cùng một place `moved`/`uses` truyền qua nhiều tầng).

Toàn bộ block suy luận đã **gỡ bỏ** khỏi `load.flow` (không còn code chết), gate xanh.

Hướng đúng cho lượt sau, rẻ hơn: **không dùng đệ quy inout**. Thay vào đó:
1. Thu thập phẳng: duyệt **arena** `program.exprs` một lượt (mọi biểu thức đều nằm trong arena, không
   cần đi theo cây), mỗi biểu thức tự xét "có phải `Path(param)` trong ngữ cảnh move không" bằng cách
   tra ngược parent — hoặc
2. Chấp nhận O(n²) nhưng **chỉ chạy khi bật cờ** (`flow build --infer-borrow`), không chạy mặc định.

Cách (2) thành thật với ngân sách 1,0 s của `perf-check` và vẫn cho người dùng tính năng.
### 4.17 Lượt 44: suy ra `borrow` **bật được** — có ngân sách theo toàn project

Bản `inout` panic (§4.16) nên quay lại bản đệ quy + clone (đã chạy đúng), nhưng **có ngân sách**:

```flow
fn infer_budget() -> int { return 20000 }   // số biểu thức
// bỏ qua nếu tổng project > 20000 biểu thức HOẶC > 200 hàm
```

Vì sao phải tính **toàn project** và phải có **số hàm**:
- Tính theo từng unit: compiler có 12 unit, unit nào cũng dưới 20 000 ⇒ chạy hết ⇒ `check` **27,56 s**.
- Chỉ giới hạn số biểu thức: chương trình perf 800/1 600 hàm có ít biểu thức/hàm ⇒ vẫn chạy ⇒
  tỉ lệ 800→1 600 là **4,28** (ngân sách 2,6).

Sau khi thêm cả hai điều kiện:

| Đo | Trước | Sau |
|---|---|---|
| `check compiler-v3/cli/main.flow` | 27,56 s → (2,65 s khi bật không ngân sách) | **0,54 s** |
| tỉ lệ 800/1 600 hàm (≤ 2,6) | 4,28 | **đạt** |

**Bằng chứng tính năng chạy**: chương trình
```flow
fn total(xs: list<int>) -> int { var n = 0; for x in xs { n += x }; return n }
```
build ra **`fn total(xs: &Vec<i64>) -> i64`** và in đúng `6`. Tức compiler tự biến tham số `list`
thành `borrow` khi thân hàm không move nó.

Gate: `selfhost-cli` PASS · `bootstrap-check` fixed point **658 306 B** (snapshot mới **658 305 B**) ·
`perf-check` 0,54 s · `suite function` 16/16 · `checker-parity` 18/18 · `golden` 16/16 · `e2e` ·
`check-demos` 25/25 (**0 demo lỗi** với inference bật) · `check-m0` · `check-docs` · fmt/clippy/test.

Giới hạn còn lại: ngưỡng 200 hàm / 20 000 biểu thức là **tạm** cho tới khi walker được tối ưu; nó
nghĩa là chương trình lớn (kể cả compiler) chưa được hưởng. Ghi ở đây để không ai ngạc nhiên.
### 4.18 Lượt 49: walker một lượt (bỏ điểm bất động) — nhưng `contains` vẫn bậc hai

Viết lại `scan_*` thành **một lượt, không điểm bất động**, truyền `list<string> moved` thay vì record
`BorrowScan` + clone mỗi bước; luật trở nên đơn giản: đối số của hàm **không** nằm trong danh sách an
toàn (`print/str/len/clone/int/float/bool/string/ok/err/some/none/fail`) là vị trí move.

Kết quả: code gọn hơn ~40%, và **không cần fixpoint** (vì đối số hàm lạ đã bị coi là owned ngay).

Nhưng đo với ngân sách mở hết: `check compiler-v3/cli/main.flow` **146 s**. Nguyên nhân: `mark_moved`
gọi `contains(moved, name)` — quét tuyến tính trên list, nên tổng là **O(n²)** theo số biểu thức.

Cách sửa (đã xác định, chưa làm): đổi `moved` thành `map<string, bool>` — `map.get` là O(log n) trên
`BTreeMap`, và `map.insert` sửa tại chỗ nên không clone. Khi đó mới bỏ được ngân sách 200 hàm /
20 000 biểu thức (§4.17).

Trạng thái: ngân sách giữ nguyên, gate xanh (`perf-check` PASS, snapshot fixed point **667 466 B**).
### 4.19 Lượt 50: `inout` trên **tham số hàm** gây panic khi compiler tự build

Thử đổi `mark_moved` sang `inout moved` (để sửa tại chỗ, tránh O(n²) — §4.18) thì compiler panic
khi biên dịch chính nó:

```
E4001: index out of bounds: the len is 1054 but the index is 18446744073709551615
```

Đã loại trừ hai nghi phạm:
1. `inout` + `map` nói chung — **chạy đúng** trong ca tối giản (`bump(inout m: map<string,int>)`).
2. `{}` (map literal rỗng) làm đối số — thay bằng `no_moved()` vẫn panic.

Nghi phạm còn lại: `inout` truyền qua **chuỗi hàm đệ quy** (`scan_expr` → `scan_call` → … → `mark_moved`).
Đây là bug thật của compiler (không phải của code tôi viết) và là **ứng viên test hồi quy** cho
`inout` — hiện `inout` chỉ được kiểm ở ca một tầng.

Trạng thái: quay lại `mark_moved(moved, name) -> list<string>` (bản hàm, có clone). Gate xanh,
`perf-check` PASS, snapshot fixed point **667 528 B**. Ngân sách 200 hàm/20 000 biểu thức giữ nguyên.

Ghi chú: 6 lượt (44–50) cho mục tiêu "bỏ ngân sách" đều dừng ở cùng một chỗ. Kết luận: **dừng** —
tính năng `borrow` đã chạy cho chương trình ≤ 200 hàm; muốn compiler tự hưởng thì phải sửa bug
`inout` đệ quy trước, việc đó cần một lượt riêng với ca tối giản.
### 4.20 Lượt 51: ba ca tối giản cho `inout` + đệ quy đều **chạy đúng**

Thử tái hiện panic của lượt 50 (§4.19) bằng ba hình dạng:

| Ca | Kết quả |
|---|---|
| `walk(depth, inout a: Acc)` tự gọi lại + `bump(inout a)` | **đúng** (`3`) |
| `var s = m; mark(inout s, "x"); return s` (map) | **đúng** (`1`) |
| hai tầng: hàm trả map vừa `inout` vừa đệ quy | **đúng** (`2`) |

⇒ panic **không** tái hiện được ở mức tối giản. Nó phụ thuộc hình dạng cụ thể trong `load.flow`
(nhiều `match` arm + `inout` + map), nên muốn sửa phải khoanh vùng trong chính file đó — không phải
việc của một lượt ngắn.

Đã thêm test thường trực `tests/suite/function/inout-recursive` (đệ quy + `inout` qua hai tầng) để
khoá hành vi **đang đúng**; `suite function` **17 ca**.

Quyết định: **dừng** nhánh này. `borrow` chạy cho chương trình ≤ 200 hàm là đủ cho người dùng; chi phí
theo đuổi tiếp (7 lượt) vượt lợi ích đo được (~1 KB Rust).
