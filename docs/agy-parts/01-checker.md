# Rà soát luật kiểu và move (`compiler-v3/compiler/checker.flow`)

Phạm vi: luật kiểu, `inout`, `borrow` và move trong `compiler-v3/compiler/checker.flow` (kèm phần suy luận `borrow` ở `compiler-v3/compiler/load.flow` và điểm phối hợp với `compiler-v3/compiler/codegen.flow` khi nguyên nhân gốc nằm ở cả hai phía). Lỗi escape lạ `"\q"` (E1004) thuộc `lexer.flow` nên không nằm trong 6 mục dưới đây.

---

## 1. Chặn `return` và mọi thao tác move trên tham số `inout`

- **Mức**: cao
- **Bằng chứng**:
  - `compiler-v3/compiler/checker.flow:5013-5021` (và tương tự ở `5889-5897`):
    ```flow
    for param in decl.params {
        map.insert(st.env, param.name, param.ty)
        map.insert(st.muts, param.name, param.ref_mut)
        if param.borrow {
            list.push(st.borrowed, clone(param.name))
        }
    }
    ```
  - `compiler-v3/compiler/checker.flow:4684-4688` (`check_return`) chỉ gọi `apply_move(value.st, value_id, clone(value.ty))`, không kiểm tra `value_id` có phải tham số `inout` hay không; `record St` (`checker.flow:19-66`) không có trường lưu danh sách tham số `inout`.
  - `compiler-v3/compiler/codegen.flow:1007-1013` (`emit_path`):
    ```flow
    if map.get(g.inouts, parts[0]) != none() {
        text = "(*" + parts[0] + ")"
    }
    if type_clone(g.enum_names, ty) || keeps(g, parts[0], ty) {
        text = text + ".clone()"
    }
    ```
- **Vì sao là vấn đề**:
  - Trái `specs/language.md` §4.1 ("Tham số `inout` không được `return`, không được đưa vào record/list (E2003)") và `docs/borrow-check.md` §7.4.
  - Khi tham số `inout` có kiểu move (`record`, `list`, `map`, `bytes`, `option<move>`, `result`, opaque), `emit_path` phát `(*a)` không `.clone()`. Mọi lệnh `return a`, `return a.items`, `let y = a`, `R { f: a }`, `[a]`, `take(a)` đều qua `flow check` sạch (nếu không dùng `a` nữa, `E2004` không bao giờ nổ) rồi `rustc` từ chối bằng `E0507: cannot move out of *a which is behind a mutable reference` (`E5003`). Ngay cả khi gán lại sau đó (`let y = a; a = new_val`), `rustc` vẫn báo `E0507`.
  - Với kiểu copy (`inout n: int`), `return n` qua `check` dù trái spec §4.1.
  - Ảnh hưởng thời gian check: chưa đo (dự kiến không đáng kể vì tra map theo tên gốc chỉ chạy ở `check_return` và `apply_move`).
- **Đề xuất**:
  1. Thêm `inouts: map<string, bool>` vào `St` (`checker.flow:19-66`), khởi tạo `{}` trong `build`, `empty_st`, `unit_state`, `file_state`, và reset `st.inouts = {}` ở đầu mỗi hàm trong `check_fns` (`:5009`), `check_project_run` (`:5885`), thân entry (`:5909`) và `job` (`:5922`).
  2. Tại `check_fns` (`:5014`) và `check_project_run` (`:5890`), khi `param.ref_mut` đúng thì `map.insert(st.inouts, clone(param.name), true)`. Không đẩy `inout` vào `st.borrowed` vì `ensure_not_borrowed` cấm gán.
  3. Tại `check_return` (`:4688`), trước `apply_move`: lấy `place = place_probe(value.st, value_id)`. Nếu `len(place) > 0 && map.has(value.st.inouts, place_root(clone(place)))`, báo `E2003` cho `return` chính tham số `inout` (và mọi field kiểu move của nó; nếu cho phép `return a.n` khi `a.n` là `int` thì chỉ chặn khi `place == root` hoặc `is_move_ty(..., value.ty)`).
  4. Tại `apply_move` (`:1647-1663`): nếu `map.has(st.inouts, place_root(clone(place)))`, báo `E2003` (hoặc `E2004` theo `docs/borrow-check.md` §7.4 — cần khớp một mã duy nhất trong `specs/language.md` §4.1 và `specs/errors.md`, gợi ý giữ `E2003` cho đúng `specs/language.md` §4.1) và gợi ý `clone(...)`.
  5. Khi `let a = ...` shadow tên tham số `inout` trong `check_let`, `check_for`, `check_if_let`, `bind_match_name`, `check_parallel`: xoá `name` khỏi `inouts` trong scope mới (và lưu `inouts` trong `Snap` để khôi phục khi ra khỏi nhánh/lambda).
  - **Rủi ro & ngữ nghĩa phải giữ**: gán vào tham số `inout` (`a = v`, `a.f = v`, `list.push(a, v)`, truyền tiếp `inout a`) và đọc không move (`len(a)`, `clone(a)`, đọc field copy `let n = a.n`) phải giữ nguyên hợp lệ. Dòng lỗi (`with_pos`/`at_expr`), checkpoint huỷ, tràn số `E4005`, capability và tính tất định của codegen không bị ảnh hưởng.
