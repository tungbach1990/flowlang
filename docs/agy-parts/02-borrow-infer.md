# Rà soát suy ra `borrow` và nạp module (`load.flow`, `resolve.flow`, `contract.flow`)

Phạm vi đọc: `compiler-v3/compiler/load.flow`, `resolve.flow`, `contract.flow`, cùng nơi gọi ở `checker.flow`, `codegen.flow`, `parser.flow`, `cli/main.flow`, `api_table.flow`, `specs/language.md`, `specs/types.md`, `specs/packages.md`, `docs/perf.md`.

---

## 1. Mở rộng `scan_call` cho tham số trần và vá 3 lỗ hổng lạc quan trong `multi_path_arg_moves`

- **Mức:** cao
- **Bằng chứng:**
  - `compiler-v3/compiler/load.flow:1120-1127`:
    ```flow
    var arg_in_move = old_in_move
    let wraps_body = len(callee) == 1 && str.ends_with(clone(callee[0]), "__contract_body")
    if pp.root != "" && (len(pp.fields) > 0 || wraps_body) {
        arg_in_move = multi_path_arg_moves(clone(callee), args, arg_idx, ctx, sigs)
    }
    state = scan_expr(program, arg_val, params, arg_in_move, ctx, sigs, state)
    ```
  - `compiler-v3/compiler/load.flow:1103-1105`:
    ```flow
    if len(callee) >= 1 && is_api_module(ctx, clone(callee[0])) {
        return false
    }
    ```
  - `compiler-v3/compiler/load.flow:994-1007` (`result_param` chỉ xét `parts[0]`) và `load.flow:1182`:
    ```flow
    StmtKind.Assign(place, op, value) => scan_expr(program, value, params, true, ctx, sigs, moved),
    ```
- **Vì sao là vấn đề:**
  1. **Báo `E2004` oan khi truyền nguyên tham số:** `scan_call` chỉ gọi `multi_path_arg_moves` khi `len(pp.fields) > 0` hoặc `wraps_body`. Khi truyền **cả tham số** (`len(pp.fields) == 0`) cho hàm chỉ đọc `g(r)` (kể cả `fn g(borrow r: R)`) hay cho API đọc thuộc module (`map.len(m)`, `map.get(m, k)`, `map.has(m, k)`, `list.contains(xs, v)`, `list.sort(xs)`, `json.stringify(r)`, `bytes.len(b)`), nhánh trên bị bỏ qua và rơi về `old_in_move = !borrow_safe_builtin(...)` = `true` (`borrow_safe_builtin` ở `load.flow:850-858` chỉ có 10 hàm 1 segment). Kết quả: tham số bị tính là move, hàm không được suy ra `borrow`, nơi gọi dùng lại biến bị `E2004`.
  2. **Suy ra `borrow` sai gây `E2016` oan nếu mở rộng `scan_call` mà chưa vá `multi_path_arg_moves` (và hiện đã lỗi sẵn với `r.f`):**
     - `is_api_module` trả `false` cho **mọi** API module, kể cả các API nhận đối số theo giá trị (move): `shared.set(cell, value)` (`checker.flow:3547`), `shared.update`/`shared.read` đối số `arg` khi callback nhận theo giá trị (`checker.flow:3581`), `json.set` (`new_value`, `api_table.flow:93`), `pg.transaction` (`state`, `api_table.flow:119`), `web.loop` (`state`, `api_table.flow:159`). Ví dụ `fn f(r: Holder) { shared.set(box, r.items) }` bị suy ra `borrow r`, rồi `checker.flow:3547` gọi `apply_move` báo **`E2016`** dù người viết không khai `borrow`.
     - Nhánh `len(callee) == 1` (`load.flow:1083-1099`) tra thẳng `sigs[fn_name]` mà không kiểm `fn_name` có bị biến/tham số kiểu `fn(...)` cục bộ che hay không; gọi biến hàm luôn move đối số (`checker.flow:3244`), không theo `sigs` của hàm top-level trùng tên.
     - `result_param` (`load.flow:994-1007`) chỉ kiểm `params[parts[0]]`, bỏ sót field kiểu `result<…>` (vd `w.res` trong `g(w.res)` với `g` chỉ đọc `Rec`): `multi_path_arg_moves` trả `false`, `result_param` trả `""` → `w` bị suy ra `borrow`, rồi `checker.flow:3325` (`auto_unwrap` → `apply_move`) báo `E2016` oan.
     - `scan_stmt` nhánh `StmtKind.Assign` (`load.flow:1182`) không quét các `PlaceStep.Index(expr)` trong `place.steps`: `xs[take(p)] = 1` không thấy `take(p)` move `p` → suy ra `borrow p` sai → `E2016`.
  - Ảnh hưởng tốc độ chạy/biên dịch của riêng thay đổi này: **chưa đo**.
