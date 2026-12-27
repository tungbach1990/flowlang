# Đánh giá độc lập Flow và kế hoạch cải tiến

Đánh giá độc lập trên trạng thái cây làm việc ngày 2026-12-25, dựa trên đọc trực tiếp mã nguồn compiler tự host (`compiler-v3/`), runtime (`crates/flow-core`, `crates/flow-std`), registry (`registry/*.toml`), spec (`specs/`) và demo (`demos/`). Phiên này **không chạy lệnh shell**; mọi số đo hiệu năng lấy đúng số đã đo trên máy dev (i7-14700K, Windows 11) hoặc trích có nguồn từ `docs/perf.md` và `docs/v1-readiness.md`, phần chưa đo ghi rõ **"chưa đo"**.

---

## 1. Kết luận

1. Flow đã làm được phần khó nhất mà hầu hết ngôn ngữ mới bỏ dở: compiler tự host deterministic (fixed point 4 tầng), registry là nguồn sự thật cho 225 API, hệ capability hai tầng, và runtime 6 pha có kiểm soát stack/cancellation/observability.
2. Trải nghiệm viết code gần đây tiến bộ rõ nhờ tự unwrap `result`, lệnh không cần tên file, bản stdlib mới (`str.*`, `bytes.*`, stdin) và tắt nhiễu lifecycle cho script.
3. Tuy nhiên, lời hứa cốt lõi **"check sạch ⇒ build sạch và chạy đúng"** hiện **chưa giữ được**: đọc mã nguồn vẫn lộ ngay gần chục ca biên dịch hỏng (`E5003`) hoặc chạy sai im lặng ở đúng các đường dùng phổ biến nhất (`http.post`, `list.sort` trên `float`, `list.reverse`/`list.map` trên `string`, `s = s + f()`, `match` trả biến move).
4. Nút cổ chai lớn nhất cho dự án cỡ vừa–lớn nay không còn là `cargo` (4,6–4,8 s) mà là chính compiler Flow (5,9–6,8 s, riêng `check` 2,4 s cho 19 868 dòng), xuất phát trực tiếp từ việc cấp phát lại bảng API và clone toàn bộ `BTreeMap` trên đường nóng.
5. Mô hình ownership/borrow đang tạo hai thế giới trái ngược: chương trình ≤ 200 hàm được tự mượn, còn vượt ngưỡng đó thì phải rải `clone(...)` khắp nơi (như chính `demos/log-analyzer` và `compiler-v3/`).
6. Chẩn đoán lỗi mới đủ cho máy sửa từng dòng, chưa đủ tốt cho người đọc: parser dừng ở lỗi đầu, không có trích đoạn nguồn `^`, cột lỗi trỏ đầu câu lệnh, và chưa có cảnh báo `W####`.
7. Hệ sinh thái và đa nền tảng còn mỏng: chưa có `pub`/namespace cho kiểu giữa các package, chưa có test trong ngôn ngữ, và CI Linux chưa chạy thật lần nào.
8. **Đã đáng dùng cho:** script tự động hoá nội bộ, công cụ CLI xử lý file/JSON/HTTP/text trên Windows, và các nguyên mẫu web/game wasm nhỏ do AI sinh rồi người duyệt lại.
9. **Chưa nên dùng cho:** dịch vụ production chịu tải công khai trên Linux, thư viện tái sử dụng nhiều package, mã cần mật mã/regex chuẩn, hay dự án cam kết ổn định API dài hạn.

---

## 2. Điểm theo từng mặt

| Mặt | Điểm (/10) | Lý do |
|---|---:|---|
| Cú pháp | 7,5 | Ít từ khoá (26 từ khoá, phẳng, không method/generic) nên dễ đọc, nhưng thiếu `if`/khối biểu thức, literal âm trong `match` (`compiler-v3/compiler/parser.flow:341-355`), và còn để `enum`/`true`/`false` lẫn `inout borrow` lọt qua parser (`compiler-v3/compiler/parser.flow:55,74-75,895-907`). |
| Hệ kiểu | 6,0 | Đủ kiểu thực dụng (`record`, enum đệ quy, `option`, `result`, `bytes`, `fn(T)->U`), nhưng checker và codegen suy luận lệch nhau: `list_elem_scan` hỏng với kiểu lồng (`compiler-v3/compiler/checker.flow:767-788`), `codegen` giữ nguyên `"T"`/`"unknown"` cho generic/HOF (`compiler-v3/compiler/codegen.flow:2058-2064,2444`), và không có namespace kiểu giữa các module (`specs/language.md:45`). |
| Xử lý lỗi | 7,5 | Một đường thống nhất (`result` tự propagate + `try/catch` + `fail()` fatal) rất sạch, nhưng hợp đồng "không cần `?`" bị thủng ở 5 vị trí codegen (`compiler-v3/compiler/codegen.flow:1118,2079,2383,2530,2828`) và `try` vẫn cấm `return`/`break`/`continue` (`compiler-v3/compiler/checker.flow:3604,4326`). |
| Chẩn đoán lỗi | 5,0 | Đã có mã lỗi ổn định, gom tới 10 lỗi checker và did-you-mean cho `E2001` (`compiler-v3/compiler/checker.flow:1170-1208`), nhưng parser vẫn dừng ở lỗi đầu (`compiler-v3/compiler/parser.flow:90-98`), vị trí chỉ lấy theo câu lệnh (`compiler-v3/compiler/checker.flow:3608-3620`), không có trích đoạn `^` (`compiler-v3/cli/main.flow:2591-2610`) và không có cảnh báo `W####`. |
| Thư viện chuẩn | 7,0 | 225 API/20 module có `registry/*.toml` làm nguồn sự thật đã phủ tốt CLI/file/JSON/HTTP/mã hoá/DB, nhưng `http.post` thiếu default ở codegen (`compiler-v3/compiler/codegen.flow:1722`), `list.sort` hỏng trên `float` (`crates/flow-core/src/core.rs:251`), thiếu regex/RNG bảo mật (`crates/flow-core/src/math.rs:394-417`), và `list.range` ngoài `for` không có trần cấp phát (`crates/flow-core/src/core.rs:235`). |
| Tốc độ build | 6,5 | Chương trình nhỏ rất nhanh (`hello` 0,3 s, `todo-cli` 0,7 s nhờ `write_if_changed` và cache target chung), nhưng compiler 19 868 dòng tốn 10,6–11,5 s với phần Flow chiếm 5,9–6,8 s do `api_spec()` cấp phát lại cả bảng và `check_call` clone `api_params` trên từng lời gọi (`compiler-v3/compiler/codegen.flow:1524-1531`, `compiler-v3/compiler/checker.flow:3093`). |
| Tốc độ chạy | 8,5 | Dịch sang Rust native cho tốc độ ngang Rust thuần (median 1,02× ở `docs/perf.md:45`; `for … in list.range` 200 triệu lượt 293 ms), nhưng `FlowString` chuyển đổi ở biên API và `__FLOW_LINE` cập nhật trước mọi câu lệnh đơn (`compiler-v3/compiler/codegen.flow:2575-2585`) làm tăng kích thước code sinh và ~12 % chi phí vòng nóng (theo `docs/20261221.md:364-370`). |
| Đồng thời | 7,0 | Async ẩn cho I/O + `parallel limit N` + `job` trong runtime giảm mạnh độ phức tạp cho người viết, nhưng `parallel` vẫn tạo thread OS + `block_on` thay vì task async và clone toàn bộ biến trong scope kể cả không dùng (`compiler-v3/compiler/codegen.flow:2989-3036`), còn WS trên nhiều service chưa tách theo listener (`crates/flow-std/src/api.rs:514-525`). |
| An toàn / quyền | 7,0 | Fail-closed (`grants::allows` mặc định từ chối), kiểm redirect HTTP, chặn SQL literal/mật khẩu tĩnh (`E2020`/`E2021`) và trần stack `E4005` (`crates/flow-core/src/runtime.rs:942-1000`) là điểm sáng hiếm có, nhưng scope `fs.*` vẫn so thuần từ vựng không xử lý symlink (`crates/flow-core/src/grants.rs:148-218`), `process::kill` không gọi `allows` lúc chạy (`crates/flow-std/src/process.rs:429`), và `api::error_response` lộ `error.message` thô (`crates/flow-std/src/api.rs:248-252`). |
| Công cụ | 6,0 | CLI một cửa (`run`/`check`/`build`/`fmt`/`init`/`inspect`/`diff`/`vendor`/`cache`) và mặc định không cần tên file rất gọn, nhưng `fmt` chỉ chỉnh thụt lề (`compiler-v3/compiler/fmt.flow:1-12`), `flow test` chỉ so golden chưa có `assert`, chưa có LSP/tô màu, và `cli/main.flow` còn nhánh `inspect` chết (`compiler-v3/cli/main.flow:1995,2125`) lẫn `build_web` in đôi `dist` (`compiler-v3/cli/main.flow:1726,2040`). |
| Tài liệu | 7,5 | Kỷ luật đồng bộ tài liệu tốt (`api-reference.md` tự sinh, `check-docs`/`check-demos` kiểm bằng máy), nhưng còn vài chỗ lệch thật so với code: `docs/ai-guide.md:148` dạy `a & 0xFF` trong khi lexer không có hex (`compiler-v3/compiler/lexer.flow:172-200`), và bảng trạng thái `specs/runtime.md:14-23` vẫn ghi M2–M6 `❌ chưa có`. |
| Độ chín của compiler | 6,5 | Tự host 4 tầng deterministic và bộ gate dày là thành quả lớn, nhưng độ lặp và ghép chuỗi thủ công trong `codegen.flow` (trùng nguyên khối `WsConn` ở `compiler-v3/compiler/codegen.flow:1874-1942`, trùng nhánh `rust_ty` ở `534-558`, chệch pha checker↔codegen) cho thấy compiler cần một đợt siết chặt bất biến trước khi thêm tính năng mới. |