- **Cách kiểm chứng**:
  - Thêm ca âm tính trong `checks/negative/`: `fn f(inout r: Box) -> Box { return r }`, `fn f(inout r: Box) -> int { let x = r; return x.n }`, `fn f(inout r: Box) -> list<Box> { return [r] }`, `fn f(inout n: int) -> int { return n }` → đều báo `E2003` ở `flow check`.
  - Thêm ca dương tính: `fn f(inout r: Box) -> Box { return clone(r) }` và `let r = Box { ... }` shadow `inout r` → `flow check` + `flow build` xanh.
  - Chạy `flow-tools suite`, `flow-tools checker-parity`, `flow-tools selfhost-cli`.

---

## 2. Gọi `ensure_alive` trong `apply_move` để chặn move trùng place trong cùng lời gọi

- **Mức**: cao
- **Bằng chứng**:
  - `compiler-v3/compiler/checker.flow:3022-3071` (`check_call`) chạy `check_expr` cho toàn bộ `args` ở vòng 1 trước khi gọi `apply_move` ở vòng 2 (`:3082`, `:3392`, `:3430`):
    ```flow
    if !want_inout && !starts(clone(param_ty), "&") && !(!want_res && starts(clone(arg_types[i]), "result<")) {
        current = apply_move(current, arg.value, arg_types[i])?
    }
    ```
  - `compiler-v3/compiler/checker.flow:1647-1663` (`apply_move`) không gọi `ensure_alive` trước `mark_place`:
    ```flow
    var next = st
    let line = next.exprs[id].line
    if marks_try(next, place_root(clone(place))) {
        map.insert(next.try_moved, clone(place), line)
    }
    next.moved = mark_place(next.moved, place, line)
    return ok(next)
    ```
  - `compiler-v3/compiler/checker.flow:4345-4347` (`check_let`) và `4422-4429` (`check_assign`) đang gọi `revive_place` **trước** `apply_move`.
- **Vì sao là vấn đề**:
  - Khi truyền cùng một record (hoặc hai place chồng nhau) cho hai tham số owned — `f(r, r)`, `f(r, r.items)`, `f(r.items, r)` — vòng 1 thấy `r` còn sống ở cả hai đối số, còn vòng 2 gọi `apply_move` hai lần và ghi đè `moved["r"]` mà không kiểm tra `ensure_alive`. Kết quả: `flow check` sạch, `rustc` từ chối với `E0382` (`E5003`).
  - Lỗi tương tự xảy ra ở: (a) constructor enum `Pair.Both(r, r)` (`:3430`); (b) `f(r, take(r))` khi cả `f` và `take` nhận owned (`take(r)` move `r` ở vòng 1 nhưng vòng 2 gọi `apply_move` cho arg 0 không kiểm `ensure_alive`); (c) `pair(res, res)` với `res: result<int, error>` tự unwrap hai lần ở dòng `:3082` hoặc `:3382`.
  - Chi phí bổ sung: chưa đo (`blocked_line` trả `0` ngay trong O(1) khi `map.len(st.moved) == 0`).
