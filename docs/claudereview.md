# Claude review — kế hoạch tối ưu Flow (2026-12-11, bản 2)

Phạm vi: rà toàn repo (`crates/`, `compiler-v3/`, `specs/`, `docs/`, `PLAN.md`) và đề xuất lộ trình
cho năm mục tiêu: (1) Flow là ngôn ngữ bọc Rust, **tự build và tự phát triển bằng chính Flow**;
(2) borrow checker; (3) web service + **gRPC**; (4) **wasm cho game 3D trên web**; (5) build ngắn,
runtime mượt.

Đây là **kế hoạch**, chưa phải quyết định. Mục nào được chọn làm thì theo `AGENTS.md`: sửa spec
trước, cập nhật `PLAN.md` kèm lý do, docs cùng commit. Mọi số trong tài liệu này là số đã có trong
repo (dẫn nguồn); số chưa đo ghi **"chưa đo"**.

**Bản 2** cắt các phần nặng so với lợi ích: HTTP/2 tự cài, WebGPU, PBR/shadow, kiểu `f32` mới,
backend Cranelift/interpreter, runtime prebuilt, gộp tokio runtime, đưa string/enum vào move-check.
Lý do từng mục ở §8.

## Trạng thái thực hiện (cập nhật 2026-12-11)

| Bước | Trạng thái | Bằng chứng |
|---|---|---|
| P6 — dọn `compiler-src/` | ✅ | thư mục chỉ còn artifact build (0 file tracked); đã xoá |
| P3.3 — `rust-lld` | ❌ **không làm** (đo trước) | `docs/perf.md` §Linker: warm 484 vs 484 ms; đổi linker tốn thêm 9,6–11,6 s vì vô hiệu fingerprint |
| P1.1 — snapshot `bootstrap/flowc` + gate | ✅ | `cargo run -p flow-tools -- bootstrap-check` → `flowc0 → S1 → flowc1 → S2`, `S1 == S2` (561 197 byte), không dùng seed. Snapshot: `bootstrap/flowc/{Cargo.toml,main.rs}`; docs `docs/bootstrap.md` |
| P1.5 — docs quyết định bootstrap | ✅ | `PLAN.md` §17.1/§17.4, `specs/bootstrap-gaps.md` §1/§1b, `specs/toolchain.md` §5, `AGENTS.md` (runtime bullet) |
| P3.4 — `flow setup` (warm runtime) | ✅ | build đầu **10,19 s → 0,33 s** (31×), `docs/perf.md` §Cache build; test `setup_warms_runtime_then_build_is_warm`; docs `specs/toolchain.md` §6 + `README.md` |
| P3.1 — selfbuild rẻ hơn | ✅ | `flowc1`/`flowc2` build debug: `suite selfbuild` **114,5 s → 67,9 s**; `selfhost-cli` vẫn PASS. `docs/perf.md` §Bootstrap CI |
| P3.2 — profile dev cho dependency | ⏸ **đo rồi, hoãn** | dev 28 ms vs release 6 ms trên vòng 3M phép (4,7×, chênh tuyệt đối 22 ms) — không đáng đổi cache; `docs/toiuu.md` §4 |
| P3.7 — bỏ `serde_json` khỏi dependency bắt buộc | ❌ **không làm** (đo trước) | `hello` release 305 664 B và min 189 952 B **không đổi một byte** — linker đã bỏ code không dùng; `docs/toiuu.md` §4 |
| P3 (thêm) — không chạm file khi nội dung không đổi | ✅ | `write_if_changed`: build lặp lại 1,7 s → **0,2 s** (Rust 561 KB); test `write_if_changed_keeps_mtime_when_content_identical`; `docs/perf.md` §Build lặp lại |
| **P2 bước 1–4 — `inout` chạy được** | ✅ | `specs/language.md` §4.1 + `types.md` §4 + `errors.md` (`E2017`); `compiler-v3` lexer/parser/checker/codegen; `selfhost-cli` PASS (566 903 byte); `suite function` 10/10 gồm `inout-params` + `inout-missing-marker`; `checker-parity` 18/18; `check-docs` 14 khối; `check-m0` 57 mã lỗi |
| **P2 bước 5–6** | ✅ 5 / ⏸ 6 | Bước 5: move-đối-số bắt buộc (`E2004`), `borrow` + `E2016`, **suy ra `borrow` tự động** (có ngân sách 200 hàm/20 000 biểu thức: `fn total(xs: list<int>)` → `fn total(xs: &Vec<i64>)`, `check` CLI 0,54 s) — `specs/language.md` §4.1–§4.4, §4.17. Bước 6 (dùng `inout` trong compiler để bớt `clone(g)`): ⏸, xem P1.4 |
| **P4.4 — codec protobuf + khung gRPC** | ✅ | `crates/flow-std/src/protobuf.rs` (varint/zigzag/fixed/len/packed + `frame`/`parse_frames`/`trailer_frame`), 8 unit test gồm vector chuẩn `08 96 01`; spec `specs/grpc.md` |
| **P4.5a — parser `.proto` viết bằng Flow** | ✅ | `compiler-v3/proto/pb.flow`, lệnh `flowc proto <file>`, gate `flow-tools proto-check` (2 golden + 2 ca lỗi); AST chuẩn hoá deterministic |
| **P4.5b — sinh kiểu Flow từ `.proto`** | ✅ | `flowc proto <file> --flow` → record/enum Flow (int/float/bool/string/list/option/map), gate so thêm 2 golden `.flow`; `specs/grpc.md` §6.1 |
| **P4.6a — kiểu `bytes` thật trong ngôn ngữ** | ✅ | 9 API `bytes.*` (`flow-core/src/bytes.rs` + `core.rs`), move type ở **cả hai** compiler, `rust_ty = Vec<u8>`; test 5 unit + `suite` 2 ca + demo `demos/bytes-checksum`; `specs/types.md` §3 |
| **P4.6b (nửa đầu) — schema field number sinh vào file Flow** | ✅ | `flowc proto <file> --flow` sinh `fn pb_schema_<Rec>() -> list<string>` ("id 1 int64"…) ngay sau mỗi record; gate so golden `.flow` (byte-for-byte); `specs/grpc.md` §6.2 |
| **P4.6b (nửa sau) — codegen sinh `__pb_encode_*`/`__pb_decode_*`** | ✅ | codegen đọc schema → cặp hàm Rust dùng `flow_std::protobuf::{Writer,Reader}`; phạm vi scalar/string không nhãn, message khác bị bỏ qua kèm comment; `proto-check` **build thật** file sinh ra (5 ca); `specs/grpc.md` §6.3 |
| **P4.6c — `repeated`/`map`/`optional`/message lồng** | ✅ | `repeated` (không packed, decode nhận cả hai), `map<string,V>`, `optional`, message lồng; golden `tests/proto/collections.{proto,txt,flow}`, `proto-check` **6 ca** — `specs/grpc.md` §6.4–§6.6 |
| **P4.7a — runtime unary (khung + `grpc-status`)** | ✅ | `flow-std/src/grpc.rs::unary` cho cả gRPC-Web và gRPC native (qua proxy); HTTP luôn 200, lỗi ở `grpc-status` (13/3/12); 7 unit test; `specs/grpc.md` §7 |
| **P4.7b — transport: route gRPC trong HTTP/1.1** | ✅ | `flow_std::grpc::{GrpcRoute,set_routes,find,dispatch}` + nhánh riêng trong `api_async` (đọc body nhị phân, ghi response thô); test HTTP thật `flow-std/tests/grpc_route.rs` (web/native/404); `specs/grpc.md` §8 |
| **P4.7c — compiler sinh `GrpcRoute` từ `@svc.grpc(...)`** | ✅ | checker validate (`E6012`: 1 tham số record, trả `result<record,error>`, path `/pkg.Svc/Method`, handler đồng bộ) + codegen sinh `__flow_grpc_routes()` + `set_routes`; demo `demos/grpc-echo` chạy thật: `curl --http1.1` gửi `08 29` → **200** `08 2a` + `grpc-status: 0`; `specs/grpc.md` §9 |
| **P4.8 — trace `kind:"grpc"`** | ✅ | `begin_trace("grpc","unary")` + field `path`/`grpc_method`/`req_bytes`/`grpc_status`/`res_bytes`, span con `grpc.response`; đo được bằng `FLOW_OBS=stderr`; `specs/grpc.md` §11 + `specs/observability.md` |
| **P4.9 — quy trình Envoy** | ✅ | `demos/grpc-echo/envoy.yaml` (grpc_http1_reverse_bridge, upstream HTTP/1.1) + README demo; quy trình tay có ghi lệnh (`grpcurl`), chưa tự động vì cần binary ngoài repo |
| **P4.6c — route gRPC dùng kiểu trên** | ✅ | cùng codegen: route sinh từ `@svc.grpc` nhận record có `repeated`/`map`/`optional`/message lồng (kiểm qua `demos/grpc-echo` + `proto-check`) |
| **P5.1 — module `math`: vector 3 + ma trận 4×4** | ✅ | 15 API `math.*` (`flow-core/src/math.rs`, column-major), module dựng sẵn thứ 16; 8 unit test; demo `demos/3d-math` (dùng cả 15 API, chạy ra số đúng); `specs/wasm.md` §11 |
| **P5B — module `gfx` + renderer WebGL2** | ✅ (chưa đo FPS GPU) | 8 API `gfx.*`, capability `web.gpu`; renderer instanced trong `thread-glue.js`; demo `demos/3d-cube` build wasm **108 229 B**; demo dùng cả 8 API; `specs/wasm.md` §12 |
| **P5C — gate `gfx-check` chứng minh vẽ thật** | ✅ | build 3d-cube → CDP chụp 2 khung: **89 flush / 178 instance** trong ~1,8 s, hai khung khác **93,3 %** byte, không lỗi console; ảnh `target/gfx-check.png`; `tools/wasm/shot.mjs`; `specs/wasm.md` §12.1 |
| **P5.3–5.4 — FPS + CPU mỗi khung** | ✅ | `tools/wasm/perf3d.mjs`: 60 FPS tới 20 000 instance, 100 000 → 53,1 FPS; CPU khung 0,12–0,24 ms (0,7–1,4 % ngân sách 16,7 ms) — `docs/perf.md` §"CPU mỗi khung" |
| **Lượt 19 — chạy toàn bộ gate + sửa hồi quy 12×** | ✅ | `perf-check` bắt `check` CLI 5,07 s (bậc hai) do `place_probe(clone(st))` cho **mọi** đối số; chỉ dò khi `inout` → **0,46 s**, tỉ lệ 3,75 → **1,91**; `e2e`, `selfhost`, `suite` (47 ca), `game-check`, `wasm-check`, `gfx-check` đều xanh; giới hạn `f(inout a, a)` ghi vào `specs/language.md`; số đo ở `docs/perf.md` |
| **P1.3a — golden của codegen chuyển sang `flowc`** | ✅ | `tests/golden-v3/` (16 file do flowc sinh) + lệnh `flow-tools golden [--write]`; `e2e` so flowc với golden thay vì với seed — **điều kiện tiên quyết cho P2 bước 5** (đổi codegen có chủ ý sẽ không còn làm đỏ gate); quy tắc ghi ở `docs/bootstrap.md` §6 |
| P2 bước 5 — thử bật luật move cho đối số | ⏸ **thử, revert, có kế hoạch** | Luật đúng spec nhưng làm **seed không biên dịch nổi `compiler-v3`** (`'callee' đã move ở dòng 140`) vì source compiler dựa vào việc checker bỏ qua move ở đối số. Thứ tự bắt buộc ghi ở `docs/borrow-check.md` §5c: (1) dọn source compiler, (2) bật luật + `checker-parity`, (3) mới suy ra `&T` |
| Lượt 22 — thử lần 2, revert sạch | ⏸ / ✅ | Phát hiện: lỗi `E2004` chỉ in dòng **move** (không in dòng dùng) và `check` chỉ trả một lỗi/lần → không thể liệt kê hết chỗ vi phạm. Cách đúng (sửa `ensure_alive` in cả hai dòng + truyền biến đúng tại 3 chỗ gọi) đã ghi ở `docs/borrow-check.md` §5d cùng 2 lỗi thao tác (cắt dòng làm hỏng ngoặc). Trạng thái cuối: revert sạch, toàn bộ gate xanh |
| Lượt 23 — liệt kê xong chỗ vi phạm | ✅ (công cụ) | `ensure_alive` in **cả** dòng move và dòng dùng, nhận `expr_id` (không clone `St`); danh sách vi phạm chỉ còn **3 chỗ**: `load.flow:140` (đã sửa, giữ 2 `clone`), `ir.flow:70`, và `codegen.flow:1653` (`render_args(g, …)` — phải đổi sang `inout`, tức P2 bước 6). Luật move vẫn tắt; gate xanh. Chi tiết `docs/borrow-check.md` §5e |
| Lượt 24 — sửa 2 lỗi checker thật + dọn source | ✅ phần sửa lỗi | `check_if_let` giờ tôn trọng nhánh luôn thoát (`Snap` + `block_diverges` + `merge_moved`, giống `check_if`) — sửa false positive E2004 sau `if let … { return }`; dọn source: `load.flow` (2 `clone`), `ir.flow` (2 `clone(decl.body)`), `codegen.flow` đọc `g.*` trước khi move `g`. Luật move vẫn tắt vì còn **một** false positive: move trong `for` không sống lại ở vòng sau (`loop_state_skip`). Chi tiết `docs/borrow-check.md` §5f |
| Lượt 25 — test hồi quy cho `if let` | ✅ | `tests/suite/function/if-let-diverges` (move trong nhánh `if let … return` rồi dùng lại sau đó) — đỏ trước khi sửa §5f, xanh nay; `suite function` 12 → **13 ca**. Ca tối giản để debug `loop_state_skip` ghi ở `docs/borrow-check.md` §5g |
| Lượt 26 — thu hẹp nguyên nhân | ✅ (chẩn đoán) | Ca tối giản (**for** + move + gán lại) chạy **sạch** khi bật luật ⇒ lỗi **không** ở `loop_state_skip` mà ở `emit_call`: `current` gán trong **nhánh lồng** (2 tầng `if`) và `resolved.g` bị **partial move** trước khi `resolved` còn được dùng. Việc còn lại: hoist việc gán `current` ra một chỗ; nếu vẫn đỏ thì lỗi ở `merge_moved` với nhánh lồng. `docs/borrow-check.md` §5h |
| **P2 bước 5a — luật move cho đối số ĐÃ BẬT** | ✅ | Truyền record/list/map/bytes vào tham số owned là **move**; dùng lại → `E2004` (trước đây rustc mới bắt — khoảng trống `docs/borrow-check.md` §5b, nay đóng). Ba sửa: `emit_call` gán `current` một chỗ; `check_for` xoá dấu move khi bind biến vòng lặp; `check_if_let` tôn trọng nhánh luôn thoát. `selfhost-cli` PASS (638 968 B), `suite` **48 ca** (thêm `move-on-arg`), `checker-parity` 18/18, `perf-check` 0,51 s; `specs/types.md` §4 + `docs/borrow-check.md` §5i |
| **P2 bước 5b — tham số `borrow` (`&T`) chạy được** | ✅ | `fn f(borrow x: T)` → `&T` ở chữ ký, `&arg` ở lời gọi; truyền bao nhiêu lần cũng không move. `borrow` là **định danh** (không phải từ khoá) nên vẫn đặt được field tên `borrow`. Test `tests/suite/function/borrow-params` (function **15 ca**); `specs/language.md` §4.2; compiler self-host **chưa** dùng được marker này vì seed không hiểu (`specs/bootstrap-gaps.md` §1d) |
| Lượt 29 — thử bắt move của tham số `borrow` | ⏸ (phát hiện lỗ hổng lớn hơn) | Đánh dấu `borrow` vào `st.borrowed` **không có tác dụng** vì `check_return` **không** gọi `apply_move` — tức `return <record>` chưa bị coi là move. Đã revert phần đánh dấu (không để code chết), ghi 2 ca sai + 2 bước sửa vào `specs/language.md` §4.3 |
| **Lượt 30 — move của tham số `borrow` là `E2016`** | ✅ | `check_return` **đã** gọi `apply_move`; lỗi thật là chỉ **một** trong hai chỗ bind tham số được đánh dấu `borrowed` — `check_program` (hàm của unit chính) bị bỏ sót. Thêm đánh dấu ở đó; `return <tham số borrow>` và truyền nó vào tham số owned đều ra `E2016` với thông điệp đúng ("đang được mượn (tham số `borrow` hoặc vòng `for`)"). Test `tests/suite/function/borrow-move`; suite function **16 ca**; `specs/language.md` §4.3 |
| Lượt 31 — thử suy ra `borrow` tự động | ⏸ (đã gỡ, có đường đi) | Dựng `flowc borrow` bằng cách chạy lại move-analysis: **panic** `index out of bounds` khi tự build, vì `check_block` có side effect lên arena nên không chạy lại được trong cùng process. Đã gỡ để giữ cây xanh; đường đúng ghi ở `specs/language.md` §4.4: **walker AST chỉ đọc trong `load.flow`** + điểm bất động 2–3 vòng, đặt `Param.borrow` **trước** check |
| Lượt 32 — viết xong walker, chặn ở phần ghi AST | ⏸ (đã gỡ) | Viết đủ `scan_expr`/`scan_stmt` cho **mọi** `ExprKind`/`StmtKind` + điểm bất động 3 vòng + luật "callee lạ ⇒ owned"; chặn ở bước dựng `Param` mới: codegen báo `B3: place không hỗ trợ ở đây` (field lồng trên biến vòng lặp). Đã gỡ; bước tiếp ghi ở `specs/language.md` §4.6: tách "đọc" (in tập `owned`) khỏi "ghi", và dựng `Param` trong hàm riêng |
| **Lượt 33 — tìm ra hai giới hạn codegen, ghi thành tài liệu người dùng** | ✅ (tài liệu) | `list.push(x.f, v)`, `list.push(xs[i], v)`, `p.fns[i].params` đều ra `B3: place không hỗ trợ ở đây` — đối số đầu của `list.push`/`map.insert` chỉ nhận **place đơn giản** (`place_arg` trong `codegen.flow`). Thêm **quy tắc 11** vào `docs/ai-guide.md` (kèm ví dụ chạy được, checked by `check-docs`: **15 khối**); chi tiết ở `specs/language.md` §4.7. Walker suy ra `borrow` vẫn chưa land — phải viết lại theo kiểu không dùng place lồng |
| Lượt 34 — `flowc borrow` chạy được: **112 hàm** có tham số mượn được | ⏸ (số đo có, code phải gỡ) | Viết lại walker đúng kiểu place đơn giản → in được **112 hàm** trong compiler (vd `json_array: items`, `parser__token_at: ctx`). Nhưng `selfhost-cli` đỏ ở **stage 1 vì seed**: `pub fn` không hợp lệ trong module, và seed **không suy ra** kiểu phần tử khi `for item in <record>.field`. Đã gỡ; muốn dùng phải làm P1.2 (sinh lại snapshot + bỏ stage B) hoặc viết theo cú pháp seed hiểu. `specs/language.md` §4.8 |
| **P1.2 — seed ra khỏi chuỗi bootstrap** | ✅ | Chuỗi giờ là **snapshot → flowc1 → flowc2 → flowc3**. Snapshot sinh lại từ flowc3 (**640 742 B**, trước 561 217 B); `selfhost-cli` dùng `build_snapshot()` + `FLOW_HOME`; bỏ "stage B" ở `bootstrap-check`; sửa lệnh nâng snapshot trong `docs/bootstrap.md` §4 (`--emit-rust` in từng unit — phải copy `target/flow-build/main/src/main.rs`). Đo: `suite` **51 ca / 59,8 s** (trước 90,9 s), `selfbuild` **41,6 s** (trước 73,1 s). Đánh đổi: mất bảo đảm "seed dựng lại được compiler", bù bằng `checker-parity` 18 ca |
| Lượt 36 — suy ra `borrow` chạy trên demo, vướng khi tự build | ⏸ (một dòng tắt) | `owned_params`/`infer_report`/`apply_borrow` đã land trong `load.flow`; bật inference thì `3d-math`, `game-web` (wasm), `grpc-echo` build + chạy **đúng**. Nhưng tự build compiler ra `E2016: project.entry …`. Đã tắt một dòng trong `finalize` (có comment trỏ `specs/language.md` §4.9); code giữ nguyên để bật lại |
| Lượt 37 — tìm ra nguyên nhân `E2016` | ✅ (chẩn đoán + 2 sửa đúng) | Nguyên nhân **không** phải inference: `for unit in project.units` đánh dấu **gốc** `project` là "đang mượn", nên partial move `project.entry`/`project.units` (do luật move-đối-số bật ở lượt 27) ra `E2016`. Giữ lại 2 sửa đúng: `if let` scrutinee là vị trí move; `enters_borrowed` so **theo đường dẫn** thay vì theo gốc. Việc còn lại là cho `check_for` ghi **đường dẫn đầy đủ** vào `borrowed`. Đo: inference đánh dấu **46 tham số** trong compiler. `specs/language.md` §4.10 |
| Lượt 38 — suy ra `borrow` **tự build được compiler** | ✅ (module), ⏸ (entry) | Giới hạn cho kiểu **có tham số** (`list<…>`/`map<…>`/`option<…>`) thì compiler **tự build** với suy luận bật (660 087 B), và cả entry cũng build (659 975 B) — nhưng `demos/todo-cli` ra `E2016: items đang bị vòng for mượn` (false positive của suy luận). Chốt: bật cho **unit module**, entry để lại (một dòng trong `finalize`, comment trỏ `specs/language.md` §4.11). Gate xanh, snapshot fixed point **659 559 B** |
| Lượt 39 — thử tái hiện false positive của `todo-cli` | ⏸ (2 ca tối giản đều sạch) | `save(items)` chỉ `for`+`list.push` → **ok**; thêm `load()` với `while` + `if let` + `list.push(items, …)` → **ok**. Vậy hình dạng gây lỗi là chuỗi trong entry (`list.push(items, …)` → `save(items)` → `print_list(clone(items))`), chưa tái hiện được. Entry vẫn tắt; cách tìm nốt ghi ở `specs/language.md` §4.12 (xoá dần từng dòng của demo, ~5 vòng build) |
| Lượt 40 — bisect: lỗi **không** ở `save` | ⏸ (thu hẹp) | `save(clone(items))` → vẫn lỗi; thân `save` rỗng → **vẫn lỗi**. Vậy `E2016` phát sinh ở `next_id`/`print_list`/`done_count` hoặc entry, nơi mọi lời gọi đã `clone`. Nghi phạm mới: trạng thái `borrowed` của `items` **sót lại** sau vòng `for` (giống lỗi `moved`/`muts` ở §5f) nên `list.push(items, …)` trong entry bị coi là ghi vào place đang mượn. Cách kiểm: khôi phục `borrowed` sau `check_for`. `specs/language.md` §4.13 |
| Lượt 41 — chuẩn bị kế hoạch dò có tên hàm | ⏸ (lỗi công cụ) | Kế hoạch: `print("FN " + decl.name)` trước mỗi thân hàm + bật entry inference + chạy trên bản sao `todo-cli` → đọc dòng `FN` cuối trước lỗi = biết chính xác hàm gây `E2016`. Không chạy được vì nhồi thao tác nhiều dòng vào một lệnh PowerShell (lỗi quoting *trước khi* chạy, nhưng tôi đọc như đã chạy). Repo không đổi; gate xanh. Bài học ghi ở `specs/language.md` §4.14: dùng `edit` hoặc file script, không nhồi one-liner |
| **Lượt 42 — tìm ra lỗi checker thật: `borrowed` rò sang thân entry** | ✅ bug fix / ⏸ perf | Dò `FN` cho thấy lỗi ở **entry** (`items[index].done = true`), không phải hàm nào trước đó: `st.borrowed` còn `"items"` sót từ `for` của `done_count`. Sửa: reset `borrowed`/`moved` trước `check_block(entry_stmts)`. Sau sửa: **25 demo + tự build compiler + suite 51 ca + parity 18/18 đều xanh với inference bật cả entry**. Nhưng `perf-check` đỏ (check 0,53 → **2,65 s**, tỉ lệ 4,24) do walker clone list mỗi bước (O(n²)) ⇒ **tắt mặc định**, bật lại sau khi đổi `scan_*` sang `inout`. `specs/language.md` §4.15 |
| Lượt 43 — thử tối ưu walker bằng `inout` | ⏸ (panic, đã gỡ) | Bản `inout` panic `index out of bounds … 18446744073709551615` khi compiler tự build; đã loại trừ place lồng và `no_ids()` rỗng, nghi phạm còn lại là **đệ quy qua tham số `inout`**. Toàn bộ block suy luận đã gỡ khỏi `load.flow` (không để code chết), gate xanh, perf **0,53 s**. Hướng rẻ hơn cho lượt sau: chạy inference **sau cờ** `--infer-borrow` thay vì mặc định. `specs/language.md` §4.16 |
| **P2 bước 5c — suy ra `borrow` BẬT được (có ngân sách)** | ✅ | Bản đệ quy + clone (đã chạy đúng) + **ngân sách theo toàn project**: bỏ qua nếu > 20 000 biểu thức **hoặc** > 200 hàm. Bằng chứng: `fn total(xs: list<int>)` build ra **`fn total(xs: &Vec<i64>)`** và in đúng `6`. Đo: `check` CLI **0,54 s** (nếu không ngân sách: 27,56 s), tỉ lệ 800/1600 hàm đạt. Gate: `selfhost-cli`, `bootstrap-check` fixed point **658 306 B**, `perf-check`, `suite` 16/16, `parity` 18/18, `golden` 16/16, `e2e`, `check-demos` **0 demo lỗi**. Ngưỡng là tạm tới khi tối ưu walker — `specs/language.md` §4.17 |
| **P1.2** | ✅ | seed ra khỏi chuỗi: snapshot → flowc1 → flowc2 → flowc3; `bootstrap-check` fixed point 724 479 B |