---

## 3. Lỗi thật tìm được khi đọc code

Tất cả các lỗi dưới đây đều mới (chưa nằm trong các mục đã xử lý của `docs/v1-readiness.md`, `docs/learngo.md`, `docs/20261221.md`, `specs/bootstrap-gaps.md`, `docs/pony.md`). Vì phiên này không chạy compiler/rustc, mọi kết quả sai đều là **suy luận trực tiếp từ mã nguồn đọc được**, kèm mức chắc chắn rõ ràng.

### L1. `http.post` thiếu `or_default` cho `content_type`/`body` (và nhánh sync thiếu hẳn tham số `content_type`) — `check` sạch, `build` hỏng

- **Vị trí:** `compiler-v3/compiler/codegen.flow:1722` (nhánh `http.post_async`) và `compiler-v3/compiler/codegen.flow:1726` (nhánh `http.post`), đối chiếu `registry/http.toml:25-33` và `crates/flow-std/src/http.rs:50-58`.
- **Nguyên nhân:** `registry/http.toml` khai `body` không bắt buộc và `content_type` có `default = "application/json"`. Nhưng `codegen.flow:1722` ghép thẳng `", &" + pick(..., "content_type", 2) + ", "` không qua `or_default`, nên khi bỏ qua `content_type` (hoặc `body`) codegen phát `&, ` (lỗi cú pháp Rust). Riêng nhánh đồng bộ `codegen.flow:1726` chỉ truyền **5 đối số** (bỏ quên hẳn `content_type`) cho `flow_std::http::post` vốn nhận **6 đối số**.
- **Chương trình tái hiện:**
  ```flow
  use http
  // Flow.toml cấp "network.http" = ["example.com:443/**"]
  let res = http.post("https://example.com/api", "{\"a\":1}")
  print(res.status)
  ```
- **Kết quả sai dự kiến:** `flow check` ra `ok`; `flow build` lỗi `E5003` vì Rust sinh ra chứa `flow_std::http::post_async(&..., &..., &, std::time::Duration::from_millis(5000u64), ...)`.
- **Kết quả đúng:** Build sạch với mặc định `body = ""` và `content_type = "application/json"`.
- **Mức chắc chắn:** **Cao** (đọc trực tiếp biểu thức nối chuỗi sinh mã Rust).

### L2. Tự unwrap `result` bị bỏ sót ở 5 vị trí trong `codegen.flow` — `check` sạch, `build` hỏng

- **Vị trí:**
  1. Gọi hàm người dùng: `compiler-v3/compiler/codegen.flow:2079` (`emit_expr`, không `unwrap_value` khi tham số không phải `result`), trong khi `compiler-v3/compiler/checker.flow:3051` chấp nhận.
  2. Map literal: `compiler-v3/compiler/codegen.flow:1118` (`emit_map_lit` không `unwrap_value`), trong khi `compiler-v3/compiler/checker.flow:2044-2053` chấp nhận (và `emit_list` ở `1100` đã gọi `unwrap_value`).
  3. Dựng variant enum: `compiler-v3/compiler/codegen.flow:2383` (`emit_enum_call` không `unwrap_value`), trong khi `compiler-v3/compiler/checker.flow:3124` chấp nhận.
  4. Tích luỹ chuỗi `s = s + f()`: `compiler-v3/compiler/codegen.flow:2828` (nhánh `push_str_target` gọi `emit_ref` không qua `unwrap_value`), trong khi `compiler-v3/compiler/checker.flow:1935` chấp nhận `string + result<string, error>`.
  5. Chỉ số khi gán `xs[f()] = v`: `compiler-v3/compiler/codegen.flow:2530` (`place_text` không `unwrap_value`), đồng thời `compiler-v3/compiler/checker.flow:3864-3873` không kiểm `result_path_ok` cho chỉ số gán.
- **Chương trình tái hiện:**
  ```flow
  enum Boxed { Val(n: int) }
  fn twice(x: int) -> int { return x * 2 }

  print(twice(int("21")))
  let m: map<string, int> = {"a": int("1"), "b": 2}
  let b = Boxed.Val(int("5"))
  var s = "x:"
  s = s + str.substring("hello", 0, 2)
  var xs = [10, 20]
  xs[int("0")] = 99
  print(str(map.len(m)) + " " + s + " " + str(xs[0]))
  ```
- **Kết quả sai dự kiến:** `flow check` ra `ok`; `flow build` lỗi `E5003` (rustc `E0308` truyền `FlowResult<i64>` cho `i64`/`BTreeMap`/`Boxed::Val`/`push_str(&FlowResult<FlowString>)`, và `E0605` cast `FlowResult<i64> as usize`).
- **Kết quả đúng:** Build sạch và in `42` rồi `2 x:he 99` (và nếu `xs[int("0")] = 99` nằm trong hàm không trả `result` thì `flow check` phải báo `E2003`).
- **Mức chắc chắn:** **Cao** (truy vết trực tiếp từng cặp `checker.flow` ↔ `codegen.flow`).

### L3. API generic `dispatch = "registry"` (`list.reverse/sort/concat/slice`, `map.remove`, `pg.transaction`) giữ nguyên `"T"` trong kiểu của codegen — `check` sạch, chạy SAI hoặc `build` hỏng

- **Vị trí:** `compiler-v3/compiler/codegen.flow:2058-2064` (trả thẳng `spec_ty = spec.returns` mang `"list<T>"`/`"option<T>"`/`"result<T, error>"`), đối chiếu `compiler-v3/compiler/checker.flow:3153-3173` (có thế kiểu `T`) và `compiler-v3/compiler/codegen.flow:1066,1322,2174,2235,2902`.
- **Nguyên nhân:** Vì `ys` lưu vào `g.env` với kiểu `"list<T>"`, phần tử `ys[0]` có kiểu `"T"` thay vì `"string"`. Khi `first_ty != "string"`, `len(ys[0])` (`codegen.flow:2235`) phát `.len()` (đếm byte UTF-8) thay vì `.chars().count()` (đếm ký tự Unicode); `ys[0] + ys[1]` (`codegen.flow:1066`) rơi vào nhánh số học phát `(ys[0] + ys[1])`; `match ys[0]` (`codegen.flow:1322`) bỏ sót `.as_str()`; `int(ys[0])` (`codegen.flow:2174`) phát `flow_core::ok(ys[0])` thay vì `flow_core::to_int(&ys[0])`; `for ch in ys[0]` (`codegen.flow:2902`) phát `.iter().cloned()`.
- **Chương trình tái hiện (chạy sai im lặng):**
  ```flow
  let ys = list.reverse(["việt"])
  print(len(ys[0]))
  ```
- **Chương trình tái hiện (`check` sạch, `build` hỏng):**
  ```flow
  let ys = list.reverse(["a", "b"])
  print(ys[0] + ys[1])
  ```
- **Kết quả sai dự kiến:** Chương trình 1 `check` sạch, build sạch, in **`6`** (số byte UTF-8) thay vì `4`. Chương trình 2 `check` sạch, build hỏng `E5003` (rustc `E0369: cannot add FlowString to FlowString`).
- **Kết quả đúng:** Chương trình 1 in `4`; chương trình 2 in `ab`.
- **Mức chắc chắn:** **Cao**.

### L4. `emit_list_hof` và `emit_lambda_value` gán kiểu tham số là `"unknown"` và làm rò biến ra `g.env` — `check` sạch, chạy SAI hoặc `build` hỏng

- **Vị trí:** `compiler-v3/compiler/codegen.flow:2443-2450` (`emit_list_hof`), `compiler-v3/compiler/codegen.flow:1077-1082` (`emit_lambda_value`), và `compiler-v3/compiler/codegen.flow:2989,3027` (`emit_parallel`).
- **Nguyên nhân:**
  1. `emit_list_hof` chèn `lambda.param -> "unknown"` thay vì kiểu phần tử suy từ `list_value.ty`, gây đúng chuỗi lỗi như L3 bên trong thân `list.map`/`list.filter`/`list.sort_by` (`len(s)` đếm byte, `s + s` ra `E0369`, `match s` thiếu `.as_str()`).
  2. Cả `emit_list_hof` và `emit_lambda_value` không khôi phục `g.env` sau khi phát thân lambda, làm `lambda.param` rò ra scope ngoài: `parallel` chạy sau đó tự sinh `let __flow_cap_z = z.clone();` cho biến `z` không tồn tại trong Rust, hoặc ghi đè kiểu của biến ngoài cùng tên thành `"unknown"`.
- **Chương trình tái hiện 1 (chạy sai im lặng):**
  ```flow
  let lens = list.map(["việt"], s => len(s))
  print(lens[0])
  ```