- **Đề xuất**:
  1. Trong `apply_move` (`checker.flow:1647-1663`), sau kiểm tra `is_move_ty` và `enters_borrowed`, gọi `var next = ensure_alive(st, clone(place), st.exprs[id].line)?` trước khi `mark_place`. (Giữ `check_expr` toàn bộ `args` ở vòng 1; **không** dời `apply_move` lên vòng 1.)
  2. Đảo thứ tự trong `check_let` (`:4344-4348`): gọi `apply_move(next, value_id, clone(value.ty))?` trước khi `map.insert(next.env, name, final_ty)` và `revive_place(next.moved, clone(name))`, để `let x = x` (shadow chính mình) move `x` cũ rồi làm biến mới `x` sống, không đánh dấu biến mới đã move.
  3. Tương tự trong `check_assign` (`:4421-4429`): `apply_move` RHS trước rồi mới `revive_place` cho LHS (chỉ khi `op == "="` và đường dẫn không qua index; xem thêm mục 3).
  - **Rủi ro & ngữ nghĩa phải giữ**:
    - Bắt buộc giữ nguyên `tests/suite/function/arg-order/main.flow` (`specs/language.md` §4.2): `add(g, "a" + show(g))` với `add` nhận owned `g` và `show` nhận `borrow` `&g` vẫn phải xanh. Vì vòng 1 kiểm `show(g)` không move `g`, đến vòng 2 `apply_move` chỉ gọi cho arg 0 (`g`) khi `g` vẫn còn sống, nên ca này giữ nguyên hợp lệ.
    - Giữ vị trí dòng lỗi `at_expr` (chỉ đúng đối số thứ hai bị dùng lại). Không ảnh hưởng checkpoint huỷ, `E4005`, capability hay tính tất định codegen.
- **Cách kiểm chứng**:
  - Ca âm tính: `f(r, r)`, `f(r, r.items)`, `f(r.items, r)`, `f(r, take(r))`, `Pair.Both(r, r)`, `pair(res, res)` (với `res: result<int, error>`) → tất cả báo `E2004`.
  - Ca dương tính: `tests/suite/function/arg-order`, `let x = x` (với `x: list<int>`), `x = x` → check và build xanh.
  - Chạy `flow-tools suite`, `flow-tools checker-parity`, `flow-tools selfhost-cli`.

---

## 3. Kiểm `ensure_alive` và hợp lệ field/index của vế trái trong `check_assign`

- **Mức**: cao
- **Bằng chứng**:
  - `compiler-v3/compiler/checker.flow:4351-4382` (`check_assign`):
    ```flow
    var place_ty = "unknown"
    if let ty = base_ty {
        place_ty = ty
        for step in place.steps {
            place_ty = match step {
                PlaceStep.Field(name) => field_ty(index_st.records, place_ty, name),
                PlaceStep.Index(_) => list_elem(place_ty)?,
            }
        }
    }
    ```
  - Toàn bộ `check_assign` (`:4351-4430`) không gọi `ensure_alive` lần nào cho `place` trước khi gán hoặc sau khi tính RHS.
- **Vì sao là vấn đề**:
  - Trái trực tiếp `specs/language.md` §4 ("place phải còn sống (E2004)... `v.items[0] = …` sau khi move `v.items` là E2004") và `specs/types.md` §4 ("Ghi vào place đã move là E2004, kể cả khi ghi qua index (`v.items[0] = …`) hay ghi vào field của một field đã move (`e.p.x = …` khi `e.p` đã move)").
  - Ba ca move đều lọt qua `flow check` rồi `rustc` báo `E0382` (`E5003`):
    1. Ghi qua index sau move container/tổ tiên: `let xs = h.items; h.items[0] = 1` hoặc `let b = xs; xs[0] = 1` hoặc `h.items[0] = take(h.items)`.
    2. Ghi field con sau khi move tổ tiên: `let p = e.p; e.p.x = 1` hoặc `let e2 = e; e.p.x = 1` (`rustc` cấm gán vào phần con của giá trị đã move).
    3. Gán ghép `+=`/`-=` trên place đã move: `let r2 = r; r.n += 1`.
  - Ngoài ra, vòng lặp tính `place_ty` (`:4376-4382`) không kiểm `record_known`/`field_impossible`/`enum_names`/`error` (E2009) và không kiểm `starts(place_ty, "list<")` cho `PlaceStep.Index` (E2003): `field_ty` và `list_elem` trả `"unknown"` nên `var r = R { a: 1 }; r.nope = 2` và `var x = 1; x[0] = 2` đều qua check sạch rồi `rustc` báo `E0609`/`E0608` (`E5003`).
  - Chi phí bổ sung: chưa đo.