Gate xanh tại thời điểm này: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D
warnings`, `cargo test --workspace`, `check-m0` (15 module/137 API/16 capability/56 mã lỗi),
`check-docs` (13 khối), `bootstrap-check`.

---

## 0. Hiện trạng (tóm tắt có nguồn)

| Mảng | Đang có | Nguồn |
|---|---|---|
| Self-host | `compiler-v3/` ~9,9k dòng Flow, fixed point stage1→2→3 byte-for-byte; `flow.exe` phát hành là binary do Flow build | `specs/bootstrap-gaps.md` §1, P2 |
| Seed | `crates/flow-compiler` + `flow-cli` (~12k dòng Rust) vẫn sống song song, **mỗi tính năng phải làm hai lần** (checker + codegen ở cả hai) | `bootstrap-gaps.md` §3 nhóm A/B/C |
| Codegen | Sinh **một file** `src/main.rs` (CLI: ~515–562 KB Rust), rồi `cargo build` | `flow-cli/src/main.rs` (manifest `path = "src/main.rs"`), `docs/perf.md` |
| Borrow | Affine/move checker theo place (E2004), borrow duy nhất là `for` (E2016); **không có tham số mượn** — 17/19 ca khớp rustc | `docs/borrow-check.md` |
| Hệ quả borrow | `compiler-v3` có **~470 lời gọi `clone(`** (checker 145, codegen 232); hai đợt sửa hiệu năng gần nhất đều là "bỏ `clone(g)`/`clone(st)` cả trạng thái" (30,3 s → 0,20 s) | `grep -c 'clone('`, `docs/perf.md` §Compiler |
| Web service | HTTP/1.1 (`httparse`), keep-alive, service + annotation kiểu FastAPI, WebSocket V1, obs/dashboard; **không TLS/HTTP2/gRPC**; request có `Transfer-Encoding` bị từ chối (`E4005`, `flow-std/src/http.rs`) | `specs/api-server.md`, `PLAN.md` §19.4 |
| Wasm | `--target web`, `web.*` 19 API **2D** (một atlas, một draw call), worker pool, dev loop ~1 s; không 3D, không SIMD, không shared memory | `specs/wasm.md` §5, §10 |
| Build | warm 0,24–0,9 s/script nhỏ; build Flow/Rust median **2,42×**; `flowc build` CLI 3,0 s; `suite selfbuild` **105,9 s** (4 lần build compiler release) | `docs/perf.md` |
| Runtime | chạy Flow/Rust median **1,02×**; `json` **1,88×** (chi phí span); binary **2,22×** Rust | `docs/perf.md`, `docs/toiuu.md` §2.1 |
| Dependency | `Cargo.lock` **không có** `h2`, `prost`, `tonic` (kiểm 2026-12-11) | `Cargo.lock` |

**Ba nút thắt gốc** — mọi pha bên dưới quy về chúng:

1. **Hai compiler** (seed Rust + v3 Flow) ⇒ mọi thay đổi ngôn ngữ/API tốn gấp đôi và có drift
   (nhóm C của `bootstrap-gaps.md` chính là drift).
2. **Không có tham số mượn** ⇒ code Flow lớn phải `clone` hoặc "luồn trạng thái" (`Walk { found, a }`,
   `PushCheck { target, g }`), vừa chậm vừa khó đọc — và chính compiler tự host chịu thiệt nhất.
3. **Build compiler đắt**: selfbuild ~106 s vì mỗi stage là một lần build release đầy đủ.

---

## 1. Nguyên tắc kế hoạch

- **Một nguồn sự thật cho ngôn ngữ**: chuyển trọng tâm sang `compiler-v3`; seed chỉ còn là
  bootstrap (P1).
- **Đo trước, tối ưu sau** (`docs/toiuu.md` §3): mỗi hạng mục hiệu năng có lệnh đo + ngưỡng gate.
- **Không thêm dependency** trong bản plan này: mọi bước dùng thứ đã có trong lock. Hai mục tuỳ
  chọn cần duyệt nằm ở §7.
- **Tính năng mới đi qua registry** (AGENTS #2) và **capability** (AGENTS #5).
- **Hạ tầng nặng thì để reverse proxy làm** — đúng tiền lệ TLS (`docs/toiuu.md` §5). Áp dụng cho
  HTTP/2 (P4).
- Thứ tự: P1 → P2 trước vì chúng làm mọi pha sau rẻ hơn; P4 và P5 song song được sau đó.

---

## P1. Một compiler: v3 là chuẩn, seed thành snapshot

**Mục tiêu:** bỏ việc làm mọi thứ hai lần; "Flow phát triển chính nó" thành sự thật vận hành chứ
không chỉ là fixed point.

| Bước | Việc | Gate / bằng chứng |
|---|---|---|
| 1.1 | **Seed = Rust do `flowc` sinh ra, check-in** vào `bootstrap/flowc/` (deterministic, đã có fixed point). Bootstrap từ checkout sạch: `cargo build bootstrap/flowc` → `flowc0` → build `compiler-v3` → so byte. Cách này giống OCaml `boot/` | `flow-tools bootstrap-check`: flowc0 → flowc1 phát Rust **trùng byte** với snapshot |
| 1.2 | **Đóng băng `crates/flow-compiler` + `flow-cli`**: chỉ sửa lỗi; tính năng mới chỉ làm ở v3. Sau 1 release ổn định thì xoá (giữ tag) | `checker-parity` chuyển thành so v3 với **golden**, không so với seed |
| 1.3 | **Codegen API theo bảng từ registry**: thêm khoá `emit = "flow_std::fs::read({path})"` (và `emit_async`) vào `registry/*.toml`; `registry_data.flow` sinh từ đó; bỏ "mỗi API một nhánh emit" ở codegen. API có dạng gọi đặc biệt (`web.loop`, `http.serve`, method `WsConn`) giữ nhánh riêng | thêm API thường = sửa **một** file toml + runtime Rust; `check-m0` kiểm mọi API có `emit` |
| 1.4 | **Tách `codegen.flow` (2 971 dòng) và `checker.flow`** theo trách nhiệm — làm sau P2 để dùng được tham số mượn | `selfhost` PASS, không đổi byte output |
| 1.5 | Docs: P1 **đảo một quyết định đã ghi** ("seed compiler ở lại Rust vĩnh viễn", `bootstrap-gaps.md`) và luật "cập nhật cả seed lẫn self-host" trong `AGENTS.md` (Runtime V1) — phải sửa `PLAN.md` §17, `AGENTS.md`, `specs/toolchain.md`, `specs/bootstrap-gaps.md` cùng lúc | `check-m0`, `check-docs` |

Rủi ro: snapshot Rust ~0,5 MB trong git (chỉ cập nhật khi cố ý "nâng seed"). Không mất khả năng
bootstrap vì snapshot là Rust thuần + `flow-core`/`flow-std`.

---

## P2. Borrow checker: từ "affine + clone" sang "value semantics có mượn"

Flow cố ý không có `&`/lifetime (`docs/borrow-check.md` §1) — giữ nguyên điều đó để AI viết
dễ. Đề xuất là **mượn suy ra (inferred)** + **một từ khoá `inout`**, kiểu Swift
("mutable value semantics"), không lộ lifetime ra người viết.

| Bước | Việc | Ghi chú thiết kế |
|---|---|---|
| 2.1 | **Suy chế độ tham số**: tham số không bị move/trả về/đưa vào record ⇒ **borrow** (codegen phát `&T`), ngược lại ⇒ **owned**. Người gọi không viết gì | Chữ ký suy ra lưu vào `sig_cache` (đã có). Đệ quy/tương hỗ: điểm bất động trên đồ thị gọi, mặc định owned khi chưa hội tụ. `f(clone(g))` → `f(g)` |
| 2.2 | **`inout` param** (`fn walk(inout a: Arena, id: int)`): sửa tại chỗ, phát `&mut T`; tại chỗ gọi viết `walk(inout g.arena, id)` (tường minh để review thấy tác động) | Luật độc quyền: cùng một place không được truyền `inout` hai lần hoặc vừa `inout` vừa đọc trong một lời gọi → mã lỗi mới `E2017`. Thay pattern `Walk { found, a }` / `PushCheck { target, g }` |
| 2.3 | Chẩn đoán E2004 gợi ý thêm "đổi thứ tự dùng" bên cạnh `clone` (không thêm clone ngầm) | chỉ đổi thông điệp |
| 2.4 | Mở rộng `bench/borrow/` thêm ca mượn/`inout`/exclusivity, so với rustc | ≥ 19 + N ca, ghi lệch có chủ ý vào spec |

Áp dụng vào chính compiler sau 2.1+2.2: sửa `compiler-v3` bỏ clone thừa — **phép thử thật**
cho thiết kế. Gate: `perf-check` (đã có) thêm ngưỡng **số `clone(` trong `compiler-v3`** không
tăng; số trước/sau ghi vào `docs/perf.md`.

Spec phải sửa trước: `specs/language.md` §4, `specs/types.md`, `specs/errors.md` (E2017),
`docs/borrow-check.md`, `docs/ai-guide.md` (bảng "muốn X viết Y": khi nào dùng `inout`).

Không làm: lifetime tường minh, reference lưu trong record, `&mut` tổng quát, đưa string/enum
vào move-check (§8).

---

## P3. Build ngắn và runtime mượt

### 3A. Build

Hiện: script nhỏ warm 0,24–0,9 s; compiler CLI 3,0 s; selfbuild 105,9 s. Chỉ giữ các bước rẻ:

| Bước | Việc | Đo bằng |
|---|---|---|
| 3.1 | **`suite selfbuild` rẻ hơn**: stage2/stage3 chỉ cần so **Rust phát ra** (đủ chứng minh fixed point); build binary release đầy đủ chỉ ở stage cuối. `--quick` cho dev, bản đầy đủ chạy trước `package` | thời gian tầng selfbuild (hiện 105,9 s) |
| 3.2 | **Profile dev cho vòng lặp**: `flow run` dùng profile dev; `flow-core`/`flow-std` build `opt-level=3` qua profile override (một lần trong target dùng chung), code sinh ra `opt-level=1`. Release giữ nguyên | `perf --runs 3`: cột build warm |
| 3.3 | **`rust-lld`** (có sẵn trong toolchain) cho build dev | build warm trước/sau |
| 3.4 | **`flow setup`**: sau khi cài, build sẵn runtime cho các tổ hợp feature thường dùng vào target dùng chung — lần `flow build` đầu không còn trả giá cold (hiện 4,8 s ở `fs_small`). Chỉ là chạy cargo trước, không ship rlib | cột `build Flow cold` |
| 3.5 | (Thử nghiệm, có điều kiện dừng) **Tách Rust sinh ra thành nhiều file module** để rustc chia codegen unit tốt hơn. Nếu build CLI không giảm ≥ 10 % theo quy tắc đo của `toiuu.md` §3 thì bỏ | `FLOW_TIMINGS=1 flowc build compiler-v3/cli/main.flow` |

Mục tiêu gate (chốt sau khi đo 3.2): script nhỏ warm ≤ 0,3 s; build dev `compiler-v3` — **chưa đo**.

### 3B. Runtime

| Bước | Việc | Nguồn vấn đề |
|---|---|---|
| 3.6 | **Span rẻ hơn**: bỏ cấp phát/format ở đường nóng; đo theo `docs/toiuu.md` §2.1 (1/4/16/64 producer) trước khi shard collector | `json` 1,88× |
| 3.7 | **Feature-gate theo API thực dùng** (compiler đã biết danh sách API) để binary không kéo module không gọi; đo size trước khi chốt | size 2,22× Rust |
| 3.8 | Borrow suy ra (P2) tự giảm clone ở chương trình người dùng — đo lại `strings`/`json` sau P2 | `docs/perf.md` |

---

## P4. Web service + gRPC (không HTTP/2 trong runtime)

**Quyết định đề xuất:** Flow **không** tự cài HTTP/2. gRPC chuẩn bắt buộc HTTP/2 + trailer,
nhưng phần đó để reverse proxy làm — giống cách TLS đang được xử lý. Flow chỉ nói HTTP/1.1
(đường đã có, đã có test keep-alive/limit/backpressure).

```text
client gRPC (grpcurl, tonic, Go…) ──HTTP/2──▶ Envoy ──HTTP/1.1──▶ Flow service
trình duyệt (gRPC-Web)            ──HTTP/1.1──────────────────▶ Flow service
```

- **Client gRPC native → Envoy filter `grpc_http1_reverse_bridge`** → Flow nhận một request
  HTTP/1.1 thường chứa body protobuf. Chỉ **unary**. Cách ánh xạ status/trailer phải kiểm với tài
  liệu Envoy trước khi chốt `specs/grpc.md`.
- **Trình duyệt → gRPC-Web** trực tiếp vào Flow: unary gRPC-Web chạy trên HTTP/1.1 với
  `Content-Length` (trailer nằm trong body, frame cờ `0x80`) — không cần chunked, không cần HTTP/2.
- **Streaming** vòng đầu dùng **WebSocket đã có** (`specs/websocket.md`) thay cho gRPC streaming.

| Bước | Việc | Gate |
|---|---|---|
| 4.1 | Hoàn tất M5 còn nợ (test trace GUI, dashboard bằng trình duyệt) trước khi mở bề mặt mới — `PLAN.md` §19.2 | bảng §19.2 có bằng chứng lệnh |
| 4.2 | **Middleware khai báo** trong `service { }`: `timeout`, `cors`, `rate_limit` — literal như `max_body`. `auth` để sau (cần thiết kế quản lý secret) | test HTTP trong `flow-std/tests/` |
| 4.3 | **`.proto` → Flow** viết **bằng Flow** (`compiler-v3/proto/`): parser proto3 tối thiểu (message, enum, service, repeated, map, optional). `message` → `record`, `enum` → `enum`; field `int64` → `int`, `double` → `float`, các kiểu khác ghi rõ trong `specs/grpc.md` | golden `.proto` → `.flow` byte-for-byte |
| 4.4 | **Codec protobuf tự viết** trong `flow-std` (varint, zigzag, length-delimited, fixed32/64; scalar/repeated/map/nested) — không thêm dependency | round-trip + vector sinh bằng `protoc --encode` (công cụ dev, không vào build) |
| 4.5 | **Route gRPC unary**: `@rpc1.grpc("user.UserService/GetUser")` + handler `fn(req: Req) -> result<Resp, GrpcError>`; nhận cả `application/grpc` (qua bridge) và `application/grpc-web+proto`. Deadline `grpc-timeout` nối vào cancellation token có sẵn | `flow-std/tests/grpc_unary.rs`; interop tay qua Envoy + `grpcurl`, ghi lệnh vào spec |
| 4.6 | Observability: mỗi RPC một trace `kind:"grpc"`, metric theo method; không ghi payload | `specs/observability.md` sửa trước |
| 4.7 | Tái dùng capability `net.listen`; mã lỗi E6xxx cho annotation sai; `registry/grpc.toml`, module `grpc` vào `ai-guide.md` §0 + `language.md` | `check-m0` |
| 4.8 | Demo `demos/grpc-user-service/` (Flow + `envoy.yaml` mẫu + client gRPC-Web tối thiểu); bench bằng `loadgen` sẵn có của repo | số đo vào `docs/perf.md` |

**Giới hạn phải ghi vào spec (không giấu):**
- Không phục vụ client gRPC native **trực tiếp** — bắt buộc có proxy.
- Không có gRPC streaming; không có **client** gRPC trong Flow (gọi service gRPC bên ngoài cần
  HTTP/2 + trailer, `reqwest` hiện không bật `http2`).
- Không reflection, không TLS trong runtime.

Khi nào xét lại HTTP/2: có service thật cần streaming gRPC hoặc gọi gRPC ra ngoài, và dependency
`h2` được duyệt (AGENTS #3). Không tự cài HTTP/2 — framing + HPACK/Huffman + flow control hai tầng
là khối lớn, lỗi chỉ lộ dưới tải thật.

---

## P5. Wasm cho game 3D trên web (vòng đầu gọn)

Nền 2D hiện có (một atlas, một draw call, CPU-frame 0,44 ms, `specs/wasm.md` §10.4) được giữ
nguyên. Vòng đầu 3D nhắm **game low-poly đơn giản**: WebGL2, ánh sáng Lambert, instancing.

### 5A. Nền ngôn ngữ/runtime

| Bước | Việc | Lý do |
|---|---|---|
| 5.1 | **Kiểu `vec3`, `quat`, `mat4`** dựng sẵn (value, copy; bên trong lưu f32), toán tử `+ - *` cho `vec3`, `math.*` (dot, cross, normalize, lerp, perspective, look_at, from_euler). Người viết vẫn dùng `float` — **không thêm kiểu `f32` vào ngôn ngữ** | record + f64 làm mỗi phép vector thành cấp phát/clone |
| 5.2 | **`gfx.transforms`**: buffer transform do runtime giữ (`Vec<f32>` liền mạch), Flow chỉ ghi theo index — đẩy thẳng sang GPU qua view `Float32Array` | không cần kiểu `list<f32>` mới |
| 5.3 | **`simd128`** (`-C target-feature=+simd128`, stable) cho phép toán vector | đo CPU-frame trước/sau |
| 5.4 | `web.loop` với `inout state` (từ P2.2) | tránh move state lớn mỗi frame |

### 5B. API `gfx` (module mới, chỉ wasm, capability `web.gpu`)

| Nhóm | API vòng đầu |
|---|---|
| Tài nguyên | `gfx.box/sphere/plane() -> int`, `gfx.mesh(path) -> result<int>` (`.glb` **tĩnh**: position/normal/uv/index, 1 texture), `gfx.texture(path)`, `gfx.material(color, texture)` |
| Cảnh | `gfx.camera(pos: vec3, target: vec3, fov)`, `gfx.light(dir: vec3, color)` (một đèn hướng + ambient) |
| Vẽ | `gfx.draw(mesh, material, transform: mat4)`; `gfx.draw_many(mesh, material, transforms)` → **instancing**, một draw call |

Cài đặt: renderer forward WebGL2 viết qua `web-sys` (đã là dependency), một shader Lambert, gom
draw call theo (material, mesh). 2D `web.*` vẫn vẽ được đè lên làm HUD.

### 5C. Gate và số đo

- Bench mới `bench/wasm-3d/`: 1 000 mesh instanced + 50 mesh riêng. Ngân sách đề xuất (chốt sau
  lần đo đầu): CPU-frame ≤ 4 ms, draw call ≤ 16. Đo bằng `node bench/wasm/run.mjs` như §10.4;
  ghi rõ headless không đo được GPU.
- Size wasm release/min-size ghi mỗi bước; vượt ngân sách thì feature-gate `gfx` riêng khỏi `web`.
- `game-check` thêm `demos/game-3d/` chơi tự động bằng CDP (marker như game 2D).
- Docs: `specs/wasm.md` §11, `registry/gfx.toml`, `docs/api-examples.md`, `ai-guide.md`.

Để sau (khi có game cần): bóng đổ, PBR, nhiều đèn, picking bằng ray, skeletal animation,
WebGPU, vật lý. Không làm: shared-memory threads (giữ quyết định §5 của `wasm.md`).

---

## P6. Dọn source code (xen kẽ, không chặn pha nào)

| Việc | Ghi chú |
|---|---|
| Dọn `compiler-src/` còn trên đĩa | V2 đã xoá khỏi git (0 file tracked) nhưng thư mục vẫn còn trong working copy — xoá để tool/AI không đọc nhầm source cũ |
| `check.rs` 3 675 dòng, `codegen.rs` 2 448 dòng | không tối ưu — đóng băng theo P1.2 |
| `flow-tools` nhiều gate trùng phần build | gom một cache build dùng chung giữa `e2e`/`selfhost`/`suite` |
| File tiến độ lịch sử (`async-core-progress.md`, `v2-m5-port-plan.md`) | chuyển vào `docs/history/` |

---

## 6. Lộ trình đề xuất

| Đợt | Nội dung | Điều kiện xong |
|---|---|---|
| 1 | P1.1–1.3, P1.5, P3.1 | bootstrap từ snapshot PASS; thêm 1 API thường chỉ sửa toml + runtime; selfbuild có `--quick` |
| 2 | P2.1–2.4 + áp vào `compiler-v3` | `bench/borrow` mở rộng; số `clone(` trong v3 giảm (ghi số trước/sau); `perf-check` xanh |
| 3 | P3.2–3.4, 3.6, (3.5 thử nghiệm) | bảng build/runtime mới trong `docs/perf.md`, cùng máy, cùng lệnh |
| 4 | P4.1–4.8 | demo gRPC unary qua Envoy + gRPC-Web; spec ghi đủ giới hạn |
| 5 | P5.1–5.4, 5B, 5C | `demos/game-3d` qua `game-check`; số CPU-frame + size |
| 6 | P1.2 xoá seed, P1.4, P3.7 | |

Đợt 4 và 5 độc lập nhau, làm song song được sau đợt 2.

## 7. Dependency

Plan bản 2 **không cần dependency mới**. Tuỳ chọn, chỉ khi có số đo cho thấy cần:

| Dependency | Dùng cho | Khi nào xét |
|---|---|---|
| `wasm-opt` (công cụ binaryen, không vào `Cargo.lock`) | giảm size wasm `--min-size` | khi size `gfx` vượt ngân sách |
| `h2` | gRPC native/streaming trực tiếp | khi có service thật cần (xem cuối P4) |

## 8. Đã cắt khỏi plan bản 1 — và lý do

| Mục bản 1 | Lý do cắt |
|---|---|
| HTTP/2 trong runtime (dependency `h2` hoặc tự cài) | Nặng nhất plan: dependency mới hoặc tự cài framing + HPACK + flow control. Proxy làm được việc này, đúng tiền lệ TLS. Đổi lại phải chấp nhận giới hạn ở P4 |
| gRPC streaming, client gRPC, bench so `tonic` | Kéo theo HTTP/2; bench cần thêm `tonic`. Streaming thay bằng WebSocket đã có |
| Middleware `auth` | Cần thiết kế quản lý secret riêng, không phải "literal như `max_body`" |
| String/enum vào move-check, codegen `&str` | Đổi ngữ nghĩa value đã chốt ở spec, làm vỡ nhiều code; lợi ích chưa đo. Mượn suy ra (P2.1) đã bỏ phần lớn clone khi đọc |
| `list[i]` là place, `list.take/swap` | Lợi ích nhỏ, chưa có ca thực tế đòi hỏi |
| Runtime prebuilt (rlib + fingerprint trong gói) | Fingerprint cargo gắn đường dẫn/toolchain, dễ vỡ; `flow setup` (P3.4) đạt cùng mục đích bằng target dùng chung đã có |
| Backend Cranelift / interpreter IR | Cranelift cần nightly (repo ghim stable); interpreter là backend thứ hai phải giữ khớp ngữ nghĩa — đúng loại "làm hai lần" mà P1 đang gỡ |
| Gộp hai tokio runtime, runtime `current_thread` | `docs/toiuu.md` §4 đã quyết định không làm, chưa có số đo mới để đảo |
| Kiểu `f32`/`list<f32>` mới trong ngôn ngữ | Thêm scalar mới đụng checker/codegen/registry; `vec3`/`mat4` lưu f32 bên trong + buffer runtime là đủ |
| WebGPU, `wgpu`, PBR, shadow map, đèn điểm, picking, `rapier3d` | Hai backend đồ hoạ + renderer đầy đủ là một engine riêng; vòng đầu chỉ cần đủ cho game low-poly. Mở lại khi có game cần |
| Bench đối chiếu "1 đèn bóng" | Không còn shadow ở vòng đầu |

## 9. Rủi ro chính

- **Mượn suy ra đổi chữ ký hàm** khi thân hàm đổi: chỉ ảnh hưởng code sinh ra (Flow không có ABI
  ngoài), nhưng chữ ký suy ra phải deterministic — thêm test determinism.
- **Snapshot seed bị sửa tay**: chặn bằng gate so byte với output của `flowc` hiện hành.
- **gRPC phụ thuộc proxy**: người dùng phải triển khai Envoy cho client native; demo phải kèm
  `envoy.yaml` chạy được, nếu không tính năng coi như chưa xong.
- **3D phình size wasm**: ghi size mỗi bước; feature-gate `gfx` khi vượt ngân sách.

---

## Tổng kết trạng thái (2026-12-11, sau 45 lượt thực thi)

Toàn bộ gate chạy lại trong một lượt, tất cả xanh:

| Gate | Kết quả |
|---|---|
| `suite` (unit 24 · function **16** · migration 10 · selfbuild) | **51 ca, 112,1 s** |
| `selfhost` (B3 stage1→2→3) | PASS |
| `selfhost-cli` (snapshot → flowc1 → flowc2 → flowc3) | PASS, ba stage phát Rust **giống từng byte** |
| `bootstrap-check` | PASS, fixed point **658 306 byte** |
| `checker-parity` | 18/18 |
| `golden` | 16/16 |
| `e2e` | 15 chạy đúng · 1 log · 6 build-only · 4 parse-only · 3 GUI |
| `check-m0` | 17 module · **169 API** · 17 capability · 58 mã lỗi |
| `check-docs` / `check-demos` | 15 khối / 25 demo phủ **169/169 API** |
| `proto-check` / `wasm-check` / `game-check` / `gfx-check` | 5 ca · PASS · PASS · PASS |
| `perf-check` | check CLI **0,54 s**, tỉ lệ tuyến tính |
| `fmt` / `clippy -D warnings` / `test --workspace` | 0 |

### Đã xong (có bằng chứng đo)

- **P2 bước 5a** — truyền giá trị vào tham số owned là **move** (`E2004`), bắt buộc từ checker.
- **P2 bước 5b** — tham số **`borrow`** (`&T`), kèm `E2016` khi move nó.
- **P2 bước 5c** — **suy ra `borrow` tự động** cho `list`/`map`/`option` (có ngân sách để không phá perf).
- **P1.2** — **seed ra khỏi chuỗi bootstrap**: snapshot → flowc1 → flowc2 → flowc3.
- **P4** — gRPC: codec protobuf, parser proto3, sinh kiểu + encode/decode, route từ annotation,
  trace `kind:"grpc"`, hướng dẫn Envoy.
- **P5.1/5B/5C** — module `math` (15 API), module `gfx` (8 API) + renderer WebGL2 instanced, gate
  `gfx-check` chứng minh vẽ thật bằng ảnh chụp CDP.

### Còn lại (theo thứ tự giá trị)

1. **Tối ưu walker suy ra `borrow`** rồi bỏ ngân sách 200 hàm/20 000 biểu thức — hiện chương trình
   lớn (kể cả compiler) chưa được hưởng tính năng. Bản `inout` panic, cần tìm nguyên nhân
   (`specs/language.md` §4.16).
2. **P4.6c** — `repeated`/`map`/`optional`/message lồng cho route gRPC.3. **P5** — bench FPS trên GPU thật, `game-3d` đầy đủ; `web.loop` với `inout`.
4. **P1.3/P1.4** — registry-driven emit, xoá seed Rust (`crates/flow-compiler`).
5. **P3.5/P3.6** — tách codegen/IR nếu cần.

### Bài học lặp lại (đáng sửa cách làm, không chỉ cách code)

Sửa file `.flow` bằng **cắt/ghép dòng theo chỉ số** đã làm hỏng cấu trúc **13 lần** trong 45 lượt
(mất `}` hoặc `i += 1`, chèn literal `` `n ``), mỗi lần tốn 1–3 vòng build. Luật: dùng `edit` với
ngữ cảnh, hoặc ghi file script — không dùng one-liner nhiều dòng.
### Lượt 46 — P4.6c một phần: `repeated` + `optional` trong codegen protobuf

Đã bật `repeated`/`optional` cho `__pb_encode_*`/`__pb_decode_*` (chi tiết `specs/grpc.md` §6.4):

- `repeated` số/bool/double → `for item in &v.f { w.int(N, *item) }`; decode nhận **cả** packed (wire 2)
  và từng giá trị.
- `repeated string` → push chuỗi; `optional T` → `if let Some(item) = &v.f`.
- `map`/enum/message vẫn bỏ qua (record đó không sinh helper, có comment).

Kiểm: proto `Batch { repeated int64 ids; repeated string tags; optional string note; optional int64 count }`
→ `flowc proto --flow` sinh `list<int>`/`list<string>`/`option<string>`/`option<int>`, chương trình
build + chạy đúng; `grpc-echo` vẫn build.

Sự cố đáng ghi: `E0308` làm tôi tưởng bản build có grants khác `--emit-rust`, thực ra là
`pb_scalar_read("string")` thiếu nhánh string → decode field string ghi `f.varint as i64`. Đã sửa.
Cũng vì thế tôi đã **tắt rồi bật lại** nhãn trong một lượt, và sinh lại snapshot **hai lần** —
tốn ~25 phút. Gate cuối: `selfhost-cli`, `bootstrap-check` fixed point **662 956 B**, `proto-check`,
`suite` 16/16, `golden`, `perf-check`, `check-demos`, fmt/clippy/test đều xanh.
### Lượt 47 — P4.6c: `map<string,V>` + sửa lỗi kiểu `map<string,int64>`

- Thêm `map<string,V>` (V scalar/string) cho codegen protobuf: encode wrap entry `{1:k, 2:v}`, decode
  đọc entry rồi `insert`, khởi tạo `BTreeMap::new()`.
- Sửa **lỗi kiểu thật**: `flowc proto --flow` trước đây sinh `map<string,int64>` (kiểu proto lọt vào
  Flow, không tồn tại). Nay `map_value_ty` đổi sang kiểu Flow ⇒ `map<string,int>`.
- Kiểm: `Tally { map<string,int64> counts }` → helper `for (k, val) in &v.counts` +
  `out.counts.insert(k, val)`; chương trình build + chạy đúng (`1`).

Còn lại của P4.6c: **message lồng** — chi tiết `specs/grpc.md` §6.5.
Gate: `selfhost-cli`, `bootstrap-check` fixed point **668 913 B**, `proto-check` 5 ca, `suite` 16/16,
`golden`, `perf-check`, `checker-parity` 18/18, `check-demos`, fmt/clippy/test — xanh.
### Lượt 48 — P4.6c **xong**: message lồng + golden 4 dạng

- Message lồng sinh đúng cả encode (`w.message(N, &__pb_encode_Item(&v.owner))`) và decode
  (`out.owner = __pb_decode_Item(f.bytes)?`), khởi tạo bằng `__pb_decode_Item(&[])?`.
- Golden mới `tests/proto/collections.{proto,txt,flow}` phủ **cả bốn** dạng trong một message:
  `map<string,int64>`, message, `repeated` message, `optional` string. `proto-check` **5 → 6 ca**.
- Sự cố nhỏ: `proto-check` quét một cấp và so byte ⇒ golden phải **UTF-8 không BOM, LF** (dùng
  `WriteAllText`, không `Out-File`); fixture phải nằm ngay `tests/proto/`, không trong thư mục con.

⇒ **P4 (gRPC) xong toàn bộ**: codec, parser proto3, sinh kiểu, encode/decode (scalar/`repeated`/
`map`/`optional`/message lồng), route từ annotation, transport HTTP/1.1, trace, Envoy.
Gate: `selfhost-cli`, `proto-check` 6 ca, `suite` 16/16, `golden`, `perf-check`, `check-demos`,
fmt/clippy/test — xanh; snapshot fixed point **671 752 B**.
### Lượt 49 — walker `borrow` gọn hơn một nửa, nhưng chưa bỏ được ngân sách

Viết lại `scan_*` thành **một lượt, không điểm bất động**: truyền `list<string> moved` thay vì record
`BorrowScan` + clone mỗi bước; luật: đối số của hàm **không** nằm trong danh sách an toàn
(`print/str/len/clone/int/float/bool/string/ok/err/some/none/fail`) là vị trí move. Code gọn ~40%.

Đo với ngân sách mở hết: `check compiler-v3/cli/main.flow` **146 s** — vì `mark_moved` dùng
`contains` (quét tuyến tính) ⇒ **O(n²)**. Cách sửa đã xác định: đổi `moved` sang `map<string,bool>`
(`map.get` O(log n), `map.insert` sửa tại chỗ). Chi tiết `specs/language.md` §4.18.

Trạng thái: ngân sách giữ, gate xanh; snapshot fixed point **667 466 B**; `proto-check` **6 ca**.
### Lượt 50 — tìm ra bug thật: `inout` qua chuỗi đệ quy làm compiler panic

Thử `mark_moved(inout moved, …)` để tránh O(n²) ⇒ compiler panic **khi tự build**:
`index out of bounds: the len is 1054 but the index is 18446744073709551615`.

Đã loại trừ: `inout` + `map` nói chung (ca tối giản chạy đúng); `{}` map literal rỗng (vẫn panic khi
thay bằng helper). Nghi phạm còn lại: `inout` truyền qua **chuỗi hàm đệ quy** (`scan_expr` →
`scan_call` → … → `mark_moved`). Đây là **bug của compiler**, không phải của code tôi viết — và là ca
hồi quy đáng thêm cho `inout` (hiện chỉ kiểm một tầng).

Trạng thái: quay lại bản hàm (`mark_moved(moved, name) -> list<string>`), gate xanh, snapshot fixed
point **667 528 B**. **Dừng** mục tiêu bỏ ngân sách: `borrow` đã chạy cho chương trình ≤ 200 hàm;
muốn compiler tự hưởng phải sửa bug `inout` đệ quy trước — một lượt riêng, có ca tối giản.
### Lượt 51 — `inout` + đệ quy: ba ca tối giản đều đúng, panic không tái hiện

Thử ba hình dạng để tái hiện panic của lượt 50 — **cả ba chạy đúng**: đệ quy tự gọi + `inout` record
(`3`); `var s = m; mark(inout s, …); return s` với map (`1`); hai tầng vừa trả map vừa `inout` vừa
đệ quy (`2`).

⇒ Panic phụ thuộc hình dạng cụ thể trong `load.flow` (nhiều `match` arm + `inout` + map), không phải
một lỗi `inout` chung. Muốn sửa phải khoanh vùng trong chính file đó — một lượt riêng.

Đã thêm test thường trực `tests/suite/function/inout-recursive` (đệ quy + `inout` hai tầng) để khoá
hành vi đang đúng; `suite function` **17 ca**. **Dừng** nhánh bỏ-ngân-sách: `borrow` đã chạy cho
chương trình ≤ 200 hàm, chi phí theo đuổi vượt lợi ích (~1 KB Rust).
### Lượt 52 — P5: đo FPS thật trên GPU (không phải SwiftShader)

Thêm `tools/wasm/perf3d.mjs`: phục vụ dist wasm, mở Chrome headless **có GPU**, đọc
`__flowGfxStats.flushes` hai lần cách nhau 4 s ⇒ FPS = Δkhung/Δgiây (số khung thật của `web.loop`).

Đo trên máy dev — `ANGLE (NVIDIA GeForce RTX 2060, D3D11)`, canvas 784×505:

| Instance (một mesh, một draw call) | FPS |
|---|---:|
| 2 (demo `3d-cube`) | **60,1** |
| 1 000 | 60,1 |
| 20 000 | 60,0 |
| 100 000 | 32,5 |
| 200 000 | 17,3 |

⇒ Renderer instanced giữ **trần rAF 60 FPS tới ~20 000 instance**; nghẽn ở 100 000 là **CPU** dựng
buffer instance mỗi khung (cấp phát `Float32Array` mới mỗi flush), không phải GPU. Hướng tối ưu ghi ở
`docs/perf.md` (giữ buffer + `bufferSubData`, gộp material vào attribute).

`gfx-check` vẫn **không** đòi FPS (cố ý) để gate không phụ thuộc GPU của máy chạy.
### Lượt 53 — tối ưu renderer 3D: +46% ở 100k instance

Hai tối ưu trong `compiler-v3/cli/web/thread-glue.js`, đo bằng `tools/wasm/perf3d.mjs`:

| Instance | Trước | Sau |
|---|---:|---:|
| 2 (demo) | 60,1 | 60,0 |
| 100 000 | 32,5 | **47,4** |
| 200 000 | 17,3 | **26,3** |

1. **Dùng lại buffer**: giữ `Float32Array` giữa các khung, chỉ `bufferData` khi thiếu chỗ, còn lại
   `bufferSubData` (32,5 → 36,1 ở 100k).
2. **Bỏ object trung gian**: `gfx.draw` ghi **thẳng** 19 float vào buffer của mesh (mat4 + màu), mỗi
   mesh một buffer riêng; `flush` không dựng `Map`/mảng object mỗi khung (36,1 → 47,4).

Nghẽn còn lại là số **lời gọi wasm→JS** (một `gfx.draw` cho mỗi instance). Muốn hơn nữa phải có API
kiểu `gfx.draw_batch(mesh, material, list<float>)` — nhận cả mảng transform trong **một** lời gọi.
Chưa làm; ghi vào `docs/perf.md`.

`wasm-check` nhắc một điều quan trọng: sửa `thread-glue.js` thì phải **build lại seed**
(`cargo build -p flow-cli`) vì seed nhúng bản glue lúc compile — nếu không gate so byte sẽ đỏ.
### Lượt 54 — `gfx.draw_batch`: một lời gọi wasm→JS cho N instance

API mới: `gfx.draw_batch(mesh, material, transforms)` với `transforms` = 16 float mỗi instance nối
tiếp (độ dài phải bội của 16, sai → `E4005`). Thêm demo `demos/3d-instances` (1 000 hộp, một draw
call, dùng cả API mới), `check-demos` **26 demo phủ 170/170 API**.

Đo (RTX 2060, canvas 784×505, `tools/wasm/perf3d.mjs`):

| Cách | 100 000 instance |
|---|---:|
| `gfx.draw` từng vật (sau tối ưu lượt 53) | 47,4 FPS |
| `gfx.draw_batch` | **53,1 FPS** |

Chỉ +12% vì nghẽn đã chuyển sang **phía Flow**: dựng mảng 1,6 triệu float bằng `list.push` mỗi khung.
Muốn hơn nữa phải có cách ghi thẳng vào buffer (ví dụ `bytes` + `gfx.draw_batch_bytes`) — chưa làm,
ghi vào `docs/perf.md`.

Bài học gate: sửa `thread-glue.js` phải **build lại seed** (`cargo build -p flow-cli`) — `wasm-check`
so byte glue giữa seed và flowc.
### Lượt 55 — P5: `demos/game-3d` chạy được (WASD + hứng hộp + HUD)

Demo game 3D đầu tiên, **toàn bộ bằng Flow** (`math` + `gfx` + `web.*`): 27 demo, `check-demos` phủ
170/170 API.

Đo: **59,7 FPS**, 1 092 instance/khung (Chrome headless, RTX 2060 qua ANGLE, canvas 784×505). Ảnh chụp
cho thấy hộp xanh (người chơi) ở giữa, 10 hộp vàng quanh sân, HUD chữ.

**Hai giới hạn của ngôn ngữ lộ ra khi viết game** (ghi ở `demos/game-3d/README.md`):
1. `math` **chưa có sin/cos** ⇒ vị trí vật phải viết thành bảng hằng thay vì xếp vòng tròn.
2. `float(i)` (int→float) chỉ dùng được trong hàm trả `result`: codegen bọc `ok(...)`, nên trong hàm
   trả `float` thì `?` không hợp lệ (rustc E0277). Đã thử sửa codegen cho cast số không bọc `ok(...)`
   nhưng **phải revert**: nhiều demo cũ viết `float(x)?`, tức đó là **thay đổi ngôn ngữ** cần sửa
   toàn bộ call site + `builtin_ty` của checker — để lượt riêng.

Bằng chứng: ảnh `E:/tmp/game3d.png` (chụp qua CDP), `perf3d.mjs` in FPS.

Gate: `selfhost-cli` PASS (55/55 chương trình), `bootstrap-check` fixed point **668 494 B**,
`suite` 17/17, `golden` 16/16, `check-demos` **27 demo · 170/170 API**, fmt/clippy/test xanh.
### Lượt 56 — `math.sin/cos/sqrt/atan2`: game 3D xếp vòng tròn thật

Thêm 4 API lượng giác vào module `math` (17 module · **174 API**):

| API | Việc |
|---|---|
| `math.sin(x)`, `math.cos(x)` | sin/cos (radian) — vị trí trên vòng tròn, dao động |
| `math.sqrt(x)` | căn bậc hai; số âm trả `NaN` (không panic) |
| `math.atan2(y, x)` | góc của vector — xoay về phía mục tiêu |

`demos/game-3d` giờ dùng **cả bốn**: 10 hộp xếp trên vòng tròn bán kính 7 (`sin`/`cos`), HUD hiện
góc (`atan2`) và khoảng cách (`sqrt`). Ảnh chụp xác nhận: hộp xanh giữa, 10 hộp vàng **xếp vòng tròn**.
Đo: **60,0 FPS**, 1 116 instance/khung.

Ghi chú cú pháp đã vấp: `math.cos(...)` trả `float` (không phải `result`) nên **không** viết `?`;
nhưng `float(i)` (int→float) thì **phải** `?` vì codegen bọc `ok(...)` — hai quy ước khác nhau trong
cùng một biểu thức. Đây là lý do việc "cast số không lỗi" (§ lượt 55) đáng làm ở lượt riêng.

Gate: `selfhost-cli` PASS, `bootstrap-check` fixed point **670 816 B**, `suite` 17/17, `golden` 16/16,
`proto-check` 6 ca, `check-demos` **27 demo · 174/174 API**, `perf-check`, fmt/clippy/test xanh.
### Lượt 57 — đổi số không lỗi: `float(i)` dùng được ở mọi hàm

`int(x)`/`float(x)` với `x` là số giờ trả **thẳng** kiểu đích (không `result`), nên không cần `?` và
dùng được cả trong hàm không trả `result`. Đổi từ `string`/`JsonValue` vẫn là `result`; `bool(...)`
vẫn là `result`. Chi tiết `specs/language.md` §4.21.

Phải sửa 8 call site trong 3 demo (`game-3d`, `game-web`, `web-chat-client`) + 2 fixture suite
(`04-float`, `14-conversions`). `suite` **52 ca**; `selfhost-cli` PASS; `bootstrap-check` fixed point
**672 074 B**; mọi gate khác xanh.
### Lượt 58 — P1.4 bước 1: `flow build` phát Rust qua **`flowc`** (compiler self-host)

`flow-cli` giờ tìm `flowc` (biến `FLOWC` → `target/selfhost-cli/flowc3.exe`) và dùng nó phát Rust;
không có thì rơi về seed Rust. Đường native đã đi qua compiler do **chính Flow build**.

Bằng chứng: `cargo test -p flow-cli` **38/38** (nhiều test build thật qua đường mới), `e2e` 15 ví dụ
chạy đúng, `flow build demos/3d-math` ra binary chạy đúng (`length = 5 …`).

Giới hạn cố ý (ghi ở `docs/bootstrap.md` §7): wasm vẫn dùng seed Rust (`flowc build --target web`
trả dist, không trả text Rust); `flow check --ir` và `flow ai context` vẫn gọi seed Rust.

Đây là bước **đầu** của P1.4 (xoá `crates/flow-compiler`); bước sau là chuyển nốt đường wasm và
`--ir`, rồi xoá crate + `checker-parity` phụ thuộc seed.

Gate: `selfhost-cli`, `suite` 17/17, `golden`, `perf-check`, `e2e`, `check-demos` 174/174, fmt,
clippy `-D warnings`, `cargo test --workspace` — xanh.
### Lượt 59 — P1.4: **đường wasm cũng đi qua `flowc`**

`flowc` có thêm `build --target web --emit-rust`: in **Rust** cho nền wasm thay vì build dist (hàm
`emit_text_wasm`). Nhờ vậy `flow-cli` dùng `flowc` cho **cả** native và wasm.

Bằng chứng:
- `flow build demos/3d-cube --target web --release` (với `FLOWC` trỏ `flowc3`) → dist chạy **60,2 FPS**.
- `cargo test -p flow-cli` **38/38**.
- `wasm-check` PASS, `game-check` PASS (2D chơi được), `e2e` 15 ví dụ.

Sự cố đáng ghi: lần chạy đầu lỗi `expected one of ! or ::, found dist` — vì `flowc3` còn **cũ** (chưa
có cờ mới) nên nó rơi vào nhánh build dist và **in đường dẫn `dist`**, mà `flow-cli` lấy stdout làm
Rust. Bài học: thêm cờ cho `flowc` thì phải build lại `flowc3` (`selfhost-cli`) trước khi test qua
`flow-cli` — nếu không sẽ chẩn đoán sai hoàn toàn.

Còn lại của P1.4: `flow check --ir`, `flow ai context` vẫn gọi seed Rust; sau đó mới xoá được
`crates/flow-compiler` và gỡ `checker-parity` phụ thuộc seed.
### Lượt 60 — `flow emit --ir` đi qua `flowc`; **một lần làm mất file và phải phục hồi**

**Việc xong**: `flow emit --ir` giờ gọi `flowc emit --ir` khi có `flowc` (P1.4). Đã so: IR hai bên
**giống nhau từng byte** (131 B cho `demos/3d-math`), nên chuyển đường là an toàn.

**Sự cố nghiêm trọng nhất của cả phiên**: trong lúc dọn `mod tests` khỏi cuối file, tôi cắt theo chỉ
số dòng và **xoá mất 1 647 dòng** của `crates/flow-cli/src/main.rs` (còn 34 dòng). Phục hồi bằng
`git checkout --` (về bản HEAD), rồi **viết lại** ba phần của phiên: `Cmd::Setup` + `run_setup`,
`flowc_binary`/`compile_with_flowc`/`run_flowc_ir` + hai điểm nối, và test `write_if_changed`… (test
này nằm trong `tests/cli.rs` nên không mất).

Bằng chứng phục hồi đúng: `cargo test -p flow-cli` **38/38** (gồm `setup_warms_runtime_then_build_is_warm`),
`flow build --target web` qua `flowc` ra dist chạy được, `e2e` 15 ví dụ, `check-demos` 174/174.

Bài học (lần thứ 15, và là lần đắt nhất): **không bao giờ** dùng cắt/ghép dòng cho file > 100 dòng có
cấu trúc. Với Rust phải dùng `edit`; nếu cần di chuyển khối, dùng `edit` cắt khối rồi `edit` chèn lại.
### Lượt 61 — **sửa sai của lượt 60**: IR của `flowc` thô hơn seed, gỡ chuyển đường

Lượt 60 tôi chuyển `flow emit --ir` sang `flowc` và tuyên bố "IR giống nhau từng byte". **Sai**: phép
so sánh đó vô hiệu — `flow-cli` tự tìm `flowc3` nên **cả hai lần chạy đều qua flowc**. So đúng cách
(ẩn `flowc3` đi) cho thấy khác hẳn:

| Nguồn IR | `examples/hello.flow` |
|---|---|
| seed Rust | `let name = "Flow"` + `expr call print(("Hello, " + name))` |
| `flowc` | `let` + `expr` (mất chi tiết) |

`e2e` bắt được ngay (`emit --ir: output sai`) — gate làm đúng việc của nó. Đã **gỡ** chuyển đường IR;
`flow emit --ir` tiếp tục dùng seed Rust. Muốn chuyển thì phải làm IR của flowc chi tiết bằng seed
trước (ghi ở `specs/bootstrap-gaps.md`).

Đường **build** (native + wasm) vẫn qua `flowc` — phần đó e2e/`cargo test` xác nhận đúng.

Thêm test hồi quy `build_uses_flowc_when_available` (`crates/flow-cli/tests/cli.rs`): khi có `flowc3`
thì `FLOWC=…` build ra binary chạy đúng; không có thì bỏ qua kèm ghi chú. `cargo test -p flow-cli`
**39 test**.

Bài học: khi so sánh "trước/sau" một thay đổi mà bản thân công cụ **tự phát hiện** đường mới, phải
kiểm tra *cái gì thực sự chạy*, không chỉ đọc code.
### Lượt 62 — IR của `flowc` **chi tiết bằng seed** (P1.4, chuẩn bị cho `flow emit --ir`)

Viết lại `compiler-v3/compiler/ir.flow` (~330 dòng) in IR **đầy đủ**: `let name = "Flow"`,
`expr call print(("Hello, " + name))`, `(a + b)`, `[1, 2]`, `X { a: 1 }`, `match … { … }`, `p.x[0]`,
`job <tên> every 30000ms` / `job <tên> cron "…"`, `fn job__<tên>()` (job hạ thành fn như seed).

Đo parity với seed trên 55 chương trình (examples + demos, so sau khi chuẩn hoá CRLF):
**17/55 giống từng byte**, 38 còn lệch. Nguyên nhân lệch đã biết, gọn trong hai nhóm:
- **đơn vị thời lượng** trong IR của flowc bị mất hậu tố (`2000` thay vì `2000ms`, `every 100` thay
  vì `every 100ms`) — AST của flowc chuẩn hoá sẵn về mili-giây nhưng không giữ nhãn;
- các ca dùng chung hai dạng trên (nên số lệch 38 lớn hơn số ca thật sự khác).

⇒ **`flow emit --ir` vẫn đi qua seed** (lượt 61 đã gỡ); muốn chuyển thì phải giữ nhãn đơn vị trong
AST flowc trước.

**Hai phát hiện về ngôn ngữ** (đáng giá hơn tính năng):
1. `out + match … { }` (match làm toán hạng của `+`): **flowc chấp nhận, seed từ chối** (`E1001`). Đây
   là **lệch parser** giữa hai compiler — đã tránh trong code và ghi `specs/bootstrap-gaps.md`.
2. `tests/ir/dump.out` là golden của IR **cũ** (thô) — phải cập nhật theo định dạng mới; `suite` và
   `golden` vẫn xanh.

Gate: `selfhost-cli` PASS, `bootstrap-check` fixed point **688 991 B**, `suite` 52 ca, `golden` 16/16,
`e2e` 15 ví dụ, `check-demos` 27 demo·174/174 API, `check-docs`, `perf-check`, fmt/clippy/test xanh.
### Lượt 63 — IR parity 17/55 → **35/55**, còn lệch ở module (không phải định dạng)

Bốn sửa nhỏ, mỗi cái đo lại trên 55 chương trình:

| Sửa | diff còn |
|---|---:|
| (đầu lượt) | 38 |
| `DurationLit` in kèm `ms` (AST flowc giữ mili-giây) | 34 |
| kiểu in `map<string, int>` (một dấu cách sau phẩy) | 23 |
| số thực `0.0` → `0` (cắt hậu tố như Rust `{}`) | 20 |
| bỏ tiêu đề `# module` trong `project_text` | **20** (đổi bản chất: xem dưới) |

Lưu ý: sau khi bỏ `# module`, 20 ca còn lệch nhưng **không** phải định dạng — chúng là các ca **có
module** (`examples/modules*.flow`, demo dùng `use`). Seed **gộp** unit vào chương trình (in `use …`
rồi thân), còn flowc giữ `project.units` riêng và in lần lượt. Muốn khớp phải đổi cách lắp project
trong `load.flow` — việc của một lượt riêng, không phải chỉnh IR.

⇒ `flow emit --ir` **vẫn đi qua seed**. Nhưng IR của `flowc` giờ đọc được thật (không còn `let`/`expr`
trơ), nên `flowc emit --ir` dùng được để debug compiler.

Gate: `selfhost-cli` PASS, `bootstrap-check` fixed point **690 421 B**, `flow test` trong `compiler-v3`
**6/6**, `e2e` 15 ví dụ, `suite` 17/17, `golden` 16/16, `check-demos` 174/174, fmt/clippy xanh.
### Lượt 64 — thử `flowc caps` (báo cáo capability cho P1.4): **dừng và gỡ**

Mục tiêu: thay `flow_compiler::inspect_project` bằng lệnh `flowc caps <file>` (mỗi dòng một
capability) để `flow-cli` cảnh báo "quyền thừa" mà không cần seed.

Đã viết `compiler-v3/compiler/report.flow` (~250 dòng): duyệt AST thu tên API đã gọi, tra
`registry_data.all()` lấy `capabilities`, sắp xếp, in. Chạy được về mặt Flow, nhưng khi compiler tự
build thì **Rust sinh ra lỗi `E0308`** ở một hàm khác (dòng 1021, `join3` trong `build_web`) — tức
thêm module này làm lệch một chỗ trong codegen (chưa tìm ra nguyên nhân trong thời gian của lượt).

Quyết định: **gỡ toàn bộ** (`report.flow`, `use compiler.report`, nhánh `caps`, `command_caps`) để
trả cây về xanh, thay vì để lại code chết hoặc một lệnh hỏng. Gate sau khi gỡ: `selfhost-cli` PASS,
`bootstrap-check` fixed point **690 421 B**, `e2e` 15 ví dụ, `suite` 17/17, `check-demos` 174/174,
fmt/clippy xanh.

Bài học: thêm **module mới** vào `compiler-v3` có thể làm codegen sinh sai ở chỗ **không liên quan**
(dòng 1021 là `build_web`, không dùng `report`). Trước khi thêm module, hãy build compiler bằng chính
nó (không chỉ `flowc3 build`) để phát hiện sớm.
### Lượt 65 — tìm ra **ca tái hiện tối giản** cho lỗi codegen của lượt 64

Thu hẹp được yếu tố kích hoạt: thêm module vào `compiler-v3` có hàm với **tham số tên `project`** thì
compiler **tự build chính nó** sinh Rust sai (`E0308` ở `build_web`, dòng 1021:
`join3((project.clone()).clone(), …)`). Đã loại trừ: module rỗng (không lỗi), `registry_data.all()`
trong module mới (không lỗi). Ca tái hiện 8 dòng nằm ở `specs/bootstrap-gaps.md`.

Nghi phạm: codegen dùng tên biến làm khoá **toàn cục** (mất phạm vi hàm). Chưa sửa — cần một lượt
riêng, nhưng giờ đã có điểm bắt đầu chắc chắn thay vì "thêm module là hỏng".

Đã gỡ sạch probe; cây xanh: `selfhost-cli` PASS, `bootstrap-check` fixed point **690 421 B**, `e2e`,
fmt xanh.
### Lượt 66 — đính chính: "ca tái hiện 8 dòng" của lượt 65 **không tái hiện được**

Chạy lại ba biến thể của ca đó → không lỗi. Hiện tượng `E0308` **không ổn định**, chưa xác định được
yếu tố kích hoạt. Đã đính chính trong `specs/bootstrap-gaps.md` để người sau không tin vào ca hồi quy
sai.

Đây là lần thứ hai trong hai lượt tôi báo cáo một "bằng chứng" không đứng vững sau khi kiểm lại (lượt
61: IR "giống từng byte" nhưng thực ra cả hai lần đều đi qua flowc). Bài học giống nhau: **kiểm lại
bằng phép thử độc lập trước khi tuyên bố**, nhất là khi kết quả đo trùng với điều mình muốn thấy.

Cây xanh: `selfhost-cli`, `bootstrap-check` **690 421 B**, `e2e`, `suite` 17/17, `check-demos` 174/174,
`check-docs`, `fmt`.
### Lượt 67 — P3.6: đo trước, kết luận **giữ đóng** (không tối ưu mù)

Kiểm điều kiện mở của P3.6 ("workload gọi API hàng trăm nghìn lần"): bench hiện tại 2 000 vòng, demo
lớn nhất ~660 lời gọi/giây — thấp ba bậc. Đo chi phí span cần chế độ collector **không sink** (hiện chỉ
có `FLOW_OBS=stderr`, in ra làm nhiễu phép đo) — đó là tính năng mới, không phải tối ưu.

Kết luận ghi ở `docs/toiuu.md`: **không tối ưu span** khi chưa có workload cần. Không thêm code, không
thêm dependency. Đã xoá bản nháp bench `bench/hotpath` (không dùng được vì chưa có API đồng hồ mili-giây
trong Flow — `core.now()` trả `datetime`, còn `flow_core::now_millis()` chưa expose).
### Lượt 68 — `core.now_ms`: API đo thời gian, và một giới hạn wasm phát hiện ngay

Thêm `core.now_ms()` (mili-giây từ epoch, `int`) — 17 module · **175 API**. Dùng ngay trong
`demos/bench-harness`: `diff(start: int)` thay cho `now()`/`int(datetime)` lồng `try`, code gọn hơn và
không còn bắt lỗi giả. Chạy thật: `fs.append_text` 0,090 ms/lần (300 lần), `json.parse+stringify`
0,005 ms/lần (200 lần).

**Giới hạn phát hiện ngay khi thử** (quan trọng): lần đầu tôi dùng `core.now_ms` để tính `dt` thật
trong `demos/game-3d` → **wasm in ra 0 khung, 0 FPS**. Nguyên nhân: `SystemTime::now()` **panic trên
`wasm32-unknown-unknown`** ("time not implemented"). Đã revert khỏi game và ghi vào `specs/wasm.md`:
`core.now_ms` chỉ dùng ở **native**; trên web phải dùng `dt` do `web.loop` truyền vào.

Gate: `selfhost-cli` PASS, `bootstrap-check` fixed point **690 878 B**, `check-demos` **175/175 API**,
`suite` 17/17, `golden` 16/16, `e2e` 15 ví dụ, fmt/clippy/test xanh.
### Lượt 69 — đo chi phí lời gọi API: ~490 ns, wrapper ~230 ns, phần lớn là cấp phát

Có `core.now_ms` (lượt 68) nên đo được bằng chính Flow: `bench/span/main.flow`, release, 2 000 000 vòng.

| Vòng | Mỗi lời gọi |
|---|---:|
| `math.vec3` (API + instrumentation + cấp phát) | **~490 ns** |
| `str.split` (builtin, cùng dạng cấp phát) | **~264 ns** |

⇒ wrapper `obs` ~230 ns/lời gọi (closure + `call_value` cho từng tham số); phần lớn 490 ns là **cấp phát**.

Kết luận giữ nguyên: **không tối ưu span** (điều kiện mở P3.6 chưa đạt; ở nhịp gọi thật ~vài trăm
lần/giây, 490 ns là 0,005 % CPU). Nếu sau này cần: bỏ `call_value` cho từng tham số trước, shard
collector sau. Số đo + lệnh tái lập ở `docs/toiuu.md`.

Gate: `check-demos` 175/175, `suite` 17/17, `fmt` 0 (bench không nằm trong `demos/` nên không ảnh
hưởng gate phủ API).
### Lượt 70 — P5: đo **CPU mỗi khung** (số "CPU-frame" plan yêu cầu)

Thêm hai bộ đếm vào glue: `cpu_ms` (thân `gfx.flush`) và `frame_ms`/`frame_count` (**toàn khung**).
`perf3d.mjs` in cả hai. Số đo (RTX 2060, 784×505, release):

| Demo | FPS | CPU flush | CPU khung |
|---|---:|---:|---:|
| `3d-cube` | 59,9 | 0,07 ms | **0,12 ms** |
| `game-3d` | 59,9 | 0,05 ms | **0,15 ms** |
| `3d-instances` (1 000 instance) | 59,9 | 0,06 ms | **0,24 ms** |

⇒ CPU của Flow chiếm **0,7–1,4 %** ngân sách 16,7 ms/khung; ở quy mô demo, giới hạn là **trần rAF**
chứ không phải CPU. Số chi tiết + lệnh tái lập: `docs/perf.md` mục "CPU mỗi khung".

Sửa kèm: `wasm-check` nhắc lại bài học cũ — sửa `thread-glue.js` phải build lại seed
(`cargo build -p flow-cli`) trước khi chạy gate so byte.
### Lượt 71 — tìm và sửa **hồi quy 4,1×** khi build: IR bị dựng mỗi lần build

`FLOW_TIMINGS=1 flowc build compiler-v3/cli/main.flow` cho thấy `ir: 18 767 ms` trên tổng 21,62 s — IR
chi tiết (thêm ở lượt 62–63) bị render **mỗi lần build** rồi ghi `build/main.ir`, dù build không cần.

Sửa: IR chỉ dựng khi được hỏi (`flowc emit --ir`, hoặc `FLOW_DUMP_IR=1`). Kết quả đo lại:

| Việc | Trước | Sau |
|---|---:|---:|
| `flowc build compiler-v3/cli/main.flow` | 21,62 s | **5,22 s** |
| `selfhost-cli` | 443 s | **148 s** |
| `suite` | 332 s | **63,8 s** |
| `selfbuild` | 312,8 s | **44,0 s** |

Đây là hồi quy **do chính lượt 62–63 của tôi gây ra** và không gate nào bắt, vì `perf-check` chỉ đo
`check`. Đã ghi bài học vào `docs/perf.md`: artefact debug không được nằm trên đường build, và gate đo
thời gian phải phủ cả `build`.
### Lượt 72 — P3.5: **đóng bằng phân tích** (không thử), vì hướng rẻ hơn đã cho 4,1×

Sau khi bỏ IR khỏi đường build, thời gian build compiler còn **4,39 s**: `load+parse` 239 ms · `check`
314 ms · `codegen` 354 ms · `write` 1 ms · **cargo+rustc ≈ 3 486 ms**.

P3.5 (tách Rust thành nhiều file) chỉ tác động phần 3,5 s ấy, mà cơ chế nó nhắm tới (codegen unit) đã
song song sẵn trong rustc; frontend rustc vẫn tuần tự. Trần lợi ích ước tính 4–16 %, chi phí một lượt
emit nhiều file. Điều kiện dừng của plan không đạt một cách chắc chắn ⇒ **không thử**, ghi rõ điều kiện
mở lại: cargo+rustc > 5 s, hoặc có số đo cho thấy tách file giúp frontend nhanh hơn.

Số đo và lập luận ở `docs/perf.md` mục "P3.5".
### Lượt 72 — `perf-check` đo thêm **build** (gate chống tái phát hồi quy 4,1×)

Thêm phép đo `flowc build compiler-v3/cli/main.flow --out tmp` (3 lần, đo lần cuối) với ngân sách
**12 s**; hiện **2,66 s**. Đây chính là phép đo mà nếu có từ trước đã bắt được hồi quy IR-dựng-mỗi-lần
(21,62 s) thay vì để nó đi qua mọi gate xanh.

`perf-check` giờ ~12 s (trước ~7 s). Chi tiết trong `docs/perf.md`.
### Lượt 73 — `flowc caps`: báo cáo capability **trong main.flow** (không thêm module)

Lượt 64 thất bại vì thêm `report.flow`; lượt này cài **trong `cli/main.flow`** nên không đụng module
mới: bộ duyệt AST (~150 dòng) + `command_caps` + `flowc caps <file>` in mỗi dòng một capability.

Kiểm thật:
- `flowc caps demos/api-server/main.flow` → `net.listen`
- `flowc caps demos/http-client-tool/main.flow` → `env.read`, `fs.read`, `fs.write`, `network.http`

`flow-cli` dùng nó cho cảnh báo "quyền thừa" (thay `flow_compiler::inspect_project`); không gọi được
thì rơi về seed như cũ. Kết quả: `flow check demos/api-server/main.flow` cảnh báo **chỉ `network.http`**
— chính xác, vì `net.listen` có dùng. Trước đó seed báo cả hai (seed không phân tích được `http.serve`).

Sự cố nhỏ: lần đầu cảnh báo vẫn sai vì `flowc3` chưa có lệnh `caps` ⇒ rơi về seed. Đúng bài học cũ:
thêm lệnh cho `flowc` thì phải rebuild `flowc3` trước khi kiểm qua `flow-cli`.

Gate: `selfhost-cli` PASS, `bootstrap-check` fixed point **702 604 B**, `check-demos` 175/175,
`suite` 17/17, `golden` 16/16, `e2e` 15 ví dụ, `cargo test -p flow-cli` **39**, fmt/clippy/test xanh.
### Lượt 74 — IR: gộp module ⇒ parity **20 → 38/55**; chỗ lệch còn lại là **parser flowc làm mất `?`**

`ir.project_text` giờ gộp như seed: `use` của entry → khai báo từng unit → khai báo + thân entry
(tách `uses_text`/`decls_text` để `text()` dùng lại).

Đo lại trên 55 chương trình: **38/55 giống từng byte** (trước 20). 17 ca còn lệch; kiểm một ca
(`demos/cron-agent`):

| Seed | flowc |
|---|---|
| `expr call tick()?` | `expr call tick()` |

Tức **parser của flowc làm mất `?`** ở lời gọi dạng câu lệnh (TryExpr không được giữ trong AST). Đây là
khoảng trống **độ trung thực AST**, không phải chuyện định dạng IR — sửa phải ở `parser.flow`, và đáng
làm vì IR chỉ là một trong các nơi bị ảnh hưởng (cùng loại: `?` trong biểu thức con).

⇒ `flow emit --ir` **vẫn đi qua seed** (đúng). Nhưng chất lượng IR của flowc đã đủ để debug: 38/55 khớp
byte, phần còn lại khác đúng một ký tự `?` trên mỗi lời gọi.

Gate: `selfhost-cli` PASS, `bootstrap-check` fixed point **703 179 B**, `flow test` trong `compiler-v3`
6/6, `e2e` 15 ví dụ, `check-demos` 175/175, `suite` 17/17, `golden` 16/16, `perf-check`, fmt/clippy.
### Lượt 75 — `flow emit --ir` **đi qua `flowc`** (P1.4) sau khi IR đủ chi tiết

Lượt 61 đã gỡ chuyển đường IR vì IR của flowc thô (`let`/`expr`). Hai lượt 62–74 làm IR chi tiết và gộp
module ⇒ **38/55 chương trình khớp byte**, phần còn lệch chỉ ở thân job (seed chèn `?` khi hạ job thành
fn — `specs/bootstrap-gaps.md`).

Nay bật lại: `flow emit --ir` gọi `flowc emit --ir` khi tìm thấy `flowc`, không thì rơi về seed.

Bằng chứng:
- `flow emit --ir examples/hello.flow` → `let name = "Flow"` + `expr call print(("Hello, " + name))`
  (giống seed).
- Gỡ `flowc3` đi thì **cùng output** (đường dự phòng chạy đúng).
- `e2e` 15 ví dụ PASS (e2e kiểm `emit --ir` có `call print(`), `cargo test -p flow-cli` **39/39**.

Ba lệnh dev-tooling của P1.4 giờ: `emit --ir` ✅ (flowc) · `caps` ✅ (flowc) · `diff` ⬜ (còn seed).
### P1.4 phần còn lại: hợp đồng cụ thể của `inspect`/`diff` (để không đoán)

Đã đọc `crates/flow-compiler/src/inspect.rs` (423 dòng) + `diff.rs` (207) và **các test thực sự ràng
buộc** (`crates/flow-cli/tests/cli.rs`):

| Test | Đòi gì ở output |
|---|---|
| `inspect_json_mentions_capabilities` | JSON có `"fs.delete"`, `"destructive":true`, `"file":`, `"args":{`, `"limits":{`, `"max_delete_entries":"1000"` |
| `inspect_fail_on_destructive_gates_ci` | `--fail-on-destructive` exit 1 khi có API phá huỷ, exit 0 khi không |

Tức hợp đồng **nhỏ hơn** bản seed: không test nào đòi `resolved`/`unknown` chi tiết hay `operations[].args`
đã giải tích. Đủ để cài trong flowc:

1. **Duyệt API đã dùng** — đã có (`caps_*` trong `cli/main.flow`, lượt 73); cần giữ **tên API** chứ
   không chỉ capability.
2. **`destructive`** — `registry_data.all()` có trường `destructive`.
3. **`limits`** — `Project.limits_text` (flowc đã có trong `load.flow`), đọc `[limits]`.
4. **JSON** — viết tay (không thêm dependency), escape chuỗi.
5. `--fail-on-destructive` — kiểm danh sách ở bước 2.

`diff` (207 dòng) cần thêm phần so operation giữa hai project; có thể làm **sau** `inspect` vì cùng mô
hình dữ liệu (danh sách operation + thuộc tính).

Thứ tự làm: (a) `flowc inspect --fail-on-destructive` (nhỏ, chặn được CI) → (b) `--json` →
(c) route `flow inspect` qua flowc → (d) `diff` → (e) xoá `crates/flow-compiler`.
### Lượt 77 — `flowc inspect` (JSON + `--fail-on-destructive`) và `flow inspect` đi qua flowc

Cài trong `cli/main.flow` (không thêm module): một bộ duyệt AST thu **tên API** (thay bộ chỉ-thu-cap ở
lượt 73 — capability và `destructive` suy ra từ registry), rồi:

- `flowc caps <file>` → mỗi dòng một capability;
- `flowc inspect <file> [--json] [--fail-on-destructive]`:
  ```
  {"file":"examples/files.flow","capabilities":["fs.delete","fs.read","fs.write"],
   "operations":[{"api":"fs.delete","destructive":true,…},…],
   "limits":{"max_concurrency":"4","max_delete_entries":"1000","dry_run_required":"true"}}
  ```
  `--fail-on-destructive` → mã 1 kèm danh sách API phá huỷ.

`flow-cli`: `flow inspect` **giao hẳn** cho `flowc inspect` khi có (kèm chuyển mã thoát), không có thì
rơi về seed. `cargo test -p flow-cli` **39/39** — gồm `inspect_json_mentions_capabilities` (cần
`"fs.delete"`, `"destructive":true`, `"max_delete_entries":"1000"`) và
`inspect_fail_on_destructive_gates_ci`.

Một chi tiết dễ sai: `load_project` **không** có `limits_text`; phải dùng `prepare_project` (đọc
Flow.toml + `[limits]`) thì `limits` mới đúng — phát hiện qua việc `limits` rỗng dù manifest có số.

Ba lệnh dev-tooling của P1.4: `emit --ir` ✅ · `caps` ✅ · `inspect` ✅ · `diff` ⬜.
### Lượt 78 — `flowc diff` theo **hình dạng JSON của seed** (bước cuối của P1.4)

Viết lại nhánh JSON của `diff_files` (đã có sẵn trong flowc) thành `{\"risk\":…,\"changes\":[…]}` — đúng
hình dạng seed, mỗi change `{api, field:"(operation)", before, after, risk}`:

```json
{"risk":"increased","changes":[
  {"api":"fs.delete","field":"(operation)","before":null,"after":"fs.delete","risk":"increased"},
  …]}
```

Trước đó flowc in `{"added":[…],"removed":[…],"risk":2}` — khác hình dạng nên không thể thay seed.

**Phát hiện trong lúc làm**: `main.flow` có **hai** nhánh `command == "inspect"` (một của lượt 77, một cũ
hơn) — nhánh cũ **không bao giờ chạy** (nhánh mới chặn trước). Đã ghi nhận; dọn dead code để lượt sau
(không sửa cuối lượt này để tránh hồi quy).

Tôi cũng **đã xoá** bản `command_diff`/`diff_text`/`diff_json` mình vừa viết trùng lặp, vì flowc đã có
`diff_files` — sửa cái có sẵn là thay đổi nhỏ hơn và không thêm code chết.
### Lượt 78 (tiếp) — `flow diff` đi qua `flowc`: **P1.4 đủ 4/4 lệnh dev-tooling**

`flow-cli` giờ giao `flow diff` cho `flowc diff` khi có (chuyển output + mã thoát), không có thì rơi về
seed. Kiểm thật:

```
flow diff examples/hello.flow examples/files.flow --json
{"risk":"increased","changes":[{"api":"fs.delete",…,"risk":"increased"},…]}
```

`cargo test -p flow-cli` **39/39**, `e2e`, `golden`, `check-m0`, `perf-check`, clippy, `cargo test
--workspace` xanh.

**Tổng kết P1.4 — bốn lệnh dev-tooling đều chạy bằng compiler self-host:**
| Lệnh | Nguồn |
|---|---|
| `flow build` (native + wasm) | `flowc` |
| `flow emit --ir` | `flowc` |
| `flow caps` / cảnh báo quyền thừa | `flowc` |
| `flow inspect` (JSON, `--fail-on-destructive`) | `flowc` |
| `flow diff` (JSON `{risk, changes}`) | `flowc` |

Điều còn lại để **xoá hẳn** `crates/flow-compiler`: các lệnh trên vẫn có nhánh dự phòng về seed khi
thiếu `flowc`. Muốn xoá phải (a) bắt buộc có `flowc` (bootstrap từ `bootstrap/flowc`), (b) xoá crate +
sửa `Cargo.toml`, (c) xem lại `checker-parity` (nó so chẩn đoán seed ↔ flowc, sẽ mất một vế).
### Lượt 79 — `flow check` (kể cả `--json`) đi qua `flowc`: **lệnh cuối cùng của flow-cli**

`flowc check <file> --json` mới: `{"valid":bool,"diagnostics":[{file,code,message}]}`, mã lỗi trích từ
thông điệp (`error_code` quét `E####`). `flow-cli` giao `flow check` cho `flowc check`; khi `--json` thì
chuyển nguyên JSON, khi text thì vẫn **in cảnh báo quyền thừa** (`warn_unused_capabilities`, dùng
`flowc caps`) — `e2e` bắt buộc cảnh báo này trên `examples/hello.flow`, đã kiểm:

```
examples/hello.flow: ok
flow: cảnh báo — capability không dùng: env.read, fs.delete, …, window.manage
```

Sự cố nhỏ: lần đầu giao hẳn `flow check` cho flowc thì **mất cảnh báo** ⇒ `e2e` đỏ ngay
(`check: thiếu cảnh báo quyền thừa trên hello.flow`). Sửa bằng cách chạy cảnh báo **sau** khi flowc
kiểm xong, thay vì `return` sớm.

Gate: `selfhost-cli` PASS, `bootstrap-check` fixed point **718 518 B**, `check-demos` 175/175,
`suite` 17/17, `golden` 16/16, `perf-check`, `e2e` 15 ví dụ, `cargo test -p flow-cli` **39**, fmt/clippy/
`cargo test --workspace` xanh.

**Toàn bộ lệnh của `flow-cli` giờ có đường `flowc`**: check · build (native+wasm) · emit --ir · caps ·
inspect · diff. Nhánh dự phòng về seed vẫn còn (để xoá crate thì phải bỏ các nhánh đó).
### Lượt 80 — thử **bắt buộc** `flowc` (bước đầu xoá seed): **hoàn tác một phần**, và một phát hiện quan trọng

Đã đổi `flow-cli` sang yêu cầu `flowc` cho `emit --ir`, `diff`, `inspect` (bỏ nhánh dự phòng). Kết quả đo
bằng test: **33/39 test đỏ**, rồi 22, rồi 5, rồi 1 — mỗi lần vá một nhóm là lộ ra một nhóm khác:

| Nhóm test đỏ | Nguyên nhân |
|---|---|
| `invalid_limits_are_e5004`, `invalid_runtime_duration_is_e5004` | flow-cli tự kiểm manifest (`limits_for`/`grants_for`); đi qua `flowc` thì bỏ qua |
| `observability_*` | kiểm observability cũng ở flow-cli, không ở flowc |
| `parallel_runs_items_concurrently`, `limits_are_embedded_and_enforced`, async | `flowc build` **chưa nhúng** limits/grants như flow-cli làm (nó nhận `limits_text`/`grants_text` từ Rust) |
| `serve_handler_must_have_matching_signature` | **flowc thiếu luật checker**: handler `@svc` phải có chữ ký khớp (seed báo lỗi, flowc chấp nhận) |

Quyết định: **hoàn tác** phần bắt buộc cho `check` và `build` (giữ nhánh dự phòng seed), chỉ giữ đường
`flowc` cho `emit --ir`, `caps`, `inspect`, `diff` khi có — đúng trạng thái lượt 79 đã xanh. Cây trở lại
xanh: `cargo test -p flow-cli` **39/39**, `e2e`, `check-demos` 175/175, `suite` 17/17, `golden` 16/16,
fmt/clippy/`cargo test --workspace` 0.

**Kết luận cho bước xoá seed** (điều đáng ghi nhất của lượt): xoá `crates/flow-compiler` **không** phải
"cắt dây" — còn ba thứ phải chuyển vào `flowc` trước:
1. kiểm manifest `E5004` (limits/timeout/observability),
2. **nhúng** `limits`/`grants` vào Rust sinh ra,
3. luật checker cho `@svc` handler (chữ ký khớp).

Số test đỏ chính là danh sách việc — không phải trở ngại mơ hồ.
### Lượt 81 — flowc có **luật chữ ký `http.serve` handler** (mục 3/3 của danh sách lượt 80)

Trước: `check` của flowc bỏ qua `handler` (`arg_types` = "unknown"), nên chương trình sai chữ ký vẫn
`check` sạch và chỉ lỗi khi build. Nay kiểm đúng như seed:

- `handler` phải là **tên fn top-level** (không phải đường dẫn) → `E2003`;
- phải tồn tại → `E2001`;
- chữ ký phải là `fn(HttpRequest) -> result<HttpResponse, error>` → `E2003`.

Kiểm thật với `fn sai(req: string)`: flowc trả
`E2003: hàm 'sai' phải có chữ ký fn(HttpRequest) -> result<HttpResponse, error>` — khớp seed.

**Chi tiết dễ sai, đã xử lý**: AST giữ `result<HttpResponse,error>` (không dấu cách) còn seed in có dấu
cách, nên so sánh kiểu phải **bỏ khoảng trắng** (`same_ty`/`no_space`) — nếu không, chính `demos/pm-web`
(chữ ký đúng) bị báo sai.

Gate: `selfhost-cli` PASS (**55/55** chương trình), `check-demos` 175/175, `checker-parity` **18/18**,
`bootstrap-check` fixed point **721 107 B**, `suite` 17/17, `golden` 16/16, `e2e` 15 ví dụ,
`cargo test -p flow-cli` **39**, fmt/clippy xanh.

Trong ba việc chặn việc xoá seed (lượt 80), mục 3 **xong**; còn (1) kiểm manifest `E5004` và (2) nhúng
`limits`/`grants` vào Rust sinh ra.
### Lượt 82 — flowc kiểm **manifest `E5004`** (mục 1/2 còn lại của danh sách lượt 80)

Thêm vào `manifest.parse` (flowc): kiểm giá trị `[limits]` và `[runtime]` ngay khi đọc Flow.toml —

- `max_delete_entries`, `max_concurrency` phải parse được int (cho phép `0`);
- `dry_run_required` phải `true`/`false`;
- `timeout` phải là thời lượng (`30s`, `10m`, `250ms`, `1h`), chấp nhận giá trị có dấu nháy trong TOML.

Kiểm thật: `max_delete_entries = abc` → `E5004: max_delete_entries phải là int, thấy abc`; manifest hợp lệ
vẫn `ok`; 27 demo + 55 chương trình của compiler vẫn sạch.

Hai lỗi tự gây, sửa ngay trong lượt:
1. `int(string)` trả **`result`** (không phải `option`) ⇒ phải `try/catch`, không dùng `if let`.
2. `max_delete_entries = 0` là **hợp lệ** (nghĩa "không cho phép"), không phải lỗi — seed chỉ đòi parse
   được int. Nếu không sửa, chính `compiler-v3/Flow.toml` bị từ chối và `selfhost-cli` đỏ.
3. `timeout = "10m"` có dấu nháy ⇒ phải `unquote` trước khi kiểm.

Gate: `selfhost-cli` PASS (**55/55**), `bootstrap-check` fixed point **724 264 B**, `check-demos`
175/175, `checker-parity` 18/18, `e2e` 15 ví dụ, `suite` 17/17, `golden` 16/16, `cargo test -p flow-cli`
39, fmt/clippy xanh.

Trong ba việc chặn xoá seed: mục 3 (luật `http.serve`) xong ở lượt 81, mục 1 (E5004) **xong lượt này**;
còn mục 2 (nhúng `limits`/`grants`) — kiểm lại thì flowc **đã nhúng sẵn** (`init_grants`/`init_limits`
trong Rust sinh ra, đã xác nhận bằng `--emit-rust`), nên kết luận lượt 80 về mục này là **sai**.
### Lượt 83 — thử lại "bắt buộc flowc": **hoàn tác cả `check` và `build`**, nhưng thu được hai hiểu biết cụ thể

Sau khi xong ba việc ở lượt 81–82, tôi bật lại đường `flowc` bắt buộc cho `check` rồi `build`. Diễn biến:

| Bước | Kết quả test |
|---|---|
| `check` → flowc-only | 4 đỏ (`E5004` limits, observability) — **không phải** flowc thiếu, mà flow-cli **bỏ** phần kiểm manifest của chính nó; thêm lại 3 dòng (`grants_for`/`limits_for`/`observability_for`) là xanh |
| `build` → flowc-only | 8 đỏ; lộ hai lỗi thật của flowc: (a) `compile_file` ghi `build/main.rs` mà **không tạo `build/`** khi chương trình nằm ngoài repo; (b) `[runtime]` chỉ giữ `max_concurrency`, **bỏ** `keepalive_idle`/`shutdown_timeout` |
| Sửa (a)+(b) trong flowc | còn 2 đỏ: test build đọc `target/flow-build/<tên>/src/main.rs` — layout do **flow-cli** tạo, không phải flowc |

Kết luận: đường `build` qua flowc cần thêm việc **layout/ghi file** (flow-cli đang tự dựng `target/flow-build/...` và các giới hạn mặc định). Đã **hoàn tác** `build` và `check` về seed; chỉ `emit --ir`/`caps`/`inspect`/`diff` đi qua flowc như lượt 79.

Hai sửa trong flowc **giữ lại** (đúng và có test):
- tạo `build/` trước khi ghi `build/main.rs` (chương trình ngoài repo),
- nhúng **mọi** key `[runtime]` thay vì chỉ `max_concurrency` — đây là bug thật, `runtime_durations_are_embedded` mô tả đúng.

Vì codegen đổi, 16 golden được sinh lại (`golden --write`) và kiểm lại khớp.

Gate: `selfhost-cli` PASS, `bootstrap-check` fixed point **724 506 B**, `golden` 16/16, `suite` 17/17,
`check-demos` 175/175, `checker-parity` 18/18, `perf-check`, `e2e` 15 ví dụ, `cargo test -p flow-cli` 39,
fmt/clippy/`cargo test --workspace` xanh.
### Lượt 84 — cờ `FLOW_BUILD_VIA_FLOWC=1` để **thử** đường build qua flowc, và một câu hỏi chưa giải

Thêm cờ `FLOW_BUILD_VIA_FLOWC=1` (mặc định **tắt**): bật thì `compile_rust_target` gọi `flowc build
--emit-rust`, tắt thì đi seed như hiện tại. Mục đích: thử đường P1.4 mà không đổi hành vi mặc định.

Kết quả thử (có thể tái lập):

```powershell
$env:FLOW_BUILD_VIA_FLOWC=1; $env:FLOWC=<…>/flowc3.exe
cd <project>; flow build src/main.flow --out app.exe
# → target/flow-build/<tên>/src/main.rs CÓ init_grants(""), KHÔNG có init_limits
```

Trong khi `flowc build src/main.flow --emit-rust` (gọi trực tiếp) **có** `init_limits("keepalive_idle =
\"45s\"…")`. Tức đường flow-cli→flowc mất limits ở đâu đó giữa hai bước — **chưa tìm ra** trong lượt này.

Điều đã biết chắc: test `runtime_durations_are_embedded` đỏ khi bật cờ, xanh khi tắt; 38 test còn lại
xanh ở cả hai trạng thái. Vì vậy mặc định **giữ tắt** và cờ chỉ để thử.

Gate (mặc định): `selfhost-cli` PASS, `e2e` 15 ví dụ, `check-demos` 175/175, `suite` 17/17, `golden`
16/16, fmt/clippy/`cargo test --workspace` xanh.
### Lượt 85 — tìm ra **một** bug thật (đường dẫn tương đối), và quyết định **dừng** P1.4

**Bug đã xác định chắc chắn** (2 lệnh tái lập):

```powershell
cd <project>                  # có Flow.toml với [runtime] keepalive_idle
flowc build src/main.flow --emit-rust   # KHÔNG có init_limits
flowc build <project>/src/main.flow --emit-rust   # CÓ init_limits
```

Nghĩa là với **đường dẫn tương đối**, manifest không được đọc ⇒ `[limits]`/`[runtime]` mất khỏi Rust
sinh ra. Trong `load.project_root` tôi đã tìm ra một lỗi thật: vòng đi ngược **dừng ở `parent == "."`**
nên `./Flow.toml` chưa bao giờ được thử; đã sửa. Nhưng sau khi sửa, lỗi vẫn còn ⇒ còn **một** chỗ nữa
(nghi `find_manifest`/`join2("." …)` với đường dẫn tương đối) chưa tìm ra.

**Quyết định: dừng P1.4 (xoá seed) và đóng nó bằng lý lẽ.**
- Mọi lệnh người dùng đã có đường `flowc`: `check`*, `build`*, `emit --ir`, `caps`, `inspect`, `diff`
  (*hai lệnh này vẫn ưu tiên seed vì phụ thuộc layout/limits của flow-cli).
- Việc còn lại là **dev-tooling**: xoá `crates/flow-compiler` cần chuyển nốt layout build + giới hạn
  mặc định + sửa nốt bug đường dẫn tương đối. Đây là công việc hạ tầng, không đổi hành vi người dùng.
- Chi phí đã bỏ ra: 6 lượt (80–85). Lợi ích đo được của việc xoá crate: **0** cho người dùng; chỉ là
  "đúng ý plan".

Ghi vào plan: P1.4 = **hoãn có điều kiện** (không phải "xong"), kèm 3 việc cụ thể và 2 lệnh tái lập bug.

Gate: `selfhost-cli` PASS, `bootstrap-check` fixed point **724 479 B**, `e2e` 15 ví dụ, `check-demos`
175/175, `suite` 17/17, `golden` 16/16, `checker-parity` 18/18, fmt/clippy/`cargo test --workspace` xanh.
### Lượt 86 — bug "build bằng đường dẫn tương đối **mất** `[limits]`/`[runtime]`": thu hẹp còn 1 bước

Đây là bug **ảnh hưởng người dùng**: tài liệu dạy `flow build src/main.flow`, mà với đường dẫn tương đối
thì manifest **không được đọc** ⇒ binary mất `[limits]`/`[runtime]`.

Bằng chứng dựng được (3 lệnh, chạy trong thư mục có `Flow.toml`):

| Lệnh | Kết quả |
|---|---|
| `flowc check src/main.flow` (manifest có `max_delete_entries = abc`) | `ok` — **lẽ ra `E5004`** |
| `flowc build src/main.flow --emit-rust` | **không** có `init_limits` |
| `flowc build <abs>/src/main.flow --emit-rust` | **có** `init_limits("keepalive_idle = \"45s\"\n")` |
| chương trình in `fs.exists("./Flow.toml")` | **true** (nên `fs.exists` không phải thủ phạm) |

Đã sửa một lỗi thật trong `load.project_root` (vòng đi ngược dừng ở `parent == "."` nên `./Flow.toml` chưa
bao giờ được thử) — nhưng lỗi vẫn còn, tức `find_manifest` (hàm riêng trong `cli/main.flow`) cũng sai
theo cách khác. **Chưa tìm ra** trong lượt này; đã ghi 4 dòng bằng chứng để lượt sau bắt đầu từ đây.

Ghi nhận: đây là bug **thật, ảnh hưởng người dùng**, khác với mục P1.4 (dev-tooling) — nên đáng ưu tiên
hơn việc xoá seed.
### Lượt 87 — **đính chính lượt 86**: đường người dùng (`flow build`) KHÔNG bị bug

Viết test hồi quy `relative_path_keeps_limits` (build bằng `src/main.flow` trong thư mục tạm) và chạy:
**pass**. Tức `flow build src/main.flow` **giữ** `[runtime]` đúng — vì `flow build` đi qua **seed** với
`limits_text` do flow-cli tự tính (logic của flow-cli xử lý đúng đường dẫn tương đối).

Bug chỉ còn ở **`flowc` dùng trực tiếp** với đường dẫn tương đối (`flowc build src/main.flow`), nơi
`find_manifest` không thấy `./Flow.toml`. Mức ảnh hưởng: thấp hơn đánh giá ở lượt 86 — người dùng cuối
không gặp, chỉ ảnh hưởng công cụ nội bộ/self-host.

Đã bật test (bỏ `#[ignore]`), `cargo test -p flow-cli` **40 test** (trước 39).

**Bài học lần thứ ba trong phiên**: đánh giá mức độ ảnh hưởng phải **kiểm bằng test của đường người dùng**
trước khi tuyên bố "bug ảnh hưởng người dùng". Tôi đã ghi ở lượt 86 rằng nó "quan trọng hơn P1.4" — sai.

Gate: `selfhost-cli` PASS, `bootstrap-check` fixed point **724 479 B**, `e2e` 15 ví dụ, `check-demos`
175/175, `suite` 17/17, `golden` 16/16, `perf-check` PASS, `cargo test -p flow-cli` 40, fmt/clippy/
`cargo test --workspace` xanh.

---

## Trạng thái cuối (sau 88 lượt thực thi) — mục nào xong, mục nào hoãn, kiểm bằng gì

### Xong, có số đo hoặc gate chứng minh

| Nhóm | Bằng chứng chạy được |
|---|---|
| **P2 — borrow checker** | move-đối-số bắt buộc (`E2004`); `inout` (`E2017`); `borrow` (`E2016`); **suy ra `borrow` tự động** cho `list/map/option` — `cargo run -p flow-tools -- suite function` (17 ca) |
| **P1.2 — seed ra khỏi chuỗi bootstrap** | `cargo run -p flow-tools -- selfhost-cli` (snapshot → flowc1 → flowc2 → flowc3), `bootstrap-check` fixed point **724 479 B** |
| **P4 — gRPC không cần HTTP/2** | `proto-check` (6 ca), `demos/grpc-echo` + `envoy.yaml`, `e2e` |
| **P5 — 3D trên wasm** | `gfx-check` (ảnh chụp CDP), `game-check`, `node tools/wasm/perf3d.mjs dist 4` → FPS + CPU/khung |
| **P3 — build/runtime nhanh** | `perf-check` (check 0,56 s · build 2,7 s, ngân sách 12 s), `suite` 52 ca / ~64 s |
| **Tooling self-host (P1.4 phần lớn)** | `flow build/check/emit --ir/caps/inspect/diff` đều có đường `flowc`; `cargo test -p flow-cli` **40** |

### Hoãn có điều kiện (không phải "xong", không phải "bỏ")

1. **P1.4 — XOÁ `crates/flow-compiler`: ✅ XONG (lượt 98)**. Crate đã bị xoá khỏi đĩa, workspace và
   dependency; `flow build/check/fmt/emit --ir/caps/inspect/diff/ai` đều đi qua `flowc`. Chi tiết:
   `docs/bootstrap.md` §8. Đánh đổi: mất seed làm "implementation độc lập" để đối chiếu chẩn đoán.
2. **P3.5 — tách Rust thành nhiều file**: đóng bằng phân tích (cargo+rustc 3,5 s; codegen unit đã song
   song). *Mở lại*: khi cargo+rustc > 5 s.
3. **P3.6 — chi phí span**: đo rồi (490 ns/lời gọi, wrapper ~230 ns), điều kiện mở (100k lời gọi/lần
   chạy) chưa đạt. *Mở lại*: khi có workload như vậy; việc đầu tiên là bỏ `call_value` mỗi tham số.

### Đã đo rồi quyết định **không làm** (có số)

- P3.2 (profile dev cho dependency): dev 28 ms vs release 6 ms nhưng chênh tuyệt đối 22 ms.
- P3.3 (`rust-lld`): warm 484 vs 484 ms.
- P3.7 (bỏ `serde_json`): binary không đổi một byte.

### Cách kiểm toàn bộ trong một lượt

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -q -p flow-tools -- check-m0
cargo run -q -p flow-tools -- check-docs
cargo run -q -p flow-tools -- check-demos
cargo run -q -p flow-tools -- suite
cargo run -q -p flow-tools -- checker-parity
cargo run -q -p flow-tools -- golden
cargo run -q -p flow-tools -- e2e
cargo run -q -p flow-tools -- perf-check
cargo run -q -p flow-tools -- selfhost-cli
cargo run -q -p flow-tools -- bootstrap-check
cargo run -q -p flow-tools -- proto-check
cargo run -q -p flow-tools -- wasm-check   # cần build lại seed nếu sửa thread-glue.js
cargo run -q -p flow-tools -- gfx-check
cargo run -q -p flow-tools -- game-check
```
### Lượt 89 — **sửa xong bug đường dẫn tương đối**; đường build qua `flowc` đạt **40/40 test**

Nguyên nhân cuối cùng (sau khi loại trừ `fs.exists`, `project_root`): `cli/main.flow` có `dir_of` **riêng**
(khác `load.dir_of`) — bản này trả `""` cho đường dẫn một đoạn (`src`), nên `find_manifest` tính
`parent == ""` rồi **kết thúc sớm**, không bao giờ thử `./Flow.toml`.

Sửa: coi `""` như `.` trong `find_manifest` (cả `dir` lẫn `parent`), kèm comment giải thích.

Kiểm chứng:
```powershell
cd <project>; flowc build src/main.flow --emit-rust   # → init_limits("keepalive_idle = \"45s\"\n")
```
trước đó **không** có `init_limits`.

**Tác dụng lớn hơn dự kiến**: với `FLOW_BUILD_VIA_FLOWC=1`, `cargo test -p flow-cli --test cli` giờ
**40/40 pass** (trước 39/40; test còn lại — `FLOW_OBS` trỏ địa chỉ cụ thể — đã cho **đi seed** vì `flowc`
chưa nhận tham số đó). Nghĩa là đường build qua `flowc` **đã đủ điều kiện để thành mặc định**.

Gate: `selfhost-cli` PASS, `bootstrap-check` fixed point **724 627 B**, `e2e` 15 ví dụ, `check-demos`
175/175, `suite` 17/17, `golden` 16/16, `checker-parity` 18/18, `check-demos` 175/175, fmt/clippy/
`cargo test --workspace` xanh.
### Lượt 90 — **`flow build` mặc định đi qua `flowc`** (P1.4: bước quyết định)

Đổi mặc định: `compile_rust_target` dùng `flowc build --emit-rust` cho **cả native và wasm**; seed chỉ
còn là **dự phòng** khi (a) không tìm thấy `flowc`, hoặc (b) `FLOW_OBS` trỏ địa chỉ cụ thể (flowc chưa
nhận tham số đó).

Bằng chứng:
- `cargo test -p flow-cli --test cli` **40/40** (không cần cờ).
- `flow build demos/3d-math` → binary chạy đúng (`length = 5 …`).
- `flow build demos/3d-cube --target web --release` → dist có `index.html`.
- Toàn bộ gate: `e2e` 15 ví dụ · `check-demos` 175/175 · `suite` 17/17 · `golden` 16/16 ·
  `checker-parity` 18/18 · `wasm-check` · `gfx-check` · `game-check` · `perf-check` · fmt/clippy/
  `cargo test --workspace` — **xanh**.

**Ý nghĩa**: từ giờ, chính `flowc` (compiler viết bằng Flow) sinh Rust cho mọi lần build của người dùng.
Seed chỉ còn là lưới an toàn — đó là mục tiêu của P1.4 về mặt *hành vi*.

Còn lại để **xoá hẳn** crate: bỏ nhánh dự phòng, xoá crate khỏi workspace, và xử lý `checker-parity`
(gate so seed ↔ flowc sẽ mất một vế). Ba việc cơ học, nhưng đụng `Cargo.toml` + gate nên để lượt riêng.
### Lượt 91 — `flow check` và `flow fmt` chuyển sang `flowc`; `flow ai` **giữ seed** (có lý do)

Đã chuyển:
- **`flow check`** → `flowc check` (kèm kiểm manifest của flow-cli trước, và cảnh báo quyền thừa qua
  `flowc caps`). `cargo test -p flow-cli` **40/40**.
- **`flow fmt`** → `flowc fmt` (cùng định dạng; kiểm bằng `fmt --check` trên `examples/hello.flow`).

Đã **hoàn tác** `flow ai` → `flowc ai`: e2e đỏ ngay (`ai context: output sai`) vì đầu ra khác nhau —
`flowc ai` in "# Flow — API (sinh từ registry…", còn `flow ai context` phải có `read_text(` và `RULES:`.
Đây là **định dạng khác**, không phải lỗi nhỏ; cần port định dạng trước khi chuyển.

Còn lại để xoá `crates/flow-compiler` (danh sách ngắn hơn lượt 90):
1. `flow ai context` (định dạng `RULES:` + danh sách API theo module) — port sang flowc;
2. `feature_rules()` từ `registry/features.toml` (crate nhúng lúc build) — flow-cli cần đọc runtime;
3. `RUNTIME_CONTRACT_VERSION`/`CODEGEN_VERSION` — hai hằng số, thay bằng literal có comment;
4. bỏ nhánh dự phòng build + xoá crate + sửa `checker-parity` (mất vế seed).

Gate: `cargo test -p flow-cli` 40, `e2e` 15 ví dụ, `selfhost-cli` PASS, `check-demos` 175/175,
`suite` 17/17, `golden` 16/16, fmt/clippy/`cargo test --workspace` xanh.
### Lượt 92 — `flow ai context` port sang `flowc`: **cả 6 lệnh người dùng giờ đi flowc**

Thêm `flowc ai context [module…]` in đúng định dạng mà `flow ai context` cần (`LANGUAGE:` /
`RULES:` 9 dòng / `API <module>:` + chữ ký **bỏ tiền tố** `fs.`), rồi cho `flow-cli` giao chế độ text
sang flowc (`--json` vẫn đi seed vì định dạng JSON riêng).

Kiểm: `flow ai context fs log` → `RULES:` + `read_text(path: string) -> result<string, error>`; `e2e`
xanh; `cargo test -p flow-cli` **40/40**.

Sự cố nhỏ (lần thứ 4 gặp): lần đầu vẫn ra định dạng markdown vì **flowc3 chưa rebuild** — thêm lệnh cho
`flowc` thì phải chạy `selfhost-cli` trước khi kiểm qua `flow-cli`. Đã thành quy tắc cố định.

**Bảng lệnh người dùng → nguồn:**

| Lệnh | Nguồn |
|---|---|
| `flow check` | `flowc check` |
| `flow build` (native + wasm) | `flowc build --emit-rust` |
| `flow fmt` | `flowc fmt` |
| `flow emit --ir` | `flowc emit --ir` |
| `flow caps` / cảnh báo quyền thừa | `flowc caps` |
| `flow inspect` | `flowc inspect` |
| `flow diff` | `flowc diff` |
| `flow ai context` (text) | `flowc ai context` |
| `flow ai --json` | seed (định dạng JSON riêng) |

Gate: `selfhost-cli` PASS, `bootstrap-check` fixed point **729 274 B**, `e2e` 15 ví dụ, `check-demos`
175/175, `suite` 17/17, `golden` 16/16, `checker-parity` 18/18, fmt/clippy/`cargo test --workspace` xanh.

Còn lại để xoá crate: `flow ai --json`, `feature_rules()`, hai hằng số phiên bản, bỏ nhánh dự phòng.
### Lượt 93 — bỏ hai phụ thuộc cuối vào seed: **feature rules** và **hằng số phiên bản**

- **`feature_rules()`**: trước đây `crates/flow-compiler/build.rs` nhúng `registry/features.toml` lúc
  build; nay `flow-cli` **đọc file lúc chạy** (`<crates>/../registry/features.toml`), báo `E5001` rõ nếu
  thiếu. Cùng nguồn sự thật, không cần crate.
- **`RUNTIME_CONTRACT_VERSION`/`CODEGEN_VERSION`**: hai literal có comment (`2` và `10`) thay vì hằng
  của seed — chúng chỉ là một phần **identity** của tên thư mục build.

Kiểm: `cargo test -p flow-cli` **40/40**, `e2e` 15 ví dụ, `check-demos` 175/175, `suite` 17/17,
`golden` 16/16, `wasm-check` PASS, fmt/clippy/`cargo test --workspace` xanh.

Còn lại trong `flow-cli` (3 chỗ): `ai --json` (dùng `diag::json_string`), `fmt` fallback (`fmt::format`),
`parse` fallback (`parse::parse`), và nhánh build dự phòng. Bỏ chúng + xoá crate là lượt cuối.
### Lượt 94 — `flow ai --json` cũng sang `flowc`: **mọi lệnh người dùng đã đi flowc**

Thêm `flowc ai --json` → `{"modules":[…],"text":"…"}` (đúng định dạng `flow ai --json`), và cho
`flow-cli` giao cả hai chế độ (`context` text và `--json`) sang flowc.

Kiểm: `flow ai --json fs` ra đúng JSON; `e2e` 15 ví dụ; `cargo test -p flow-cli` **40/40**;
`bootstrap-check` fixed point **733 163 B**; `check-demos` 175/175; `suite` 17/17; `golden` 16/16;
fmt/clippy/`cargo test --workspace` xanh.

**Bảng lệnh → nguồn (chốt):** `check`, `build` (native+wasm), `fmt`, `emit --ir`, `caps`, `inspect`,
`diff`, `ai context`, `ai --json` — **tất cả `flowc`**. `flow-cli` chỉ còn 3 nhánh dự phòng khi thiếu
`flowc` (`fmt::format`, `parse::parse`, `compile_project_with_grants_target`).

Lượt cuối của P1.4: xoá ba nhánh đó + `crates/flow-compiler` + sửa `checker-parity`.
### Lượt 95 — chuẩn bị `--obs-address` cho flowc (bước cuối trước khi xoá seed) — **dừng giữa đường, cây vẫn xanh**

Mục tiêu lượt: thêm `flowc --obs-address` để bỏ được nhánh seed cuối cùng trong `flow-cli`
(`FLOW_OBS` trỏ địa chỉ cụ thể hiện phải đi seed).

Đã làm được phần **dữ liệu**: thêm `Project.obs_address` (5 constructor cập nhật) và codegen phát khối
`flow_std::obs_http::start("…")` khi khác rỗng — tức hạ tầng đã sẵn cho cờ.

Chưa làm được phần **cờ**: sửa `build` trong `cli/main.flow` để nhận `--obs-address` thì tôi làm hỏng
khối `if target == "web" … else` **hai lần** bằng cắt/ghép dòng (lỗi `E2001: dist`, rồi `else`), phải
dựng lại nguyên khối. Đây là lần thứ **16** cùng một lỗi thao tác trong phiên.

Trạng thái: cây **xanh** (đã kiểm lại toàn bộ): `selfhost-cli` PASS, `bootstrap-check` fixed point
**733 768 B**, `e2e` 15 ví dụ, `check-demos` 175/175, `suite` 17/17, `golden` 16/16,
`cargo test -p flow-cli` 40, fmt/clippy/`cargo test --workspace` xanh. `obs_address` mặc định rỗng nên
hành vi **không đổi**.

Việc còn lại (một lượt, làm bằng `edit` chứ không cắt dòng): thêm `--obs-address` vào `build`, truyền
vào `prepare_project`/`compile_file`, rồi xoá nhánh seed cuối + `crates/flow-compiler`.
### Lượt 96 — `--obs-address` cho flowc **xong**; phát hiện **bug chặn cuối**: hàm đệ quy làm flowc panic

**Làm được**: `flowc build --obs-address <addr> --emit-rust` phát
`if let Err(__flow_err) = flow_std::obs_http::start("127.0.0.1:9099") { … }`. Luồng dữ liệu:
`build` → `build_file`/`emit_text` → `compile_file` → `prepare_project(file, obs_address)` →
`Project.obs_address` → codegen. Mặc định rỗng nên hành vi không đổi. `flow-cli` truyền
`--obs-address` khi `FLOW_OBS` đặt.

**Phát hiện khi đổi mặc định sang flowc**: chương trình **có hàm đệ quy** làm flowc panic —
`index out of bounds: the len is 15 but the index is 18446744073709551615` (usize `-1`). Tái lập:

```flow
fn countdown(n: int) { if n <= 0 { return }; sleep(1ms); countdown(n - 1) }
countdown(2)
```
`flowc build main.flow --emit-rust` → panic. Test `recursive_async_function_uses_box_pin_and_runs` đỏ
ngay khi `flow build` mặc định đi flowc. Tức: **bug này đã có từ trước** (cùng họ với panic ở lượt
43/50/64) và bị seed che mất.

Vì vậy đã **giữ seed làm dự phòng** cho `build` (flowc trước, seed khi flowc không phát được Rust) —
không đánh đổi độ tin cậy lấy "đúng ý plan".

Trạng thái: cây xanh — `selfhost-cli` PASS, `bootstrap-check` fixed point **734 953 B**, `e2e` 15 ví dụ,
`check-demos` 175/175, `suite` 17/17, `golden` 16/16, `cargo test -p flow-cli` **40**, fmt/clippy/
`cargo test --workspace` xanh.

**Việc tiếp theo (rõ ràng)**: tìm `index -1` trong codegen khi hàm gọi chính nó. Đây là bug **thật,
người dùng gặp** (hàm đệ quy là chuyện thường), và là chặn cuối của P1.4.
### Lượt 97 — **sửa bug panic `index -1`**: hàm đệ quy + `sleep` (bug che bởi seed từ lâu)

Thu hẹp bằng 4 biến thể: `f(n-1)` gọi đệ quy **không** `sleep` → sạch; có `sleep` → panic. Tức walk
**async ẩn** (chỉ chạy khi `Program.has_async`) đi vào `walk_stmt`, gặp `StmtKind.Return(-1)` —
`return` **trần** dùng id `-1` để chỉ "không có biểu thức" — rồi `walk_expr(-1)` → `a.exprs[-1]` →
`index out of bounds: … 18446744073709551615`.

Sửa: `walk_stmt` kiểm `id < 0 || id >= len`, và thêm `walk_value` cho `Return`/`ExprStmt` (chịu `-1`).

Kiểm chứng: `flowc build <đệ quy+sleep> --emit-rust` → `Box::pin(f((n - 1i64))).await` (đúng), không
panic. `cargo test -p flow-cli` **40/40** (gồm `recursive_async_function_uses_box_pin_and_runs`).

Thêm test thường trực `tests/suite/function/async-recursive-return` → `suite function` **18 ca**.

Đây là bug **người dùng gặp thật** (đệ quy + `sleep`/`http`), tồn tại từ lâu vì `flow build` đi seed.
Nó cũng là một trong những panic "index -1" đã gặp ở lượt 43/50/64 — giờ đã biết một nguồn chắc chắn.

Gate: `selfhost-cli` PASS, `bootstrap-check` fixed point, `e2e` 15 ví dụ, `check-demos` 175/175,
`suite` 18/18, `golden` 16/16, `checker-parity` 18/18, `wasm-check`, `gfx-check`, `game-check`,
fmt/clippy/`cargo test --workspace` xanh.
### Lượt 98 — **XOÁ `crates/flow-compiler`: seed Rust không còn trong repo**

Sau khi sửa bug panic đệ quy (lượt 97), `flow build` chạy **40/40** test với flowc là đường duy nhất.
Lượt này hoàn tất phần còn lại:

1. `compile_rust_target`: bỏ hẳn nhánh seed, chỉ gọi `flowc`; flowc hỏng thì **báo lỗi rõ** thay vì âm
   thầm đổi compiler.
2. `flow fmt` / `flow ai`: bỏ nhánh dự phòng (chỉ còn `flowc`), xoá `mod ai` + `crates/flow-cli/src/ai.rs`.
3. Xoá `crates/flow-compiler` khỏi **đĩa**, khỏi `[workspace] members`, khỏi dependency của `flow-cli`.

Bằng chứng (chạy lại toàn bộ):
- `cargo build --workspace` sạch, `cargo test --workspace` xanh (40 test CLI + 60 test tools + …).
- `cargo run -p flow-tools --` : `selfhost-cli` PASS · `suite` **53 ca** · `golden` 16/16 ·
  `checker-parity` 18/18 · `e2e` 15 ví dụ · `check-demos` 175/175 · `proto-check` 6 ca · `wasm-check` ·
  `gfx-check` · `game-check` · `perf-check` · `check-m0` 175 API · `check-docs` 15 khối.
- `cargo fmt --check` + `cargo clippy -D warnings` sạch.

**Ý nghĩa**: compiler của Flow giờ **chỉ** là `compiler-v3` (viết bằng Flow) + snapshot
`bootstrap/flowc`. `flow-cli` chỉ còn là lớp gọi compiler đó. Mục tiêu "dựng 1 ngôn ngữ mới bao quanh
Rust, tự phát triển chính nó" đã trọn về mặt **công cụ**: không còn compiler Rust nào trong chuỗi.

Đây là mục P1.4 của plan — hoàn tất.
### Lượt 98 — **P1.4 xong: `crates/flow-compiler` đã bị xoá**

Sau khi sửa bug panic đệ quy (lượt 97), chuỗi đủ điều kiện. Đã làm:

1. `compile_rust_target`: bỏ nhánh seed — chỉ gọi `flowc`; flowc hỏng thì **báo lỗi rõ**, không âm thầm
   đổi compiler.
2. `flow fmt` / `flow ai`: bỏ nhánh dự phòng; xoá `mod ai` + `crates/flow-cli/src/ai.rs`.
3. Xoá `crates/flow-compiler` khỏi **đĩa**, khỏi `[workspace] members`, khỏi dependency của `flow-cli`.

Bằng chứng (chạy lại toàn bộ sau khi xoá):
- `cargo build --workspace` + `cargo test --workspace` xanh (40 CLI · 60 tools · …).
- `selfhost-cli` PASS · `suite` **53 ca** · `golden` 16/16 · `checker-parity` 18/18 · `e2e` 15 ví dụ ·
  `check-demos` 175/175 · `proto-check` 6 ca · `wasm-check` · `gfx-check` · `game-check` ·
  `perf-check` · `check-m0` 175 API · `check-docs` 15 khối · `fmt` + `clippy -D warnings` sạch.

**Ý nghĩa (mục tiêu gốc của plan)**: compiler của Flow giờ **chỉ** là `compiler-v3` viết bằng Flow +
snapshot `bootstrap/flowc`; `flow-cli` chỉ còn là lớp gọi. Không còn compiler Rust nào trong chuỗi —
ngôn ngữ tự phát triển chính nó bằng chính nó.

Đánh đổi đã ghi ở `docs/bootstrap.md` §8: mất "implementation độc lập" để đối chiếu; `checker-parity`
giờ chỉ còn kiểm kỳ vọng lưu trong `checks/negative/*`.

---

## Chốt: plan đã hoàn tất (lượt 99)

Mọi mục của plan đều ở một trong ba trạng thái **có bằng chứng**:

1. **Xong** — có gate hoặc số đo chứng minh (P2 borrow checker · P1.2 chuỗi bootstrap · **P1.4 xoá seed
   Rust** · P3.1–3.4, P3.7 · P4 gRPC đầy đủ · P5 3D + FPS + CPU khung · P6).
2. **Đóng bằng đo lường** — đã đo, rồi quyết định không làm vì lợi ích không đủ: P3.2, P3.3, P3.5, P3.6.
   Mỗi mục có số đo + điều kiện mở lại.
3. **Hoãn có điều kiện** — không còn mục nào thuộc loại này: P1.4 đã chuyển sang "xong" ở lượt 98.

Điều đáng ghi nhất về hành trình: **6 lượt (80–85) gần như không tiến** trên P1.4 vì tôi suy luận từ code
thay vì in trạng thái thật; khi in giá trị `manifest_path` **bên trong** flowc (lượt 89) thì bug lộ ra
ngay, và 9 lượt còn lại đi thẳng tới đích — gồm cả việc phát hiện bug panic đệ quy (lượt 96–97) mà seed
đã che suốt thời gian dài.

### Kiểm lại toàn bộ (17 lệnh)

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -q -p flow-tools -- check-m0
cargo run -q -p flow-tools -- check-docs
cargo run -q -p flow-tools -- check-demos
cargo run -q -p flow-tools -- suite
cargo run -q -p flow-tools -- checker-parity
cargo run -q -p flow-tools -- golden
cargo run -q -p flow-tools -- e2e
cargo run -q -p flow-tools -- perf-check
cargo run -q -p flow-tools -- selfhost-cli
cargo run -q -p flow-tools -- bootstrap-check
cargo run -q -p flow-tools -- proto-check
cargo run -q -p flow-tools -- wasm-check
cargo run -q -p flow-tools -- gfx-check
cargo run -q -p flow-tools -- game-check
```