- **Chương trình tái hiện 2 (`check` sạch, `build` hỏng):**
  ```flow
  let ys = list.map([1, 2], z => z + 1)
  parallel item in ys limit 1 {
      print(item)
  }
  ```
- **Kết quả sai dự kiến:** Chương trình 1 in **`6`** thay vì `4` (và `s => s + s` lỗi rustc `E0369`). Chương trình 2 `check` sạch, build hỏng `E5003` (rustc `E0425: cannot find value z in this scope`).
- **Kết quả đúng:** Chương trình 1 in `4`; chương trình 2 build sạch và in `2`, `3`.
- **Mức chắc chắn:** **Cao**.

### L5. `list.sort` trên `list<float>` — `check` sạch, `build` hỏng

- **Vị trí:** `compiler-v3/compiler/checker.flow:1671` (`sortable_ty`), `registry/core.toml:357`, `specs/language.md:274` đối chiếu `crates/flow-core/src/core.rs:251`.
- **Nguyên nhân:** Spec, registry và `sortable_ty` đều khai báo `list.sort` nhận `float` (và `list<option<float>>`, …), nhưng hàm Rust `pub fn list_sort<T: Ord + Clone>` đòi `T: Ord` trong khi `f64` của Rust chỉ có `PartialOrd`.
- **Chương trình tái hiện:**
  ```flow
  let xs = list.sort([3.0, 1.5, 2.0])
  print(xs[0])
  ```
- **Kết quả sai dự kiến:** `flow check` ra `ok`; `flow build` lỗi `E5003` (rustc `E0277: the trait bound f64: Ord is not satisfied`).
- **Kết quả đúng:** Build sạch và in `1.5`.
- **Mức chắc chắn:** **Cao**.

### L6. Suy luận `borrow` (`load.flow:660`) và `check_match` (`checker.flow:2541-2625`) bỏ qua move trong nhánh `match` và `Pattern.Bind` — `check` sạch, `build` hỏng

- **Vị trí:** `compiler-v3/compiler/load.flow:660-666` (`scan_arms`) và `compiler-v3/compiler/checker.flow:2541-2625` (`check_match`).
- **Nguyên nhân:**
  1. `scan_arms` gọi `scan_expr(..., arm.body, params, false, state)` (cứng `in_move = false`), nên `apply_borrow` tưởng tham số `r: R` trả qua `match` không bị move và đổi chữ ký thành `r: &R`. Trong khi `check_match` không gọi `apply_move` cho `arm.body`, còn `check_return` gọi `apply_move` trên node `Match` (có `place_probe == ""`) nên bỏ qua `E2016`.
  2. `check_match` cũng không gọi `apply_move` cho `arm.body` (khi trả biến move như `xs`) và không gọi `apply_move` cho `scrutinee` khi nhánh có `Pattern.Bind(ys)`.
- **Chương trình tái hiện 1 (chương trình hợp lệ bị hỏng build vì `apply_borrow`):**
  ```flow
  record R { x: int }
  fn pick(r: R, flag: bool) -> R {
      return match flag {
          true => r,
          false => R { x: 0 },
      }
  }
  print(pick(R { x: 1 }, true).x)
  ```
- **Chương trình tái hiện 2 (use-after-move lọt qua `check`):**
  ```flow
  let xs = [1, 2]
  let ys = match true {
      true => xs,
      false => [3],
  }
  print(len(xs))
  ```
- **Kết quả sai dự kiến:** Chương trình 1 `check` sạch, build hỏng `E5003` (rustc `E0308`: nhánh `true` trả `&R`, nhánh `false` trả `R`). Chương trình 2 `check` sạch, build hỏng `E5003` (rustc `E0382: borrow of moved value: xs`).
- **Kết quả đúng:** Chương trình 1 build sạch và in `1`; chương trình 2 bị `flow check` chặn bằng `E2004`.
- **Mức chắc chắn:** **Cao**.

### L7. Ba từ khoá nghiêm ngặt của Rust (`enum`, `true`, `false`) lọt qua cả parser lẫn checker — `check` sạch, `build` hỏng

- **Vị trí:** `compiler-v3/compiler/parser.flow:55,74-75` (`is_ident_like`) và `compiler-v3/compiler/checker.flow:3693-3747` (`rust_keyword`).
- **Nguyên nhân:** `is_ident_like` chấp nhận mọi từ khoá Flow làm định danh (gồm `KwEnum`, `KwTrue`, `KwFalse`), dựa vào `checker.flow` (`rust_keyword`) để chặn tên trùng từ khoá Rust. Danh sách `rust_keyword` quên mất 3 từ khoá nghiêm ngặt của Rust 2021 là `"enum"`, `"true"`, `"false"`.
- **Chương trình tái hiện:**
  ```flow
  let enum = 1
  let true = 2
  print(enum)
  ```
- **Kết quả sai dự kiến:** `flow check` ra `ok`; `flow build` lỗi `E5003` (rustc báo lỗi cú pháp `expected identifier, found keyword enum`/`true`).
- **Kết quả đúng:** `flow check` chặn ngay bằng `E1001`.
- **Mức chắc chắn:** **Cao**.

### L8. `check_field` bỏ sót kiểm tra field trên kiểu không có field, và `check_type_refs` không kiểm vế lỗi của `result<T, E>` — `check` sạch, `build` hỏng

- **Vị trí:** `compiler-v3/compiler/checker.flow:2102-2119` (`check_field`) và `compiler-v3/compiler/checker.flow:4812-4814` (`check_type_refs`) + `compiler-v3/compiler/codegen.flow:573-582` (`rust_ty`).
- **Nguyên nhân:**
  1. `check_field` (dùng cho `expr.field` không phải đường dẫn biến trần, ví dụ `"abc".length`, `xs[0].foo`, `Empty {}.foo`) không gọi `field_impossible`, `enum_type_exists`, kiểm `error` hay kiểm `record_names` như `check_path` (`checker.flow:1854-1870`).
  2. `check_type_refs` cho `result<T, E>` chỉ kiểm `T` qua `result_payload`, không kiểm vế thứ hai phải là `error`; `codegen.flow:573-582` chỉ cắt hậu tố `,error` nên phát `flow_core::FlowResult<i64,string>` (sai số tham số kiểu).
- **Chương trình tái hiện:**
  ```flow
  fn bad() -> result<int, string> { return ok(1) }
  print("abc".length)
  ```
- **Kết quả sai dự kiến:** Cả hai dòng đều `flow check` sạch (`ok`), rồi `flow build` hỏng `E5003` (rustc `E0107` cho `FlowResult<int,string>` và `E0609` cho `FlowString.length`).
- **Kết quả đúng:** `flow check` báo `E2003` cho `result<int, string>` và `E2009` cho `"abc".length`.
- **Mức chắc chắn:** **Cao**.

### L9. `list_elem_scan` không đếm độ sâu `<...>` — báo lỗi OAN `E2003` trên chương trình hợp lệ có `list<option<T>>`

- **Vị trí:** `compiler-v3/compiler/checker.flow:767-795` (`list_elem_scan` và `option_elem`).
- **Nguyên nhân:** `list_elem_scan` dừng ở dấu `>` đầu tiên mà không theo dõi độ sâu `<` (dù `inner_of` ở `checker.flow:182` đã có bộ đếm độ sâu). Với `"list<option<int>>"`, `list_elem_scan` trả `"option<int"` (thiếu `>`). Khi vào `if let`, `option_elem` cắt `substring(7, len - 1)` thành `"in"` (cắt mất chữ `t`).
- **Chương trình tái hiện:**
  ```flow
  for o in [some(1)] {
      if let v = o {
          print(v + 1)
      }
  }
  ```
- **Kết quả sai dự kiến:** `flow check` từ chối oan với `E2003: '+' chỉ dùng cho số (int/float) hoặc '+' cho string, thấy in và int`.
- **Kết quả đúng:** `flow check` ra `ok`, chạy in `2`.
- **Mức chắc chắn:** **Cao**.

### L10. Các lỗi nhỏ hơn có bằng chứng trực tiếp trong mã nguồn