- **Đề xuất cụ thể:**
  1. Ở `scan_call` (`load.flow:1123`): đổi `if pp.root != "" && (len(pp.fields) > 0 || wraps_body)` thành `if pp.root != ""` và đổi tên `multi_path_arg_moves` thành `arg_moves`.
  2. Trong `BorrowCtx`, nạp bảng tham số `pass == "value"` từ `api_table.api_specs()` (hoặc kiểm tường minh các API nhận giá trị move: `json.set` vị trí `new_value`/2, `pg.transaction` vị trí `state`/0, `web.loop` vị trí `state`/0), cộng `shared.set` (`value`/1 luôn `true`) và `shared.update`/`shared.read` (`arg`/2: kiểm chữ ký callback trong `sigs`, không biết thì `true`), đặt **trước** nhánh `is_api_module`.
  3. Truyền tập tên biến cục bộ (`locals`) của hàm vào `scan_call`/`arg_moves`: nếu `len(callee) == 1` và `callee[0]` thuộc `locals`, trả `true` (coi là gọi biến `fn(...)`), không tra `sigs`.
  4. Trong `scan_expr` nhánh `else` (`load.flow:1027`): thay `result_param` bằng kiểm `resolve_param_path_ty(pp, params, ctx)` có bắt đầu bằng `"result<"` hay không (để bắt cả field `w.res`), chỉ trừ khi `arg_val` là đối số của hàm người dùng mà tham số tương ứng khai `result<…>` hoặc `&result<…>`.
  5. Trong `scan_stmt` nhánh `StmtKind.Assign` (`load.flow:1182`): quét mọi `PlaceStep.Index(idx)` trong `place.steps` với `in_move = false` trước khi quét `value`.
  - **Rủi ro & ngữ nghĩa phải giữ:**
    - Không làm đổi chữ ký các hàm dùng làm giá trị (`fn_values`: `http.serve`, `pg.transaction`, `web.loop`, `fn(T)->U`), tham số `inout`, hay `borrow` tường minh.
    - Thêm nhiều hàm được suy ra `borrow` sẽ làm giảm `.clone()` và đổi Rust sinh ra của một số hàm; cần chạy lại fixed-point bootstrap (`bootstrap-check`) và cập nhật `tests/golden-v3/clones.txt` nếu số clone giảm.
    - Giữ nguyên thứ tự duyệt/map `BTreeMap` để codegen tất định, không đổi dòng báo lỗi, checkpoint huỷ, tràn số `E4005`, hay capability.
- **Cách kiểm chứng:**
  - Thêm test ở `tests/suite/function/` và `checks/negative/`: (a) `fn f(m: map<string, int>) -> int { return map.len(m) }` và `fn wrap(r: R) -> int { return read_only(r) }` gọi 2 lần không bị `E2004`; (b) `fn f(xs: list<int>) { shared.set(box, xs) }`, `fn f(w: W) -> result<int, error> { return ok(read_only(w.res)) }`, `xs[take(p)] = 1`, và biến cục bộ `let f: fn(R)->int = ...` che `fn f(r: R)` đều `flow check` + `flow build` sạch (không `E2016` oan, gọi 2 lần báo `E2004` đúng).
  - Chạy `flow-tools checker-parity`, `flow-tools suite function`, `flow-tools selfhost-cli`, `flow-tools bootstrap-check`.

---

## 2. Mở `borrowable_ty` cho `bytes` và `enum` (nền bỏ `.clone()` sâu của `tree` 13,7×), bỏ `&Option<scalar>` thừa