- **Đề xuất**:
  1. Viết helper `ancestor_blocked_line(borrow st: St, place: string) -> int` chỉ kiểm `key == place || starts(place, key + ".")` (tổ tiên hoặc chính nó — **không** kiểm hậu duệ `starts(key, place + ".")`, để gán lại `r = new_r` hoặc `r.a = new_a` sau khi chỉ move `r.b` vẫn hợp lệ).
  2. Trong `check_assign`:
     - Khi duyệt `place.steps`, kiểm từng bước giống `check_path`/`check_index`:
       - `PlaceStep.Field(name)`: chặn `error`, `enum_names`, `field_impossible`, và `field_ty == "unknown" && record_known(...)` → `E2009`.
       - `PlaceStep.Index(_)`: chặn `!starts(place_ty, "list<") && place_ty != "unknown"` → `E2003`.
     - Tính `prefix` = phần đường dẫn trước `PlaceStep.Index` đầu tiên (bằng `place_key` nếu không có index) và `has_index`:
       - Nếu `has_index` hoặc `op != "="`: sau khi tính chỉ số và `apply_move` RHS, gọi `ensure_alive(next, prefix, line)?` (bắt cả `h.items[0] = 1` sau move `h.items`, `h.items[0] = take(h.items)`, `r.n += 1` sau move `r`).
       - Nếu `!has_index && op == "="`: với mọi tiền tố tổ tiên nghiêm ngặt của `key` (ví dụ `key = "e.p.x"` thì kiểm `"e"` và `"e.p"`, hoặc gọi `ancestor_blocked_line` trên tiền tố cha `"e.p"`), nếu `> 0` thì báo `E2004`. Chỉ sau khi hợp lệ mới gọi `revive_place(next.moved, key)` (sau `apply_move` RHS).
  - **Rủi ro & ngữ nghĩa phải giữ**:
    - Phải giữ hợp lệ: gán lại toàn biến đã move (`let y = x; x = [1]`), gán lại đúng field đã move (`let y = r.a; r.a = [1]`), và gán lại toàn record sau partial move (`let y = r.a; r = R { a: [1], b: 2 }`).
    - Không đổi vị trí dòng lỗi (`check_stmt` gắn dòng câu gán; sai kiểu RHS vẫn dùng `at_expr`), không đổi codegen hay hành vi runtime.
- **Cách kiểm chứng**:
  - Ca âm tính: `h.items[0] = 1` sau move `h.items`; `xs[0] = 1` sau move `xs`; `e.p.x = 1` sau move `e.p`; `r.n += 1` sau move `r`; `r.nope = 1` (E2009); `x[0] = 1` trên `x: int` (E2003).
  - Ca dương tính: `let y = r.a; r.a = [1]`, `let y = r.a; r = R { a: [1], b: 2 }`, `let y = r.a; r.b = 2`.
  - Chạy `flow-tools suite`, `flow-tools checker-parity`, `powershell -File bench/borrow/compare.ps1`.

---

## 4. Không tự unwrap/move đối số của `clone(r)` ở cả `checker.flow` và `codegen.flow`

- **Mức**: cao
- **Bằng chứng**:
  - `compiler-v3/compiler/checker.flow:3079-3086` (`check_call`):
    ```flow
    if !user_fn_call {
        var arg_check_index = 0
        for arg_ty in arg_types {
            if starts(clone(arg_ty), "result<") {
                let unwrapped = auto_unwrap(ExprResult { ty: clone(arg_ty), st: current }, args[arg_check_index].value, "đối số " + str(arg_check_index + 1) + " của '" + clone(name) + "'")?
                current = unwrapped.st
            }
            arg_check_index += 1
        }
    }
    ```
  - `compiler-v3/compiler/codegen.flow:2029-2039` (`emit_operand`):
    ```flow
    if key != "" && !root_is_result(current, key) {
        let value = emit_place_expr(current, id)?
        if !starts(value.ty, "result<") && !ends(value.text, ".clone().to_flow()") {
            return ok(ArgText { lets: "", text: value.text, ty: value.ty, place: true, g: value.g })
        }
        current = value.g
    }
    let value = unwrap_value(emit_expr(current, id)?)?
    ```
  - `compiler-v3/compiler/codegen.flow:3557-3563` (`emit_call`, nhánh `"clone"`):
    ```flow
    if name == "clone" {
        if !first_place {
            return ok(EE { text: rendered[0], ty: first_ty, g: current })
        }
        return ok(EE { text: "(" + rendered[0] + ").clone()", ty: first_ty, g: current })
    }
    ```