| Lỗi | Vị trí | Tái hiện / tác động | Mức chắc chắn |
|---|---|---|---|
| Cả `inout` và `borrow` trên cùng tham số | `compiler-v3/compiler/parser.flow:895-907`, `compiler-v3/compiler/codegen.flow:3157-3165` | `fn f(inout borrow x: int) { x += 1 }`: `check` sạch (`muts[x] = true`), codegen ghi đè `&mut` bằng `&` rồi phát `*x += 1i64` → rustc `E0594` (`E5003`). | **Cao** |
| Nuốt lỗi bind/capability ở WS blocking | `crates/flow-std/src/api.rs:284-300` | `serve_all_with_ws` gọi `let _ = crate::http::serve_with_ws(...)` trong thread rồi luôn trả `Ok(())`: cổng bị chiếm (`E4009`) hoặc ngoài scope `net.listen` (`E3002`) bị nuốt im lặng (vi phạm AGENTS §6). | **Cao** |
| `api::error_response` sinh JSON hỏng & lộ message thô | `crates/flow-std/src/api.rs:248-252` | Chỉ `.replace('"', "'")`, không escape `\`/`\n`/`\r`/`\t` và trả thẳng `error.message` (trái `crates/flow-std/src/http.rs:892`). | **Cao** |
| Tài liệu dạy cú pháp không tồn tại (`0xFF`) | `docs/ai-guide.md:148`, `compiler-v3/compiler/lexer.flow:172-200` | Bảng "Muốn X viết Y" dạy `a & 0xFF`, nhưng lexer chỉ đọc chữ số thập phân nên `0xFF` báo `E1001`. | **Cao** |
| `list.range` không giới hạn cấp phát ngoài `for` | `crates/flow-core/src/core.rs:235` | `let xs = list.range(0, 10000000000)` cố cấp phát 80 GB thay vì có trần (khác `str.repeat` trần 64 MB ở `core.rs:152`). | **Trung bình–Cao** (tuỳ allocator/RAM máy chạy) |

---

## 4. Kế hoạch cải tiến

Xếp theo **giá trị cho người dùng / công sức** (cao xuống thấp). Mọi việc dưới đây đều tuân thủ ràng buộc: **không thêm dependency**, **không thêm cú pháp khi thư viện làm được**, **không sửa tiêu chí test để xanh**, **output codegen tất định**, và **không dùng API mới trong `compiler-v3/`** (`str.starts_with`/`ends_with`/`index_of`/`lines`/`upper`/`lower`/`repeat`, `list.contains`/`reverse`/`range`, `bytes.to_hex`/`base64`/`sha256`, `os.read_line`/`read_all`, `math.random_int`) để `bootstrap/flowc` cũ vẫn biên dịch được `compiler-v3/`.

> **Sơ đồ đụng file để điều phối song song/tuần tự:**
> - Nhóm đụng `compiler-v3/compiler/codegen.flow`: **V1 → V2 → V3 → V7** (chạy tuần tự).
> - Nhóm đụng `compiler-v3/compiler/checker.flow`: **V2 → V5 → V6 → V7** (chạy tuần tự với nhau; V1 chạy song song được với V4, V5, V8, V9).
> - Nhóm độc lập hoàn toàn (chạy song song với nhóm compiler ngay từ đợt 1): **V4** (`flow-core/src/core.rs`), **V8** (`cli/main.flow` + `docs/ai-guide.md`), **V9** (`flow-std/src/api.rs`).

---

### V1. Vá `http.post` thiếu default `content_type`/`body` và nhánh đồng bộ sai số đối số

- **Mục tiêu:** Mọi lời gọi `http.post(url)` hoặc `http.post(url, body)` theo đúng `registry/http.toml` đều biên dịch sạch ở cả đường async lẫn đồng bộ.
- **File và hàm cần sửa:**
  - `compiler-v3/compiler/codegen.flow`: hàm `emit_module_call` (dòng 1722 và 1726).
- **Thiết kế cụ thể:**
  - Dòng 1722 (`name == "http.post_async"`): bọc `body` bằng `or_default(pick(clone(texts), clone(names), "body", 1), "String::new()")` và bọc `content_type` bằng `or_default(pick(clone(texts), clone(names), "content_type", 2), "String::from(\"application/json\")")`.
  - Dòng 1726 (`name == "http.post"`): truyền đủ **6 đối số** khớp `flow_std::http::post(url, body, content_type, timeout, retries, headers)` với cùng hai `or_default` ở trên, và sửa chỉ số vị trí `timeout` = 3, `retries` = 4, `headers` = 5 (hiện đang lệch 2/3/4).
- **Ca kiểm:**
  - Thêm `checks/negative/ok_http_post_defaults.flow` (có `// expect: ok` và `// flowc: ok`, gọi `http.post("https://example.com/a")` và `http.post("https://example.com/a", "{}")` bên trong hàm không chạy hoặc bọc `if false { ... }`; lưu ý cần `Flow.toml` hoặc chỉ đặt ca build trong `tests/suite/function/http-post-defaults/` gồm `Flow.toml` cấp `"network.http" = ["example.com:443/**"]`, `main.flow` chứa `if false { let _ = http.post("https://example.com/a"); let _ = http.post("https://example.com/a", "{}"); } print("ok")`, `main.out` = `ok`). Dùng `tests/suite/function/http-post-defaults/` để kiểm cả `flow check` lẫn `flow build` + chạy thật.
- **Docs/spec phải sửa:** Không cần (đây là sửa code cho khớp `registry/http.toml` và `docs/api-reference.md`).
- **Rủi ro:** Rất thấp; không ảnh hưởng lời gọi đã truyền đủ `content_type`, không đổi golden hiện có (vì chưa golden nào bỏ `content_type`).
- **Phụ thuộc / đụng file:** Đụng `codegen.flow` (chạy trước V2, V3, V7).

---

### V2. Hoàn tất tự unwrap `result` ở 5 vị trí còn sót trong codegen + kiểm `result_path_ok` cho chỉ số gán

- **Mục tiêu:** Đóng kín hợp đồng `specs/language.md` §5 ("mọi vị trí cần `T` đều tự unwrap `result`") cho lời gọi hàm người dùng, map literal, dựng enum, `s = s + f()`, và chỉ số gán `xs[f()] = v`.
- **File và hàm cần sửa:**
  - `compiler-v3/compiler/codegen.flow`: `emit_map_lit` (:1118), `emit_call` nhánh `raw_sig != none()` (:2079), `emit_enum_call` (:2383), `place_text` (:2530), `emit_assign` nhánh `push_str_target` (:2828).
  - `compiler-v3/compiler/checker.flow`: `check_assign` (:3864-3873).
- **Thiết kế cụ thể:**
  - `emit_map_lit`: đổi `let value = emit_expr(current, value_id)?` → `let value = unwrap_value(emit_expr(current, value_id)?)?`.
  - `emit_enum_call`: đổi `let value = emit_expr(current, arg.value)?` → `let value = unwrap_value(emit_expr(current, arg.value)?)?`.
  - `place_text`: đổi `let value = emit_expr(current, idx)?` → `let value = unwrap_value(emit_expr(current, idx)?)?`.
  - `emit_assign` (nhánh `if let target_id = check.target`): đổi `let rhs = emit_ref(target.g, target_id)?` → `let rhs = unwrap_value(emit_ref(target.g, target_id)?)?`.
  - `emit_call` (nhánh `raw_sig != none()`): với mỗi đối số tại `arg_index`, kiểm `let want_res = arg_index < len(clone(want_params)) && (starts(clone(want_params[arg_index]), "result<") || starts(clone(want_params[arg_index]), "&result<"))`. Nếu `!arg.ref_mut && !want_res`, gọi `unwrap_value(...)` trước khi thêm `&` (nếu tham số `borrow`, `&expr?` trong Rust có độ ưu tiên đúng là `&(expr?)`).
  - `checker.flow` `check_assign` (trong vòng `for step in clone(place.steps)`): nếu `starts(clone(index_value.ty), "result<") && !result_path_ok(index_st)` thì trả `err("E2003: chỉ số gán là result nhưng scope không có đường trả lỗi — dùng \`try\` hoặc hàm trả result")`, đồng thời gọi `index_st = apply_move(index_st, index_expr, clone(index_value.ty))?` nếu biến `result` bị move qua unwrap.
- **Ca kiểm:**
  - `checks/negative/assign_index_result_no_path.flow` (`// expect: E2003`, hàm `fn f(inout xs: list<int>) { xs[int("0")] = 1 }`).
  - `tests/suite/function/auto-unwrap-all/main.flow` + `main.out`: kiểm đủ cả 5 vị trí (gọi hàm người dùng thường + hàm nhận `borrow` + hàm nhận `result` nguyên vẹn, map literal, enum variant, `s = s + str.substring(...)`, `xs[int("0")] = 99`), kỳ vọng build sạch và in đúng giá trị.
- **Docs/spec phải sửa:** Không cần đổi spec (`specs/language.md` §5 đã nêu quy tắc này); nếu muốn gọn, kiểm lại không có ngoại lệ sai trong `docs/ai-guide.md` §3.3.
- **Rủi ro:** Khi hàm người dùng khai báo tham số `result<T, error>` (như hàm nhận kết quả thô), điều kiện `want_res` bảo đảm không unwrap nhầm. Cần giữ thứ tự: kiểm `arg.ref_mut` trước vì `inout` không thể là biểu thức `result` unwrap.
- **Phụ thuộc / đụng file:** Đụng `codegen.flow` và `checker.flow` (chạy sau V1, trước V3, V5, V6, V7).

---

### V3. Thế kiểu generic trong `codegen.flow` cho API `dispatch = "registry"` và tham số lambda + đóng rò `g.env`

- **Mục tiêu:** Codegen biết đúng kiểu cụ thể (`string`, `list<int>`, …) sau `list.reverse`/`sort`/`concat`/`slice`, `map.remove`, `pg.transaction` và bên trong `list.map`/`filter`/`sort_by`, đồng thời không làm rò tên tham số lambda ra `g.env` cho `parallel` phía sau.
- **File và hàm cần sửa:**
  - `compiler-v3/compiler/codegen.flow`: `emit_call` nhánh `if let spec = api_spec(name)` (:2058-2064), `emit_list_hof` (:2424-2472), `emit_lambda_value` (:1077-1082), thêm helper thuần `subst_registry_ret(name: string, spec_ret: string, arg_tys: list<string>) -> result<string, error>`.