- **Mức:** cao
- **Bằng chứng:**
  - `compiler-v3/compiler/load.flow:1233-1246`:
    ```flow
    fn borrowable_ty(borrow enum_names: map<string, bool>, borrow record_names: map<string, bool>, ty: string) -> bool {
        if is_copy_ty(clone(ty)) {
            return false
        }
        if manifest.starts_with(clone(ty), "fn(") {
            return false
        }
        if map.get(enum_names, clone(ty)) != none() {
            return false
        }
        if map.get(record_names, clone(ty)) != none() {
            return true
        }
        return str.contains(ty, "<")
    }
    ```
  - `tests/suite/perf/tree/main.flow:14-19`:
    ```flow
    fn eval(t: Tree) -> int {
        return match t {
            Tree.Leaf(v) => v,
            Tree.Node(v, l, r) => (v + eval(l) * 3 + eval(r) * 5) % 1000000007,
        }
    }
    ```
  - `compiler-v3/compiler/codegen.flow:916, 969, 1562`: `type_clone` trả `true` cho mọi `enum`, nên `eval(tree)` phát `eval(tree.clone())` và `match t` phát `match t.clone()`.
- **Vì sao là vấn đề:**
  1. **`enum` bị loại cứng ở `load.flow:1240`:** hàm đệ quy chỉ đọc như `eval(t: Tree)` không bao giờ nhận `&Tree`, nên nơi gọi phát `eval(tree.clone())` (sao chép sâu cả cây `Box<Tree>`). Đây là nửa chữ ký bắt buộc để giải bài **`tree` chậm 13,7×** (nửa còn lại là `emit_match` ở `codegen.flow:1562` hiện vẫn gọi `emit_expr(t)` phát `match t.clone()`, cần phối hợp match trên `&Tree`). Lợi ích riêng của phần `load.flow` khi chưa sửa `emit_match`: **chưa đo** (bỏ clone ở lời gọi ngoài `eval(tree)`, chưa bỏ clone trong từng tầng đệ quy).
  2. **`bytes` bị bỏ sót:** `bytes` là kiểu move (`Vec<u8>`, `moves_ty` ở `load.flow:900`), nhưng không nằm trong `record_names` và không có `<`, nên `borrowable_ty` trả `false`. Mọi hàm tiện ích đọc `bytes` (vd `fn u32_at(b: bytes, at: int) -> result<int, error> { return bytes.u32(b, at) }`) đều bị ép nhận owned `Vec<u8>` và gây `E2004` ở lần gọi thứ hai.
  3. **`option<scalar>` bị mượn vô ích:** `str.contains(ty, "<")` trả `true` cho `option<int>`, `option<float>`, `option<bool>`, `option<duration>`, `option<datetime>` (đều là `Copy` 16 B trong Rust). Truyền `&Option<i64>` buộc `codegen.flow:911-914` (`type_clone`) phải `.clone()` mỗi lần đọc để tránh `if let` ra `&i64`. Mức lợi ích thực tế: **chưa đo**.
- **Đề xuất cụ thể:**
  - Trong `borrowable_ty` (`load.flow:1233-1246`, nhận thêm `borrow ctx: BorrowCtx`):
    - Thêm `if ty == "bytes" { return true }` (phối hợp mục 1 để `bytes.len`/`bytes.u32`/… trả `false` trong `arg_moves`).
    - Mở cho `enum_names`: bỏ nhánh `if map.get(enum_names, clone(ty)) != none() { return false }` và trả `true` cho `enum_names` (vẫn giữ `!as_value` ở `finalize:610`). Nhờ `scan_expr` (`load.flow:1016-1018`) đã đánh dấu `pp.root` ở mọi vị trí `in_move` (kể cả `return t`, `let x = t`, `Tree.Node(1, t, ...)`), hàm nào trả/cất `t` đi sẽ giữ owned `Tree`; hàm chỉ đọc/match như `eval(t: Tree)` nhận `&Tree`. **Cần phối hợp** đổi `emit_match` (`codegen.flow:1562`) match theo `&Enum` để triệt hẳn 13,7× của `tree`.
    - Với `option<…>`: chỉ trả `true` khi `moves_ty(ctx, clone(ty))` là `true` (hoặc payload là `string`/enum có dữ liệu), không mượn `option<int>`/`option<float>`/`option<bool>`.
    - **Giữ nguyên việc loại trừ mọi kiểu opaque** (`WsConn`, `WsHub`, `HttpRequest`, `PgTx`, …): `checker.flow:3075` (`http.serve`) và `checker.flow:3619` (`pg.transaction`) so `same_ty` không có `&`, còn `conn.send` trên `borrow WsConn` sẽ bị `E2016`.
  - **Rủi ro & ngữ nghĩa phải giữ:**
    - Phải cập nhật `specs/language.md` §4.1b/§4.4 trước (luật 1 `AGENTS.md`) vì §4.1b hiện ghi "trừ enum".
    - Kiểm `codegen.flow:1158-1168` (`emit_binary` so `==`/`!=` trên `&Enum` và `Enum`), `emit_path` (`t.clone()` trên `&Enum` trong Rust tự deref và trả `Enum`), `emit_match` và `emit_args` (`is_borrow_param`).
    - Không ảnh hưởng checkpoint huỷ, tràn số `E4005`, capability hay tính tất định codegen.
