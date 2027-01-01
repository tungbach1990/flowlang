# Rà soát giá trị cốt lõi Rust (`crates/flow-core/src/{core,flow_string_arc,encoding,math,property,alloc,jobs}.rs`)

Phạm vi: cấp phát, độ phức tạp, `unsafe`, kiểm biên và panic. Các đề xuất đã đối chiếu nơi gọi trong `compiler-v3/compiler/codegen.flow`, `crates/flow-core/src/{runtime,obs}.rs`, `docs/perf.md` và `specs/*.md`.

---

## 1. Inline đường nóng `FlowString::push_str`/`Deref`, dùng `realloc` trong `reserve`, ghi thẳng trong `push_all`/`concat` và kẹp trần `MAX_CAP`

- **Mức:** cao
- **Bằng chứng:**
  - `crates/flow-core/src/flow_string_arc.rs:204-206` và `:302-308` (`push_str` và `Deref::deref` đều không có `#[inline]`):
    ```rust
    pub fn push_str(&mut self, text: &str) {
        match &mut self.0 {
            Repr::Heap(block) => block.push(text.as_bytes()),
    ```
    ```rust
    impl Deref for FlowString {
        type Target = str;
        fn deref(&self) -> &str {
            self.as_str()
        }
    }
    ```
  - `crates/flow-core/src/flow_string_arc.rs:84-90` và `:234-243`:
    ```rust
    if need > cap {
        let grown = need.max(2 * cap);
        let layout = Self::layout(grown);
    ```
    ```rust
    fn reserve(&mut self, need: usize) {
        ...
        let cap = need.max(2 * self.len()).max(2 * INLINE);
        self.0 = Repr::Heap(Block::with(self.as_str().as_bytes(), &[], cap));
    }
    ```
  - `crates/flow-core/src/flow_string_arc.rs:257-267`:
    ```rust
    pub fn concat(parts: &[&str]) -> FlowString {
        let len: usize = parts.iter().map(|part| part.len()).sum();
        let mut out = FlowString::default();
        if len > INLINE { out.0 = Repr::Heap(Block::with(&[], &[], len)); }
        for part in parts { out.push_str(part); }
        out
    }
    ```
- **Vì sao là vấn đề:**
  - Profile `--release` của Flow không bật LTO (`docs/perf.md`), nên `flow-core` biên dịch thành crate riêng. Mọi hàm không `#[inline]` đều bị gọi xuyên crate. Trong `tests/suite/perf/string-build/main.flow:28-29` (đang chậm 1,33×), 20 triệu vòng lặp phát `out.push_str(&parts[idx]); out.push_str(&FlowString::from_static(","));` (`compiler-v3/compiler/codegen.flow:4333`) — tổng 80 triệu lời gọi xuyên crate qua `Deref::deref` và `push_str`, dù `","` là hằng 1 byte. Mức cải thiện cụ thể cho `string-build`: chưa đo.
  - `Block::push` đặt cả hai nhánh lạnh (`refs != 1` và `need > cap`) trong thân hàm nên khó inline gọn.
  - `FlowString::reserve` (được `push_all` gọi cho `out = out + a + b`, `codegen.flow:4260`) không dùng `realloc` khi `refs == 1` và `need > cap`; nó cấp phát `Block::with` mới, chép toàn bộ rồi `dealloc` khối cũ.
  - `push_all` và `concat` đã xin đủ chỗ trước nhưng vẫn lặp gọi `push_str` cho từng mảnh: mỗi mảnh lặp lại `match &mut self.0`, `refs.load(Ordering::Acquire)` và kiểm `need > cap`. Khi `concat` ra chuỗi ≤ 14 byte, `FlowString::default()` là `Repr::Static(0)` nên mảnh đầu đi vòng qua nhánh `Repr::Static` → `Self::new("")` → `own.push_str(part)` rồi gán lại `*self`.
  - Khi `text.is_empty()`, `push_str` trên `Repr::Static` > 14 byte hoặc `Repr::Heap` dùng chung (`refs > 1`) vẫn cấp phát và chép cả chuỗi.
  - Lỗi biên: `Block::layout` đặt trần `MAX_CAP = i32::MAX as usize - 64` (~2,14 GiB), nhưng `2 * cap` / `2 * len` không kẹp về `MAX_CAP`. Chuỗi vượt ~1,07 GiB chỉ nối thêm 1 byte đã bị `2 * cap > MAX_CAP` và panic sớm với `"chuỗi quá dài"` (thiếu tiền tố `E4005:` nên `runtime::panic_error` ánh xạ thành `E4001` thay vì `E4005`). Ngoài ra `parts.iter().map(|p| p.len()).sum()` trong `concat`/`push_all` có thể tràn `usize` trên `wasm32` nếu nhiều phần tử trỏ cùng một slice lớn.