- **Thiết kế cụ thể:**
  - Helper `subst_registry_ret(name, spec_ret, arg_tys)`:
    - Nếu `(name == "list.sort" || name == "list.concat" || name == "list.reverse")` và `len(arg_tys) > 0 && starts(clone(arg_tys[0]), "list<")`: trả `ok(clone(arg_tys[0]))`.
    - Nếu `name == "list.slice"` và `len(arg_tys) > 0 && starts(clone(arg_tys[0]), "list<")`: trả `ok("result<" + clone(arg_tys[0]) + ",error>")`.
    - Nếu `name == "map.remove"` và `len(arg_tys) > 0 && starts(clone(arg_tys[0]), "map<")`: cắt phần sau `string,` (bỏ dấu `>` cuối và `str.trim`) thành `val_ty`; nếu `val_ty != ""` trả `ok("option<" + val_ty + ">")`.
    - Nếu `name == "pg.transaction"` và `len(arg_tys) > 0 && arg_tys[0] != "unknown"`: trả `ok("result<" + clone(arg_tys[0]) + ",error>")`.
    - Mặc định trả `ok(spec_ret)`.
  - Trong `emit_call` nhánh `api_spec`: gọi `let spec_ty = subst_registry_ret(clone(name), clone(spec.returns), clone(call_args.tys))?`.
  - Trong `emit_list_hof`:
    - Trích `elem_ty`: nếu `starts(clone(list_value.ty), "list<")`, `elem_ty = str.substring(clone(list_value.ty), 5, len(clone(list_value.ty)) - 1)?`; ngược lại `"unknown"`.
    - Lưu `let saved_env = clone(list_value.g.env)` trước khi `map.insert(body_g.env, lambda.param, elem_ty)`.
    - Sau `let body = emit_expr(body_g, lambda.body)?`, khôi phục `var out_g = body.g; out_g.env = saved_env;` rồi trả `out_g` (và truyền `out_g` cho `desc_id` ở nhánh `sort_by`).
  - Trong `emit_lambda_value`: lưu `let saved_env = clone(g.env)` trước `map.insert`, khôi phục `out_g.env = saved_env` trước khi `return`.
- **Ca kiểm:**
  - `checks/negative/ok_parallel_after_hof.flow` (`// expect: ok`, `// flowc: ok`: `list.map` rồi `parallel`, tương tự `ok_parallel_after_scopes.flow`).
  - `tests/suite/function/generic-string-ops/main.flow` + `main.out`: kiểm `len(list.reverse(["việt"])[0])` = `4`, `list.reverse(["a", "b"])[0] + list.reverse(["a", "b"])[1]` = `"ba"`, `list.map(["việt"], s => len(s))[0]` = `4`, `list.map(["a"], s => s + s)[0]` = `"aa"`, `match list.sort(["a"])[0] { "a" => 1, _ => 0 }` = `1`, `if let v = map.remove(m, "k") { print(len(v)) }` = `4`, và `parallel` sau `list.map`.
- **Docs/spec phải sửa:** Không cần (sửa code cho khớp `specs/language.md` §4.1d và `specs/types.md` §1).
- **Rủi ro:** Trong `tests/golden-v3/*.rs`, nếu có golden chứa `list.map` trên `list<string>` mà dùng biến lambda ở vị trí `emit_expr` (không phải `emit_ref`), codegen có thể thêm `.clone()` cho biến `string` (vốn đúng ngữ nghĩa value của Flow). Người điều phối chạy `flow-tools golden` để xem diff; nếu chỉ là thay đổi hợp lệ của chính sửa lỗi này thì chốt lại golden.
- **Phụ thuộc / đụng file:** Đụng `codegen.flow` (chạy sau V2, trước V7).

---

### V4. Hỗ trợ `list.sort` cho `list<float>` đúng spec bằng trait `FlowOrd`

- **Mục tiêu:** `list.sort` hoạt động thật và tất định trên `list<float>` (cũng như `list<option<float>>`, `list<list<float>>`) đúng như `specs/language.md` và `registry/core.toml` đã hứa.
- **File và hàm cần sửa:**
  - `crates/flow-core/src/core.rs`: thêm trait `pub trait FlowOrd` và đổi chữ ký `pub fn list_sort<T: FlowOrd + Clone>(xs: &[T]) -> Vec<T>`.
- **Thiết kế cụ thể:**
  - Định nghĩa `pub trait FlowOrd { fn flow_cmp(&self, other: &Self) -> std::cmp::Ordering; }`.
  - Implement `FlowOrd` cho:
    - `i64`, `bool`, `u8`, `()`, `String`, `crate::FlowString`, `std::time::Duration`: uỷ quyền `self.cmp(other)`.
    - `f64`: uỷ quyền `self.total_cmp(other)` (chuẩn IEEE 754 totalOrder, tất định với cả `-0.0` và `NaN`, không panic, không cần crate ngoài).
    - `impl<T: FlowOrd> FlowOrd for Vec<T>`: so sánh từng phần tử bằng `flow_cmp`, rồi so độ dài (tự phủ cả `bytes` = `Vec<u8>` và `list<list<T>>` mà không chồng trait!).
    - `impl<T: FlowOrd> FlowOrd for Option<T>`: `None < Some(_)`, `Some(a)` vs `Some(b)` dùng `a.flow_cmp(b)`.
    - `impl<K: FlowOrd, V: FlowOrd> FlowOrd for std::collections::BTreeMap<K, V>`: duyệt `.iter().zip(...)` so `k1.flow_cmp(k2).then_with(|| v1.flow_cmp(v2))`, rồi so độ dài.
  - `pub fn list_sort<T: FlowOrd + Clone>(xs: &[T]) -> Vec<T>`: `let mut out = xs.to_vec(); out.sort_by(FlowOrd::flow_cmp); out`.
- **Ca kiểm:**
  - Unit test trong `crates/flow-core/src/core.rs` (`collection_tools_tests`): kiểm `list_sort(&[3.0, -1.5, 0.0, 2.5])`, `f64::NAN`, `-0.0` vs `0.0`, và `Vec<Option<f64>>`.
  - `tests/suite/unit/26-sort-float.flow` + `26-sort-float.out`: sắp xếp `[3.5, -1.0, 2.0, 0.0]` và in từng phần tử.
- **Docs/spec phải sửa:** `specs/language.md` §4.1d (thêm một câu ngắn: `float` sắp xếp theo IEEE 754 `total_cmp`, tất định với `-0.0`/`NaN`).
- **Rủi ro:** Không đổi đường dẫn hàm hay chữ ký gọi từ codegen nên không cần bump `RUNTIME_CONTRACT_VERSION` hay sinh lại snapshot.
- **Phụ thuộc / đụng file:** Độc lập hoàn toàn (chạy song song được với V1–V3, V5–V9).

---

### V5. Siết chặt checker & parser: `list_elem_scan` theo độ sâu, chặn `enum`/`true`/`false`, `inout borrow`, `check_field` và `result<T, E>` sai `E`

- **Mục tiêu:** Sửa lỗi báo oan trên `list<option<T>>` và chặn 4 lỗ hổng "check sạch ⇒ build hỏng" còn lại trong `parser.flow` và `checker.flow`.
- **File và hàm cần sửa:**
  - `compiler-v3/compiler/parser.flow`: `parse_fn` (:895-907).
  - `compiler-v3/compiler/checker.flow`: `list_elem_scan` (:767-788), `rust_keyword` (:3693-3747), `check_field` (:2102-2119), `check_type_refs` (:4812-4814).
- **Thiết kế cụ thể:**
  - `parser.flow` `parse_fn`: sau nhánh `if current.tokens[current.pos].kind == TokenKind.KwInout`, nếu tiếp theo lại gặp marker `borrow` (tức `ref_mut && borrow`), trả ngay `err(tok.diag("E2017", "tham số không thể vừa là inout vừa là borrow — chọn một", current.tokens[current.pos].line, current.tokens[current.pos].column))` (hoặc đặt `else if` và nếu sau `inout` là `borrow <ident>` thì báo `E2017`).
  - `checker.flow` `list_elem_scan`: thay bằng gọi `inner_of(clone(ty))` (đã có sẵn ở `checker.flow:182` và đã đếm đúng độ sâu `<...>` lẫn bỏ qua `->` của `fn(...) -> ...`)! Kiểm nếu kết quả rỗng thì trả `"unknown"`.
  - `checker.flow` `rust_keyword`: bổ sung `"enum" => true`, `"true" => true`, `"false" => true`.
  - `checker.flow` `check_field`: ngay sau `let base_ty = value.ty`, thêm đủ 4 kiểm tra giống `check_path` (:1854-1870):
    1. `base_ty == "error" && name != "code" && name != "message"` → `E2009`.
    2. `enum_type_exists(clone(value.st.enums), clone(base_ty))` → `E2009`.
    3. `field_impossible(clone(base_ty))` → `E2009`.
    4. `ty == "unknown" && (record_known(clone(value.st.records), clone(base_ty)) || map.get(clone(value.st.globals.record_names), clone(base_ty)) != none())` → `E2009`.
  - `checker.flow` `check_type_refs` (nhánh `starts(clone(text), "result<")`): tách phần trong bằng `inner_of(clone(text))` rồi `split_type_pair(...)` (đã có ở `checker.flow:3325`). Nếu `pair.right != "error"` (gồm cả rỗng như `result<int>`), trả `err("E2003: result phải có dạng result<T, error> ở " + clone(owner) + ", thấy " + clone(text))`; sau đó kiểm đệ quy `pair.left`.
