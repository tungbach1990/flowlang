# Rà soát tối ưu codegen biểu thức (`compiler-v3/compiler/codegen.flow`)

Phạm vi: codegen biểu thức trong `compiler-v3/compiler/codegen.flow` (clone thừa ở enum/match/đối số/last-use, chuỗi hằng, index, toán tử) và đường đưa `tree` (13,7×), `string-build` (1,33×) về ≤ 1,10× so với `rustc -O`.

---

## 1. Mượn scrutinee khi `match` enum (`match &scrut`) và suy luận `borrow` cho tham số enum chỉ đọc — mức: cao

**Bằng chứng:**

- `compiler-v3/compiler/codegen.flow:1563-1570`:
```flow
    if arms_compare_only(arms) {
        let operand = emit_operand(scrut_value.g, scrutinee)?
        scrut_value = EE { text: operand.text, ty: operand.ty, g: operand.g }
    } else {
        scrut_value = unwrap_value(emit_expr(scrut_value.g, scrutinee)?)?
    }
```
- `compiler-v3/compiler/codegen.flow:938` (`type_clone` trả `true` cho mọi enum) và `compiler-v3/compiler/load.flow:1238-1244`:
```flow
    if map.get(enum_names, clone(ty)) != none() {
        return false
    }
```
- Hệ quả thấy ngay ở `tests/golden-v3/enums.rs:25`: `return match t.clone() { ... }`.

**Vì sao là vấn đề:**

- Trong `tests/suite/perf/tree/main.flow:15-20`, `eval(t: Tree)` không được suy luận `borrow` (do `load.flow:1242` loại enum) nên nơi gọi `eval(tree)` (dòng 27) phát `eval(tree.clone())` — chép sâu cả cây 65.535 nút.
- Bên trong `eval`, `emit_match` gọi `emit_expr(t)` → `emit_path` thấy `type_clone` là `true` → phát `match t.clone()`. Ở độ sâu 15, mỗi nút trong chép lại toàn bộ cây con của nó: tổng khoảng ~1,1 triệu lần `Box::new`/giải phóng mỗi vòng (120 vòng ≈ 130 triệu cấp phát, độ phức tạp O(N log N) thay vì O(N); cây lệch thành O(N²)), là nguyên nhân trực tiếp kéo `tree` lên 13,7×.
- Cùng mẫu này xảy ra ở `match node.kind` khắp `compiler-v3` (chép cả `ExprKind`/`StmtKind` kể cả khi rơi vào nhánh `_ =>`) và hàm đệ quy `ty_same(left: Ty, right: Ty)` trong `compiler-v3/compiler/checker.flow:255`. Mức giảm thời gian trên `flowc`: chưa đo.

**Đề xuất cụ thể:**

1. Thêm bảng `enum_field_tys: map<string, string>` vào `G` (dạng `"Enum.Variant" -> "ty0;ty1"`, dựng một lần trong `emit_project` giống `enum_text_map` tại `codegen.flow:674`).
2. Trong `emit_match` (`codegen.flow:1561`): khi `scrutinee` là place kiểu enum (`emit_operand` cho `place == true` và `map.has(g.enum_names, ty)`), phát `match scrut` nếu `is_borrow_param(g, scrutinee)` ngược lại `match &scrut`.
3. Ở từng nhánh `Pattern.Variant(enum_name, variant, bindings)` khi match theo tham chiếu:
   - Field `Copy` (`as_copy_ty(fty)`): phát `let b = *b;` và `bind_local(current, b, fty)`.
   - Field tự tham chiếu (`Box<Enum>`, tra `enum_boxed`): nếu thân nhánh chỉ đọc `b` (không trả, không đưa vào record/list/enum, chỉ truyền vào chỗ `ref`), phát `let b = &**b;` và `bind_ref(current, b, fty)`; ngược lại phát `let b = (**b).clone();` và `bind_local(current, b, fty)`.
   - Field không `Copy` khác (`string`, `list`, `record`, enum khác): chỉ đọc thì `bind_ref(current, b, fty)` (không clone); cần owned thì `let b = b.clone();` và `bind_local`.
   - Với `eval(t: &Tree)`, mã sinh ra thành `match t { Tree::Leaf { value: v } => { let v = *v; v }, Tree::Node { val: v, left: l, right: r } => { let v = *v; let l = &**l; let r = &**r; ... eval(l) ... eval(r) ... } }` — 0 `.clone()`.
