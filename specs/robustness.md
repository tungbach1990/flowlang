# Độ bền vững — panic, `unwrap`, và biên dữ liệu

Quy tắc gốc (AGENTS.md §6): **không nuốt lỗi im lặng, không `unwrap` trên dữ liệu từ bên ngoài.**
Tài liệu này nói cách quy tắc đó được **thực thi bằng máy**, những chỗ còn được phép panic và vì sao.

## 1. Cơ chế giữ luật

Cả 5 crate (`flow-core`, `flow-std`, `flow-compiler`, `flow-cli`, `flow-tools`) đều có ở đầu `lib.rs`/`main.rs`:

```rust
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
```

Nghĩa là: **thêm một `.unwrap()`/`.expect()` trong code không phải test ⇒ `cargo clippy -D warnings` đỏ ⇒ CI đỏ.**
Muốn panic có lý do thì phải viết `#[allow(clippy::expect_used)]` **ngay tại chỗ** kèm comment giải thích —
tức là panic phải được biện minh trong diff, không lọt vào được.

Test (`#[cfg(test)]`, kể cả `#[cfg(all(test, windows))]`) được miễn: test panic là tín hiệu, không phải lỗi thư viện.

## 2. Các chỗ còn panic (toàn bộ, 8 điểm)

| Vị trí | Loại | Vì sao chấp nhận |
|---|---|---|
| `flow-core/src/runtime.rs` `async_runtime()` | `expect` | Tạo tokio runtime thất bại = máy hết tài nguyên; hàm trả `&'static Runtime` nên **không có** đường trả `Result`. Panic kèm thông điệp rõ. |
| `flow-core/src/runtime.rs` `block_on_large_stack` | `expect` | Không tạo được thread entrypoint = không chạy được chương trình. `Builder::spawn` trả closure đã move nên không thể thử lại. |
| `flow-core/src/runtime.rs` `block_on_large_stack` | `resume_unwind` | Thread con panic ⇒ **phải** ném lại ở thread chính. Nuốt panic ở đây là giấu lỗi. |
| `flow-core/src/property.rs` `checkpoint_budget` | `panic_any` | Cắt một ca property test chạy quá 200 ms; `execute` bắt lại ngay. Chỉ có trong chương trình do `flow test` sinh. |
| `flow-core/src/property.rs` `execute` | `resume_unwind` | Người dùng bấm Ctrl+C giữa lúc chạy property test: ném tiếp để dừng thật, không tính là ca hỏng. |
| `flow-core/src/runtime_wasm.rs` `fatal_fail` | `panic!` | wasm không có exit code; panic là cách duy nhất dừng chương trình. Xem `specs/wasm.md`. |
| `flow-core/src/runtime_wasm.rs` `finish` | `panic!` | wasm không có `process::exit`; mã thoát khác 0 phải để JS bắt được. |
| `flow-std/src/http.rs` handler server | `resume_unwind` | Panic `fail()` trong handler phải dừng ứng dụng, không bị biến thành HTTP 500. |

Khởi tạo toàn cục (`grants`, `limits`, route API/gRPC) dùng `OnceLock`: bản debug `debug_assert!` nếu bị
set lại khác giá trị (hoặc set lần hai với route), bản release giữ lần đầu; test gọi lại cùng giá trị vẫn
hợp lệ. Không còn `let _ = ONCE.set(...)` nuốt lỗi ở các chỗ này.

Không còn `.unwrap()` nào trong code production.

## 3. Đợt rà soát này đã sửa gì

| Chỗ | Trước | Sau |
|---|---|---|
| `flow-compiler/src/parse.rs` `fold_binary` | 2 × `.unwrap()` + `operands.remove(i+1)` có thể panic | Hàm **tổng**: kiểm `operands.len() == ops.len() + 1`, trả `Expr::Unsupported` (⇒ lỗi `E1001`/`E2003` có địa chỉ) thay vì sập compiler |
| `flow-compiler/src/parse.rs` `parse()` | `pairs.next().expect("program luôn tồn tại")` | Trả `Diagnostic` `E1001` nếu pest không trả program |
| `flow-compiler/src/parse.rs` `b_ty` | `.next().expect("tyarg có ty")` | Bỏ qua tyarg rỗng thay vì panic |
| `flow-std/src/api.rs` `serve` | `ALL.get().expect("vừa set")` | `let ... else` trả `E4001` ("chưa đăng ký service") |
| `flow-std/src/api.rs` `serve_all_with_ws` | Bọc `http::serve`/`serve_with_ws` trong `thread::spawn` kèm `let _ =` làm nuốt lỗi `E3002`/`E4009` | Gọi trực tiếp tuần tự với `?` (chỉ bind + `register_service`, không block), trả lỗi ngay lên runtime |
| `flow-std/src/api.rs` `error_response`/`bad_request`/`unsupported` | Nhúng thẳng `error.message` (chỉ đổi `"` → `'`) làm rò thông điệp nội bộ và dễ vỡ JSON | Ẩn `error.message` khỏi HTTP 500 (ghi log phía server qua `log_event`), escape mọi chuỗi bằng `serde_json::to_string` |
| `flow-core/src/obs.rs` `quantile` | `BUCKETS_US.last().expect("có bucket")` | `last().copied()` (đã là `Option<u64>`) |
| `flow-tools/src/common.rs` `repo_root` | `.expect("crate nằm trong crates/<tên>")` | `unwrap_or_else` về thư mục crate |