- **Vì sao là vấn đề**:
  - Trái `specs/types.md` §4 ("`clone(x)` là borrow + copy tường minh, không move") và `specs/language.md` §4.4 ("mọi chỗ dùng tham số `result<…>` trừ `clone(r)`, là move").
  - Khi `r: result<int, error>` (hoặc `result<Box, error>`), viết `let a = clone(r)?; let b = clone(r)?`:
    1. Trong `checker.flow:3079`, vì `clone` là builtin (`!user_fn_call`), vòng lặp gọi `auto_unwrap` lên đối số `r`, làm `apply_move` đánh dấu `r` đã move ⇒ câu thứ hai báo `E2004` oan. Ngoài ra `let r2: result<int, error> = clone(r)` trong hàm không trả `result` bị báo `E2003` oan vì `auto_unwrap` đòi đường trả lỗi.
    2. Trong `codegen.flow:2032`, `emit_operand` thấy `root_is_result(current, "r") == true` nên nhảy qua nhánh place xuống `unwrap_value(emit_expr(...))`, phát `r?` với `place = false` và `ty = T`; rồi nhánh `name == "clone"` thấy `!first_place` nên trả nguyên `r?` (không có `.clone()`, move hẳn `r`!). Vì vậy nếu chỉ sửa `checker.flow` mà bỏ qua `codegen.flow`, `clone(r)?` sẽ qua `check` rồi `rustc` báo `E0382` (`E5003`).
  - Hiệu năng: không đo (không thêm vòng duyệt hay cấp phát đáng kể).
- **Đề xuất**:
  1. Trong `compiler-v3/compiler/checker.flow:3079`: đổi điều kiện thành `if !user_fn_call && name != "clone"`. Giữ kiểm `clone_ty_basic` ở `:3133` bằng `clone(arg_types[0])` (hàm `clone_ty_basic` ở `:1844` đã xử lý `result<T, error>` bằng cách kiểm payload `T`, vì `FlowError` có `Clone`). Khi đó `clone(r)` có kiểu `result<T, error>`, không move `r`; `clone(r)?` chỉ unwrap bản sao (không phải place nên `apply_move` trong `check_try_expr` không move `r`).
  2. Trong `compiler-v3/compiler/codegen.flow`:
     - Ở `arg_modes` (`:1898`), với `name == "clone"` dùng mode riêng (ví dụ `"clone"` hoặc `"refres"` khi đối số có kiểu `result<...>`) thay vì `"ref"`.
     - Ở `emit_args` (`:2158`), với mode `"clone"`: nếu `key != ""` và không đi qua `r.f` (tức bản thân biểu thức là place có thể là `result`, không cần unwrap gốc như `r?.f`), gọi `emit_place_expr` và giữ `place = true`, `ty = value.ty` (nguyên `result<...>`); nếu không phải place (giá trị tạm) thì gọi `emit_expr` **không** qua `unwrap_value` (`place = false`).
     - Nhánh `name == "clone"` (`:3557`) phát `(r).clone()` với `ty = "result<T,error>"`; `emit_try` bên ngoài cho `clone(r)?` sẽ phát `(r).clone()?` với `ty = T`.
  - **Rủi ro & ngữ nghĩa phải giữ**:
    - `clone(r.f)` (với `r: result<Rec, error>`) vẫn phải unwrap `r` thành `r?.f` và move `r` như spec §5 (`check_result_path` ở `checker.flow:2029` đã tự move `r` ngay trong `check_expr`, và `path_text` ở `codegen.flow:986` sinh `r?.f`).
    - `clone(f())` khi `f()` trả `result<T, error>`: nếu gán vào `let x = clone(f())` (không khai `result`), `emit_let` và `check_let` vẫn tự unwrap `result` như mọi biểu thức `result` khác.
    - `clone(r)` cho `r: result<WsConn, error>` vẫn phải báo `E2003` (vì `clone_ty_basic` kiểm payload `WsConn`).
    - Codegen giữ nguyên deterministic; cần kiểm `tests/golden-v3/` nếu có file nào gọi `clone(expr_result)`.