4. Mở rộng `borrowable_ty` trong `compiler-v3/compiler/load.flow:1242` cho enum; đồng thời sửa `scan_arms` (`load.flow:1126`) để nếu nhánh `match` lấy binding của tham số enum vào vị trí move/owned (`return`, `Tree.Node`, hàm không borrow) thì đánh dấu tham số đó không borrow.
5. **Lưu ý cho mục tiêu `tree` ≤ 1,10×:** xoá ~1,1 triệu clone/vòng giải quyết phần lớn 13,7×, nhưng `tree` vẫn gọi `build` + `eval` 15,7 triệu lần nên còn trả phí `flow_core::runtime::enter()` (chung vấn đề với `calls` 3,3×) và `__FLOW_LINE` trong `build`/`eval`. Tỉ lệ còn lại sau khi bỏ clone: chưa đo.

**Rủi ro và ngữ nghĩa phải giữ:**

- `specs/language.md` §4.1b hiện ghi suy luận borrow áp cho record/container "trừ enum": theo luật 1 của `AGENTS.md`, phải sửa `specs/language.md` §4.1b trước khi đổi `load.flow`.
- Ngữ nghĩa value của enum không đổi: `eval(tree); eval(tree)` vẫn hợp lệ, không phát sinh `E2004`/`E2016` (`checker.flow` chỉ áp `E2016` cho `is_move_ty`).
- Hàm dùng như giá trị `fn(Enum) -> U` đã được `fn_values` trong `load.flow:1345` chặn đổi chữ ký, phải giữ nguyên.
- Giữ codegen tất định (`BTreeMap`, thứ tự duyệt AST cũ), không đụng checkpoint `enter()`/`tick()`, `E4005` và capability.

**Cách kiểm chứng:**

- Đo lại `tests/suite/perf/tree` (`--release` vs `rustc -O`) và `flow emit tests/suite/perf/tree/main.flow` kiểm tra 0 `.clone()`.
- Chạy `flow-tools golden` (kiểm tra `tests/golden-v3/enums.rs` giảm từ 1 xuống 0 `.clone()`, và `clones.txt` của `bootstrap/flowc/main.rs`), `flow-tools suite`, `flow-tools bootstrap-check`.

---

## 2. Move ở lần dùng cuối (last-use move) cho kiểu `type_clone` (`enum`, `string`, `option<...>`) — mức: cao

**Bằng chứng:**

- `compiler-v3/compiler/codegen.flow:1010-1017` (`emit_path`):
```flow
        var text = parts[0]
        if map.get(g.inouts, parts[0]) != none() {
            text = "(*" + parts[0] + ")"
        }
        if type_clone(g.enum_names, ty) || keeps(g, parts[0], ty) {
            text = text + ".clone()"
        }
```
- `compiler-v3/compiler/codegen.flow:929-939` (`type_clone` luôn chèn `.clone()` cho `string`, `error`, `enum`, `option<scalar|string|enum>`).

**Vì sao là vấn đề:**

- Kể cả khi hàm đích thực sự cần owned (ví dụ dựng `Tree.Node(v, left, right)` từ biến cục bộ, `list.push(xs, s)`, `map.insert(m, k, v)`, `return t`, hoặc `eval(tree)` nếu giữ `enum` owned không đổi spec), `emit_path` vẫn luôn `.clone()`.
- Trong `tests/suite/perf/tree/main.flow:26-28`: `tree` khai trong vòng `while`, dùng đúng một lần ở `eval(tree)`, không nhắc lại ở `round += 1`, vẫn bị phát `eval(tree.clone())`. Trong `eval(t: Tree)`, `return match t` không dùng lại `t` trong arm nào, vẫn bị phát `match t.clone()`.
- Với `FlowString` nằm trên heap (> 14 byte), `.clone()` ở lần dùng cuối (vd `let s = ...; list.push(xs, s)`) làm một cặp `fetch_add` + `fetch_sub` atomic ngay trước khi drop biến gốc. Mức chậm thực tế trên `words`/`map-string`: chưa đo.

**Đề xuất cụ thể:**