- **Cách kiểm chứng:**
  - `flow emit tests/suite/perf/tree/main.flow` kiểm chữ ký `fn eval(t: &Tree) -> i64` và lời gọi `eval(&tree)`.
  - Thêm test `fn read_bytes(b: bytes) -> int { return bytes.len(b) }` gọi 2 lần không bị `E2004`.
  - Chạy `flow-tools suite function`, `flow-tools checker-parity`, `flow-tools selfhost-cli`, và đo lại `tests/suite/perf/tree` sau khi phối hợp với `codegen.flow`.

---

## 3. Hợp nhất và gỡ mâu thuẫn giữa `specs/language.md` §4.1b, §4.4 và `specs/types.md` §4

- **Mức:** cao
- **Bằng chứng:**
  - `specs/language.md:404-409` (§4.1b):
    ```markdown
    Đọc qua index (`xs[i]`, `ps[0].name`) **không move** tham số container — `bare_param` trong `compiler-v3/compiler/load.flow` trả `""` cho nhánh `ExprKind.Index`...

    Áp dụng cho `list<…>`, `map<…>`, `string`. **Record thì move** như bình thường
    (`fn take_p(p: P)` + `take_p(p)` hai lần là `E2004`).
    ```
  - `specs/language.md:422-424` (ngay 13 dòng dưới trong **chính §4.1b**):
    ```markdown
    Luật mượn áp cho **mọi kiểu chứa container** ở bất kỳ độ sâu nào (`option<list<T>>` thành `&Option<Vec<T>>`
    trong Rust) và cả **record** không bị move trong thân (`fn total(c: Crate)` chỉ đọc field → `&Crate`), trừ enum và
    hàm đang được dùng như giá trị `fn(...)`.
    ```
  - `specs/language.md:505-516` (§4.4): mô tả lại cùng cơ chế "Suy ra `borrow` tự động" nhưng không liệt kê phạm vi kiểu/ngoại lệ.
  - `specs/types.md:222-231` (§4):
    ```flow
    fn take(b: Box) -> int { return b.n }

    let box = Box { n: 1 }
    print(str(take(box)))
    print(str(take(box)))   // E2004: 'box' đã move ở dòng …
    ```
  - Đối chiếu thực tế `compiler-v3/compiler/load.flow:835-843, 1233-1246`: `string` thuộc `is_copy_ty` nên **không** được suy ra `borrow`; `record` **có** được suy ra `borrow` (ví dụ `fn take(b: Box) -> int { return b.n }` ở `specs/types.md:225` thực tế **không** báo `E2004` — chính `tests/suite/function/move-on-arg/main.flow:6` đã phải viết `return b` mới ra `E2004`); `bytes` hiện không được mượn; `bare_param` không còn tồn tại trong `load.flow`.
- **Vì sao là vấn đề:**
  - Spec tự mâu thuẫn ngay trong cùng mục §4.1b ("Record thì move như bình thường" ↔ "cả record không bị move trong thân → `&Crate`"), mâu thuẫn với §4.4, và `specs/types.md` §4 ghi một ví dụ chạy ngược hoàn toàn với compiler hiện tại.
  - Người viết và AI đọc spec không thể biết chắc kiểu nào bị move khi truyền vào hàm; khi sửa `load.flow` (mục 1–2) cũng thiếu nguồn sự thật duy nhất (trái luật 1 của `AGENTS.md`).