- **Ca kiểm:**
  - `checks/negative/ok_list_option_nested.flow` (`// expect: ok`: `for o in [some(1)] { if let v = o { print(v + 1) } }`).
  - `checks/negative/rust_kw_enum.flow` (`// expect: E1001`: `let enum = 1`).
  - `checks/negative/rust_kw_true.flow` (`// expect: E1001`: `let true = 1`).
  - `checks/negative/inout_and_borrow.flow` (`// expect: E2017`: `fn f(inout borrow x: int) { x += 1 }`).
  - `checks/negative/field_on_expr_primitive.flow` (`// expect: E2009`: `print("abc".length)`).
  - `checks/negative/result_bad_err_type.flow` (`// expect: E2003`: `fn f() -> result<int, string> { return ok(1) }`).
- **Docs/spec phải sửa:** `specs/language.md` §4 (thêm câu: `result<T, E>` chỉ chấp nhận `E = error`; tham số không được vừa `inout` vừa `borrow`), `specs/errors.md` E2017 (ghi thêm trường hợp viết cùng lúc `inout borrow`).
- **Rủi ro:** Cần kiểm `checks/negative/` hiện có không có ca nào cố tình khai `result<int, unknown>` hay dùng `enum`/`true`/`false` làm tên trường/biến.
- **Phụ thuộc / đụng file:** Đụng `parser.flow`, `checker.flow` (chạy sau V2, trước V6, V7).

---

### V6. Vá lỗ hổng move/borrow của `match` trong `load.flow` và `checker.flow`

- **Mục tiêu:** Tham số record/list trả qua nhánh `match` không bị `apply_borrow` đổi sai thành `&T`, và `check_match` bắt đủ `E2004`/`E2016` khi move biến trong nhánh hoặc bind toàn bộ scrutinee kiểu move.
- **File và hàm cần sửa:**
  - `compiler-v3/compiler/load.flow`: `scan_expr` (:628), `scan_arms` (:660-666).
  - `compiler-v3/compiler/checker.flow`: `check_match` (:2541-2625), thêm helper `pattern_is_bind(pattern: Pattern) -> bool`.
- **Thiết kế cụ thể:**
  - `load.flow`: đổi chữ ký `scan_arms(program: Program, scrutinee: int, arms: list<Arm>, params: list<string>, in_move: bool, moved: list<string>) -> list<string>`:
    - Quét `scrutinee` với `in_move = true` nếu bất kỳ nhánh nào có `Pattern.Bind(_)` (vì Rust move scrutinee vào biến bind), ngược lại `false`.
    - Quét từng `arm.body` truyền thẳng `in_move` (không cứng `false`), cập nhật lời gọi ở `scan_expr:628`.
  - `checker.flow` `check_match`:
    - Trước vòng lặp nhánh: nếu bất kỳ nhánh nào có `Pattern.Bind(_)` (không phải `Pattern.Wild`), gọi `apply_move(base, scrutinee, clone(value.ty))?` và dùng trạng thái đó làm `base` cho `snap`.
    - Trong mỗi nhánh sau `let body = check_expr(arm_st, arm.body)?`: gọi `let after_arm = apply_move(body.st, arm.body, clone(body.ty))?` rồi gộp `after_arm.moved` vào `moved`. (Nếu nhánh trả tham số `borrow` kiểu move, `apply_move` sẽ lập tức báo `E2016`; nếu nhánh trả biến cục bộ kiểu move `xs`, `xs` được đánh dấu đã move sau `match` nên dùng lại báo `E2004`.)
    - Sau vòng lặp `arms`: `state.moved = moved`.
- **Ca kiểm:**
  - `tests/suite/function/match-return-record/main.flow` + `main.out`: hàm `pick(r: R, flag: bool) -> R` dùng `return match flag { true => r, false => R { x: 0 } }` (kiểm build sạch, in `1`).
  - `checks/negative/match_arm_move.flow` (`// expect: E2004`: `let xs = [1, 2]; let ys = match true { true => xs, false => [3] }; print(len(xs))`).
  - `checks/negative/match_bind_move.flow` (`// expect: E2004`: `let xs = [1, 2]; let n = match xs { ys => len(ys) }; print(len(xs))`).
  - `checks/negative/match_borrow_steal.flow` (`// expect: E2016`: `record R { x: int } fn f(borrow r: R) -> R { return match true { true => r, false => R { x: 0 } } }`).
- **Docs/spec phải sửa:** `specs/types.md` §4 mục "Move-check (E2004)" (bổ sung một gạch đầu dòng: nhánh `match` trả place kiểu move hoặc pattern bind trên scrutinee kiểu move đều tính là move).
- **Rủi ro:** Code cũ nào vô tình dùng lại biến sau `let a = match ... { true => x, _ => ... }` sẽ bắt đầu bị báo `E2004` lúc check (trước đây vốn đã không build được bằng rustc). Lưu ý riêng trường hợp `match` làm biểu thức bỏ đi (`ExprStmt`) mà nhánh trả `xs`: trong Rust biểu thức arm vẫn move `xs`, nên đánh dấu move ở `check_match` luôn khớp rustc.
- **Phụ thuộc / đụng file:** Đụng `load.flow` và `checker.flow` (chạy sau V5, trước V7).

---

### V7. Tăng tốc compiler Flow không đổi byte output: cache bảng API/type vào `Globals`/`G`, bỏ `clone(globals.*)` ở đường nóng và dọn mã trùng

- **Mục tiêu:** Cắt phần cấp phát/clone thừa trong `checker.flow` và `codegen.flow` (nút cổ chai 5,9–6,8 s của build compiler) mà vẫn giữ output Rust sinh ra **giống từng byte**.
- **File và hàm cần sửa:**
  - `compiler-v3/compiler/checker.flow`: `Globals` (:4363), `build_globals` (:4382), `record_known` (:1110), `is_move_ty` (:1260), `eq_ty_basic` (:1690), `clone_ty_basic` (:1723), `check_call` (:3093-3185), `check_type_refs` (:4856), `builtin_type_name` (:5062).
  - `compiler-v3/compiler/codegen.flow`: `G` (:15), `emit_project` (:3630-3715), `rust_ty` (:480-585), `emit_module_call` (:1707), `emit_call` (:1874-1942, 2058, 2293).
- **Thiết kế cụ thể:**
  - Trong `checker.flow`:
    1. Thêm vào `Globals`: `api_specs: map<string, ApiSpec>` (dựng **một lần** trong `build_globals` từ `api_table.api_specs()`, chèn cả `spec.id` lẫn tên ngắn bỏ `"core."`), và `opaque_moves: map<string, bool>`, `opaque_eq: map<string, bool>`, `opaque_clone: map<string, bool>`, `opaque_names: map<string, bool>` (dựng **một lần** từ `registry_data.types()`).
    2. Trong `check_call`: bỏ `clone(...)` trên `current.globals.api_params` khi tra `map.get(current.globals.api_params, clone(name))`; thay cả 2 lời gọi `codegen.api_spec(clone(name))` (:3098, :3180) bằng `map.get(current.globals.api_specs, clone(name))`.
    3. Trong `check_record_lit`, `check_path`, `check_field`: thay `record_known(clone(current.records), ...)` (đang quét O(số field toàn dự án) qua `map.keys`) bằng tra O(log n) trên `record_names` (`map.get(st.globals.record_names, clone(ty)) != none()`).
    4. Trong `is_move_ty`, `eq_ty_basic`, `clone_ty_basic`: đổi tham số bảng sang `borrow` (giống `result_path_ok`/`blocked_line` đã chạy tốt với `bootstrap/flowc`) và tra các map `opaque_*` dựng sẵn thay vì gọi `registry_data.types()`.
  - Trong `codegen.flow`:
    1. Thêm `api_specs: map<string, ApiSpec>` và `opaque_rust: map<string, string>` vào `G`, dựng **một lần** trong `emit_project`.
    2. Trong vòng `for unit in units` (:3698-3705): tái dùng `clone(fns_map)`, `clone(enums_map)`, `clone(enum_names)`, `clone(boxed_map)`, `clone(records_map)`, `clone(record_order)`, `clone(api_specs_map)`, `clone(opaque_rust_map)` thay vì gọi lại 6 hàm `*_map(clone(all_*))` cho mỗi trong 23 unit.
    3. Thay lời gọi `api_spec(name)` ở `emit_module_call` (:1707) và `emit_call` (:2058, :2293) bằng `map.get(g.api_specs, clone(name))` (vẫn giữ `pub`-like `fn api_spec` nếu module khác gọi, hoặc kiểm không còn caller ngoài `checker.flow`).
    4. Xoá khối `WsConn` bị copy-paste lặp y hệt ở `codegen.flow:1909-1942` (34 dòng) và các nhánh opaque thừa đã có trong `registry_data.types()` ở `rust_ty` (:534-558).
- **Ca kiểm:**
  - Không thêm ca mới về ngữ nghĩa; nghiệm thu bằng: `flow-tools golden` (16/16 giống từng byte), `flow-tools selfhost-cli` (3 tầng giống từng byte), `flow-tools bootstrap-check`, `flow-tools perf-check`, và đo trước/sau bằng `FLOW_TIMINGS=1 flowc check compiler-v3/cli/main.flow` + `flowc build compiler-v3/cli/main.flow` (mức tăng tốc hiện **chưa đo**).