1. Thực hiện thuần trong `compiler-v3/compiler/codegen.flow` (không đổi checker, không đổi ABI hàm, không cần sửa spec):
   - Thêm tập `dead_after: map<string, bool>` và `block_locals: map<string, bool>` vào `G`.
   - Trong `emit_each` (`codegen.flow:3746`): với mỗi câu lệnh `id` tại vị trí `index`, thu tập tên còn được nhắc trong `ids[index..len(ids)]` bằng `body_names` (đã có sẵn ở `codegen.flow:4815`). Một biến `x` thuộc `block_locals` (khai trong chính khối hiện tại, không phải biến khai ngoài vòng `while`/`for`/`every`, không thuộc `borrows`/`inouts`/`try_outer`) mà không có trong `used_later` và chỉ xuất hiện **đúng 1 lần** trong câu lệnh `id` (đếm bằng hàm quét nhẹ kiểu `expr_names`) được đánh dấu là `last_use`.
   - Khi `emit_path` (`codegen.flow:1014`, nhánh `len(parts) == 1`) hoặc `emit_match` (`codegen.flow:1566`, nhánh scrutinee là biến đơn `Path([x])` và `x` không xuất hiện trong `arm.body` nào) gặp `x` trong `last_use` và `!keeps(g, x, ty)`: bỏ `.clone()` (di chuyển thẳng `x`) và xoá `x` khỏi `last_use`.
2. Riêng ca `tests/suite/perf/tree/main.flow`: chỉ riêng tối ưu này đã xoá 100% `.clone()` ở cả `eval(tree)` lẫn `match t`, sinh ra Rust khớp cấu trúc `tests/suite/perf/tree/main.rs` mà không cần đổi `load.flow`. Khi kết hợp với mục 1, mục 1 lo đường đọc tái sử dụng nhiều lần (`eval(tree); eval(tree)`), còn mục 2 lo đường dựng/chuyển sở hữu (`Tree.Node(v, a, b)`, `list.push(xs, s)`, `return t`).

**Rủi ro và ngữ nghĩa phải giữ:**

- **Cấm** đưa biến khai ngoài vòng lặp (`while`/`for`/`every`) vào `last_use` bên trong thân vòng lặp (lần lặp sau sẽ bị rustc E0382).
- **Cấm** move khi `g.keep_outer` hoặc biến nằm trong `g.try_outer` (thân `try` là closure; move sẽ gây E0382 sau khối `try`), hoặc bên trong lambda / thân `parallel`.
- **Cấm** move nếu biến xuất hiện ≥ 2 lần trong cùng biểu thức (ví dụ `f(t, t)`, `t == t`, `match t { _ => t }`) — yêu cầu đếm số lần xuất hiện `== 1` đảm bảo điều này.
- Không đổi ngữ nghĩa value của `enum`/`string`, không ảnh hưởng thứ tự đánh giá, dòng lỗi, tràn số hay tính tất định.

**Cách kiểm chứng:**

- Thêm ca test dùng biến enum/string hai lần (`let a = t; let b = t`, `f(t, t)`, biến enum khai ngoài vòng `while` dùng trong vòng) và ca last-use (`tests/suite/perf/tree`).
- Chạy `flow-tools golden`, `flow-tools suite`, `flow-tools bootstrap-check`.

---

## 3. Bỏ dựng `FlowString::from_static(...)` cho hằng chuỗi ở ngữ cảnh `&str` và gộp `out += ...` liên tiếp — mức: cao

**Bằng chứng:**

- `compiler-v3/compiler/codegen.flow:956`:
```flow
        ExprKind.StrLit(text) => ok(EE { text: "flow_core::FlowString::from_static(\"" + escape_str(text) + "\")", ty: "string", g: g }),
```
- `compiler-v3/compiler/codegen.flow:4274-4276` (`emit_assign`):
```flow
        let target = place_text(g, clone(place), false)?
        let rhs = emit_operand(target.g, target_id)?
        return ok(append(rhs.g, indent(level) + target.text + ".push_str(&" + rhs.text + ");\n"))
```
- `compiler-v3/compiler/codegen.flow:1158-1164` (`concat_part` phải cắt chuỗi để lột ngược `from_static`):
```flow
        let literal = "flow_core::FlowString::from_static("
        if starts(text, literal) {
            return str.substring(text, len(literal), len(text) - 1)
        }
```
- `compiler-v3/compiler/codegen.flow:3429-3437`, `3505` (`str.split`, `str.contains`, `str.replace`, `map.get`), `2639` (`boundary_ref`), và mã sinh thực tế ở `tests/golden-v3/borrow_place.rs:36`:
```rust
mob.name.push_str(&flow_core::FlowString::from_static("*"));
```