- **Đề xuất cụ thể:**
  1. Gắn `#[inline]` cho `Deref::deref`, `AsRef::as_ref`, `Borrow::borrow`, `Default::default`, `FlowString::push_str` và đường nhanh của `Block::push`. Tách nhánh `refs != 1 || need > cap` của `Block::push` thành `#[cold] #[inline(never)] fn push_slow(&mut self, tail: &[u8])` và thêm `if text.is_empty() { return; }` ở đầu `push_str`.
  2. Định nghĩa `const MAX_CAP: usize = i32::MAX as usize - 64;`. Trong `Block::layout`, đổi thông điệp thành `"E4005: chuỗi quá dài"`. Khi tính sức chứa mới, dùng `let Some(need) = len.checked_add(add) else { panic!("E4005: chuỗi quá dài") };` (không dùng `.expect()` vì crate có `deny(clippy::expect_used)`) và kẹp hệ số nhân đôi: `let grown = cap.saturating_mul(2).min(MAX_CAP).max(need);`.
  3. Trong `FlowString::reserve`, nếu `Repr::Heap(block)` có `refs == 1` và `need > cap` thì gọi `block.grow_in_place(need)` (dùng `realloc` thay vì `Block::with`).
  4. Trong `concat` và `push_all`: cộng tổng độ dài bằng `try_fold(0usize, |acc, p| acc.checked_add(p.len()))`. Nếu tổng ≤ `INLINE` thì ghi trực tiếp vào `[u8; INLINE]` rồi bọc `Repr::Small` (không đi qua `Repr::Static`); nếu > `INLINE` thì sau một lần cấp phát/reserve ghi thẳng toàn bộ mảnh qua `copy_nonoverlapping` với một con trỏ `pos` rồi cập nhật `(*raw).len` một lần duy nhất.
  - **Rủi ro & ngữ nghĩa phải giữ:** mọi bất biến `unsafe` của `Block` (`refs == 1` trước khi ghi/realloc, `len <= cap <= MAX_CAP`, UTF-8 vì mọi nguồn là `&str`, `Send`/`Sync` với `Ordering::Acquire` khi xác nhận chủ duy nhất); giữ nguyên kích thước `size_of::<FlowString>() == 16` trên 64-bit và tính tất định. Tăng inline có thể làm kích thước binary tăng nhẹ (chưa đo; cần kiểm `--min-size`).
- **Cách kiểm chứng:**
  - `cargo test -p flow-core flow_string_arc` (thêm ca test: `push_str("")` trên `Static` dài và `Heap` dùng chung không đổi địa chỉ `as_ptr()`; test kẹp `grown` gần `MAX_CAP`).
  - Đo lại `tests/suite/perf/string-build` và `tools/bench/strings.flow` bản `--release`.

---

## 2. Sửa rò `running`/trace và sai mã thoát khi job panic hoặc nhận `Cancelled`; đổi đếm `missed` sang O(1) chống burst

- **Mức:** cao
- **Bằng chứng:**
  - `crates/flow-core/src/jobs.rs:138-145`:
    ```rust
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run_job(&shared, name, schedule, run);
    }));
    if let Err(payload) = outcome {
        crate::runtime::log_panic(&format!("job {name}"), payload.as_ref());
        shared.died.store(true, Ordering::Release);
    }
    ```
  - `crates/flow-core/src/jobs.rs:208-214`:
    ```rust
    fn run_once(shared: &Shared, name: &'static str, run: fn() -> FlowResult<()>) -> bool {
        shared.running.fetch_add(1, Ordering::AcqRel);
        crate::obs::begin_trace("job", name);
        let result = run();
        crate::obs::end_trace(&result);
        shared.running.fetch_sub(1, Ordering::AcqRel);
    ```
  - `crates/flow-core/src/jobs.rs:247-253`:
    ```rust
    next += interval;
    let now = Instant::now();
    let mut missed = 0u64;
    while next <= now && missed < MAX_MISSED_PER_TICK {
        next += interval;
        missed += 1;
    }
    ```
