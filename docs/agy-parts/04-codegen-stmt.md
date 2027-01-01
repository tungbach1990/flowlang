# Rà soát tối ưu: codegen câu lệnh/vòng lặp và runtime checkpoint

Phạm vi: `compiler-v3/compiler/codegen.flow` (câu lệnh, vòng lặp, vào hàm) và `crates/flow-core/src/runtime.rs` (`tick`, `enter`, `checkpoint`, `__FLOW_LINE`), nhắm đưa `calls` (3,3×), `matmul` (1,70×), `dp` (1,35×), `sieve` (1,32×) về sát `rustc -O` (ngưỡng ≤ 1,10×).

---

## 1. Thay `__FLOW_LINE.set` trên đường nóng bằng bảng ánh xạ tĩnh `rust_line -> flow_line` trong panic hook

- **Mức:** cao

- **Bằng chứng:**
  - `compiler-v3/compiler/codegen.flow:3855-3863`
    ```flow
    fn emit_stmt(g: G, id: int, level: int) -> result<G, error> {
        let node = g.stmt_nodes[id]
        let line = node.line
        var next = g
        if line > 0 && stmt_may_fail(next, node.kind) {
            next = append(next, indent(level) + set_line(line) + "\n")
        }
        return emit_stmt_inner(next, id, level)
    }
    ```
  - `compiler-v3/compiler/codegen.flow:4393-4396` (`emit_while` bọc điều kiện `may_fail` thành `{ __FLOW_LINE.with(|c| c.set(line)); cond }`), `compiler-v3/compiler/codegen.flow:395-404` (`__FLOW_LINE`, `__flow_line_tag`), `crates/flow-core/src/runtime.rs:780` (`std::panic::set_hook(Box::new(|_info| {}));`).

- **Vì sao là vấn đề:**
  - `dp` (`tests/suite/perf/dp/main.flow:16-25`, 196 triệu vòng `j`): mỗi vòng chạy 3–4 lệnh ghi TLS `__FLOW_LINE.set(...)` nằm ngay trong từng nhánh `if`/`else if`/`else` trước phép index. Hai nhánh `else if` ghi hai số dòng khác nhau (`20` và `22`) vào bộ nhớ TLS trước `curr[j] = ...`, cản LLVM chuyển nhánh thành `cmov` không rẽ nhánh như bản `dp/main.rs`.
  - `matmul` (`tests/suite/perf/matmul/main.flow:10-13`, 216 triệu vòng `k`) và `sieve` (`tests/suite/perf/sieve/main.flow:11-14`, ~110 triệu vòng `j`; `20-27`, 50 triệu vòng `k`): mỗi vòng chạy 2–3 lệnh ghi TLS (một trước phép index/số học, một trước `k += 1`/`j += p`).
  - `calls` (`tests/suite/perf/calls/main.flow:6`): ~102 triệu lời gọi `fib` không thuộc nhánh nền ghi `__FLOW_LINE = 6` trước `return fib(n - 1) + fib(n - 2)`.
  - Ngoài ra `may_fail` (`codegen.flow:3909`) không xét kiểu nên mọi phép `+`/`-`/`*`/`/` trên `float` và `+` trên `string` đều bị phát `__FLOW_LINE.set`.
  - Trong khi đó Rust luôn nhúng `&'static Location` (`src/main.rs:dòng_rust`) vào nhánh lạnh của panic tràn số (`overflow-checks = true`) và index ngoài biên (`Vec::index` có `#[track_caller]`), ngay cả khi `debug = false` và `strip = "symbols"`.
  - Tỉ trọng riêng của `__FLOW_LINE` trên từng ca `dp`/`matmul`/`sieve`/`calls`: **chưa đo**.