- **Đề xuất cụ thể:**
  - Hợp nhất nội dung suy ra `borrow` vào **một chỗ duy nhất** ở `specs/language.md` §4.4; tại §4.1b chỉ giữ một dòng trỏ sang §4.4 (tránh gãy các tham chiếu "§4.1b" ở tài liệu khác).
  - Bảng phạm vi trong §4.4 ghi rõ từng nhóm kiểu khớp 1-1 với `borrowable_ty` sau khi chốt mục 1–2:
    - Tự động suy ra `borrow`: `list<…>`, `map<…>`, `bytes`, `record`, `option<T>` chứa kiểu move, `result<…>`, (và `enum` nếu áp dụng mục 2).
    - Không suy ra `borrow`: kiểu vô hướng (`int`, `float`, `bool`, `duration`, `datetime`, `unit`), `string` (`FlowString` clone O(1)), kiểu opaque (`WsConn`, `WsHub`, `HttpRequest`, `PgTx`, …), tham số `inout`, hàm được dùng như giá trị `fn(...)`.
  - Xoá nhắc tên hàm cũ `bare_param` (đổi sang `param_path` nếu cần nêu).
  - Sửa ví dụ `specs/types.md:225-231` dùng thân thật sự move (`fn take(b: Box) -> Box { return b }`, khớp `tests/suite/function/move-on-arg/main.flow`) và trỏ sang `specs/language.md` §4.4 cho trường hợp hàm chỉ đọc.
  - **Rủi ro:** Chỉ đổi tài liệu sau khi chốt quyết định cho mục 1–2 để spec và code khớp trong cùng commit (`AGENTS.md` luật 11).
- **Cách kiểm chứng:**
  - Chạy `flow-tools check-docs`, `flow-tools check-m0`, và chạy `flow check` + `flow emit` cho từng ví dụ trong `specs/language.md` §4.4 và `specs/types.md` §4.

---

## 4. Tôn trọng biến cục bộ ở `program_fn_values`, `contract.clause_problem`/`fn_facts` và quét `place.steps` khi viết lại path hàm

- **Mức:** vừa
- **Bằng chứng:**
  - `compiler-v3/compiler/load.flow:1388` (`expr_fn_values`) và `load.flow:1425-1431` (`arm_fn_values`):
    ```flow
    ExprKind.Lambda(param, body) => expr_fn_values(program, body, locals, ctx, values),
    ...
    fn arm_fn_values(..., arms: list<Arm>, borrow locals: list<string>, ...) -> map<string, bool> {
        var out = expr_fn_values(program, scrutinee, locals, ctx, values)
        for arm in arms {
            out = expr_fn_values(program, arm.body, locals, ctx, out)
        }
        return out
    }
    ```
    (Trong khi `expr_fn_path_rewrites` ở `load.flow:1559` và `arm_fn_path_rewrites` ở `load.flow:1622` đều đã thêm `add_local(..., param)` và `pattern_locals(arm.pattern, ...)`.)
  - `compiler-v3/compiler/load.flow:1354` (`stmt_fn_values`) và `load.flow:1525` (`stmt_fn_path_rewrites`):
    ```flow
    StmtKind.Assign(place, op, value) => expr_fn_values(program, value, locals, ctx, values),
    ```
  - `compiler-v3/compiler/contract.flow:816-835` (`clause_problem`, gọi tại `checker.flow:5044`):
    ```flow
    fn clause_problem(borrow exprs: list<Expr>, cond: int, borrow purity: Purity) -> string {
        for id in expr_closure(exprs, [cond]) {
            ...
            if name == "" {
                name = path_single(kind)
            }
            if map.has(purity.inouts, clone(name)) {
                return "hàm '" + name + "' có tham số inout"
            }
            if let why = map.get(purity.impure, clone(name)) {
                return "hàm '" + name + "' " + why
            }
        }
    ```