**Vì sao là vấn đề:**

- Trong `tests/suite/perf/string-build/main.flow:31-32` (chạy 20 triệu vòng):
  ```flow
  out += parts[idx]
  out += ","
  ```
  phát thành `out.push_str(&parts[idx as usize]);` và `out.push_str(&flow_core::FlowString::from_static(","));`. Mỗi vòng tạo một tạm `FlowString(Repr::Static)` 16 byte, giải tham chiếu qua `Deref`/`as_str()` (3 nhánh `Repr`), rồi kiểm tra nhánh `Drop` của `FlowString`.
- Ngoài ra, `str.contains(out, "november_0,oscar_3")` phát `.contains(flow_core::FlowString::from_static("...").as_str())`; `map.get(m, "k")` phát `m.get(&flow_core::FlowString::from_static("k")).cloned()` dù `FlowString: Borrow<str>` (`crates/flow-core/src/flow_string_arc.rs:348`) nhận thẳng `&str`; so sánh `s == "a"` dựng `FlowString::from_static("a")` dù `FlowString: PartialEq<&str>` (`flow_string_arc.rs:413`).
- Hai lệnh `out += parts[idx]; out += ","` phát 2 lời gọi `FlowString::push_str` xuyên crate mỗi vòng (40 triệu lần). Vì `--release` tắt LTO (`docs/perf.md`) và `FlowString::push_str` không có `#[inline]` (`crates/flow-core/src/flow_string_arc.rs:212`), mỗi lệnh trả đủ chi phí gọi hàm + `match Repr` + `AtomicU32::load(Acquire)` trên `refs`. Mức đóng góp riêng của từng thành phần trong 1,33×: chưa đo.

**Đề xuất cụ thể:**

1. Thêm helper `str_lit_raw(borrow g: G, id: int) -> option<string>` trong `codegen.flow`: nếu `g.exprs[id].kind` là `ExprKind.StrLit(text)` thì trả `some("\"" + escape_str(text) + "\"")`.
2. Dùng `str_lit_raw` ở mọi chỗ chỉ cần `&str`:
   - `emit_assign` (`codegen.flow:4275`): nếu `str_lit_raw(g, target_id)` có giá trị `lit` thì phát `target.text + ".push_str(" + lit + ");\n"` (tránh `from_static` và `&`).
   - `emit_call` (`codegen.flow:3429-3437`, `3505`): dùng thẳng `lit` cho đối số pattern của `str.split`/`str.contains`/`str.replace` (bỏ `.as_str()`) và khoá của `map.get` (`m.get("k").cloned()`).
   - `emit_binary` (`codegen.flow:1230`): khi `is_compare(op)` trên `string` và một vế là `StrLit`, phát `(lhs.as_str() <op> "lit")` hoặc `("lit" <op> rhs.as_str())` — dùng được cho cả `==`/`!=`/`<`/`<=`/`>`/`>=` và cả `FlowString` lẫn `&FlowString`.
   - `boundary_ref` (`codegen.flow:2639`): khi `ty == "string"` và đối số là `StrLit`, truyền thẳng `"lit"`.
   - `concat_part` (`codegen.flow:1158`): dùng `str_lit_raw` thay vì cắt tiền tố chuỗi.
3. Gộp chuỗi `+=` liên tiếp trong `emit_each` (`codegen.flow:3746`): khi câu `i` và `i+1..k` đều là `place += rhs` trên cùng một `place` kiểu `string` không qua index (giống `emit_append` tại `codegen.flow:4295`), và các `rhs` sau không nhắc/đụng `place` và không gây lỗi ở dòng khác dòng đầu tiên (`!may_fail(g, rhs)`), gom thành một lệnh `place.push_all(&[&*parts[idx as usize], ","]);`.
4. **Phụ thuộc phía runtime để `string-build` chắc chắn ≤ 1,10×:** `FlowString::push_all` hiện ở `crates/flow-core/src/flow_string_arc.rs:246-259` gọi `self.reserve(...)` rồi lại lặp `self.push_str(part)` (vẫn kiểm `refs.load(Acquire)` 3 lần cho 2 đoạn), và `push_str` không `#[inline]`. Cần phối hợp sửa `push_all` chép thẳng vào `Block` vừa `reserve` (1 lần kiểm `refs`) và/hoặc gắn `#[inline]` cho fast-path của `push_str` trong `flow-core`.