- **Đề xuất:**
  - Trong `compiler-v3/compiler/codegen.flow`:
    - Thêm `rust_line: int` (tăng khi `append` gặp `\n`) và `line_map: list<string>` vào `G`.
    - Trong `emit_stmt`, `emit_while` (điều kiện `may_fail`) và `emit_fn` (dòng `enter()`): không phát `__FLOW_LINE.with(|c| c.set(line));` nữa; chỉ ghi cặp `(rust_line, flow_line)` vào bảng `const __FLOW_LINES: &[(u32, u32)] = &[...];` khi câu lệnh/điều kiện có thể lỗi.
    - Quét một lần các hàm có `requires` trong `emit_project` (`requires_fns`). Chỉ giữ `__FLOW_LINE.with(|c| c.set(line));` ngay trước câu lệnh gọi hàm nằm trong `requires_fns` (hoặc gọi biến kiểu `fn(...)` khi `requires_fns` không rỗng) để `contract_panic` (`codegen.flow:2981-2987`) vẫn in `— gọi từ dòng N`. Chương trình không có `requires` không phát một lệnh ghi TLS nào.
    - Trong `main()` sinh ra, gọi `flow_core::runtime::set_line_map(__FLOW_LINES);`. Sửa `__flow_line_tag` (`codegen.flow:396-404`) và `property_target` (`codegen.flow:5210`) đọc `flow_core::runtime::last_panic_line()`.
  - Trong `crates/flow-core/src/runtime.rs` (và đồng bộ chữ ký trong `runtime_wasm.rs`):
    - Thêm `static LINE_MAP: OnceLock<&'static [(u32, u32)]>`, `thread_local! static LAST_PANIC_LINE: Cell<u32>`, `pub fn set_line_map(map: &'static [(u32, u32)])` và `pub fn last_panic_line() -> u32`.
    - Trong `start()` (`runtime.rs:780`), panic hook lấy `info.location()`: nếu `file()` kết thúc bằng `main.rs`, `partition_point` trên `LINE_MAP` tìm `rust_line` lớn nhất `<= loc.line()` và ghi `flow_line` vào `LAST_PANIC_LINE` (chỉ chạy khi panic, 0 lệnh trên đường nóng).
    - Gắn `#[track_caller]` lên `enter()`, `measure_stack()`, `check_stack()`, `stack_exhausted()`, `tick()`, `full_checkpoint()`, `checkpoint()` (`runtime.rs:1033-1090`). Vì `enter`/`tick` là `#[inline(always)]`, `&'static Location` chỉ truyền vào nhánh `#[cold] #[inline(never)]`, không thêm chi phí đường nóng.
  - **Rủi ro & ngữ nghĩa phải giữ:**
    - Phải bump `RUNTIME_CONTRACT_VERSION` (`12 → 13`) ở `runtime.rs:18`, `runtime_wasm.rs:11`, `codegen.flow:5640` và `specs/runtime.md §9`, kèm tái sinh snapshot `bootstrap/flowc/` nếu cần.
    - Với `E4005` đệ quy quá sâu, dòng báo từ `stack_exhausted` sẽ trỏ vào dòng thân hàm có `enter()` thay vì dòng gọi ở hàm cha; vẫn giữ `(dòng N)` có nghĩa.
    - Giữ nguyên tràn số `E4005`, checkpoint huỷ, capability, và `const __FLOW_LINES` phát theo thứ tự nguồn nên codegen hoàn toàn tất định.

- **Cách kiểm chứng:**
  - `cargo run -q -p flow-tools -- suite function` (đặc biệt `tests/suite/function/line-of-panic/main.flow` báo `(dòng 5)`), `suite logic`, `suite rust`, `suite perf` (`dp`, `matmul`, `sieve`, `calls`), `flow-tools determinism`, `flow-tools golden`.

---

## 2. Gộp `runtime::tick()` theo lô (strip-mining 4096 lượt) cho vòng lặp lá thuần trong RAM

- **Mức:** cao

- **Bằng chứng:**
  - `compiler-v3/compiler/codegen.flow:4397-4401`
    ```flow
    var current = append(cond_value.g, indent(level) + "while " + cond_text + " {\n")
    current = append(current, indent(level) + "    flow_core::runtime::tick();\n")
    current = emit_loop_body(current, body, level + 1)?
    current = append(current, indent(level) + "}\n")
    ```
  - `compiler-v3/compiler/codegen.flow:4470-4471` (`emit_for` chèn `flow_core::runtime::tick();` ở đầu thân vòng `for`), `crates/flow-core/src/runtime.rs:1058-1064` (`tick()` đọc `ATTENTION.load(Ordering::Relaxed)` và rẽ nhánh vào `full_checkpoint()`).