- **Vì sao là vấn đề:**
  - Khi `run()` unwind — do lỗi runtime (`E4005` tràn số/đệ quy, index, `E4020`, `fail()`) **hoặc** do shutdown sạch bằng SIGINT/SIGTERM làm `tick()`/`enter()`/`sleep_interruptible()` gọi `runtime::cancel_now()` (`crates/flow-core/src/runtime.rs:1032-1042`) — hai dòng `obs::end_trace(&result)` và `shared.running.fetch_sub(1, ...)` bị bỏ qua hoàn toàn.
  - Hệ quả 1: `shared.running` kẹt vĩnh viễn ≥ 1. `JobScheduler::drain` (`jobs.rs:184-194`) lặp chờ `running == 0` cho tới hết `shutdown_timeout` (mặc định 10 giây) rồi trả `DrainOutcome::TimedOut` (`forced = true`), khiến tiến trình treo 10 giây trước khi thoát.
  - Hệ quả 2: `jobs.rs:143` không kiểm `runtime::fatal_kind(payload.as_ref()) == Some(FatalKind::Cancelled)` (dù `runtime.rs:1244` viết hàm này cho đúng boundary worker), nên `Cancelled` vẫn gán `shared.died = true`. `runtime::supervise` (`runtime.rs:640-644`) coi đó là `critical-failure` và trả `EXIT_FAILURE` (1) thay vì `EXIT_OK` (0), trái `specs/runtime.md` §5.
  - Hệ quả 3: `obs::end_trace` bị bỏ qua làm rò bộ đếm `active_now` và mất span root của job lỗi.
  - Hệ quả 4: ở `run_every` (`jobs.rs:248-252`), nếu một lượt job chạy lâu hơn `10_000 * interval` (ví dụ 15 s với `interval = 1ms`), vòng lặp dừng ở `MAX_MISSED_PER_TICK` trong khi `next` vẫn ở quá khứ. Vòng ngoài thấy `now >= next` nên chạy liên tiếp không nghỉ (burst), trái `specs/runtime.md` §10.1.
  - Ngoài ra, nếu `JobScheduler::start` (`jobs.rs:150-156`) spawn lỗi ở job thứ `k`, `runtime::ready_with_budget` (`runtime.rs:487-496`) không đưa scheduler vào danh sách `started`, nên `k` thread đã spawn trước đó không được gán `shared.stop = true`.
- **Đề xuất cụ thể:**
  1. Trong `run_once`, dùng RAII guard (`struct RunGuard<'a> { shared: &'a Shared, closed: bool }`) giảm `shared.running.fetch_sub(1, Ordering::AcqRel)` trong `Drop` và gọi `crate::obs::end_trace(&Err(FlowError::new("E4001", "job panic")))` nếu chưa đóng trace khi unwind.
  2. Trong `JobScheduler::start`, kiểm `if crate::runtime::fatal_kind(payload.as_ref()) != Some(crate::runtime::FatalKind::Cancelled)` trước khi gọi `log_panic` và đặt `shared.died.store(true, Ordering::Release)`.
  3. Trong nhánh `Err` của `thread::Builder::spawn` ở `JobScheduler::start`, gọi `self.shared.stop.store(true, Ordering::Release)` trước khi trả `Err`.
  4. Ở `run_every`, thay vòng `while next <= now` bằng tính trực tiếp O(1):
     ```rust
     if next <= now {
         let behind = now.duration_since(next).as_nanos();
         let step = interval.as_nanos().max(1);
         let skips = behind / step + 1;
         missed = skips.min(u128::from(u64::MAX)) as u64;
         next = skips
             .checked_mul(step)
             .and_then(|ns| u64::try_from(ns).ok())
             .and_then(|ns| next.checked_add(Duration::from_nanos(ns)))
             .unwrap_or(now + interval);
     }
     ```
  - **Rủi ro & ngữ nghĩa phải giữ:** panic thật trong job vẫn phải log `error` với `operation = "job <tên>"`, đánh dấu `ServiceHealth::Failed`, dừng app với exit 1 (`specs/runtime.md` §5); `fail()` vẫn là `FatalKind::Fail` nên vẫn làm `died = true` và exit 1; `Cancelled` trả exit 0 và drain xong ngay. Không ảnh hưởng `jobs_wasm.rs` vì wasm không chạy scheduler.