**Rủi ro và ngữ nghĩa phải giữ:**

- Khi gộp `out += e1; out += e2`: chỉ gộp khi `e2` không thể panic (`!may_fail`) hoặc cùng dòng, để giữ chính xác `(dòng N)` nếu `parts[idx]` vượt biên `E4005`; và phải giữ điều kiện `!expr_mentions`/`!expr_touches` trên `out` (trường hợp `out += out` không được gộp).
- Giữ thứ tự đánh giá từ trái sang phải; không đổi hành vi UTF-8 hay codegen tất định.

**Cách kiểm chứng:**

- Đo `tests/suite/perf/string-build` (`--release` vs `rustc -O`) và `tools/bench/strings.flow`.
- Kiểm tra mã sinh ở `tests/golden-v3/borrow_place.rs` (`push_str("*")`), chạy `flow-tools golden`, `flow-tools suite`.

---

## 4. Thu hẹp `may_fail` theo kiểu/hằng số và bỏ kiểm tràn số cho biến đếm vòng lặp có chặn trên — mức: cao

**Bằng chứng:**

- `compiler-v3/compiler/codegen.flow:3899-3915`:
```flow
    let own = match g.exprs[id].kind {
        ExprKind.Call(callee, _) => !cannot_fail(g, join_path(callee)),
        ExprKind.Binary(op, _, _) => op == "+" || op == "-" || op == "*" || op == "/" || op == "%" || op == "<<" || op == ">>",
        ExprKind.Unary(op, inner) => op == "-" && !is_number_lit(g, inner),
        ExprKind.Index(_, _) => true,
        ExprKind.TryExpr(_) => true,
        _ => false,
    }
```
- Mã sinh thực tế ở `tests/golden-v3/control.rs:28-33`:
```rust
            while (i < 20i64) {
                flow_core::runtime::tick();
                __FLOW_LINE.with(|c| c.set(7));
                i += 1i64;
                __FLOW_LINE.with(|c| c.set(9));
                if (((i % 2i64) == 0i64) && (i < 10i64)) {
```

**Vì sao là vấn đề:**

- `may_fail` không xét kiểu toán hạng hay giá trị hằng số:
  1. Phép `+ - * / %` và `-x` trên **`float`** (`f64`) và `+` trên **`string`** không bao giờ panic trong Rust, nhưng `may_fail` vẫn trả `true` → phát `__FLOW_LINE.with(|c| c.set(N))` ở mọi dòng tính toán `float` (trong `tests/suite/perf/nbody/main.flow:25-39` là 6 câu/vòng).
  2. Phép `/` và `%` với hằng mẫu số `c != 0` và `c != -1` (như `state % 16` ở `string-build:30`, `state % 1000003` ở `string-build:29`/`tree:10`/`loops:6`, `i % 2` ở `control.rs:33`) không bao giờ chia 0 hay tràn `i64::MIN / -1`, nhưng vẫn phát `__FLOW_LINE`.
  3. Phép `<<` / `>>` với hằng dịch `0 <= c <= 63` không bao giờ tràn số bit dịch, vẫn phát `__FLOW_LINE`.
  4. Biến đếm `i += 1` trong `while i < limit` (với `i`, `limit` kiểu `i64`): điều kiện `i < limit` đảm bảo `i <= i64::MAX - 1`, nên `i + 1` không thể tràn `i64`. Hiện tại vòng trong của `string-build` phát **4 lần** ghi TLS `__FLOW_LINE` mỗi vòng (dòng 29, 30, 31, 33) + 1 nhánh kiểm tràn trên `i += 1`; `matmul` (1,70×), `dp` (1,35×), `sieve` (1,32×) đều trả thêm ghi TLS và nhánh panic ở biến đếm `k += 1`/`j += 1`, cản LLVM tối ưu vòng lặp. Mức giảm riêng của từng ca: chưa đo.

**Đề xuất cụ thể:**