## 4. Rà biên: mọi chỗ cắt chuỗi/slice đều đã kiểm

Panic hay gặp nhất khi xử lý dữ liệu ngoài là cắt `&str`/`&[u8]` sai biên. Đã rà từng chỗ:

| Chỗ | Bảo đảm |
|---|---|
| `flow-core/src/math.rs` | List sai độ dài → lỗi `E4005`, không panic: mọi hàm nhận `list<float>` kiểm `check_vec3` (3 phần tử) / `check_mat4` (16 phần tử) ở đầu hàm trước khi đọc; phần tử đọc qua `at()` (`.get(i).copied().unwrap_or(0.0)`) nên không còn index có thể panic. Index còn lại chỉ là hằng trên mảng cố định nội bộ `[f32; 3]`/`[f64; 16]`. |
| `flow_core::substring` | Kiểm `start <= end <= len` **theo scalar Unicode** (`Vec<char>`), không cắt byte |
| `flow-std/src/json.rs` `get_at` | Mọi index đến từ `find('[')`/`find(']')` ⇒ luôn ở biên ký tự; `get(1..close)` trả `Option` |
| `flow-std/src/ws.rs` `decode` | Kiểm `len < offset + 4 + length` **trước** khi cắt mask/payload; `length` bị chặn bởi `max_payload` trước khi cộng |
| `flow-std/src/api_async.rs` `read_body` | `while buffer.len() < total` đảm bảo đủ byte trước khi `buffer[header_end..total]` |
| `flow-std/src/http.rs` | `header_end` đến từ tìm kiếm chuỗi; `&buffer[..header_end]` cùng lý do |
| `flow-core/src/grants.rs` `match_segments` | `&value[skip..]` là slice **của mảng segment** (`&[&str]`), không phải byte của đường dẫn ⇒ tên file tiếng Việt an toàn |
| `flow-std/src/x11_parse.rs` | `end` đến từ `find`, có kiểm `rest.len() >= end` |

Không có đường nào từ dữ liệu người dùng (file, mạng, clipboard, tiến trình) tới panic.

Path của `json.set` tối đa 128 bước, vượt thì `E4003`, để chặn đệ quy sâu.

`process.run` giữ tối đa 64 MiB mỗi luồng stdout/stderr, vượt thì kill tiến trình
và trả `E4005`.

HTTP client đọc body response tối đa 64 MiB, vượt là `E4005`.

## 5. Số đo: gate docs chạy song song

Trước đợt này hai gate chạy **tuần tự** từng file (mỗi lần là một process `flow check`).
Giờ chạy song song theo số nhân, có cờ `--jobs` để tái lập.

Máy đo: Windows 11, i7-14700K (28 luồng), `flow-tools` build debug, đo bằng `System.Diagnostics.Stopwatch`
trên chính binary (không qua `cargo run`), mỗi cấu hình một lần chạy đủ:

| Lệnh | `--jobs 1` | mặc định (28→16 luồng) | Nhanh hơn |
|---|---|---|---|
| `flow-tools check-examples` (134 ví dụ) | 1916 ms | 359 ms | **5,3×** |
| `flow-tools check-demos` (20 demo) | 1129 ms | 226 ms | **5,0×** |

Tái lập:

```bash
cargo build -p flow-tools
target/debug/flow-tools check-examples --jobs 1
target/debug/flow-tools check-examples            # số nhân, tối đa 64
```

Chế độ `check-examples --build` **giữ tuần tự**: nhiều `cargo` dùng chung target dir sẽ tranh khoá,
chậm hơn chứ không nhanh hơn.

Output lỗi được **sắp xếp** trước khi in, nên chạy song song vẫn cho thứ tự cố định.

## 6. Còn lại (chưa làm)

- **Chưa có fuzz** cho parser/JSON/WS. Đây là chỗ nên làm tiếp nếu muốn tự tin hơn: `cargo-fuzz` với
  target `parse()`, `json::parse`, `ws::decode`.
- Panic trong thread con của `parallel`/`job`: hiện `resume_unwind` ra thread chính (đúng), nhưng chưa có
  test khẳng định thông điệp panic đi kèm `FlowError` — chỉ có test hành vi gián tiếp qua lifecycle.
- `#[allow(clippy::expect_used)]` ở `codegen.rs` là nợ kỹ thuật nhỏ: đổi hai nhánh sang `if let Some(record)`
  sẽ xoá được, nhưng phải đụng vào cấu trúc `match` lớn — chưa đáng trong đợt này.