- **Vì sao là vấn đề:**
  1. **`program_fn_values` tắt nhầm `borrow` toàn cục:** bất kỳ tham số lambda hay binding `match` nào trùng tên một hàm top-level (vd `list.map(xs, total => total + 1)` hoặc `match e { E.A(total) => total }`) đều bị ghi vào `fn_values["total"] = true`. Hàm `total` mất suy ra `borrow` trên toàn dự án dù chưa bao giờ dùng như giá trị `fn(...)` → nơi gọi bất ngờ dính `E2004`. Mức độ xảy ra trên repo hiện tại: **chưa đo**.
  2. **`StmtKind.Assign` bỏ sót `place.steps`:** biểu thức chỉ số như `xs[apply(mod.f, i)] = 1` không qua `stmt_fn_path_rewrites` và `stmt_fn_values` → `mod.f` không được đổi thành `mod__f` (`E2001`), và `mod__f` không vào `fn_values`.
  3. **`contract.clause_problem` báo `E2024` oan cho tham số trùng tên hàm:** `clause_problem` không nhận danh sách tham số hàm (`decl.params`), nên nếu file có hàm `fn step(inout s: State)` hoặc hàm không thuần `fn run()`, rồi hàm khác viết `fn clamp(step: int) -> int requires step > 0`, `clause_problem` thấy `Path(["step"])` trong `requires` và báo **`E2024: điều kiện requires phải thuần nhưng hàm 'step' có tham số inout`** dù `step` là tham số `int`. Tương tự, `contract.local_names` (`contract.flow:544-550`) trong `fn_facts` bỏ sót tham số lambda và binding `match`, dễ gắn nhãn nhầm một hàm thuần là không thuần (`E2024`/`E2025`/bỏ qua property test).
- **Đề xuất cụ thể:**
  - `load.flow:1388`: truyền `add_local(clone(locals), param)` vào `expr_fn_values`.
  - `load.flow:1428`: truyền `pattern_locals(arm.pattern, clone(locals))` vào `expr_fn_values` (tái dùng `pattern_locals` ở `load.flow:1302`).
  - `load.flow:1354` và `load.flow:1525`: viết helper duyệt mọi `PlaceStep.Index(idx)` trong `place.steps` rồi mới duyệt `value`.
  - `contract.flow:816`: đổi chữ ký thành `clause_problem(borrow exprs: list<Expr>, cond: int, borrow purity: Purity, borrow params: list<Param>)` (cập nhật lời gọi duy nhất ở `checker.flow:5044`); chỉ tra `purity.inouts`/`purity.impure` cho nhánh `path_single` khi `name` không thuộc `params`, không phải `"result"` và không bắt đầu bằng `"old__"`. Trong `contract.flow:544-575`, thu thêm tên tham số `ExprKind.Lambda` và binding của `Pattern.Bind`/`Pattern.Variant` vào `locals` (hoặc truyền `locals` theo phạm vi biểu thức).
  - **Rủi ro & ngữ nghĩa phải giữ:** Giữ nguyên chặn hàm thật sự dùng như giá trị không thuần trong `requires`/`ensures` và trong `shared.*`; không đổi thứ tự duyệt nên codegen tất định không đổi.
- **Cách kiểm chứng:**
  - Thêm test: (a) `fn total(r: R) -> int` vẫn gọi 2 lần được khi chỗ khác có `list.map(xs, total => total + 1)` và `match e { E.A(total) => total }`; (b) `fn clamp(step: int) -> int requires step > 0` cạnh `fn step(inout x: int)` `flow check` sạch; (c) `xs[apply(mod.f, 0)] = 1` build + chạy đúng.
  - Chạy `flow-tools suite function`, `flow-tools checker-parity`, `flow-tools selfhost-cli`.

---

## 5. Khử `clone(local)` bậc hai O(E × F) và sửa lỗi đè shadow biến `fn` trong `scope_local_calls`

- **Mức:** vừa
- **Bằng chứng:**
  - `compiler-v3/compiler/load.flow:215-242` (gọi tại `finalize`, `load.flow:535`):
    ```flow
    fn scope_local_calls(program: Program, alias: string, local: list<string>) -> Program {
        var exprs: list<Expr> = []
        for expr in program.exprs {
            let node = expr
            if len(local) > 0 {
                let renamed = match node.kind {
                    ExprKind.Call(callee, args) => scoped_call(node, clone(callee), clone(args), alias, clone(local)),
                    _ => node,
                }
    ...
    fn scoped_call(expr: Expr, callee: list<string>, args: list<Arg>, alias: string, local: list<string>) -> Expr {
        if len(callee) == 1 && contains(local, callee[0]) {
    ```