1. Thêm hàm nhẹ `quick_expr_ty(borrow g: G, id: int) -> string` (suy từ literal, `g.env`, `plain_field_ty`, `binary_ty`) để `may_fail` (`codegen.flow:3899`) loại chính xác các biểu thức bất khả lỗi:
   - `Binary(op, l, r)`: nếu kiểu là `"float"` hoặc `"string"` → `own = false` (vẫn duyệt `expr_kids` phòng đối số có index/call).
   - `Binary("/", _, r)` và `Binary("%", _, r)`: nếu `r` là `IntLit(t)` với `t != "0"` và `t != "-1"` (và không phải `Unary("-", IntLit("1"))`) → `own = false`.
   - `Binary("<<", _, r)` và `Binary(">>", _, r)`: nếu `r` là `IntLit(t)` trong `0..=63` → `own = false`.
   - `Unary("-", inner)`: nếu `quick_expr_ty(g, inner) == "float"` → `own = false`.
2. Trong `emit_while` (`codegen.flow:4390`): nhận diện biến đếm đơn giản `v` khi điều kiện là `v < bound` (hoặc `v <= bound` với `bound` là `len(...)` hay `IntLit` `< 9223372036854775807`), `v` là biến cục bộ `int`, và thân vòng có đúng **1** câu `v += 1` ở mức ngoài cùng (không gán `v` ở chỗ khác, không truyền `inout v`, không sửa `v` trong vòng con). Ghi `v` vào `safe_inc: map<string, bool>` trên `G` (giải phóng sau `emit_while`): câu `v += 1` đó được `assign_may_fail` trả `false` (bỏ `__FLOW_LINE`) và `emit_assign` phát `v = v.wrapping_add(1i64);`.
3. Với `string-build/main.flow`: số lần ghi `__FLOW_LINE` trong vòng 20 triệu lượt giảm từ **4 → 2** (chỉ còn dòng 29 `state = ...` và dòng 31 `out += parts[idx]`), đồng thời bỏ 20 triệu kiểm tràn trên `i += 1`.

**Rủi ro và ngữ nghĩa phải giữ:**

- **Tuyệt đối không** bỏ kiểm tràn số (`overflow-checks` → `E4005`) ở bất kỳ phép toán nào có thể tràn: `state * 1103515245 + 12345`, `row_i + k`, `k * n + j`, `j += p` (bước nhảy động `p`), `x / y` hoặc `x % y` với mẫu số biến, `-x` trên `int` (`-i64::MIN` tràn).
- Nếu `v` bị gán/tăng ở ≥ 2 chỗ trong thân vòng hoặc có `continue` bỏ qua hay lặp lại không kiểm soát, không đưa vào `safe_inc`.
- Giữ nguyên `flow_core::runtime::tick()` (checkpoint huỷ) và mọi dòng `__FLOW_LINE` trước `Index`, lời gọi hàm có thể lỗi, và phép tính `int` có thể tràn.

**Cách kiểm chứng:**

- Đo lại `tests/suite/perf/{string-build,matmul,dp,sieve,loops}`.
- Chạy test tràn số/chia 0/vượt biên có kiểm tra `(dòng N)` trong `tests/suite/unit`, `flow-tools golden`, `flow-tools suite`.

---

## 5. Thêm `enum` vào `heavy_ty` để mượn chỉ đọc từ `list`/`map`/HOF (khớp `specs/language.md` §4.2) — mức: vừa

**Bằng chứng:**

- `compiler-v3/compiler/codegen.flow:3757-3760`:
```flow
/// Kiểu mà một bản chép tốn theo kích thước dữ liệu: record, list, map.
fn heavy_ty(borrow g: G, ty: string) -> bool {
    return starts(clone(ty), "list<") || starts(clone(ty), "map<") || map.has(g.record_order, ty)
}
```
- `compiler-v3/compiler/codegen.flow:1762-1768` (`place_moves` bỏ qua enum vì `type_clone` là `true`):
```flow
fn place_moves(borrow g: G, id: int, key: string) -> bool {
    if ends(key, "[") {
        return false
    }
    let ty = plain_place_ty(g, id)
    return !as_copy_ty(ty) && !type_clone(g.enum_names, ty)
}
```
- `specs/language.md` §4.2 (dòng 346) đã chốt: *"Biến chỉ đọc lấy từ list/map (từ 0.10.0) cũng mượn thay vì chép, khi phần tử là list, map, record hoặc **enum**"*.

**Vì sao là vấn đề:**