- **Vì sao là vấn đề:**
  - Mọi vòng trong cùng của `matmul` (`while k < n`, 216 triệu vòng), `dp` (`while j <= n`, 196 triệu vòng), `sieve` (`for i in list.range(0, n)` 50 triệu + `while j < n` ~110 triệu + `while k < n` 50 triệu) đều đọc atomic `ATTENTION` và có một nhánh tới hàm `#[inline(never)]` có thể unwind (`full_checkpoint`) ở từng lượt lặp.
  - Ngoài chi phí trực tiếp mỗi vòng, việc đặt atomic load + nhánh unwind trong vòng lặp lá chặn LLVM auto-vectorize (SIMD) và cản unroll/hoist kiểm biên.
  - Chi phí riêng của `tick()` trên `matmul`/`dp`/`sieve`: **chưa đo**.

- **Đề xuất:**
  - Thêm `is_hot_leaf_loop(borrow g: G, borrow body: list<int>) -> bool` trong `codegen.flow`: trả `true` khi `body` **không** chứa `While`/`For`/`Every`/`Parallel`/`Try`, **không** gọi hàm người dùng hay biến `fn(...)`, và **không** gọi API I/O hay module ngoài (chỉ cho phép biểu thức, gán, `if`, và builtin trong RAM như `list.push`, `len`, `min`/`max`/`abs`/`round`).
  - Trong `emit_for` (`codegen.flow:4427-4433`), khi là `list.range(start, end)` và `is_hot_leaf_loop`: tách lô `4096i64`:
    ```rust
    let mut __flow_cur = (start);
    let __flow_end = (end);
    '__flow_l0: while __flow_cur < __flow_end {
        flow_core::runtime::tick();
        let __flow_hi = __flow_cur.saturating_add(4096i64).min(__flow_end);
        for i in __flow_cur..__flow_hi {
            // body (`break` phát `break '__flow_l0;`, `continue` giữ nguyên)
        }
        __flow_cur = __flow_hi;
    }
    ```
  - Trong `emit_while` (`codegen.flow:4388-4402`), khi `is_hot_leaf_loop`:
    - Với vòng đếm chuẩn `while k < n { ...; k += 1 }` (hoặc `<=`, `k`/`n` kiểu `int`, `n` bất biến trong thân, không có `continue` bỏ qua `k += 1`): tách lô `while k < n { let __flow_hi = k.saturating_add(4096i64).min(n); while k < __flow_hi { ... } flow_core::runtime::tick(); }` để vòng trong chỉ có **một** điều kiện thoát duy nhất cho LLVM tính trip count và vector hoá.
    - Với `while` lá tổng quát (như `while j < n { marks[j] = false; j += p }` của `sieve`):
      ```rust
      '__flow_l0: loop {
          for _ in 0u32..4096u32 {
              if !(cond) { break '__flow_l0; }
              // body (`break` phát `break '__flow_l0;`)
          }
          flow_core::runtime::tick();
      }
      ```
  - Vòng **không phải lá** (có vòng lồng nhau hoặc gọi hàm/I/O) giữ nguyên `tick()` mỗi lượt để tránh vòng lồng `4096 × 4096` bỏ lỡ huỷ.
  - Thêm bộ đếm nhãn tăng dần `loop_id: int` và `break_label: string` trong `G` để `jump_text` (`codegen.flow:4518-4526`) phát đúng `break '__flow_l<N>;`.
  - **Rủi ro & ngữ nghĩa phải giữ:**
    - **Sửa spec trước (AGENTS luật 1):** cập nhật `specs/runtime.md §4` (ghi rõ vòng lá thuần trong RAM kiểm `tick()` tối đa mỗi 4096 lượt).
    - **Khả năng huỷ & property test:** 4096 lượt vòng lá thuần chạy trong vài µs (≪ 100 ms mục tiêu huỷ và ≪ 200 ms `CASE_LIMIT` của `property.rs`). Vòng rỗng `while true {}` (`signal_stops_an_endless_loop`) vẫn gọi `tick()` mỗi lô (LLVM gập vòng rỗng bên trong thành `loop { tick(); }`) nên vẫn dừng ở `--release`.
    - Không đổi `RUNTIME_CONTRACT_VERSION`, không đổi dòng lỗi hay tràn số `E4005`, không ảnh hưởng capability, bộ đếm nhãn tăng tuần tự nên tất định.

- **Cách kiểm chứng:**
  - `cargo test -p flow-core --release --test stop_signal` (`signal_stops_an_endless_loop`), `cargo test -p flow-core property`, `cargo run -q -p flow-tools -- suite perf` (`matmul`, `dp`, `sieve`, `loops`), `suite logic`, `suite unit`.