- **Vì sao là vấn đề:**
  1. **Chi phí biên dịch O(E × F) trên mỗi module:** với **mọi** `ExprKind.Call` trong arena của module (kể cả lời gọi API `map.get`, `clone`, `len`, `list.push` vốn chiếm đa số), `scope_local_calls` gọi `clone(local)` (sao chép cả danh sách tên hàm của module), `clone(callee)`, `clone(args)`, rồi tìm tuyến tính `contains(local, callee[0])`. Với module lớn (~200–250 hàm, >10.000 `Call` như `checker.flow`, `codegen.flow`), đây là hàng triệu phép so sánh chuỗi và hàng chục nghìn lần cấp phát `Vec` thừa. Số ms tách riêng của riêng hàm này: **chưa đo** (pha `load+parse` của `compiler-v3` hiện ~530–560 ms theo `docs/perf.md:1079`).
  2. **Sai luật shadow biến `fn(...)` trong module:** `specs/language.md` §4.0 quy định biến cục bộ trùng tên hàm top-level phải **che** hàm khi gọi (`checker.flow:3227` ưu tiên `current.env` trước `fns`). Nhưng trong module (khác entry), `scope_local_calls` quét phẳng `program.exprs` không xét biến cục bộ, nên trong module có `fn f(x: int) -> int` và `fn apply(f: fn(int) -> int, x: int) -> int { return f(x) }`, lời gọi `f(x)` bị viết lại thành `mod__f(x)` — gọi nhầm hàm top-level thay vì tham số `f`.
- **Đề xuất cụ thể:**
  - Chuyển `local` sang `borrow local: map<string, bool>` (dựng một lần bằng `fn_name_set(unit.program.fns)` ở `finalize`), bỏ hẳn `clone(local)`, và chỉ tạo `Expr` mới khi `len(callee) == 1 && map.has(local, callee[0])` (không đổi thì trả nguyên `node`, không `clone(callee)`/`clone(args)`).
  - Tốt hơn: gộp bước đổi tên `Call` tên trần của module vào chung lượt duyệt theo hàm/khối của `rewrite_fn_paths` (`load.flow:553`, vốn đã thu `locals` cho từng `FnDecl` và cập nhật `program.exprs` một lần) — vừa bỏ được một lượt duyệt + sao chép toàn bộ `program.exprs` cho mỗi unit, vừa kiểm `!contains(locals, callee[0])` nên sửa triệt để lỗi shadow biến `fn(...)` trong module.
  - **Rủi ro & ngữ nghĩa phải giữ:**
    - Lời gọi tên trần trong `requires`/`ensures`: `contract.lower` (`contract.flow:287, 360`) gắn thẳng `clause.cond` vào `decl.body`, nên duyệt `decl.body` đã sửa cùng `expr id` mà `decl.contracts[k].cond` trỏ tới; tuy nhiên cần giữ nguyên đường duyệt cho cả `decl.contracts` nếu về sau có nhánh nào không hạ trực tiếp.
    - Không đổi tên mangle và thứ tự `program.exprs` để codegen tất định từng byte.
- **Cách kiểm chứng:**
  - Thêm test module có `fn f(x: int) -> int { return x + 1 }` và `fn apply(f: fn(int) -> int, x: int) -> int { return f(x) }`, gọi `mod.apply(x => x * 10, 3)` phải in `30` (không phải `4`).
  - Đo trước/sau bằng `FLOW_TIMINGS=1 flowc check compiler-v3/cli/main.flow` và chạy `flow-tools perf-check`, `flow-tools selfhost-cli`, `flow-tools check-packages`.

---

## 6. Chặn `resolve_call` báo `E2001` oan khi biến `WsConn`/`WsHub` hoặc enum trong app trùng alias `use` ở file khác