- **Docs/spec phải sửa:** Ghi số đo trước/sau (máy đo + lệnh tái lập) vào `docs/perf.md` sau khi người điều phối đo thật.
- **Rủi ro:** Phải giữ `bootstrap/flowc` biên dịch được `compiler-v3/`: chỉ dùng `borrow` trên kiểu/vị trí đã tồn tại trong `checker.flow` và tuyệt đối không dùng API mới T4–T8. Không đổi thứ tự sinh code của `codegen.flow`.
- **Phụ thuộc / đụng file:** Đụng `checker.flow` và `codegen.flow` (chạy **sau cùng** sau V1, V2, V3, V5, V6).

---

### V8. Thêm trích đoạn nguồn kèm dấu `^` cho `flow check` và sửa lỗi tài liệu `0xFF` / `build_web` in đôi

- **Mục tiêu:** Người đọc (và AI) nhìn thấy ngay dòng code gây lỗi kèm mũi tên `^` trong output text của `flow check`, không cần mở file tra số dòng, đồng thời dọn 2 lỗi lặt vặt rõ ràng ở CLI và `docs/ai-guide.md`.
- **File và hàm cần sửa:**
  - `compiler-v3/cli/main.flow`: `render_diag` (:2591-2610), thêm helper `source_snippet(file: string, line: int, column: int) -> string`, bỏ nhánh `else if command == "inspect"` chết ở :2125-2145, bỏ `print(clone(dist))` thừa trong `build_web` (:1726) để `command == "build"` (:2040) chỉ in `dist` một lần.
  - `docs/ai-guide.md`: dòng 148 (đổi ví dụ `a & 0xFF` thành `a & 255` và ghi rõ "chưa có literal hex `0x`").
- **Thiết kế cụ thể:**
  - Trong `render_diag(file, message)`: giữ **nguyên dòng đầu** `E<code>: <target_file>:<line>:<col>: <body>` để tương thích 100% với `checker-parity` và mọi `.err` hiện có. Khi `pos.line > 0`, gọi `source_snippet(clone(target_file), pos.line, pos.column)`:
    - Đọc `target_file` trong `try/catch` (nếu không đọc được thì trả `""`, không fail thêm).
    - Tách theo `"\n"`, lấy dòng `pos.line - 1` (bỏ `\r` cuối nếu có).
    - Tạo dòng mũi tên `^` dịch `pos.column - 1` khoảng trắng (giữ `\t` thành khoảng trắng để thẳng cột, kẹp trong `0..len(line)`).
    - Trả `"\n  " + str(line) + " | " + src_line + "\n  " + pad_num + " | " + caret_pad + "^"`.
  - `check_json` (:2613) không đổi định dạng JSON.
- **Ca kiểm:**
  - `tests/suite/function/diag-snippet/main.flow` + `main.err`: file cố tình sai kiểu ở dòng 2 (`let x: int = "s"`), kiểm `main.err` chứa `E2003:` và chứa chuỗi `2 | let x: int = "s"` và `^`.
  - Gate `flow-tools check-docs`, `flow-tools checker-parity`, `flow-tools wasm-check`.
- **Docs/spec phải sửa:** `docs/ai-guide.md:148` (như trên) và `specs/errors.md` mục "Định dạng chẩn đoán" (ghi text mode kèm trích đoạn dòng + `^`, còn cột vẫn theo vị trí câu lệnh cho tới đợt span).
- **Rủi ro:** Nếu test nào trong `crates/flow-cli/tests/cli.rs` so bằng toàn bộ chuỗi stderr của `flow check` (thay vì `contains`), cần kiểm tra lại khi chạy `cargo test --workspace`; nếu có thì chỉ giữ snippet khi không có biến môi trường hoặc điều chỉnh định dạng cho khớp hợp đồng.
- **Phụ thuộc / đụng file:** Độc lập với nhóm `compiler-v3/compiler/` (chỉ đụng `cli/main.flow` và `docs/ai-guide.md`).

---

### V9. Không nuốt lỗi ở `api::serve_all_with_ws` và sửa JSON/rò thông điệp ở `api::error_response`

- **Mục tiêu:** Lỗi bind cổng/thiếu quyền `net.listen` của service có WebSocket phải trả `Err` lên runtime thay vì bị nuốt im lặng, và HTTP 500 từ `api::error_response` luôn là JSON hợp lệ không lộ `error.message` thô.
- **File và hàm cần sửa:**
  - `crates/flow-std/src/api.rs`: `serve_all_with_ws` (:284-305), `error_response` (:248-257), `bad_request` (:235-244), `unsupported` (:259-267).