- Vì `heavy_ty` thiếu `map.has(g.enum_names, ty)`, mọi `let x = xs[i]`, `for x in xs`, `if let x = map.get(m, k)`, `list.map`/`list.filter`/`list.sort_by` trên `list<Enum>` / `map<string, Enum>` đều rơi vào nhánh chép sâu toàn bộ phần tử.
- Riêng `list.filter` (`codegen.flow:3594-3599`) khi `by_ref == false` chép phần tử **hai lần** trên mỗi phần tử của `list<Enum>`: một lần ở `.iter().cloned()` và một lần nữa ở `let x = (*x).clone();` trong predicate.
- Mức cải thiện trên `flowc` (nhiều vòng `for` trên `Expr`/`Stmt` là record nên đã được mượn, còn `list<Token>`/`list<Pattern>` chưa): chưa đo.

**Đề xuất cụ thể:**

1. Sửa `heavy_ty` (`codegen.flow:3758`) thành:
   ```flow
   fn heavy_ty(borrow g: G, ty: string) -> bool {
       return starts(clone(ty), "list<") || starts(clone(ty), "map<") || map.has(g.record_order, ty) || map.has(g.enum_names, ty)
   }
   ```
2. **Sửa đi kèm bắt buộc trong `only_reads` / `lambda_reads` (`codegen.flow:3763`, `3541`):** hiện `body_touches` gọi `expr_touches` → `place_moves`, mà `place_moves` trả `false` cho enum (`!type_clone`). Nếu không sửa, `for t in trees { return t }` sẽ bị nhận nhầm là chỉ đọc và phát `return t` với `t: &Tree` (lỗi rustc E0308). Tách cờ hoặc hàm `expr_needs_owned(g, id, key, mode)` cho `only_reads`/`lambda_reads` coi mọi lần dùng `!as_copy_ty(ty)` (gồm cả `enum`) ở `mode != "ref"` là cần sở hữu — chỉ khi mọi chỗ dùng `t` đều ở `mode == "ref"` (so sánh, `match &t` từ mục 1, tham số `borrow`) mới mượn `by_ref`.

**Rủi ro và ngữ nghĩa phải giữ:**

- Khi thân vòng/khối trả về hoặc lưu `t` vào list/record/enum, `only_reads` trả `false` và giữ nhánh clone như cũ — không gây E0308/E0507.
- Khớp chính xác hành vi đã mô tả ở `specs/language.md` §4.2; không đổi kết quả chương trình, dòng lỗi hay tính tất định.

**Cách kiểm chứng:**

- Thêm ca `list<Enum>` và `map<string, Enum>` (`let`, `for`, `if let`, `list.map`, `list.filter`) vào `tests/suite/function/read-borrow`, kiểm tra `flow emit` không còn `.cloned()`/`.clone()` ở nhánh chỉ đọc.
- Chạy `flow-tools golden`, `flow-tools suite`.

---

## 6. Chuyển các nhánh `render_args` còn sót sang `emit_args` và bỏ `format!`/`show` thừa ở `print(string)`/`str(string)` — mức: vừa

**Bằng chứng:**

- `compiler-v3/compiler/codegen.flow:2743` (`emit_module_call` dùng `render_args` cho `fs.*`, `process.*`, `os.*`, `log.*`, `http.*`), cùng `codegen.flow:2892`, `2907`, `2981`, `3198`, `3233` (`ws.*`, `shared.*`, `desktop.*`, `vision.*`, `gui.*`):
```flow
    let rendered = render_args(g, args)?
    ...
    if name == "fs.read_text" {
        text = "flow_std::fs::read_text(&" + pick(texts, names, "path", 0) + ")"
```
- `compiler-v3/compiler/codegen.flow:3357-3374`:
```flow
    if name == "print" {
        ...
        return ok(EE { text: "{ let __flow_span = flow_core::obs::span(\"print\"); flow_core::io::print_line(&format!(\"{}\", " + ref0 + ")); flow_core::obs::end(__flow_span); }", ty: "unit", g: current })
    }
    if name == "str" {
        ...
        return ok(EE { text: "flow_core::show(&(" + ref0 + "))", ty: "string", g: current })
    }
```

**Vì sao là vấn đề:**

- `render_args` (`codegen.flow:2303`) gọi `emit_expr` cho mọi đối số thay vì `emit_args`:
  - Mọi `string` truyền vào `fs.*`/`http.*`/`log.*`/`process.*`/`ws.*`/`gui.*` bị phát `&path.clone()` dù phía Rust nhận `&str`.
  - Mọi `list<string>`/`map<string, string>` (như `headers` của `http.get`/`http.post`, `args`/`env` của `process.run`, `fields` của `log.info`, `paths` của `fs.delete`) bị **chép đôi** khi lấy qua index hoặc bị move oan rồi lại `.to_rust()` cấp phát thêm bản `Vec<String>`/`BTreeMap<String, String>`.