- **Cách kiểm chứng:**
  - Thêm 3 unit test trong `crates/flow-core/src/jobs.rs`: (a) job panic → `health()` là `Failed` và `drain(Instant::now() + 200ms)` trả `DrainOutcome::Done` ngay (không timeout), `shared.running == 0`; (b) job ném `FatalKind::Cancelled` → `died == false` và `drain` trả `Done`; (c) `interval = 1ms`, job ngủ 20 s hoặc mô phỏng `next` lùi xa → `next > now` ngay sau một lượt, không burst.
  - Chạy `cargo test -p flow-core jobs` và `cargo test -p flow-core --test stop_signal`.

---

## 3. Bỏ cấp phát `Vec<f32>` tạm trong `math.rs` bằng mảng stack cố định và chặn `NaN` ở `mat4_perspective`/`scale`

- **Mức:** cao (với ứng dụng 3D / `gfx`)
- **Bằng chứng:**
  - `crates/flow-core/src/math.rs:69-75`, `:111-128`, `:235-243`:
    ```rust
    pub fn dot(a: &[f64], b: &[f64]) -> FlowResult<f64> {
        let a = to_f32(a, "dot")?;
        let b = to_f32(b, "dot")?;
        check_vec3(&a, "dot")?;
        check_vec3(&b, "dot")?;
        Ok((at(&a, 0) * at(&b, 0) + at(&a, 1) * at(&b, 1) + at(&a, 2) * at(&b, 2)) as f64)
    }
    ```
    ```rust
    fn to_f32(values: &[f64], what: &str) -> FlowResult<Vec<f32>> {
        if values.iter().any(|value| !value.is_finite()) { ... }
        Ok(values.iter().map(|value| *value as f32).collect())
    }
    ```
  - `crates/flow-core/src/math.rs:160-166`:
    ```rust
    pub fn mat4_perspective(fov_y: f64, aspect: f64, near: f64, far: f64) -> FlowResult<Vec<f64>> {
        if aspect == 0.0 || near <= 0.0 || far <= near {
    ```
- **Vì sao là vấn đề:**
  - Chú thích đầu file (`math.rs:7`) ghi "không cấp phát ngoài list trả về", nhưng mọi hàm nhận slice đều gọi `to_f32` tạo `Vec<f32>` trên heap rồi bỏ ngay:
    - `mat4_mul(a, b)` cấp phát **4 lần** (2 `Vec<f32>` đầu vào + 1 `Vec<f32>` `out` + 1 `Vec<f64>` trả về) và giải phóng 3 lần cho mỗi phép nhân ma trận (`bench/gfx-map/main.flow:102` gọi 4.640 lần khi dựng cảnh; `demos/3d-cube/main.flow:22` gọi mỗi khung).
    - `mat4_look_at`: 4 cấp phát, 3 giải phóng; `add`/`sub`/`cross`: 3 cấp phát, 2 giải phóng; `dot`/`length` trả scalar `f64` nhưng vẫn cấp phát 2 / 1 `Vec<f32>` trên heap. Số liệu giảm thời gian khung thực tế: chưa đo.
  - `to_f32` chạy **trước** `check_vec3`/`check_mat4`: truyền list sai độ dài (ví dụ list lớn từ input) vẫn duyệt hết O(n) và cấp phát `Vec<f32>` lớn trước khi báo `E4005`.
  - Biên số thực: `scale(a, k)` không kiểm `k.is_finite()`; `mat4_perspective` dùng `aspect == 0.0 || near <= 0.0 || far <= near` — khi bất kỳ tham số nào là `NaN` (hoặc `fov_y` là `0.0`/`NaN`/`inf`), điều kiện so sánh trả `false` nên hàm trả ma trận chứa `NaN`/`inf` thay vì `E4005`.