- **Thiết kế cụ thể:**
  - Trong `serve_all_with_ws` (nhánh blocking `for service in services`): bỏ `std::thread::spawn` thừa (mỗi `http::serve`/`serve_with_ws` chỉ bind socket rồi `register_service`, **không** block!) hoặc thu `FlowResult<()>` từ mỗi `handle.join()` và trả ngay lỗi đầu tiên bằng `?`. Gọi thẳng `crate::http::serve_with_ws(...)` / `crate::http::serve(...)` tuần tự với `?` là gọn nhất, tất định thứ tự lỗi, và bỏ hoàn toàn `let _ =`.
  - Trong `error_response(error: FlowError)`: đổi body thành `format!("{{\"error\":{{\"code\":{}}}}}", flow_core::json_string(&error.code))` (hoặc giữ khoá `"code"` + `"detail": "internal error"` nếu test cũ kiểm `"code"`/`"detail"` — kiểm `crates/flow-std/tests/` trước khi đổi tên khoá, nhưng **tuyệt đối không** nhúng `error.message` thô và luôn thoát chuỗi qua `serde_json::to_string` để JSON không bao giờ vỡ vì `\` hay `\n`). Tương tự escape `field`/`what` trong `bad_request` và `unsupported` bằng `serde_json::to_string`.
- **Ca kiểm:**
  - Unit test mới trong `crates/flow-std/src/api.rs`:
    1. `error_response_escapes_and_hides_raw_message`: truyền `FlowError::new("E4001", "C:\\secret\\file\nline2")`, parse body bằng `serde_json::from_str::<serde_json::Value>` phải `Ok`, không chứa `"secret"`, và có mã `"E4001"`.
    2. `serve_all_with_ws_propagates_bind_or_grant_error` (chạy trong integration test riêng hoặc test dùng địa chỉ ngoài scope `net.listen` như `"198.51.100.1:1"`): khẳng định `serve_all_with_ws` trả `Err` mã `E3002`/`E4009` thay vì `Ok(())`.
- **Docs/spec phải sửa:** `specs/api-server.md` (ghi rõ 500 không trả `error.message` thô, nhất quán với `http.rs:892`) và `specs/robustness.md` (bổ sung ghi nhận không nuốt lỗi khi đăng ký listener).
- **Rủi ro:** Nếu test tích hợp API hiện có kiểm trường `"detail"` trong HTTP 500, giữ cả `"detail":"lỗi nội bộ"` và `"code":"..."` (chỉ bỏ `error.message` thô) để tránh làm vỡ client/test đang đọc `detail`.
- **Phụ thuộc / đụng file:** Độc lập hoàn toàn (chỉ đụng `crates/flow-std/src/api.rs`).

---

## 5. Cần chủ dự án quyết (không đưa vào kế hoạch)

1. **Chính sách ổn định và lộ trình `0.5.0` → `1.0`:**
   - *Vấn đề:* Chưa có quy định viết ra về cái gì được đổi ở bản phụ, cách deprecate cú pháp/API, hay phạm vi cam kết 1.0 (ví dụ `@app.get`/`@grpc`/M5 dashboard có nằm trong cam kết 1.0 không).
   - *Lời khuyên:* Phát hành **`0.5.0`** ngay sau đợt vá lỗi V1–V9, đồng thời chốt 1 trang chính sách ổn định trong `specs/language.md` và gắn nhãn `experimental` cho `@grpc` + `service`/`@app.*` (vì `@app.*` hiện chỉ parse/serialize JSON phẳng 1 cấp, trả 501 cho record lồng/list ở `codegen.flow:3262-3310`). Không gắn `1.0` khi còn thay đổi phá vỡ sắp làm.
2. **Phạm vi hiển thị `pub` và namespace cho `record`/`enum`:**
   - *Vấn đề:* Hiện mọi hàm/kiểu đều công khai và `record`/`enum` là toàn cục trên cả dự án (`specs/language.md:45`), hai package độc lập đặt trùng tên `record Config` sẽ va `E2006`. Thêm `pub` (mặc định private) sau 1.0 là thay đổi phá vỡ toàn bộ code cũ.
   - *Lời khuyên:* Chốt **trước 1.0** theo hướng tối giản: giữ hàm module hiện tại hoặc thêm `pub` tường minh cho package, và ít nhất cho phép kiểu gắn namespace module (`mod.Type`) khi trùng tên.
3. **Ngưỡng 200 hàm của suy luận `borrow` (`load.flow:367`):**
   - *Vấn đề:* Hiện chương trình ≤ 200 hàm được mượn tham số tự động, vượt ngưỡng thì tắt hẳn (`specs/language.md` §4.4), khiến code lớn đột ngột gãy với hàng loạt `E2004` và phải rải `clone(...)` khắp nơi.
   - *Lời khuyên:* Bỏ ngưỡng cứng này bằng cách viết lại `scan_expr`/`scan_stmts` trong `load.flow` theo kiểu truyền `borrow program` (tuyến tính O(n) thay vì `clone(program)` ở mọi nút như hiện tại), rồi đo lại bằng `perf-check`. Một luật ngôn ngữ không nên đổi hành vi chỉ vì dự án thêm hàm thứ 201.
4. **Đổi API có thể phá vỡ: `time.format`, `list.range` ngoài `for`, và kiểm runtime capability boolean:**
   - *Vấn đề:* `time.format` trả `string` nên chuỗi format sai có thể làm `chrono` panic (`crates/flow-core/src/time.rs:12`); `list.range(a, b)` trả `list<int>` không có trần cấp phát khi gọi ngoài `for` (`crates/flow-core/src/core.rs:235`); `process.kill` và các capability boolean khác chưa kiểm `grants::allows` ở runtime (`crates/flow-std/src/process.rs:429`).
   - *Lời khuyên:* (a) `time.format` nên dùng `std::fmt::Write` vào `String` (không đổi chữ ký, trả `""` nếu format hỏng) trừ khi chủ dự án chấp nhận đổi sang `result<string, error>` trước 1.0; (b) `list.range` nên đổi sang trả `result<list<int>, error>` với trần phần tử (hoặc giữ `list<int>` và ghi rõ giới hạn); (c) thêm `grants::allows` cho `process.kill` và thêm gate `check-m0` đối chiếu `registry capabilities` ↔ `grants::allows` để lớp runtime thực sự tự vệ.
5. **Duyệt thêm dependency mới (AGENTS §3):**
   - *Vấn đề:* `math.random_int` dùng SplitMix64 không an toàn mật mã và trên wasm sinh cùng một dãy mỗi lần tải trang (`crates/flow-core/src/math.rs:394-417`); Flow chưa có regex; `fs.find` dùng glob tự viết chỉ khớp tên file sau `**` (`crates/flow-std/src/fs.rs:212`).
   - *Lời khuyên:* **Duyệt `getrandom`** cho `bytes.random(n)` (nhẹ, chạy cả native lẫn wasm, cần thiết cho mọi web/API thật); **chưa duyệt `regex`** ở 0.5 (nặng cold build và wasm); giữ glob nội bộ cho `fs.find` tới khi thật sự cần đường dẫn nhiều cấp.
6. **Chạy CI thật trên Linux (cần remote/máy Linux) và quyết định xoá `crates/flow-cli`:**
   - *Vấn đề:* Mọi gate đến hôm nay chỉ chạy trên một máy Windows; `crates/flow-cli` (~3 200 dòng Rust) chỉ còn là vỏ chuyển tiếp sang `flowc`, còn `cli/toolchain.flow` chưa được kiểm tự động trên máy trắng không có Rust.
   - *Lời khuyên:* Đẩy repo lên remote (hoặc chạy container Linux trong `tools/matrix/`) để chạy xanh `suite` + `e2e` + `selfhost-cli` trên Linux trước `0.5.0`; sau khi kiểm `flow build` tự tải toolchain trên máy trắng Windows + Linux thì xoá `crates/flow-cli`.
7. **Cập nhật bảng trạng thái `specs/runtime.md` §0 và chốt phạm vi `canonicalize` symlink:**
   - *Vấn đề:* `specs/runtime.md:14-23` vẫn ghi M2–M6 là `❌ chưa có`, gây hiểu nhầm cho AI/người mới đọc spec; còn việc `canonicalize` symlink cho `fs.*` đổi hành vi junction/ổ mạng trên Windows (`docs/pony.md` Đợt 5).
   - *Lời khuyên:* Cập nhật ngay bảng `specs/runtime.md` §0 cho khớp thực tế; giữ kiểm từ vựng + ghi rõ giới hạn symlink cho 0.5, chỉ làm `canonicalize` khi có bộ test Windows junction + Linux symlink thật.

---

## 6. Đừng làm

- **Không viết backend LLVM/Cranelift hay thay Rust làm ngôn ngữ đích:** Rust + `cargo` mang lại an toàn bộ nhớ, tốc độ chạy ngang Rust thuần (1,02× median) và hệ sinh thái crate, trong khi nút cổ chai build chương trình lớn hiện nằm ở chính compiler Flow (5,9–6,8 s > 4,6–4,8 s của `cargo`).
- **Không thêm generic do người dùng định nghĩa, trait/interface hay FFI tự do:** Trái thẳng mục tiêu "cú pháp ít để AI viết ứng dụng, người đọc lại", làm phình checker/codegen gấp nhiều lần mà hầu hết script/service không cần.
- **Không thêm nội suy chuỗi (`"${x}"`), toán tử `?:`, method hay `if` dạng biểu thức:** Mỗi thứ đều tạo cách viết thứ hai cho việc đã làm được (`+ str(x)`, `match`, hàm phẳng), làm AI dao động phong cách và mở thêm bề mặt lỗi.
- **Không xây LSP đầy đủ (completion, rename, refactor) hay debugger lúc này:** Khi parser chưa phục hồi lỗi, cột lỗi còn ở đầu câu lệnh và vẫn còn lỗ hổng `E5003`, mọi công sức cho editor server sẽ bị cản bởi chính front-end.
- **Không mở package registry mạng hay resolver version (`flow.lock`) trước khi chốt `pub` và namespace kiểu:** Hệ sinh thái gói ngoài sẽ lập tức va chạm tên `record`/`enum` toàn cục (`E2006`) mà không sửa tương thích ngược được.
- **Không thêm `async`/`await` tường minh hay kênh/goroutine kiểu Go:** Async ẩn + `parallel limit N` đã giải quyết đúng bài toán I/O và đồng thời có giới hạn; thêm `async`/`await` chỉ đẩy gánh nặng "màu hàm" sang cho AI và người review.
- **Không viết lại JS keo wasm (`compiler-v3/cli/web/*.js`) sang Rust hay kéo crate `pest` để chạy `specs/grammar.pest`:** Keo web bắt buộc chạy trong trình duyệt và đã có `wasm-check`/`game-check`, còn thêm `pest` tạo parser thứ hai lệch với `parser.flow` và tăng dependency vô ích.

---

## 7. Kết quả thực hiện (2026-12-26, bản 0.5.0)

Phần này do người điều phối viết, không phải neon high. V1–V9 giao cho `gemini-4-neon-medium` qua `tools/agy/`; diff được đọc
lại và gate chạy trước khi nhận. L1–L10 đều tái lập được trước khi sửa và hết sau khi sửa.

| Mục | Kết quả |
|---|---|
| V1–V6, V8, V9 | Xong. Ca test: `tests/suite/function/{http-post-defaults,auto-unwrap-all,generic-string-ops,match-return-record,diag-snippet}`, `unit/29-sort-float`, `checks/negative/` |
| V7 | Xong: `check` nhanh hơn ~3,5 lần, codegen ~12 lần (`docs/perf.md`), Rust sinh ra giống từng byte |
| §5.1 chính sách ổn định, 0.5.0 | Xong: `specs/language.md` §12, `service`/`@app.*`/`@grpc` là `experimental` |
| §5.3 ngưỡng 200 hàm | Đã bỏ; suy luận tuyến tính, chạy trên toàn project |
| §5.4 `time.format`, `list.range`, quyền lúc chạy | Mẫu hỏng → `E4005` (không trả `""` như đề xuất: luật §6 cấm nuốt lỗi); `list.range` ghi giới hạn; quyền kiểm lúc chạy, có gate |
| §5.5 `getrandom` | Đã thêm (`bytes.random`, hạt giống `math.random_int`); `regex` không thêm |
| §5.7 bảng `specs/runtime.md` §0, symlink | Xong; `canonicalize` chưa làm, ghi là giới hạn |
| §5.6 chạy gate trên Linux | Xong trong container (`docs/platform-matrix.md`); lộ và sửa hai lỗi chỉ có trên Linux. CI thật chờ remote |
| §5.2 `pub`/namespace kiểu | Đã làm ở 0.6.0 (`pub`, `mod.Type`, `use … as`, git + `Flow.lock`, `specs/packages.md`) |
| §5.6 xoá `crates/flow-cli` | **Chưa**, chủ dự án quyết |

Lỗi cùng loại mà bản đánh giá không nêu, tìm thấy khi làm (đều đã sửa):

- `x = f()` / `x += f()` với `f` trả `result` không tự unwrap.
- Dùng lại `option<string>`, `option<enum>`, `error` sau khi đọc; `if let` trên `option<int>` mượn; `borrow x: int`.
- `return x` không bọc `ok(...)` trong hàm trả `result`; lambda `x => 1` cho `fn -> result`.
- Suy luận `borrow` coi move field, `if let`, tham số `result` là chỉ đọc → báo oan `E2016`.
- Handler gRPC và WebSocket nhận tham số mượn; `inout conn: WsConn`; `borrow conn` rồi `send`.

`tools/type-matrix.py` (2.058 tổ hợp kiểu × ngữ cảnh) được viết để canh lớp lỗi này; hiện 0 tổ hợp hỏng. Nó không phủ service,
handler và kiểu opaque.