---

## 3. Bọc hàm tự đệ quy bằng bộ đếm bước nhảy qua thanh ghi và đẩy `enter()` xuống sau nhánh nền thuần

- **Mức:** cao

- **Bằng chứng:**
  - `compiler-v3/compiler/codegen.flow:5126-5132`
    ```flow
    var current = append(g, keyword + decl.name + "(" + params + ")" + ret_part + " {\n")
    current.in_async = fn_async
    current.ret = decl.ret
    // Checkpoint vào hàm: cancel giữa thân hàm cũng dừng được.
    current = append(current, "    flow_core::runtime::enter();\n")
    ```
  - `tests/suite/perf/calls/main.flow:2-7` (`fib(39)` gọi ~204,7 triệu lần, trong đó ~102,3 triệu lần rơi vào nhánh nền `if n < 2 { return n }`).

- **Vì sao là vấn đề:**
  - `calls` chậm **3,3×** Rust (`docs/perf.md` đo `fib(38)` 126 triệu lần gọi mất 167 ms ≈ 1,32 ns/lần trên Windows).
  - Một nửa tổng số lời gọi `fib` trả về ngay ở `if n < 2 { return n }` nhưng vẫn phải chạy `enter()` (2 đọc TLS `STACK`, 1 đọc atomic `ATTENTION`, 2 nhánh, 1 `black_box`).
  - Nửa còn lại chạy `enter()` ở **mọi** tầng đệ quy, vừa tốn chi phí kiểm tra trực tiếp vừa ngăn LLVM nội tuyến nhiều tầng `fib` và biến một nhánh đệ quy thành vòng lặp như `rustc -O`.
  - Lưu ý không dùng bộ đếm TLS trong `enter()` (tăng/ghi lại một ô TLS mỗi lời gọi sẽ tạo dây chuyền store-to-load forwarding ~4–5 chu kỳ giữa các lời gọi liên tiếp).
  - Mức tăng tốc thực tế khi kết hợp đẩy `enter()` + bước nhảy 8 tầng: **chưa đo**.

- **Đề xuất:**
  - Trong `emit_fn` (`codegen.flow:5096-5148`):
    1. **Đẩy `enter()` xuống sau các câu `if <điều kiện không gọi hàm> { return <biểu thức không gọi hàm> }` đứng đầu thân hàm:** mọi nhánh nền như `if n < 2 { return n }` không chạm `enter()`.
    2. **Với hàm đồng bộ (`!fn_async`), tự đệ quy trực tiếp, không có `ensures`, và có số lời gọi tự đệ quy tĩnh trong thân `<= 4`:** giữ nguyên hàm ngoài `fn fib(n: i64) -> i64 { __flow_rec_fib(n, 0u32) }` (để không vỡ chữ ký `fn(T) -> U`, API route, hay `property_case`), rồi phát hàm nội bộ nhận thêm `__flow_d: u32` qua thanh ghi:
       ```rust
       fn __flow_rec_fib(n: i64, __flow_d: u32) -> i64 {
           if (n < 2i64) {
               return n;
           }
           if (__flow_d & 7u32) == 0u32 {
               flow_core::runtime::enter();
           }
           let __flow_nd = __flow_d.wrapping_add(1u32);
           return (__flow_rec_fib((n - 1i64), __flow_nd) + __flow_rec_fib((n - 2i64), __flow_nd));
       }
       ```
       Mọi lời gọi trực tiếp tới `decl.name` bên trong thân chuyển sang `__flow_rec_<name>(..., __flow_nd)`. Tiền tố `__flow_` đã bị checker cấm (`E1001`) nên không trùng tên người dùng.
  - **Rủi ro & ngữ nghĩa phải giữ:**
    - **Sửa spec trước (AGENTS luật 1):** cập nhật `specs/runtime.md §4, §11` (ghi rõ đệ quy trực tiếp kiểm `enter()` theo chu kỳ 8 tầng và sau nhánh nền).
    - **Trần stack (`E4005`):** 8 khung đệ quy của Flow (không có mảng kích thước cố định trên stack; `list`/`map`/`bytes` ở heap) chỉ tốn vài KiB, nhỏ hơn rất nhiều so với lề `256 KiB` (trên `DEFAULT_STACK_BUDGET = 768 KiB`) và `STACK_MARGIN = 1 MiB` (trên `run_large_stack`).
    - **Khả năng huỷ & property test:** với `<= 4` lời gọi tự đệ quy trong thân, cây con giữa hai tầng được kiểm có tối đa `4^7 = 16.384` lời gọi (vài chục µs ≪ 100 ms / 200 ms). Đệ quy đuôi vô hạn (`fn spin(n: int) -> int { return spin(n) }`) vẫn tăng `__flow_d` nên vẫn gọi `enter()` mỗi 8 lượt kể cả khi LLVM chuyển thành vòng lặp.
    - Không đổi `RUNTIME_CONTRACT_VERSION`, giữ nguyên tràn số `E4005`, capability và tính tất định.