- **Đề xuất cụ thể:**
  1. Thay `to_f32`, `check_vec3`, `check_mat4`, `at` bằng hai helper trả mảng cố định trên stack (kiểm độ dài trước khi duyệt):
     ```rust
     fn to_array<const N: usize>(values: &[f64], what: &str) -> FlowResult<[f32; N]> {
         let Ok(slice): Result<&[f64; N], _> = values.try_into() else {
             return Err(FlowError::new(
                 "E4005",
                 format!("math.{what} cần {N} phần tử, thấy {}", values.len()),
             ));
         };
         let mut out = [0.0f32; N];
         for (dst, &src) in out.iter_mut().zip(slice.iter()) {
             if !src.is_finite() {
                 return Err(FlowError::new("E4005", format!("math.{what}: có giá trị không hữu hạn")));
             }
             *dst = src as f32;
         }
         Ok(out)
     }
     ```
  2. Dùng `to_array::<3>` cho `add`, `sub`, `scale`, `dot`, `cross`, `length`, `normalize`, `mat4_look_at` và `to_array::<16>` cho `mat4_mul`. Trong `mat4_mul`, ghi thẳng kết quả vào `let mut out = [0.0f64; 16];` rồi trả `Ok(out.to_vec())` (4 → 1 cấp phát; `dot`/`length` còn 0 cấp phát).
  3. Kiểm thêm `!k.is_finite()` ở `scale`, và `!(fov_y.is_finite() && aspect.is_finite() && near.is_finite() && far.is_finite()) || fov_y <= 0.0 || fov_y >= std::f64::consts::PI` ở `mat4_perspective`.
  - **Rủi ro & ngữ nghĩa phải giữ:** giữ nguyên phép tính bằng `f32` nên kết quả số học khớp từng bit với hiện tại; mọi lỗi kích thước/giá trị vẫn trả `E4005` không panic (thỏa `specs/robustness.md` §4); đổi thứ tự kiểm khi vừa sai kích thước vừa có `NaN` vẫn trả `E4005` (chỉ đổi thông điệp ưu tiên sai kích thước). Cập nhật mô tả hàng `math.rs` ở `specs/robustness.md` §4 nếu bỏ helper `at()`.
- **Cách kiểm chứng:**
  - `cargo test -p flow-core math` (bổ sung ca test `NaN`/`inf` cho `scale`, `mat4_perspective` và test kiểm `alloc::snapshot()` với `--features alloc-stats` xác nhận `dot`/`length` = 0 cấp phát, `mat4_mul` = 1 cấp phát).

---

## 4. Giảm cấp phát kép `String` ↔ `FlowString` ở biên `core.rs`/`flow_string_arc.rs` và thêm nhánh nhanh ASCII cho `str_chars`/`str_index_of`

- **Mức:** vừa
- **Bằng chứng:**
  - `crates/flow-core/src/core.rs:8-10`, `:178-180`, `:206-214`:
    ```rust
    pub fn str_chars(text: &str) -> Vec<crate::FlowString> {
        text.chars().map(crate::FlowString::from).collect()
    }
    ```
    ```rust
    pub fn str_join(parts: &[String], sep: &str) -> String {
        parts.join(sep)
    }
    ```
    ```rust
    pub fn str_index_of(text: &str, needle: &str) -> Option<i64> {
        text.find(needle).map(|at| text[..at].chars().count() as i64)
    }
    pub fn str_lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }
    ```
  - `crates/flow-core/src/flow_string_arc.rs:348-358` và `:446-451`:
    ```rust
    impl FromIterator<char> for FlowString {
        fn from_iter<I: IntoIterator<Item = char>>(iter: I) -> Self {
            Self::from(iter.into_iter().collect::<String>())
        }
    }
    ```
    ```rust
    impl<T: ToRust + Clone> ToRust for &Vec<T> {
        type Out = Vec<T::Out>;
        fn to_rust(self) -> Vec<T::Out> {
            self.iter().cloned().map(ToRust::to_rust).collect()
        }
    }
    ```