- `print(s)` khi `first_ty == "string"` luôn cấp phát một `String` tạm qua `format!("{}", s)` rồi mới mượn `&str` đưa cho `flow_core::io::print_line` (thấy ngay ở `tests/golden-v3/control.rs:42`). Trong `docs/perf.md`, `hello_io` (500 dòng `print`) đang ở 1,22× Rust; phần đóng góp riêng của `format!`: chưa đo.
- `str(s)` khi `first_ty == "string"` gọi `flow_core::show(&(s))` — đi qua `fmt::Write` chép từng byte vào một `FlowString` mới thay vì giữ nguyên giá trị tạm hoặc `.clone()` O(1).

**Đề xuất cụ thể:**

1. Trong `emit_call` (`codegen.flow:3357-3374`):
   - Nhánh `print`: nếu `first_ty == "string"`, phát `flow_core::io::print_line("...")` (khi `StrLit`) hoặc `flow_core::io::print_line(&ref0)` (bỏ `format!`).
   - Nhánh `str`: nếu `first_ty == "string"`, trả thẳng `ref0` khi `!first_place` (giá trị tạm), ngược lại `ref0 + ".clone()"` (O(1)).
2. Thay `render_args` ở `emit_module_call`, `emit_ws_connect`, `emit_ws_method`, và các nhánh `desktop.*`/`vision.*`/`gui.*` bằng `emit_args` (chế độ `"ref"` cho tham số chỉ đọc, kết hợp `boundary_ref` ở `codegen.flow:2639` cho `list<string>`/`map<string, string>` để không clone container trước `.to_rust()`). Với `fs.*`/`http.*`/`process.*`/`log.*` nên đưa dần về `emit_registry_call` nếu chữ ký khớp registry để bỏ trùng lặp.

**Rủi ro và ngữ nghĩa phải giữ:**

- Giữ nguyên span quan sát bắt buộc (`flow_core::obs::span("print")`, `obs_wrap`) và kiểm capability trong `flow-std` (không tắt span để kéo số đẹp — đúng nguyên tắc `docs/perf.md` mục 4).
- `emit_args` đã có `plan_args` (hoist/snapshot khi hai đối số chạm cùng place), an toàn hơn `render_args` về thứ tự đánh giá.
- `print(s)` với `s` là `borrow string` (`&FlowString`): `&*ref0` hoặc `ref0.as_str()` đảm bảo khớp `&str` ở mọi dạng `FlowString` / `&FlowString`.

**Cách kiểm chứng:**

- Chạy `flow-tools perf` (theo dõi `hello_io`), kiểm tra diff ở `tests/golden-v3/{hello,files,http,logging,control}.rs` (giảm `.clone()` và bỏ `format!`).
- Chạy `flow-tools golden`, `flow-tools suite`, `flow-tools check-demos`.

---

## Tóm tắt đường đưa `tree` và `string-build` về ≤ 1,10×

| Ca đo | Hiện tại | Nút nghẽn trong `codegen.flow` | Việc cần làm trong `codegen.flow` | Phần phụ thuộc ngoài `codegen.flow` |
|---|---|---|---|---|
| `tree` | 13,7× | `match t.clone()` + `eval(tree.clone())` (~1,1 triệu `Box` clone/vòng) | Mục 1 (`match &scrut` + `borrow` enum) và/hoặc Mục 2 (last-use move) → 0 clone; Mục 4 giảm `__FLOW_LINE` ở `% 1000003` | `flow_core::runtime::enter()` trên 15,7 triệu lời gọi đệ quy (chung mảng `calls` 3,3×) |
| `string-build` | 1,33× | `out.push_str(&FlowString::from_static(","))` (20M lần), tách 2 `push_str`, 4 `__FLOW_LINE` + kiểm tràn `i += 1` mỗi vòng | Mục 3 (bỏ `from_static` ở `&str`, gộp `out += ...`) + Mục 4 (bỏ `__FLOW_LINE` ở `% 16`, bỏ kiểm tràn + `__FLOW_LINE` ở `i += 1`) | `FlowString::push_str` (`#[inline]` fast-path) và `push_all` (chép thẳng 1 lần kiểm `refs`) trong `crates/flow-core/src/flow_string_arc.rs:212-259` |