- **Cách kiểm chứng:**
  - `cargo run -q -p flow-tools -- suite perf` (`calls`), `cargo test -p flow-core deep_recursion_is_e4005_not_stack_overflow`, thêm ca test: đệ quy vô hạn ra `E4005`, bấm Ctrl-C dừng được `fib(45)`, và gán hàm tự đệ quy cho biến `fn(int) -> int`.

---

## 4. Bỏ `std::hint::black_box(&marker)` trong `runtime::enter()`, chốt `top` sẵn ở `run_large_stack`, và miễn `enter()` cho hàm lá

- **Mức:** vừa

- **Bằng chứng:**
  - `crates/flow-core/src/runtime.rs:1070-1079`
    ```rust
    #[inline(always)]
    pub fn enter() {
        let marker = 0u8;
        let here = std::hint::black_box(&marker) as *const u8 as usize;
        if STACK.with(|stack| stack.top.get().wrapping_sub(here) > stack.budget.get()) {
            measure_stack(here);
        }
        tick();
    }
    ```
  - `crates/flow-core/src/runtime.rs:1158-1161` (`run_large_stack` gọi `set_stack_budget` nhưng không gọi `mark_stack_top()`), `compiler-v3/compiler/codegen.flow:5131` (phát `enter()` cho cả hàm lá không có vòng lặp và không gọi hàm nào).

- **Vì sao là vấn đề:**
  - `std::hint::black_box(&marker)` trong `#[inline(always)] pub fn enter()` ép LLVM cấp ô stack, ghi `0u8`, và đặt một rào cản tối ưu mờ trong mọi hàm Flow. Ngay cả khi kết hợp mục 3 (chỉ gọi `enter()` mỗi 8 tầng) hoặc khi LLVM nội tuyến hàm phụ, rào cản này vẫn làm nặng mỗi lần chạy `enter()` và cản tối ưu cục bộ quanh điểm gọi.
  - Mọi hàm lá không vòng lặp và không gọi hàm khác (như `at`, `has_in` trong `tools/bench/borrow.flow`) không thể gây tràn stack hay vòng lặp vô hạn, nhưng hiện vẫn phải trả đủ chi phí `enter()` (2 đọc TLS + 1 đọc atomic).
  - Ngoài ra `run_large_stack` không gọi `mark_stack_top()`, nên lời gọi `enter()` đầu tiên trên thread chính luôn phải đi nhánh lạnh `measure_stack`.
  - Mức giảm riêng của từng thay đổi này trên `calls` và `borrow.flow`: **chưa đo**.