- **Vì sao là vấn đề:**
  - Ở `compiler-v3/compiler/codegen.flow:2563-2615`, mọi lời gọi API registry có trả `string`/`list<string>` đều gắn `.to_flow()`, còn tham số `list<string>` (`str.join`, `path.join`) bị phát `&(&parts).to_rust()`.
  - Khi Flow gọi `str.join(parts, sep)` với `N` chuỗi: `(&parts).to_rust()` clone từng `FlowString` (atomic inc/dec), cấp phát `N` `String` heap + 1 `Vec<String>`, `str_join` tạo thêm `String` kết quả, rồi `.to_flow()` (`FlowString::from(String)`) cấp phát thêm `Block` và chép lại toàn bộ kết quả.
  - Tương tự, `str_lines` cấp phát `Vec<String>` + `N` `String` (kể cả dòng ≤ 14 byte), rồi `.to_flow()` cấp phát tiếp `Vec<FlowString>` và giải phóng toàn bộ `String` tạm; `str_upper`, `str_lower`, `str_repeat`, `path_dir/base/ext`, `bytes_to_string`, `bytes_to_text` đều trả `String` rồi bị `.to_flow()` chép lại lần hai. `FromIterator<char>`/`FromIterator<&str>` cũng gom vào `String` trung gian rồi mới dựng `FlowString`. Tác động thực tế lên chương trình đầy đủ: chưa đo.
  - `str_chars` được gọi bởi cả `str.chars(s)` (lexer) lẫn `for c in s` (`codegen.flow:4464`). Vì `Chars::size_hint()` có cận dưới `len / 4`, trên chuỗi ASCII `Vec<FlowString>` bị cấp phát lại 2 lần (`len/4 → len/2 → len`), đồng thời mỗi byte đi qua giải mã UTF-8 rồi `char::encode_utf8`. `str_index_of` cũng đếm `.chars().count()` trên toàn tiền tố `text[..at]` dù chuỗi ASCII chỉ cần trả `at as i64` (giống `flow_core::substring` ở `crates/flow-core/src/lib.rs:144`).
- **Đề xuất cụ thể:**
  1. Trong `core.rs`, đổi `str_chars` có nhánh nhanh `text.is_ascii()`: cấp phát `Vec::with_capacity(text.len())` và dựng trực tiếp `FlowString` 1 byte (thêm helper `FlowString::from_ascii_byte(u8)` tạo `Repr::Small(1, ...)` không qua `encode_utf8`). Trong `str_index_of`, nếu `text[..at].is_ascii()` thì trả thẳng `at as i64`.
  2. Trong `core.rs`, đổi `str_lines` trả `Vec<FlowString>` (dùng `FlowString::new`) và các hàm chỉ phục vụ codegen như `str_upper`, `str_lower`, `str_repeat`, `path_dir`, `path_base`, `path_ext`, `bytes_to_string`, `bytes_to_text` trả `FlowString` (hoặc `FlowResult<FlowString>`). Vì `impl ToFlow for FlowString` là hàm đồng nhất, codegen hiện tại vẫn biên dịch và bỏ ngay lần cấp phát/chép thứ hai. (Lưu ý kiểm các test Rust gọi trực tiếp `flow_core::core::*` trước khi đổi kiểu trả về.)
  3. Đổi chữ ký `str_join<S: AsRef<str>>(parts: &[S], sep: &str) -> FlowString` và `path_join<S: AsRef<str>>(parts: &[S]) -> FlowString` (chấp nhận cả `&[String]` lẫn `&[FlowString]`). Bước nối tiếp ở `codegen.flow` có thể bỏ `.to_rust()` cho hai API này để xóa hẳn `N + 1` lần cấp phát tạm ở đối số.
  4. Trong `flow_string_arc.rs`, viết `FromIterator<char>` và `FromIterator<&str>` đẩy thẳng vào `FlowString` (chỉ cấp phát 1 lần khi tổng > 14 byte, 0 cấp phát khi ≤ 14 byte).
  - **Rủi ro & ngữ nghĩa phải giữ:** giữ nguyên `E4005` và trần `STR_REPEAT_MAX_BYTES` ở `str_repeat`, giữ nguyên kết quả Unicode của `str_upper`/`str_lower`/`str_chars`/`str_index_of`, giữ nguyên thứ tự và tính tất định. Kiểm `flow-tools check-m0` để chắc chữ ký khớp registry.
- **Cách kiểm chứng:**
  - `cargo test -p flow-core core` và `cargo test -p flow-core flow_string_arc`.
  - Chạy `flow-tools check-m0`, `flow-tools check-docs`, `flow-tools suite unit`.

---

## 5. Giảm số lần gọi FFI/TLS trong `alloc.rs` trên `windows-gnu` và sửa `counters::get` làm mất `LastError`