- **Mức:** vừa
- **Bằng chứng:**
  - `compiler-v3/compiler/resolve.flow:777-801` gom mọi `link.name` của mọi file cùng package/app vào `tables.pkg_link_paths` (`unit.package + "/" + link.name -> link.path`).
  - `compiler-v3/compiler/resolve.flow:409-439`:
    ```flow
    if n == 2 {
        let first = clone(callee[0])
        let second = clone(callee[1])
        if pctx.pkg != "" {
            if let info = map.get(tables.pkg_types, pctx.pkg + "/" + clone(first)) { ... }
        }
        if let link = map.get(pctx.links_by_name, clone(first)) { ... }
        check_bare_enum(tables, pctx, clone(first), clone(second), line, column)?
        if map.get(tables.builtin_modules, clone(first)) == none() {
            if let path = map.get(tables.pkg_link_paths, pctx.pkg + "/" + clone(first)) {
                return err(err_at(pctx.err_file, line, column, "E2001: file này chưa `use` module '" + first + "' — thêm `use " + path + "`"))
            }
        }
    ```
- **Vì sao là vấn đề:**
  - `resolve_call` chạy phẳng trên `program.exprs`, không biết danh sách biến cục bộ/tham số của hàm, nhưng lại đối chiếu `first` với `tables.pkg_link_paths` (bảng toàn cục của cả app/package).
  - Trường hợp cụ thể: trong cùng app, file A có `use net.hub` (hoặc `use ws.conn as conn`), còn file B (không `use net.hub`) có handler `fn on_ws(hub: WsHub) -> result<unit, error> { let _ = hub.send(1, "hi"); return ok(()) }`. `resolve_call` thấy `callee = ["hub", "send"]`, `hub` không có trong `pctx.links_by_name` và không thuộc `builtin_modules`, nhưng có trong `tables.pkg_link_paths["/hub"]` → **từ chối file B bằng `E2001: file này chưa use module 'hub'`** dù `hub.send(...)` là lời gọi method hợp lệ trên tham số `WsHub`!
  - Tương tự, ở app (`pctx.pkg == ""`), nhánh kiểm enum ở dòng 409 bị khóa sau `if pctx.pkg != ""`: nếu file A đặt `use foo.bar as Step` và file B gọi constructor `Step.Done(1)` của enum `Step` (không `use foo.bar`), dòng 435 cũng báo `E2001` oan.
- **Đề xuất cụ thể:**
  - Trong `resolve_call` (`resolve.flow:409-415`): bỏ điều kiện `if pctx.pkg != ""` khi kiểm `info.is_enum` trong `tables.pkg_types` (khi `pctx.pkg == ""` thì chỉ trả sớm `ok(...)` giữ nguyên `callee`, không mangle), để không rơi xuống nhánh `pkg_link_paths`.
  - Với lời gọi method trên biến cục bộ (`conn.send`, `hub.next`): có hai cách gọn, đều giữ nguyên gợi ý `E2001: file này chưa use module ...`:
    - **Cách ưu tiên:** thu tên biến cục bộ/tham số theo từng `FnDecl`/`JobDecl`/top-level (giống `load.block_locals`) hoặc ghi một tập tên biến có mặt trong file vào `ProgCtx`; chỉ báo `E2001` từ `pkg_link_paths` khi `first` không trùng biến/tham số trong hàm đang xét (nếu là method sai kiểu như `xs.len()`, `checker.flow:3448` đã chặn bằng `E2003: không có method`).
    - Hoặc chuyển gợi ý `"file này chưa use module ..."` từ `resolve.flow:434-437` sang `checker.flow:3461` (chỉ chạy sau khi `checker` đã chắc `first` không thuộc `st.env` và không phải `WsConn`/`WsHub`).
  - **Rủi ro & ngữ nghĩa phải giữ:** Giữ nguyên mã lỗi `E2001`, vị trí `dòng:cột` và hậu tố `(trong <file>)` khi thật sự quên `use` một module; không ảnh hưởng ranh giới `pub` (`E2019`), không đổi AST hay tính tất định codegen.
- **Cách kiểm chứng:**
  - Thêm test 2 file: module `net/hub.flow` (có `fn ping() -> int`), file A `use net.hub`, file B có `fn handle(hub: WsHub) -> result<unit, error> { let _ = hub.send(1, "ok")?; return ok(()) }` (không `use net.hub`) → `flow check` phải sạch; đồng thời file C gọi `hub.ping()` không có tham số `hub` và không `use net.hub` vẫn phải báo `E2001: file này chưa use module 'hub'`.
  - Chạy `flow-tools check-packages`, `flow-tools checker-parity`, `flow-tools suite function`.