- **Đề xuất:**
  - Trong `crates/flow-core/src/runtime.rs`:
    - Đổi dòng 1073 trong `enter()` thành `let here = std::ptr::addr_of!(marker) as usize;` (sinh `lea reg, [rsp+...]`, bỏ ghi `0u8` và bỏ hàng rào `black_box`; giữ nguyên `black_box` trong `stack_marker()` vốn `#[inline(never)]`).
    - Trong `run_large_stack` (`runtime.rs:1159`), thêm `mark_stack_top();` ngay sau `set_stack_budget(ENTRY_STACK - STACK_MARGIN);`.
  - Trong `compiler-v3/compiler/codegen.flow`:
    - Thêm `fn_is_leaf(borrow g: G, borrow decl: FnDecl) -> bool`: trả `true` khi `!fn_async`, thân hàm không có `While`/`For`/`Every`/`Parallel`, không gọi hàm nào trong `g.fns` và không gọi biến kiểu `fn(...)`.
    - Trong `emit_fn` (`codegen.flow:5131`), chỉ phát `flow_core::runtime::enter();` khi `!fn_is_leaf(g, decl)`.
  - **Rủi ro & ngữ nghĩa phải giữ:**
    - Hàm lá chạy O(1) câu lệnh (vài ns) và dùng tối đa 1 khung stack (≪ `256 KiB` lề), nên không làm mất khả năng huỷ hay chống tràn stack; cập nhật `specs/runtime.md §4, §11` cho khớp.
    - Bỏ `black_box` có thể cho phép LLVM tối ưu đệ quy đuôi (TCO) thành vòng lặp trên hàm dạng `fn inf(n: int) -> int { return inf(n + 1) }`: khi đó hàm không tràn stack (`E4005`) mà chạy lặp vô hạn (vẫn dừng được bằng Ctrl-C nếu có mục 3). Cần kiểm lại các ca test đệ quy vô hạn xem có ca nào viết dạng đuôi thuần và kỳ vọng `E4005` không.
    - Cần kiểm `deep_recursion_is_e4005_not_stack_overflow` ở profile `--release` trên cả Windows (`windows-gnu` và `windows-msvc`) lẫn Linux để chắc LLVM không tối ưu mất phép lấy địa chỉ stack trên đệ quy phi-đuôi.
    - Không đổi `RUNTIME_CONTRACT_VERSION`, codegen tất định.

- **Cách kiểm chứng:**
  - `cargo test -p flow-core --release` (`deep_recursion_is_e4005_not_stack_overflow`, `shallow_calls_do_not_trip`, `enter_raises_the_top_when_called_from_a_shallower_frame`), `cargo run -q -p flow-tools -- suite perf` (`calls`), `suite logic`, `tools/bench/borrow.flow`.

---

## 5. Tiền kiểm O(1) + lát cắt an toàn (không `unsafe`) cho vòng đếm chỉ số tuyến tính trong `matmul`, `dp`, `sieve`

- **Mức:** vừa

- **Bằng chứng:**
  - `compiler-v3/cli/main.flow:494`: `[profile.release]` bật `overflow-checks = true` (theo `specs/types.md §1`), trong khi baseline Rust (`crates/flow-tools/src/suite_perf.rs:58-66`) dịch bằng `rustc -O` (`overflow-checks = false`).
  - `compiler-v3/compiler/codegen.flow:1488-1492` (`emit_index_place`)
    ```flow
        if starts(value.ty, "list<") {
            elem = str.substring(value.ty, 5, len(value.ty) - 1)?
        }
        return ok(EE { text: value.text + "[" + index_value.text + " as usize]", ty: elem, g: index_value.g })
    }
    ```
  - `compiler-v3/compiler/codegen.flow:4254-4297` (`emit_assign` phát `k += 1i64` / `j += p`).
  - Vòng nóng thật:
    - `tests/suite/perf/matmul/main.flow:10-13`: `while k < n { s += a[row_i + k] * b[k * n + j]; k += 1 }` (216 triệu vòng).
    - `tests/suite/perf/dp/main.flow:16-25`: `while j <= n { if ai == b[j - 1] { curr[j] = prev[j - 1] + 1 } ...; j += 1 }` (196 triệu vòng).
    - `tests/suite/perf/sieve/main.flow:11-14`: `while j < n { marks[j] = false; j += p }` (~110 triệu vòng).

- **Vì sao là vấn đề:**
  - Ngay cả sau khi bỏ `__FLOW_LINE` (mục 1) và gộp `tick()` theo lô (mục 2), ba vòng nóng trên vẫn còn hai khoản chênh thật so với `rustc -O`:
    1. **Kiểm tràn `i64` trong biểu thức chỉ số:** trong `matmul`, `row_i + k`, `k * n`, `(k * n) + j` đều có nhánh `jo panic` mỗi vòng; đặc biệt `k * n` dạng `smul.with.overflow` cản LLVM giảm sức mạnh (strength reduction) phép nhân `k * n + j` thành phép cộng `b_idx += n`. Trong `sieve`, `j += p` vẫn phải kiểm tràn mỗi vòng vì LLVM không biết `n <= i64::MAX - p`.
    2. **Kiểm biên `Vec` không được LLVM loại bỏ:** trong `dp`, `prev` và `curr` dựng bằng vòng `list.push` (khác `vec![0; n + 1]` trong `dp/main.rs`) nên LLVM không chứng minh được `prev.len() > n` và `curr.len() > n`, phải giữ cả 5 kiểm biên mảng trong mỗi vòng `j` (cùng lý do cho `marks[j]` trong `sieve` và `a[row_i + k]`, `b[k * n + j]` trong `matmul`).
  - Chi phí riêng của kiểm tràn chỉ số và kiểm biên sau khi đã áp mục 1 + mục 2: **chưa đo** (nên đo lại sau mục 1 và 2 trước khi quyết định triển khai mục này).