- **Mức:** vừa
- **Bằng chứng:**
  - `crates/flow-core/src/alloc.rs:92-110`:
    ```rust
    pub fn get(slot: usize) -> u64 {
        // SAFETY: chỉ số lấy từ TlsAlloc và không bao giờ bị trả lại.
        index(slot).map_or(0, |index| unsafe { TlsGetValue(index) } as u64)
    }
    pub fn add(slot: usize, value: u64) {
        unsafe {
            let saved = GetLastError();
            if let Some(index) = index(slot) { ... }
            SetLastError(saved);
        }
    }
    ```
  - `crates/flow-core/src/alloc.rs:128-149`:
    ```rust
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            let size = layout.size() as u64;
            counters::add(BYTES, size);
            counters::add(COUNT, 1);
        }
        pointer
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        counters::add(FREED, layout.size() as u64);
        unsafe { System.dealloc(pointer, layout) }
    }
    ```
- **Vì sao là vấn đề:**
  - Chương trình có `[observability]` bật feature `alloc-stats` (`crates/flow-core/Cargo.toml:15`), và bộ dịch phát hành của Flow dùng `windows-gnu` (`alloc.rs:9`).
  - Trên `windows-gnu`, mỗi lệnh `alloc`, `alloc_zeroed`, `realloc` gọi `counters::add` **hai lần** tách rời (`BYTES`, `COUNT`) ⇒ 8 lời gọi FFI Win32 (`GetLastError`, `TlsGetValue`, `TlsSetValue`, `SetLastError` × 2) + 2 atomic load `Acquire` cho **mỗi một lần cấp phát** trong toàn tiến trình. Trên MSVC/Linux cũng đi qua `SLOTS.try_with` 2 lần thay vì 1. Chi phí đo được trên `windows-gnu` với tải cấp phát lớn: chưa đo (`docs/perf.md` ghi ~1–2 ns/alloc là số của 2 biến TLS thường).
  - Trong `dealloc`, mọi lần giải phóng đều gọi `counters::add(FREED, ...)` (thêm 4 lời gọi FFI Win32 trên `windows-gnu`), nhưng kiểm tra toàn bộ `crates/flow-core/src/obs.rs`, `crates/flow-std/src/obs_http.rs` và `specs/observability.md` §2 cho thấy **chỉ dùng `alloc::snapshot()` (`BYTES`, `COUNT`), không nơi nào gọi `alloc::freed()`**. (Ngoài ra `realloc` thu nhỏ bộ nhớ cũng không cộng vào `FREED`.)
  - Lỗi đúng đắn trên `windows-gnu`: `counters::get` (dòng 92-95) gọi `TlsGetValue(index)` mà **không** lưu/khôi phục `GetLastError`/`SetLastError`, trong khi chính `alloc.rs:99` đã ghi "`TlsGetValue` xoá mã lỗi của thread". Nếu `alloc::snapshot()` chạy xen giữa một lời gọi Win32 lỗi và `io::Error::last_os_error()`, mã lỗi OS bị xoá về `0`.
- **Đề xuất cụ thể:**
  1. Thêm `counters::record_alloc(bytes: u64)` cập nhật cả `BYTES` và `COUNT` trong **một** lần `SLOTS.try_with` (non-`windows-gnu`) hoặc **một** cặp `GetLastError`/`SetLastError` (trên `windows-gnu`), rồi gọi từ `alloc`, `alloc_zeroed`, `realloc`.
  2. Lưu và khôi phục `GetLastError`/`SetLastError` trong `counters::get` trên `windows-gnu` (giống `add`).
  3. Kiểm xem có embedder nào dùng `alloc::freed()` không; nếu không (hàm không có trong `specs/observability.md` hay `registry/*.toml`), bỏ nhánh `counters::add(FREED, ...)` khỏi `GlobalAlloc::dealloc` và để `freed()` trả `0` (hoặc ghi chú deprecate) để đưa đường `dealloc` về 0 chi phí cộng thêm.
  - **Rủi ro & ngữ nghĩa phải giữ:** không được cấp phát bộ nhớ trong `counters::*` (tránh đệ quy allocator); giữ nguyên `alloc_bytes`/`alloc_count` của `obs::Span` (`specs/observability.md` §2) và bảo toàn `GetLastError()` trên mọi nhánh `windows-gnu`.