- **Cách kiểm chứng**:
  - Ca dương tính: `let r: result<int, error> = ok(1); let a = clone(r)?; let b = clone(r)?` và `fn copy_res(r: result<int, error>) -> result<int, error> { return clone(r) }` → `flow check` + `flow build` + chạy đúng.
  - Ca âm tính: `clone(r)` với `r: result<WsConn, error>` → `E2003`; `let x = clone(r.a); let y = r?` → `E2004` (vì `r.a` unwrap `r`).
  - Chạy `flow-tools suite`, `flow-tools golden`, `flow-tools selfhost-cli`.

---

## 5. Áp dụng `multi_path_arg_moves` cho tham số trần trong suy luận `borrow` (`load.flow`)

- **Mức**: cao
- **Bằng chứng**:
  - `compiler-v3/compiler/load.flow:1037-1057` (`scan_call`):
    ```flow
    fn scan_call(...) -> list<string> {
        let old_in_move = !borrow_safe_builtin(str.join(clone(callee), "."))
        ...
        var arg_in_move = old_in_move
        let wraps_body = len(callee) == 1 && str.ends_with(clone(callee[0]), "__contract_body")
        if pp.root != "" && (len(pp.fields) > 0 || wraps_body) {
            arg_in_move = multi_path_arg_moves(clone(callee), args, arg_idx, ctx, sigs)
        }
        state = scan_expr(program, arg_val, params, arg_in_move, ctx, sigs, state)
    ```
  - `compiler-v3/compiler/load.flow:851-859`: `borrow_safe_builtin` chỉ gồm 10 tên 1-segment (`print`, `str`, `len`, `clone`, `int`, `float`, `bool`, `string`, `none`, `fail`), không có `map.len`, `map.get`, `map.has`, `map.keys`, `bytes.len`, `list.contains`, hay hàm người dùng.
  - `compiler-v3/compiler/load.flow:1029-1035` (`multi_path_arg_moves`):
    ```flow
    if len(callee) >= 1 && is_api_module(ctx, clone(callee[0])) {
        return false
    }
    return true
    ```
- **Vì sao là vấn đề**:
  - Trái `specs/language.md` §4.4 ("Compiler tự đổi tham số thành `borrow` khi thân hàm không move nó... suy luận lặp tới khi ổn định nên đúng qua cả chuỗi hàm gọi nhau").
  - Do điều kiện `len(pp.fields) > 0 || wraps_body` ở dòng `:1052`, truyền **field** của tham số (`w.m`) vào `map.len(w.m)` hoặc vào hàm chỉ đọc `reader(w.box)` thì được suy ra `borrow`, nhưng truyền **cả tham số** (`map.len(m)` hoặc `reader(box)`) lại rơi về `old_in_move = true`!
  - Hệ quả: `fn n(m: map<string, int>) -> int { return map.len(m) }` và `fn outer(b: Box) -> int { return inner(b) }` (khi `inner` chỉ đọc `b`) đều bị hạ xuống owned thay vì `borrow`, khiến nơi gọi `n(m); n(m)` hay `outer(b); outer(b)` báo `E2004` oan — và sinh thêm `clone(...)` thừa trong code người dùng.
  - Chi phí thời gian check: chưa đo (điểm bất động vẫn đơn điệu `true -> false` nên luôn hội tụ; cần đo lại `perf-check` vì nhiều hàm giữ `borrow` hơn có thể tăng nhẹ số vòng lặp điểm bất động).