- **Đề xuất:**
  - Làm theo nguyên tắc **không dùng `unsafe`** (giữ chặt AGENTS luật 8) bằng kỹ thuật **chuyên biệt vòng đếm an toàn (safe loop versioning)** trong `emit_while` (`codegen.flow:4388-4402`) cho vòng lá đếm chuẩn `while iv < lim { ...; iv += step }` (hoặc `<=`) mà các `list` bị index không bị đổi độ dài (`push`/`pop`/`truncate`/gán lại) trong thân:
    1. **Bước tăng biến đếm không thể tràn:** khi điều kiện là `iv < lim` và bước là `iv += 1`, `iv < i64::MAX` luôn đúng nên phát `iv = iv.wrapping_add(1i64)` (tự đúng mà không cần tiền kiểm).
    2. **Tiền kiểm O(1) trước vòng (nhánh nhanh + nhánh dự phòng nguyên bản):** khi mọi chỉ số trên mỗi list `xs` trong thân có dạng tuyến tính đơn giản theo `iv` (`iv`, `iv - 1`, `base + iv`, `iv * stride + off`) và các biến phụ (`lim`, `step`, `base`, `stride`, `off`) bất biến trong thân:
       - Kiểm **một lần** trước vòng rằng `iv >= 0`, `step > 0`, `lim.checked_add(step)` hợp lệ (khi `step != 1`), và biên nhỏ nhất/lớn nhất của từng biểu thức chỉ số đều không tràn `i64` và `< xs.len()`.
       - Trong nhánh nhanh (100% Rust an toàn): rebind slice đúng khoảng (`let __a = &a[row_i as usize..ae as usize];`, `let __prev = &prev[..=hi];`, `let __curr = &mut curr[..=hi];`, `let __marks = &mut marks[..n as usize];`) và đổi phép toán chỉ số đã được chứng minh không tràn sang `wrapping_add`/`wrapping_mul` (kết hợp strip-mining `tick()` ở mục 2). LLVM thấy chỉ số nằm gọn trong độ dài slice sẽ xoá kiểm biên và tự giảm sức mạnh `k.wrapping_mul(n).wrapping_add(j)` thành cộng `n`.
       - Nếu tiền kiểm sai (tức sẽ có tràn số hoặc vượt biên ở một lượt nào đó): chạy **nhánh dự phòng** giữ nguyên codegen có kiểm tràn và kiểm biên đầy đủ.
  - **Rủi ro & ngữ nghĩa phải giữ:**
    - **Không `unsafe`:** tuyệt đối không sinh `get_unchecked` vào `main.rs` (AGENTS luật 8).
    - **Tràn số `E4005` & vượt biên & dòng lỗi:** bất kỳ đầu vào nào có thể tràn `i64` hoặc vượt biên mảng (ví dụ `p <= 0`, `row_i < 0`, `n * n` tràn `i64`, `prev.len() <= n`) đều rẽ sang nhánh dự phòng và panic đúng lượt, đúng mã `E4005`/index out of bounds, đúng `(dòng N)`. Các phép tính giá trị không phải chỉ số (như `prev[j - 1] + 1` trong `dp`) vẫn giữ `overflow-checks = true`.
    - **Kích thước mã sinh ra:** chỉ áp cho vòng lá ngắn (ví dụ ≤ 15 câu lệnh trong thân) và giới hạn đúng các mẫu tuyến tính đơn giản để tránh phình `main.rs` và thời gian biên dịch `rustc`.
    - Không đổi `RUNTIME_CONTRACT_VERSION`, không ảnh hưởng capability, codegen tất định.

- **Cách kiểm chứng:**
  - Đo `cargo run -q -p flow-tools -- suite perf` (`matmul`, `dp`, `sieve`) trước/sau để xác nhận lợi ích thực; thêm ca test âm tính với `step = 0`, `base` âm, `n` gần `i64::MAX` (tràn `E4005`), và mảng ngắn hơn `n` (index out of bounds đúng dòng) trong `tests/suite/logic/`.