- **Cách kiểm chứng:**
  - `cargo test -p flow-core --features alloc-stats alloc` (bổ sung test `snapshot_keeps_last_os_error` trên `#[cfg(windows)]` tương tự `counting_keeps_last_os_error`).
  - Chạy `cargo test -p flow-core --release --test obs_bench -- --nocapture` trên cả `windows-msvc` và toolchain `windows-gnu` của gói phát hành.

---

## 6. Bỏ chép đệm 64 byte ở `Sha256::update` và bỏ `String::push(char)` từng ký tự trong `encoding::{to_hex,to_base64}`

- **Mức:** thấp
- **Bằng chứng:**
  - `crates/flow-core/src/encoding.rs:88-100`:
    ```rust
    fn push_hex(out: &mut String, table: &[u8; 16], byte: u8) {
        if let Some(&hi) = table.get(usize::from(byte >> 4)) {
            out.push(char::from(hi));
        }
        if let Some(&lo) = table.get(usize::from(byte & 0x0f)) {
            out.push(char::from(lo));
        }
    }
    ```
  - `crates/flow-core/src/encoding.rs:283-301`:
    ```rust
    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        while !data.is_empty() {
            let space = 64 - self.buf_len;
            let take = space.min(data.len());
            if let (Some(dst), Some(src)) = (self.buf.get_mut(self.buf_len..self.buf_len + take), data.get(..take)) {
                dst.copy_from_slice(src);
            }
            self.buf_len += take;
            data = data.get(take..).unwrap_or(&[]);
            if self.buf_len == 64 { sha256_compress(&mut self.state, &self.buf); self.buf_len = 0; }
        }
    }
    ```
- **Vì sao là vấn đề:**
  - Trong `Sha256::update`, ngay cả khi `self.buf_len == 0` (toàn bộ đường chạy của `sha256(data)`), mỗi khối 64 byte của dữ liệu lớn đều bị chép vào `self.buf` rồi mới truyền vào `sha256_compress`.
  - Trong `to_hex` (`encoding.rs:118-124`) và `to_base64` (`encoding.rs:159-184`), mỗi ký tự ASCII đầu ra đều gọi `out.push(char::from(byte))`: `String::push(char)` rẽ nhánh độ dài UTF-8 và kiểm tra sức chứa `Vec` cho từng byte một (2 lần/byte với hex, 4 lần/3 byte với base64). Ngoài ra `core.rs:78-82` re-export trực tiếp các hàm này nên kết quả `String` còn bị `.to_flow()` chép lại một lần nữa ở codegen. Tỉ lệ cải thiện trên payload lớn (ví dụ 1–10 MiB): chưa đo.
- **Đề xuất cụ thể (giữ 100% safe Rust, không `unsafe`):**
  1. Trong `Sha256::update`: khi `self.buf_len == 0`, tách thẳng bằng `let (blocks, rest) = data.as_chunks::<64>();` và gọi `sha256_compress(&mut self.state, block)` trực tiếp cho từng khối trong `blocks`, chỉ chép phần dư `rest` (< 64 byte) vào `self.buf`.
  2. Trong `to_hex`, gom đầu ra theo lô trên mảng stack (hoặc dùng `Vec<u8>` điền qua `as_chunks_mut::<2>()` rồi `String::from_utf8` — hoặc tốt hơn, trả `FlowString` nếu áp dụng cùng mục 4); với `to_base64`, điền từng bộ 4 byte vào `Vec<u8>` đã cấp phát sẵn rồi chuyển sang `String::from_utf8` (một lượt kiểm UTF-8 SIMD nhanh hơn hàng triệu lần gọi `String::push(char)`).
  - **Rủi ro & ngữ nghĩa phải giữ:** giữ cam kết không `unsafe` của `encoding.rs` (`encoding.rs:1`); không dùng `.unwrap()`/`.expect()` (luật `clippy::unwrap_used, clippy::expect_used` ở `crates/flow-core/src/lib.rs:5`); giữ nguyên kết quả với mọi vector FIPS 180-4, RFC 4648, RFC 4231, RFC 3986 và các mã lỗi `E4005`/`E4001`.
- **Cách kiểm chứng:**
  - `cargo test -p flow-core encoding` (đã có đủ vector FIPS 180-4 tới 1 triệu byte, RFC 4231, RFC 4648, roundtrip 0..=255).