- **Đề xuất**:
  1. Đổi `compiler-v3/compiler/load.flow:1052` thành `if pp.root != ""` (bỏ `len(pp.fields) > 0 || wraps_body`) để mọi đối số là tham số trần hoặc field tham số đều đi qua `multi_path_arg_moves`.
  2. Siết chặt `multi_path_arg_moves` (`load.flow:1005-1035`) trước khi mở rộng cho tham số trần, để không suy ra `borrow` sai cho API nhận owned/mut hoặc biến hàm cục bộ:
     - **Biến cục bộ shadow tên hàm**: nếu `len(callee) == 1` và `callee[0]` là biến cục bộ (có trong `locals` của hàm đang quét, không phải hàm top-level), phải trả `true` (biến `fn(T)->U` luôn nhận owned) thay vì tra `sigs[callee[0]]`.
     - **API dựng sẵn nhận `pass != "ref"`**: thay vì trả `false` cho mọi `is_api_module` ở dòng `:1031`, tra bảng `api_specs` (đã có sẵn trong `api_table.api_specs()`): nếu tìm thấy `spec` và tham số tương ứng có `pass == "value"` hoặc `pass == "mut"` thì trả `true` (đóng các ca thật trong `api_table.flow`: `json.set` tham số `new_value`, `pg.transaction` tham số `state`, `web.loop` tham số `state`, `bytes.push*`/`list.pop`/`list.truncate`/`map.remove` tham số 0). Với các API ngoài `api_specs`, xử lý tường minh `list.push` (arg 0 mut + arg `value` move), `map.insert` (arg 0 mut + arg `value` move), `shared.set` (arg `value` move), `shared.update`/`shared.read` (arg `arg` move nếu callback nhận owned).
  - **Rủi ro & ngữ nghĩa phải giữ**:
    - Đổi nhiều hàm sang `borrow` sẽ đổi chữ ký Rust (`T` → `&T`) ở cả `tests/golden-v3/` và mã tự sinh của `compiler-v3`: cần cập nhật golden trong cùng commit và kiểm `selfhost-cli` (fixed-point tất định) + `perf-check`.
    - Hàm dùng như giá trị `fn(T)->U` (`fn_values`) đã khởi tạo `init_borrow = false` ở `finalize` (`:659`) nên không bị đổi chữ ký.
    - Tham số `result<...>` vẫn bị `result_param` (`load.flow:978`) đánh dấu move ở mọi nơi dùng trừ `clone(r)`, giữ đúng `specs/language.md` §4.4.
- **Cách kiểm chứng**:
  - Ca dương tính:
    - `fn count(m: map<string, int>) -> int { return map.len(m) }` → gọi `count(m)` hai lần không `E2004`.
    - `fn inner(b: Box) -> int { return b.n }; fn outer(b: Box) -> int { return inner(b) }` → gọi `outer(b)` hai lần không `E2004`.
  - Ca âm tính: `fn f(j: JsonValue, v: JsonValue) -> result<JsonValue, error> { return json.set(j, "a", v) }` → `v` phải là owned (dùng lại `v` ở nơi gọi → `E2004`, không để `rustc` lỗi).
  - Chạy `flow-tools suite`, `flow-tools golden`, `flow-tools selfhost-cli`, `flow-tools perf-check`.

---

## 6. Sửa theo dõi `moved` trong vòng lặp (`loop_state_skip`, `check_while`, `check_for`)

- **Mức**: vừa
- **Bằng chứng**:
  - `compiler-v3/compiler/checker.flow:1506-1515` (`loop_state_skip`):
    ```flow
    let grew = map.len(first.moved) != map.len(snap.moved)
    if !grew {
        var unchanged = first
        unchanged.env = clone(snap.env)
        unchanged.muts = clone(snap.muts)
        unchanged.borrowed = clone(snap.borrowed)
        unchanged.loops = outer_loops
        return ok(unchanged)
    }
    ```
  - `compiler-v3/compiler/checker.flow:4512-4518` (`check_while`): kiểm `cond` một lần trước `loop_state`, không kiểm lại `cond` với trạng thái sau lượt 1 thân vòng.
  - `compiler-v3/compiler/checker.flow:4532` (`check_for`) và `1460-1466` (`blocked_line`):
    ```flow
    // checker.flow:4532
    map.insert(current.moved, clone(name), 0)
    ```
    ```flow
    // checker.flow:1460-1466
    for key in map.keys(st.moved) {
        let hit = key == place || starts(clone(key), place + ".") || starts(clone(place), clone(key) + ".")
        if hit {
            if let line = map.get(st.moved, clone(key)) {
                return line
            }
        }
    }
    ```
- **Vì sao là vấn đề**:
  - Ba lỗi tách biệt trong move-check vòng lặp khiến chương trình sai qua `flow check` rồi `rustc` từ chối `E0382` (`E5003`), trái `docs/borrow-check.md` §3:
    1. **`loop_state_skip` so `map.len`**: nếu `a` đã bị move trước vòng (`len = 1`), trong vòng gán lại `a = new_a` (revive) đồng thời move `b` (`len` vẫn là `1`), `grew` thành `false`. Hệ quả kép: bỏ lượt 2 nên không bắt `b` bị move lặp lại ở vòng sau; đồng thời trả `first.moved` mà không `merge_moved(snap.moved, ...)`, làm `a` được coi là còn sống sau vòng dù vòng có thể chạy 0 lần.
    2. **`check_while` bỏ qua `cond` ở lượt 2**: `while len(xs) > 0 { let y = xs }` (đọc `xs` ở điều kiện, move `xs` trong thân) không kiểm lại `cond` sau lượt 1 nên qua `check` sạch rồi `rustc` báo `E0382`.
    3. **`check_for` chèn `name -> 0`**:
       - Nếu biến ngoài cùng tên `item` đã bị partial move (`moved["item.items"] = 3`), `map.insert(moved, "item", 0)` đặt `"item"` đứng **trước** `"item.items"` trong `BTreeMap`. Sau vòng `for`, `blocked_line` gặp `"item"` trước và trả `0`, vô hiệu hoá hoàn toàn dấu move của `"item.items"`.
       - Nếu biến ngoài `item` đã move toàn biến, `map.insert(..., "item", 0)` ghi đè và không khôi phục sau vòng `for` → dùng lại `item` sau vòng lọt qua check.
       - Mục rác `name -> 0` còn nằm lại trong `st.moved` đến hết hàm, làm đường nhanh `if map.len(st.moved) == 0` ở `blocked_line` (`:1456`) mất tác dụng cho mọi câu lệnh sau vòng `for` đầu tiên (mức tác động tốc độ: chưa đo).
- **Đề xuất**:
  1. Viết `moved_has_new(borrow before: map<string, int>, borrow after: map<string, int>) -> bool`: trả `true` nếu tồn tại khoá trong `after` không có trong `before` (chỉ kiểm khi có move mới, vẫn tránh `2^độ sâu` khi vòng không move gì). Kể cả khi `!has_new`, **luôn** đặt `unchanged.moved = merge_moved(snap.moved, unchanged.moved)` để không mất dấu move trước vòng khi vòng có thể chạy 0 lần.
  2. Thêm tham số `cond: int` (hoặc hàm `while_loop_state(st, cond, body)`) để lượt 2 của `check_while` kiểm lại `cond` bằng trạng thái sau lượt 1 trước khi chạy `check_block(second_in, body)` (với `for`/`every` truyền `cond = -1`).
  3. Trong `check_for` (`:4520-4544`):
     - Trước vòng lặp, trích các mục có `place_root(key) == name` trong `current.moved` vào `saved_name_moved`.
     - Dùng `current.moved = revive_place(current.moved, clone(name))` thay cho `map.insert(current.moved, clone(name), 0)`.
     - Sau `loop_state_skip`, bỏ mọi dấu move của biến vòng lặp cục bộ `name` (`revive_place(out.moved, clone(name))`) rồi hợp lại `saved_name_moved` (và gọi `forget_local_move` cho `out.try_moved` tương tự `check_match:2696`), để không rò trạng thái biến vòng lặp và giữ nguyên dấu move của biến ngoài bị shadow.
  - **Rủi ro & ngữ nghĩa phải giữ**:
    - `for decl in a { ... }` rồi `for decl in b { ... }` vẫn xanh (không còn dấu move của `decl` rò ra ngoài vòng đầu).
    - Không chạy lượt 2 khi `moved_has_new == false` (nhất là vòng lồng sâu không move gì) để giữ tuyến tính trong `perf-check`.
    - Không đổi codegen hay hành vi runtime (`tick()`, dòng lỗi, `E4005`, capability).
- **Cách kiểm chứng**:
  - Ca âm tính:
    - `var a = [1]; var b = [2]; let t = a; while i < 2 { a = [3]; let u = b; i += 1 }` → `E2004` cho `b` (và dùng `a` sau vòng → `E2004`).
    - `while len(xs) > 0 { let y = xs }` → `E2004`.
    - `let item = Box { items: [1] }; let t = item.items; for item in [1, 2] { print(str(item)) }; print(str(len(item.items)))` → `E2004`.
  - Ca dương tính: `for decl in a { let t = decl }` nối tiếp `for decl in b { print(str(decl.n)) }` → xanh.
  - Chạy `flow-tools suite`, `flow-tools checker-parity`, `flow-tools perf-check`.
