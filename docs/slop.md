# Rà "slop" trong source: kết quả deslop và lời khuyên (2026-12-21)

"Slop" ở đây là phần thừa do AI để lại:
- chữ còn nhắc thứ đã xoá hay đổi tên;
- đường dẫn chết;
- code chép thay vì dùng lại;
- hàm phình to;
- comment ghi lịch sử review thay vì lý do;
- docs tích tụ.

Tài liệu này không bàn đúng/sai của logic. Phần đó đã có ở `docs/20261216.md` và `docs/20261221.md`.

## Cách làm

- **Công cụ:** [agent-sh/deslop](https://github.com/agent-sh/deslop), commit `c6ced3c`. Clone vào
  `E:\work\tools-ext\deslop`, ngoài repo, và không thêm vào dependency (AGENTS §3). Node v25.2.1, ripgrep có sẵn.
- **Lệnh:**
  - Toàn repo: `node <deslop>/scripts/detect.js . --scope=repo --worktree --json`. Quét 965 file
    tracked trong 23 s, ra **113** phát hiện.
  - Thay đổi chưa commit: `node <deslop>/scripts/detect.js . --base=HEAD --worktree --json`. Quét 85 file
    đổi trong 23 s, ra **78** phát hiện.
- **Không chạy bước xác nhận bằng model nhỏ** (`confirm.js`). Lượt này không dùng subagent hay opencode,
  nên mình đọc từng phát hiện và kiểm lại trên đĩa.
- **Không đo complexity cho Python và JS/TS:** máy không có ruff, repo không có eslint config.
- **Detector không đọc `.flow`:** nó không biết ngôn ngữ Flow. Phần compiler self-host (`compiler-v3/**/*.flow`)
  được quét tay bằng script tìm hàm không ai gọi, xem mục B.
- **Công cụ thứ hai:** [deterministic-machines/deslop-please](https://github.com/deterministic-machines/deslop-please)
  v0.3.0 (commit `a2945f2`). Đây là linter kiến trúc theo *A Philosophy of Software Design*: module sâu, interface
  hẹp. Nó đọc code bằng tree-sitter và có các lint `module-cycle`, `tangle`, `field-leak`, `shallow-module`,
  `wide-directory`, `long-file`, `time-in-test`. Kết quả ở **mục H**.
  - Clone vào `E:\work\tools-ext\deslop-please`, ngoài repo.
  - Bản phát hành không có binary Windows, và code của nó cần rustc ≥ 1.95 (`if let` guard; dependency
    `oxc_resolver` cũng đòi 1.95). Vì vậy đã cài thêm toolchain `1.95.0` bên cạnh. `rust-toolchain.toml` của
    repo vẫn ghim 1.90.0.
  - Lệnh build: `cargo +1.95.0 build --release`.
  - Lệnh chạy, ở gốc repo: `<deslop-please>/target/release/deslop-please.exe --json`.
- Cây làm việc có nhiều thay đổi chưa commit của các phiên khác. Kết quả phản ánh trạng thái lúc 05:20
  ngày 21/12; riêng deslop-please chạy lúc 05:55.

## 0. Kết luận ngắn

Code Rust sạch ở các kiểu slop cũ: không có debug print, TODO rỗng hay catch rỗng. Slop của repo nằm ở **chữ**:
- **Docs và comment nhắc crate `crates/flow-compiler` đã xoá:** 76 lần trong 25 file, gồm cả `README.md` và
  `specs/`. Theo `specs/bootstrap-gaps.md`, crate này đã xoá ở commit `3eebf8c`.
- **Khoảng 40 đường dẫn chết** trong docs sống.
- **Spec chứa lịch sử sửa lỗi:** `specs/language.md` có 36 dòng ghi ngày, 14 câu "trước 2026-12-xx".
- **9 file review/tối ưu dạng ảnh chụp** nằm lẫn với docs sống trong `docs/`.

Về code:
- **13 hàm chết** trong compiler Flow.
- Vài khối chép nguyên văn giữa các gate `flow-tools`, giữa `spike/` và `flow-std`, giữa các script `tools/wasm/*.mjs`.
- **3 hàm vượt ngưỡng cognitive complexity của clippy** (25): `e2e::run` 55, `m0::check_registry` 51, `package::run` 26.

Trong 113 phát hiện toàn repo, mình xác nhận khoảng **70 là thật**. Còn lại là báo nhầm (mục F): bí mật giả trong
test, file chưa track, chữ trùng dạng đường dẫn. Trong 78 phát hiện ở chế độ diff, 60 là `em-dash`, một quy ước
văn phong của deslop mà repo này không theo.

Về kiến trúc, deslop-please ra **54 phát hiện** (mục H). Phần lớn là thật:
- **2 vòng phụ thuộc module:**
  - `flow_core::jobs` ↔ `runtime`;
  - `flow_std::api` ↔ `api_async` ↔ `http`.
- **`ApiStats` bị sửa từng field từ ngoài:** hàm `obs::aggregate` sửa 6 field của nó.
- **10 test HTTP/WS chờ server lên bằng `sleep` cố định 250–350 ms**, thay vì chờ đúng sự kiện. Đây là nguồn test
  chập chờn khi máy bận.

Hai lint `tangle` và `shallow-module` ra 0 phát hiện ở chỗ nó đọc được, tức Rust.
Nó không đọc `.flow`, không đọc JS/Python, vì repo không có `package.json`/`pyproject`.

Thứ tự nên làm ở mục G. Làm trước loại rẻ và người dùng thấy ngay: README và specs trỏ tới thứ không tồn tại.

## 1. Bảng phân loại (chế độ toàn repo, 113 phát hiện)

| Check | Số | Thật | Báo nhầm | Ghi chú |
|---|---:|---:|---:|---|
| `missing-path` | 66 | ~40 | ~26 | 13 là file có trên đĩa nhưng chưa track (`docs/20261217.md`, `crates/runtime.lock`, `tools/opencode/*`); ~13 là cụm chữ giống đường dẫn hoặc tên thiếu đuôi `.flow` |
| `duplicate-code` | 38 | 38 | 0 | Đều là chép thật; mức đáng sửa khác nhau (mục C) |
| `secret` | 5 | 0 | 5 | Toàn là fixture `hunter2` trong test của `pg`/`redis` và `tests/suite/function/sdf-db-password` (test cố ý kiểm việc che mật khẩu) |
| `complexity` | 3 | 3 | 0 | Mục D |
| `test-cannot-fail` | 1 | 0 | 1 | `crates/flow-std/tests/gui_actor.rs:8` có `assert_eq!` trong khối `block_on(async { … })`; parser của deslop không thấy |

## A. Đường dẫn và tên đã chết trong docs sống (sửa trước)

Docs sống là những file người và AI đọc để làm việc: `README.md`, `specs/*`, `docs/ai-guide.md`, `docs/bootstrap.md`,
`registry/*`, comment trong code. Các file review cũ (mục E.4) không tính ở đây.

| Chỗ | Đang ghi | Thực tế | Sửa |
|---|---|---|---|
| `README.md:182` (sơ đồ thư mục) | `crates/flow-compiler/   grammar.pest, parse, check, codegen` | crate đã xoá; compiler ở `compiler-v3/` | Thay dòng bằng `compiler-v3/` và `bootstrap/flowc/` |
| `README.md:190` | `tests/flow/` là test của `flow test` | không có thư mục này; test ở `tests/suite/` | Đổi thành `tests/suite/` (xem `tests/suite/README.md`) |
| `README.md:249` | link chữ `crates/flow-compiler/src/fmt.rs` (đích đúng là `compiler-v3/compiler/fmt.flow`) | chữ hiển thị sai | Đổi chữ cho khớp đích |
| `specs/types.md:178`, `registry/types.toml:3` | "`crates/flow-compiler/build.rs` nhúng file này vào seed" | seed Rust đã xoá; file được `flow-tools emit-registry` đọc | Bỏ nửa câu về seed |
| `specs/types.md:203` | `compiler-v3/codegen.flow`, `ast.rs`, `check.rs` của seed | đúng là `compiler-v3/compiler/codegen.flow`; `ast.rs`/`check.rs` không còn | Sửa đường dẫn, bỏ phần seed |
| `specs/capabilities.md:141`, doc comment `crates/flow-tools/src/main.rs:125` | `tests/negative/` | đúng là `checks/negative/` | Sửa |
| ~~`specs/grpc.md:70`~~ | `demos/grpc-user-service/` | dòng này nằm trong bảng "Các bước còn lại" (bước 4.9 **chưa làm**) | **Báo nhầm** (rà lại 21/12 14:00): đường dẫn tương lai, giữ |
| ~~`specs/wasm.md:444`~~ | `bench/wasm-3d/` | câu "Còn lại của P5: …", tức việc chưa làm | **Báo nhầm** (rà lại 21/12 14:00): giữ |
| `examples/Flow.toml:2` | "Test policy dùng manifest riêng ở tests/policy" | không có | Sửa hoặc bỏ câu |
| `demos/pm-web/README.md:49` | `crates/flow-compiler/src/asyncness.rs` | không còn; danh sách async ở `compiler-v3/compiler/` | Bỏ đường dẫn seed |
| `docs/desktop-manual-test.md:50` | `docs/manual-runs/` | không có | Tạo thư mục khi có lần chạy đầu, hoặc bỏ |
| `crates/flow-tools/src/golden.rs:3` | lý do không dùng golden của `crates/flow-compiler/tests/golden/` | lịch sử | Rút còn một câu lý do, không cần đường dẫn chết |
| `docs/bootstrap.md:3,101,151`, `specs/bootstrap-gaps.md:12,34,41` | nhắc `crates/flow-compiler` | Đây là câu **lịch sử có chủ ý** ("đã xoá ở `3eebf8c`") | Giữ, nhưng gom về một chỗ (`specs/bootstrap-gaps.md`) |

Có thêm hai nghi vấn từ chế độ diff:
- **`flowc.exe` còn sót?** `crates/flow-cli/src/main.rs:667` vẫn tìm `flowc.exe` làm phương án dự phòng, và
  `docs/bootstrap.md:149` còn ghi `flowc.exe`. Trong khi đó gói phát hành giờ chỉ có `flow.exe` (= flowc3) theo
  `crates/flow-tools/src/package.rs`. Mình chưa kiểm còn ai tạo `flowc.exe` không. Nếu không còn thì bỏ.
- **Chữ "seed" không còn nghĩa rõ.** Có 131 lần trong code (`codegen.flow` 26, `cli/main.flow` 13,
  `wasm_check.rs` 13, `e2e.rs` 10, …) sau khi seed Rust đã xoá. Một số nay chỉ `bootstrap/flowc`, một số chỉ
  `crates/flow-cli`, một số là tham số RNG (`mutate --seed`).
  - Ví dụ cụ thể: doc comment đầu `crates/flow-tools/src/bootstrap_check.rs` còn mô tả **phần B** "Seed còn hiểu
    source compiler không". Theo `docs/bootstrap.md` §4, bước đó đã bỏ từ 2026-12-11. Lần chạy `bootstrap-check`
    hôm nay cũng chỉ in phần A.
  - Nên chốt một từ ("snapshot" cho `bootstrap/flowc`) và sửa một lượt. Việc này đi cùng mục `stale-mention`.

## B. Code chết trong compiler self-host (quét tay)

Script quét tay tìm 721 hàm `fn` trong `compiler-v3/**/*.flow`. Có 14 hàm không có lời gọi nào. Kiểm lại theo
tên trần (`rg -w`), 13 hàm chỉ xuất hiện đúng một lần, tức là ở chính định nghĩa:

| File:dòng | Hàm |
|---|---|
| `compiler-v3/cli/main.flow:1050` | `ai_context_old` (bản cũ của `flow ai`, tên đã nói) |
| `compiler-v3/compiler/checker.flow:886, 1140, 1285` | `record_name_map`, `snapshot_of`, `expr_line` |
| `compiler-v3/compiler/codegen.flow:1168, 2471, 3145, 3682` | `find_init`, `arg_expr_value`, `emit_program`, `pb_line_has_label` |
| `compiler-v3/compiler/ir.flow:11` | `stmt_kind` |
| `compiler-v3/compiler/load.flow:152, 416` | `callee_of`, `alias_copy` |
| `compiler-v3/compiler/parser.flow:90` | `token_at` |
| `compiler-v3/proto/pb.flow:163` | `expect_ident` |

Hàm thứ 14 là `outer_name` (`checker.flow:174`). Rà lại 21/12 14:00: 3 lần còn lại (`checker.flow:2358–2360`) là **biến cục bộ** trùng tên, không phải lời gọi, nên hàm này cũng chết. Tổng cộng **14 hàm**.

- **Cách sửa:** xoá cả 13 hàm trong một commit, rồi chạy `selfhost-cli`. Rust sinh ra của compiler sẽ nhỏ đi.
  Snapshot `bootstrap/flowc` phải sinh lại cùng commit (`docs/bootstrap.md` §4).
- **Gốc của vấn đề:** compiler Flow không có cảnh báo hàm không dùng (`docs/20261221.md`, cảnh báo `W####`).
  Còn rustc thì bị tắt bằng `#![allow(dead_code)]` trong header sinh ra. Khi làm tầng cảnh báo, cảnh báo
  "hàm không ai gọi" sẽ ngăn loại này quay lại.

## C. Code chép (38 phát hiện, xếp theo mức đáng sửa)

| Mức | Chỗ | Chép gì | Lời khuyên |
|---|---|---|---|
| Cao | `crates/flow-tools/src/gfx_check.rs:14-57` ↔ `game_check.rs:14-54` | Cả thân gate, chỉ khác tên demo, thư mục `target/…`, cờ `--release`/`--min-size` | Một hàm `browser_demo_gate(name, demo, profile)` trong `common.rs` |
| Cao | `selfhost_cli.rs:269-280`, `wasm_check.rs:330-342` ↔ `game_check.rs:77-89` | Cùng một đoạn tìm/khởi chạy Chrome+node | Gộp vào `common.rs` |
| Cao | `crates/flow-tools/src/e2e.rs` (135-163 ↔ 182-210, 225-237, 258-271) | Ba lần cùng vòng build+chạy+so output | Tách `run_example(...)`; việc này cũng giải mục D (`e2e::run` 55) |
| Cao | `spike/gui-actor/src/main.rs:22-124` ↔ `crates/flow-std/src/gui_actor.rs:29-131` | Bản PoC đã được chép vào crate thật (M0b xong, `docs/async-core-progress.md`) | Xoá `spike/gui-actor` (hoặc cả `spike/` khi M0 xong), giữ số đo trong docs; spike ngoài workspace nên không ai build lại |
| Cao | `tools/wasm/play.mjs`, `shot.mjs` ↔ `perf3d.mjs`, `dev.mjs` (khối 23-51 dòng) | Khởi Chrome/CDP, chờ trang, chụp | Một module `tools/wasm/cdp.mjs` dùng chung |
| Trung bình | `crates/flow-cli/src/main.rs` (415-431 ↔ 450-466; 689-696 ↔ 708-715; 755-766 ↔ 778-788) | Nhánh build host/wasm giống nhau | Gom khi dọn `flow-cli`; `docs/20261217.md` đã đề xuất thu nhỏ shim này |
| Trung bình | `crates/flow-std/src/api_async.rs` (356-373 ↔ 650-666; 409-420 ↔ 436-447; 432-449 ↔ 478-496) | Xử lý request/response lặp giữa các transport | Tách helper; cần test `obs_http` chạy lại |
| Trung bình | `crates/flow-std/src/protobuf.rs:351-364` ↔ `grpc.rs:121-134` | Mã hoá varint/frame | Giữ một bản ở `protobuf.rs` |
| Trung bình | `redis.rs:22-29` ↔ `pg.rs:32-41` | Phân tích URL kết nối | Helper chung trong `flow-std` |
| Trung bình | `flow-core/src/jobs_wasm.rs:17-29` ↔ `jobs.rs:32-43` | Logic job chung giữa native và wasm | Tách phần không phụ thuộc nền ra module chung |
| Thấp | `crates/flow-tools/src/mutate.rs:27-36` ↔ `build_parity.rs:18-27` | Kiểm compiler + tạo thư mục output (**do đợt opencode hôm nay thêm**) | Helper `gate_setup(root, name)`; gộp cùng mục "Cao" của `common.rs` |
| Thấp | `bootstrap_check.rs` (50-72 ↔ 122-147), `db_check.rs` (539-561 ↔ 574-596), `perf.rs`, `m0.rs`, `obs.rs`, `obs_http.rs`, `json.rs`, `math.rs`, `process.rs`, `apitab.rs` ↔ `apidoc.rs` | Đoạn 4-25 dòng lặp trong cùng file | Sửa khi chạm tới file, không cần đợt riêng |
| Bỏ qua | `bench/plan/process_10k.rs` ↔ `bench/perf/rust/...`, `crates/flow-std/examples/http_cost.rs` | Bench và ví dụ cố ý độc lập | Thêm vào `ignore` của deslop |

## D. Hàm quá phức tạp (clippy `cognitive_complexity`, ngưỡng 25)

| Hàm | Điểm | Lời khuyên |
|---|---:|---|
| `crates/flow-tools/src/e2e.rs:94` `run` | 55 | Tách theo loại ví dụ ("build+chạy", "log stderr", "chỉ build", "parse", "GUI"). Mỗi loại một hàm, dùng `run_example` ở mục C |
| `crates/flow-tools/src/m0.rs:510` `check_registry` | 51 | Tách thành kiểm từng phần: module, API, kiểu, capability, mã lỗi |
| `crates/flow-tools/src/package.rs:51` `run` | 26 | Chỉ vừa vượt ngưỡng. Tách bước kiểm trước khi đóng gói ra một hàm |

Cả ba đều là công cụ nội bộ, không phải runtime. Ưu tiên thấp hơn mục A và B, nhưng nên làm trước khi thêm gate mới
vào `e2e`/`m0`.

## E. Slop ở chữ: lịch sử, provenance, docs tích tụ

1. **Spec chứa lịch sử sửa lỗi.** `specs/language.md` có 36 dòng ghi ngày và 14 câu dạng "trước 2026-12-16 … rustc
   E0xxx". Spec nên nói luật hiện hành và mã lỗi; chuyện "trước đây lỗi thế nào" thuộc về `CHANGELOG.md` hoặc
   commit message.
   - **Cách sửa:** một lượt rút §4.0–§4.5 còn luật + ví dụ + mã lỗi. Chuyển các câu "trước …" sang
     `CHANGELOG.md` mục tương ứng.
   - Lợi ích: AI đọc spec ít chữ hơn và không lẫn luật cũ với luật mới. §4.1b hiện là đoạn khó đọc nhất.
   - Luật AGENTS §11 vẫn giữ: mỗi thay đổi hành vi vẫn ghi spec, chỉ là ghi luật chứ không ghi nhật ký.
2. **Comment ghi tiến trình thay vì lý do.** Có khoảng 58 chỗ trong `compiler-v3/` và `crates/` kiểu "(P1.4)",
   "bước 4.5 của gRPC", "B7.1 bước 6", "P2 bước 5c", "docs/astrareview.md". Nhiều nhất là `flow-cli/src/main.rs` (8),
   `cli/main.flow` (5), `proto/pb.flow` (4).
   - Nhãn bước có ích khi đang làm, nhưng thành nhiễu khi kế hoạch đã xong.
   - **Cách sửa:** thay bằng lý do ("vì sao code thế này"), hoặc trỏ về spec một lần ở đầu file.
3. **Doc comment lỗi thời:** phần B của `bootstrap_check.rs` (mục A ở trên) và thuật ngữ "seed".
4. **Docs tích tụ.** `docs/` có 26 file, 11 553 dòng. Trong đó 9 file là **ảnh chụp một lần review/tối ưu**:
   `review20261213.md`, `20261216.md`, `20261217.md`, `20261221.md`, `astrareview.md`, `claudereview.md`,
   `toiuu.md`, `toiuu20261212.md`, `toiuu202612121.md`, cộng `v2-m5-port-plan.md` của V2 đã xoá.
   - Phần lớn đường dẫn chết còn lại (mục F) nằm trong các file này. Chúng đúng tại thời điểm viết và không cần sửa,
     nhưng đang nằm cạnh docs sống nên dễ bị đọc nhầm là hiện hành.
   - **Cách sửa:** chuyển vào `docs/archive/` và thêm `docs/archive/README.md` một dòng mỗi file (ngày, chủ đề, còn
     việc nào mở). Cấu hình deslop đã bỏ qua thư mục `archive/` cho các check đồng bộ docs.
   - Việc còn mở trong các file đó (ví dụ P1 của `docs/20261221.md`) chuyển sang một danh sách việc sống: `PLAN.md`
     hoặc mục "Còn thiếu" của spec liên quan (AGENTS bảng docs).
5. **`AGENTS.md` đang phình vì chính đợt điều phối hôm nay.** Mục "Điều phối opencode" thêm khoảng 50 dòng, gồm
   bảng độ trễ, số token, bảng công tắc. Đây là slop do mình (Claude) thêm.
   - `AGENTS.md` là file luật được nạp vào mọi phiên. Số đo làm nó dài và sẽ lỗi thời.
   - **Cách sửa:** giữ trong `AGENTS.md` khoảng 8 dòng luật (model mặc định, dự phòng, phân vai, đóng stdin, worktree,
     không giao gì). Chuyển số đo và bảng sang `docs/opencode.md`. Bản global `~/.claude/AGENTS.md` cũng nên rút như
     vậy.
6. **`duplicate-line` trong `docs/20261221.md:308, 371`** là báo nhầm. Đó là chương trình tái lập cố ý gọi hàm hai lần.

## F. Báo nhầm của deslop trên repo này (để cấu hình bỏ qua)

- `secret`: mật khẩu giả `hunter2` trong test, cố ý dùng để kiểm việc che mật khẩu
  (`crates/flow-std/src/pg.rs:1545,1848,1881`, `redis.rs:649`, `tests/suite/function/sdf-db-password/main.flow:3`).
- `missing-path` với file chưa track (deslop chỉ thấy file đã `git add`): `docs/20261217.md`, `crates/runtime.lock`,
  `tools/opencode/*`. Khi commit các file này, báo nhầm sẽ tự hết.
- `missing-path` với cụm chữ giống đường dẫn: "registry/gate", "registry/docs/demos", "docs/specs/README",
  "registry/crates", "docs/t". Cũng bị bắt nhầm tên ca test không kèm đuôi (`tests/suite/unit/04-float` → có
  `04-float.flow`) và đường dẫn tương đối theo crate (`tests/gui_actor.rs`, `tests/cancellation.rs`).
- `test-cannot-fail`: `gui_actor.rs` (assert nằm trong khối async).
- `em-dash` (60 trong chế độ diff): quy ước văn phong của deslop, không phải của repo này.

## H. Kiến trúc Rust: deslop-please (54 phát hiện)

| Lint | Số | Thật? |
|---|---:|---|
| `time-in-test` | 43 | ~22 đáng sửa; còn lại là test vốn đo thời gian (H.4) |
| `field-leak` | 6 | thật, cùng một chỗ (H.3) |
| `wide-directory` | 3 | thật nhưng rẻ để sống chung (H.5) |
| `module-cycle` | 2 | thật (H.1, H.2) |
| `tangle`, `shallow-module`, `long-file` | 0 | — |

Mọi phát hiện đều nằm trong `flow-core`, `flow-std`, `flow-cli/tests`.
- `flow-tools`, `flow-cli/src` và `flow-gfx` không có phát hiện kiến trúc nào, chỉ có `wide-directory`.
- Một lần chạy mất 0,27–0,28 s (3 lần, i7-14700K).
- Vì nhanh như vậy, có thể chạy trước mỗi commit mà không tốn gì.

### H.1 Vòng `flow_core::jobs` ↔ `flow_core::runtime`

Hai module dùng qua lại nhau:
- `jobs.rs:12` dùng 11 item của `runtime`: `Service`, `ServiceKind`, `ServiceHealth`, `DrainOutcome`, `runtime::current()`.
- `runtime.rs:1255` re-export `jobs::{JobSchedule, JobScheduler, JobSpec}` và có hàm chuyển tiếp `register_jobs`.

Code sinh ra (`codegen.flow:3059–3068`, `tests/golden-v3/job.rs`) gọi `flow_core::runtime::register_jobs` và
`flow_core::runtime::JobSpec`.

**Sửa:** `jobs` là một service nằm *trên* `runtime`, nên `runtime` không được biết `jobs`.
1. Xoá re-export và `register_jobs` khỏi `runtime.rs`.
2. Cho codegen phát `flow_core::jobs::register(...)` / `flow_core::jobs::JobSpec`.
3. Sinh lại golden `job.rs`.
4. Xem có phải sinh lại snapshot không: snapshot chỉ cần nếu chính compiler dùng job. Compiler không dùng
   job, nên chạy `bootstrap-check` để xác nhận.

### H.2 Vòng `flow_std::api` ↔ `api_async` ↔ `http`

Ba chiều phụ thuộc:
- `http.rs:765` gọi `crate::api::ws_accept`. Đây là hàm thuần (SHA-1 + base64 của khoá WebSocket), không thuộc
  về tầng API.
- `api.rs:270` gọi `api_async::serve_all_async` khi có handler async.
- Ngược lại, `api_async.rs` dùng `ServiceConfig`, `Route`, `BoundRoute`, `dispatch_all_async` của `api`.

**Sửa:**
1. Chuyển `ws_accept` xuống `http`, hoặc vào module `ws` nếu có. Bước này cắt cạnh `http → api`.
2. Tách kiểu dùng chung (`ServiceConfig`, `Route`, `BoundRoute`, phần dispatch) ra một module dưới, ví dụ
   `api_types`. Khi đó `api` (blocking) và `api_async` cùng đứng trên nó, và `api` chọn giữa hai bên. Thứ
   tầng đúng là `http` → `api_types` → `api_async` → `api`.
3. Đổi xong chạy `cargo test -p flow-std` và `e2e`.

### H.3 `ApiStats` để lộ field (6 phát hiện, một chỗ)

`obs.rs:624–642`: hàm `aggregate` tự cộng `calls`, `sum_us`, `max_us`, `buckets[...]`, `errors`, `errors_by_code`
của `ApiStats`. **Sửa:** thêm `impl ApiStats { fn record(&mut self, span: &Span, slot: u8) }`, chứa đúng đoạn
đó. Khi đó `aggregate` chỉ còn gọi `state.apis.entry(..).or_default().record(&span, slot)`.
- Chỉ sửa trong một file.
- Không đổi hành vi.
- Kiểm bằng `cargo test -p flow-core`.

### H.4 Test dùng đồng hồ thật (43 phát hiện)

Chia làm bốn nhóm:

| Nhóm | Chỗ | Đánh giá |
|---|---|---|
| **Chờ server lên bằng `sleep` cố định** (250–350 ms) | `flow-std/tests/`: `api_async.rs:52`, `api_blocking.rs:60`, `api_docs.rs:39`, `api_keepalive.rs:57`, `api_limits.rs:64`, `api_multi.rs:76`, `api_ws.rs:48`, `grpc_route.rs:52`, `ws_server.rs:29`, `ws_upgrade.rs:60` | **Sửa trước.** Máy bận thì 300 ms không đủ, test đỏ giả; máy rảnh thì phí 3 s mỗi lượt. `http_server.rs:20–27` và `obs_http.rs` đã làm đúng: thử `TcpStream::connect` lặp, mỗi lần 10 ms, tối đa 50 lần. Nên gom thành một helper `wait_listening(port)` dùng chung cho cả 12 file. Tốt hơn nữa là cho `serve` trả về sau khi đã `bind`. |
| **Đo song song bằng thời gian** | `cli.rs:737` (`parallel_runs_items_concurrently`), `async_core.rs:19`, `async_http.rs:47`, `api_async.rs`/`api_blocking.rs` (chạy đồng thời), `parallel.rs:73` | Nên đổi dần. Thay "tổng thời gian < N ms" bằng bằng chứng trực tiếp: một `Barrier`, hoặc bộ đếm "đang chạy đồng thời" đạt ≥ 2, như `parallel.rs` đã đếm. Commit `8aa7dc4` ("làm test huỷ lúc startup hết chập chờn") cho thấy repo đã từng trả giá cho loại này. |
| **Logic dùng `Instant::now()` bên trong** | `jobs.rs:337–383` (`every_runs_and_skips_missed_without_burst` ngủ 220 ms), `runtime.rs:1506–1741` (deadline, drain) | Thiết kế đáng xem: cho `JobScheduler`/drain nhận đồng hồ qua tham số (`trait Clock`) để test tự đặt giờ. Đây là đổi interface trong `flow-core`, cần chủ dự án duyệt. Chưa nên làm trước H.1. |
| **Báo nhầm / vốn là đo thời gian** | `cpu.rs:105,128` (kiểm CPU time không đếm lúc ngủ), `obs_bench.rs:18` (gate hiệu năng), `clipboard.rs:124` (chờ clipboard OS có hạn chót), `cli.rs:50` (`cleanup_stale_temp` xét tuổi file), `api_limits.rs:130` (client chậm 7 s để chạm timeout idle), `http.rs:148` (test timeout `E4002`), `async_http.rs:25`, `api_async.rs:12`, `api_blocking.rs:13` (handler cố tình chậm) | Giữ nguyên. Nếu dùng `--allow` thì ghi những chỗ này vào allow file. `api_limits.rs:130` sẽ nhanh hơn nếu timeout idle cấu hình được trong test. |

### H.5 Thư mục rộng (3 phát hiện)

| Thư mục | Số mục (ngưỡng 15) |
|---|---:|
| `crates/flow-tools/src/` | 31 |
| `crates/flow-std/tests/` | 24 |
| `crates/flow-std/src/` | 19 |

Với `flow-tools`, mỗi gate là một file. Nên gom theo nhóm khi làm bước 5 ở mục G: `gates/{web,game,gfx,wasm}`,
`selfhost/{bootstrap_check,checker_parity,build_parity,mutate}`, `docs/{apidoc,apitab,m0}`. Đi cùng việc gộp
helper ở mục C thì có lợi. Gom riêng chỉ là di chuyển file, đúng loại "mechanical move" mà chính deslop-please dặn
đừng làm. Hai thư mục còn lại để nguyên.

### H.6 Cách dùng tiếp

- Giữ nợ hiện tại bằng allow file, để chỉ chặn phát hiện **mới**:
  `deslop-please --update-allow .deslop-please.allow`, sau đó `deslop-please --allow .deslop-please.allow`.
  - Làm vậy sau khi đã sửa H.1–H.3.
  - Allow file chỉ nên còn nhóm "báo nhầm" của H.4.
- Chưa nên đưa vào `ci`:
  - Mỗi máy dev phải có rustc ≥ 1.95 để build công cụ, mà repo ghim 1.90.
  - Lint `time-in-test` cần allow file trước.
- Nó không thay được mục A–E. Mục A–E là slop ở chữ và code chết. deslop-please chỉ nhìn cấu trúc module và
  không đọc compiler Flow.

## G. Thứ tự làm và cách giữ sạch

| # | Việc | Chi phí | Kiểm khi xong |
|---|---|---|---|
| 1 | Sửa đường dẫn và tên chết ở docs sống (mục A, ~15 chỗ) | nhỏ, chỉ docs | `check-m0` (có kiểm link markdown), chạy lại deslop: `missing-path` chỉ còn trong `docs/archive/` |
| 2 | Xoá 13 hàm chết trong compiler (mục B) và sinh lại snapshot | nhỏ | `selfhost-cli`, `suite`, `golden`, `bootstrap-check` |
| 2b | Helper `wait_listening(port)` thay 10 chỗ `sleep(300ms)` trong test `flow-std` (H.4) | nhỏ | `cargo test -p flow-std`, chạy 3 lần liên tiếp |
| 2c | `ApiStats::record` (H.3); chuyển `ws_accept` xuống `http` (H.2, bước 1) | nhỏ | `cargo test -p flow-core -p flow-std` |
| 3 | Chuyển 10 file ảnh chụp vào `docs/archive/` kèm index; chuyển việc còn mở sang `PLAN.md` | nhỏ | `check-m0`, `check-docs` |
| 4 | Rút mục opencode trong `AGENTS.md` (và bản global) còn luật; số đo sang `docs/opencode.md` | nhỏ | đọc lại |
| 5 | Gộp helper gate trong `flow-tools/common.rs` (mục C, "Cao") rồi tách `e2e::run`, `m0::check_registry` (mục D) | trung bình | `cargo clippy -p flow-tools -- -D warnings`, chạy lại các gate bị đụng |
| 5b | Cắt vòng `jobs`↔`runtime` (H.1: đổi codegen, golden) và vòng `api`↔`api_async` (H.2, bước 2) | trung bình | `golden --write`, `selfhost-cli`, `bootstrap-check`, `e2e`, chạy lại deslop-please: `module-cycle` = 0 |
| 6 | Xoá `spike/gui-actor` (và `spike/` khi M0 chốt); gộp `tools/wasm/*.mjs` | nhỏ | `game-check`, `gfx-check`, `wasm-check` |
| 7 | Rút lịch sử khỏi `specs/language.md` sang `CHANGELOG.md`; thay nhãn "Px.y/bước" trong comment bằng lý do; chốt thuật ngữ "snapshot" thay "seed" | trung bình, nhiều chữ | `check-docs`, `check-m0` |
| 8 | Phần trùng còn lại (mục C, "Trung bình"/"Thấp") | sửa khi chạm tới file | test của crate tương ứng |
| 9 | `trait Clock` cho `jobs`/drain (H.4 nhóm 3), cần chủ dự án duyệt | trung bình | test `jobs`/`runtime` không còn `sleep` |

**Giữ sạch về sau** (không thêm dependency vào repo, deslop chạy từ bản clone ngoài):

- Thêm `.deslop.json` ở gốc repo để lần chạy sau chỉ còn phát hiện thật:

  ```json
  {
    "ignore": ["docs/archive/**", "bench/**", "crates/flow-std/examples/**", "tests/golden-v3/**",
               "bootstrap/flowc/**", "compiler-v3/compiler/registry_data.flow", "ragnarokgame/**"],
    "disable": ["em-dash"],
    "together": [
      {"when": "registry/*.toml", "also": "docs/ai-guide.md", "message": "đổi API phải cập nhật ai-guide (AGENTS §11)"},
      {"when": "compiler-v3/compiler/codegen.flow", "also": "bootstrap/flowc/main.rs", "message": "codegen đổi thì xem có cần sinh lại snapshot không"}
    ]
  }
  ```

  `secret` không tắt toàn cục. Nếu muốn bỏ fixture, liệt kê đúng file test vào `ignore`.
- Trước khi commit một thay đổi lớn, chạy `node <deslop>/scripts/detect.js . --base=HEAD --worktree`. Chế độ diff
  không tốn gì khi thay đổi sạch, và bắt đúng loại hay gặp ở repo này (`stale-mention`, `missing-path`,
  `missing-companion`).
- Đừng biến nó thành gate bắt buộc trong `ci` khi chưa chạy vài lần với `.deslop.json`. Tỉ lệ báo nhầm hiện là ~40 %
  ở `missing-path`.
- Trên đây là các bước detector. Còn bước xác nhận bằng model nhỏ (`confirm.js`) có thể trỏ vào opencode: `DESLOP_SMALL_CMD='["opencode","run","{prompt}","-m","opencode-go/deepseek-v4.1-flash"]'`.
  Lượt này chưa thử bước đó.

## 5. Số liệu dùng trong tài liệu

| Số | Giá trị | Lệnh / nguồn |
|---|---|---|
| Phát hiện toàn repo | 113 (66 `missing-path`, 38 `duplicate-code`, 5 `secret`, 3 `complexity`, 1 `test-cannot-fail`), 965 file, 23 s | `detect.js . --scope=repo --worktree --json` |
| Phát hiện chế độ diff | 78 (60 `em-dash`, 10 `missing-path`, 4 `duplicate-code`, 2 `duplicate-line`, 2 `stale-mention`), 85 file, 23 s | `detect.js . --base=HEAD --worktree --json` |
| Lần nhắc `flow-compiler` | 76 trong 25 file | `rg -c flow-compiler -g '*.md' -g '*.rs' -g '*.flow' -g '*.toml'` |
| Hàm chết trong compiler Flow | 13 / 721 | script quét `fn` + `rg -w <tên>` |
| Lần nhắc "seed" trong code | 131 | `rg -c -w seed compiler-v3 crates -g '*.flow' -g '*.rs'` |
| Comment dạng tiến trình | ~58 | `rg "P[0-9]\.[0-9]\|B[0-9]\.[0-9]\|bước [0-9]\|astrareview\|claudereview" compiler-v3 crates` |
| Dòng có ngày trong `specs/language.md` | 36 / 688 (14 câu "trước 2026-…") | `rg -c '20[0-9]{2}-[01][0-9]-[0-3][0-9]'` |
| `docs/` | 26 file, 11 553 dòng | `wc -l docs/*.md` |
| deslop-please | 54 (43 `time-in-test`, 6 `field-leak`, 3 `wide-directory`, 2 `module-cycle`), 0,27–0,28 s/lần (3 lần) | `deslop-please.exe --json` ở gốc repo, v0.3.0 build bằng rustc 1.95.0 |
| Test chờ server bằng `sleep` cố định | 10 file, 250–350 ms mỗi file | `rg -n "thread::sleep" crates/flow-std/tests` |
| Complexity của Python, JS/TS | chưa đo | máy không có ruff; repo không có eslint config |

## 6. Đánh giá tài liệu này (rà lại 2026-12-21 14:00)

Đã kiểm lại các khẳng định chính trên cây hiện tại, HEAD `07a1d93` cộng thay đổi chưa commit.

**Đúng:**
- 14 hàm chết (mục B, thêm `outer_name`).
- Các đường dẫn chết ở README, `specs/types.md`, `registry/types.toml`, `specs/capabilities.md`.
- 54 phát hiện của deslop-please. Chạy lại vẫn 54.
- `ws_accept` chỉ có 3 nơi gọi: `http.rs`, `ws.rs`, test `ws_accept.rs`.
- `runtime::register_jobs` chỉ được gọi từ code sinh ra (codegen và golden).

**Sai, đã sửa ở trên:**
- `specs/grpc.md:70` và `specs/wasm.md:444` là việc **chưa làm** ghi trong bảng kế hoạch, không phải đường dẫn chết.
- Mục B thiếu một hàm.

**Điểm yếu của tài liệu:**
1. **Dài và trộn hai công cụ.** 357 dòng; mục đánh số lẫn chữ (0, 1, A–H, 5). Người đọc cần đi thẳng tới bảng
   việc. Vì vậy mục 7 dưới đây là **nguồn sự thật về việc phải làm**, còn các mục A–H giữ vai trò bằng chứng.
2. **Chưa tách việc "cần chủ dự án quyết" khỏi việc kỹ thuật thuần.** Các việc sau đổi quy ước hoặc xoá thứ
   người khác có thể đang dùng, nên **không** giao opencode và không tự làm:
   - xoá `spike/`;
   - đưa lịch sử khỏi spec sang `CHANGELOG.md`;
   - đổi thuật ngữ "seed";
   - `trait Clock`;
   - chuyển docs vào `docs/archive/`, vì `docs/20261217.md` và `docs/toiuu.md` đang được phiên khác sửa.
3. **Việc "seed" (131 chỗ) đắt mà lợi ít.** Phần lớn là tên biến hay tham số RNG. Chỉ đáng sửa chữ trong docs
   và doc comment, đã gộp vào S1 qua `bootstrap_check.rs` và `main.rs`.
4. **Gốc vấn đề ở mục B (thiếu cảnh báo hàm không dùng) quan trọng hơn chính 14 hàm.** Nếu không có cảnh báo
   `W` thì hàm chết sẽ lại quay về. Việc này nằm ở P1 của `docs/20261221.md`, không ở đợt dọn này.

## 7. Kế hoạch thực hiện (đợt 2026-12-21, điều phối opencode)

Cách chạy theo `AGENTS.md` mục "Điều phối opencode":
- Worktree `E:\work\oc-slop`, nhánh `oc/slop`, commit nền `4dab606`. Commit nền này = HEAD cộng mọi thay đổi chưa
  commit lúc 14:10.
- Prompt ở `E:\work\oc-logs\slop\S*.md`.
- Opencode chỉ sửa file. Người điều phối chạy gate, đọc diff, rồi áp patch vào cây chính.
- Việc nào cùng sửa một file thì chạy tuần tự: S2 và S7 cùng sửa `codegen.flow`.

| ID | Việc | Ai | File | Gate nhận | Trạng thái |
|---|---|---|---|---|---|
| S1 | Sửa 12 chỗ đường dẫn/tên chết ở docs sống và doc comment (mục A, E.3) | opencode | `README.md`, `specs/types.md`, `registry/types.toml`, `specs/capabilities.md`, `flow-tools/src/{main,golden,bootstrap_check}.rs`, `examples/Flow.toml`, `demos/pm-web/README.md` | `check-m0`, `check-docs`, `cargo build -p flow-tools` | **xong** (§8) |
| S2 | Xoá 14 hàm chết trong compiler Flow (mục B) | opencode, rồi điều phối sinh lại snapshot | `compiler-v3/**/*.flow`, `bootstrap/flowc/main.rs` | `selfhost-cli`, `suite`, `golden`, `bootstrap-check`, `checker-parity` | **xong** (§8) |
| S3 | Chuyển `ws_accept`/`sha1`/`base64` từ `api` sang `ws` (H.2 bước 1) | opencode | `flow-std/src/{api,ws,http}.rs`, `tests/ws_accept.rs`, `specs/websocket.md` | `cargo test -p flow-std --test ws_accept --test ws_server --test ws_upgrade --test api_ws`, deslop-please | **xong** (§8) |
| S4 | `ApiStats::record` (H.3) | opencode | `flow-core/src/obs.rs` | `cargo test -p flow-core`, deslop-please: `field-leak` = 0 | **xong** (§8) |
| S5 | Helper `common::wait_listening` thay `sleep` khởi động server ở 12 file test (H.4 nhóm 1) | opencode | `flow-std/tests/*.rs`, `tests/common/mod.rs` mới | `cargo test -p flow-std`, chạy 3 lần | **xong** (§8) |
| S7 | Cắt vòng `jobs`↔`runtime`: codegen gọi `flow_core::jobs::register` (H.1) | opencode, rồi điều phối sinh lại golden và snapshot | `flow-core/src/{jobs,jobs_wasm,runtime,runtime_wasm}.rs`, `codegen.flow` | `golden --write`, `selfhost-cli`, `e2e`, `bootstrap-check`, `cargo test -p flow-core`, deslop-please | **xong** (§8) |
| S8 | Rút mục opencode trong `AGENTS.md` còn luật; số đo sang `docs/opencode.md` (E.5) | Claude (file luật, không giao) | `AGENTS.md`, `docs/opencode.md` | `check-m0` | **xong**: `AGENTS.md` 117 → 84 dòng, `docs/opencode.md` mới |
| S9 | Gộp `gfx_check`/`game_check` và helper Chrome vào `common.rs` (C "Cao", 2 dòng đầu) | opencode, đợt 2 | `flow-tools/src/{gfx_check,game_check,wasm_check,selfhost_cli,common}.rs` | `game-check`, `gfx-check`, `wasm-check` (cần Chrome) | **xong** (§9) |
| S10 | Tách `e2e::run` theo loại ví dụ, cùng `run_example` (C, D) | opencode, đợt 2 | `flow-tools/src/e2e.rs` | `e2e`, `clippy` | **xong** (§9) |
| S11 | Tách kiểu dùng chung `api`/`api_async` (H.2 bước 2) | đợt 2, cần thiết kế chi tiết trước | `flow-std/src/api*.rs` | `cargo test -p flow-std`, `e2e` | **xong** (§9) |
| — | Xoá `spike/`, lịch sử spec sang `CHANGELOG.md`, `docs/archive/`, đổi "seed", `trait Clock`, `.deslop.json` | **chủ dự án quyết** | — | — | chờ duyệt |

## 8. Kết quả đợt 2026-12-21 (S1–S5, S7, S8)

**Đã áp vào cây chính.** Chưa commit.
- Trên cây chính đã chạy lại, tất cả PASS: `selfhost-cli`, `bootstrap-check`, `golden`, `suite` 74/74,
  `determinism`, `checker-parity`, `check-m0`, `check-docs`, test `flow-core`/`flow-std`, clippy, fmt, `e2e`.
  Log ở `E:\work\oc-logs\slop\gates2.txt`.
- `registry/types.toml` ở cây chính dùng CRLF nên được sửa tay, cùng nội dung với patch. Worktree `E:\work\oc-slop`, patch `E:\work\oc-slop-apply.patch`:
41 file, gồm snapshot và golden sinh lại.

| Việc | Opencode | Người điều phối sửa thêm |
|---|---|---|
| S1 docs/đường dẫn chết | 43 s, 5 bước, đúng 12/12 chỗ | — |
| S2 xoá 14 hàm chết | 79 s, 10 bước, 156 dòng `.flow` bỏ | sinh lại snapshot: 1 613 860 → **1 601 363 byte** (−12 497) |
| S3 `ws_accept` → `ws` | 59 s, 8 bước | — |
| S4 `ApiStats::record` | 19 s, 6 bước | bỏ `.clone()` trên `&'static str` (clippy `clone_on_copy`), `cargo fmt` |
| S5 `common::wait_listening` | 47 s, 4 bước; 12 file test | lần đầu bị `run.sh` dừng oan sau 12 s (model nhỏ 402, `docs/opencode.md` §4) → sửa `run.sh`, chạy lại |
| S7 cắt vòng `jobs`↔`runtime` | 71 s, 11 bước | `golden --write`: chỉ `tests/golden-v3/job.rs` đổi |

**Gate trên worktree** (i7-14700K, Windows 11, Rust 1.90.0; log `E:\work\oc-logs\slop\gates1.txt`), tất cả PASS:
- `selfhost-cli` (3 stage giống từng byte, 1 601 364 byte; 30/30 demo; 58/58 chương trình);
- `bootstrap-check` (fixed point từ snapshot mới);
- `golden` 16/16;
- `suite` 74/74;
- `determinism`;
- `checker-parity` 306/306;
- `check-m0`;
- `check-docs`;
- `e2e`;
- `cargo test -p flow-core`;
- `cargo test -p flow-std` **3 lần liên tiếp**;
- `cargo clippy -p flow-core -p flow-std -p flow-tools --all-targets -D warnings`;
- `cargo fmt --check`;
- `cargo check -p flow-core --target wasm32-unknown-unknown`.

**Chưa chạy:** `wasm-check`, `game-check`, `gfx-check`, `perf-check`, `check-packages`, `cargo test --workspace`.

**deslop-please sau đợt:** 54 → **38** phát hiện.
- `module-cycle` 2 → 1: còn `api`↔`api_async`, là việc S11.
- `field-leak` 6 → 0.
- `time-in-test` 43 → 34: 34 chỗ còn lại là nhóm 2–4 của H.4, cộng chính helper `wait_listening`, vốn phải
  thăm dò bằng đồng hồ.
- `wide-directory` 3 → 3.

**Token:**
- opencode (`opencode-go/deepseek-v4.1-flash`, 7 lần chạy kể cả lần S5 bị dừng oan, đọc từ `step_finish`):
  - input 209 844;
  - output 24 426;
  - reasoning 11 071;
  - cache_read 995 134;
  - 45 bước.
- Claude Opus 5.5 (phiên điều phối, từ 13:55, `usage` trong transcript, 53 lượt gọi):
  - input 110;
  - output 43 131;
  - cache_read 7 967 949;
  - cache_write 82 321.

**Còn lại:**
- **Đợt 2:** S9, S10, S11 (bảng §7).
- **Chờ chủ dự án quyết:** dòng cuối bảng §7.
- `.deslop-please.allow` nên tạo **sau** S11, để allow file chỉ còn nhóm "vốn đo thời gian".

## 9. Kết quả đợt 2 (2026-12-21 15:30–16:10: S9, S10, S11)

**Quét lại trước khi làm** (trên cây chính sau đợt 1):
- deslop-please: 38 phát hiện, như §8.
- agent-sh/deslop toàn repo: 104 (lần đầu 113).
  - Trong docs sống chỉ còn một lỗi thật: `README.md:302` hiển thị `docs/bootstrap-gaps.md` nhưng link trỏ tới
    `specs/`. Đã gộp vào S9.
  - Còn lại là file chưa track, câu lịch sử cố ý, việc chưa làm, hoặc báo nhầm (§F).

**Cách chạy:**
- Worktree `E:\work\oc-slop2`, nhánh `oc/slop2`, commit nền `6fcc8e4`.
- Model **`opencode-go/deepseek-v4.1-flash`** đặt tường minh bằng `OPENCODE_MODEL`. `run.sh` xác nhận
  `opencode[opencode-go/deepseek-v4.1-flash] → done` cho cả 3 việc, không lần nào phải chuyển model dự phòng.
- Prompt ở `E:\work\oc-logs\slop2\`. Ba việc không trùng file nên chạy song song.

| Việc | Opencode | Kết quả |
|---|---|---|
| S9 | 118 s, 19 bước | `common::tail` thay 7 bản chép (hai biến thể gộp thành một: trim, cắt theo ký tự, tiền tố "…"); `common::browser_demo_gate` thay thân trùng của `game_check`/`gfx_check`; sửa chữ ở `README.md:302` |
| S10 | 334 s, 16 bước | `e2e::run` tách thành 8 hàm `check_*`, cùng `Ctx`, `exec_or_record`, `build_example`. Chuỗi thông báo giữ nguyên nội dung (ghép `label: {e}`) |
| S11 | 43 s, 5 bước | Đảo phụ thuộc: `api_async` nhận `Dispatch` (`fn` pointer) và `(name, address)`, không còn `use crate::api`; `dispatch_all_async` thành private |

Người điều phối chỉ phải chạy thêm `cargo fmt` (một chỗ ở `perf.rs`).

**Gate trên worktree** (i7-14700K, Windows 11, Rust 1.90.0; log `E:\work\oc-logs\slop2\gates3.txt`), tất cả PASS:
- `cargo fmt --check` (sau khi format);
- `clippy -D warnings` cho `flow-core`, `flow-std`, `flow-tools`;
- `cargo test -p flow-tools` 28/28;
- `cargo test -p flow-std` 2 lần;
- `selfhost-cli`;
- `e2e`;
- **`game-check`** (Chrome: menu → play → hit → over → restart);
- **`gfx-check`** (2 khung khác 96,6 % byte);
- **`wasm-check`**;
- `check-m0`;
- `suite` 74/74.

**Đã áp vào cây chính:** 12 file. Trên cây chính đã chạy lại fmt, clippy, test `flow-tools`/`flow-std`, `e2e`,
`game-check`.

**Quét sau đợt 2:**
- deslop-please: 38 → **37**. `module-cycle` = **0**; còn 34 `time-in-test` (nhóm 2–4 của H.4) và 3 `wide-directory`.
- clippy `cognitive_complexity`: `e2e::run` (55) **hết**; còn `m0::check_registry` 51 và `package::run` 26.
- agent-sh/deslop `duplicate-code`:
  - **Hết 5 khối:** `gfx_check`↔`game_check`, 2 bản `tail`, 2/3 khối `e2e`.
  - **Còn 1 khối:** build + chạy lặp giữa `check_run_cases` và `check_stderr_cases` trong `e2e.rs`. Nếu cần, gom
    thành `run_example`.
  - Các mục "mới" trong báo cáo chỉ là dời số dòng, cộng với file vừa được track trong commit nền
    (`ragnarokgame/`, `mutate.rs`).

**Token:**
- opencode (`opencode-go/deepseek-v4.1-flash`, 3 lần chạy):
  - input 119 908;
  - output 20 767;
  - reasoning 38 220 (S10 chiếm 31 957);
  - cache_read 1 357 114;
  - 40 bước.
- Claude Opus 5.5 (điều phối, từ 15:30, 33 lượt gọi):
  - input 68;
  - output 24 879;
  - cache_read 7 356 987;
  - cache_write 231 338.

**Còn lại:**
- Tách `m0::check_registry` (51); đây là ứng viên đợt 3.
- `package::run` (26) chỉ vượt ngưỡng 1 điểm.
- Khối `run_example` trong `e2e`.
- Các việc chờ chủ dự án quyết (bảng §7).

## 10. Tự đánh giá và chốt phương án cho phần còn lại (2026-12-21 20:30)

Chủ dự án giao quyền chọn ("tự đánh giá và chọn phương án phù hợp nhất"). Tiêu chí chọn:
1. **Kiểm được bằng gate có sẵn.**
2. **Không đụng file đang có phiên khác sửa dở:** `specs/language.md`, `docs/toiuu.md`, `docs/20261217.md`,
   `CHANGELOG.md`, `crates/flow-tools/src/package.rs`, `crates/flow-cli/src/main.rs`.
3. **Lợi ích lớn hơn chi phí sửa và rủi ro lệch.**

| Việc còn mở | Chốt | Lý do |
|---|---|---|
| Tách `m0::check_registry` (51) | **Làm** (S12) | `check-m0` kiểm ngay; hàm lớn nhất còn lại |
| Khối build+chạy còn lặp trong `e2e` | **Làm** (S13) | `e2e` kiểm |
| `mutate`↔`build_parity`, `apidoc`↔`apitab`, trùng nội bộ `perf.rs`, `bootstrap_check.rs` | **Làm** (S14, S15) | Nhỏ; có gate (`mutate`, `check-build-parity`, `bootstrap-check`, `api-doc`/`emit-api-table`) |
| `percent_encode` `protobuf`↔`grpc`; trùng nội bộ `api_async` | **Làm** (S16) | Test `flow-std` (grpc_route, api_*) phủ |
| Đoạn "chạy một lượt job" lặp trong `jobs.rs` | **Làm** (S17) | Test `jobs` trong `flow-core` |
| `tools/wasm/*.mjs` chép khối Chrome/server | **Làm** (S18), chỉ phần giống hệt (tìm Chrome, MIME, server tĩnh) | `game-check`/`gfx-check` chạy `play.mjs`/`shot.mjs`. Phần CDP khác nhau giữa script nên giữ |
| Xoá `spike/` | **Chỉ xoá `spike/gui-actor`** (S19) | Đã chép thành `flow-std/src/gui_actor.rs`. `spike/async-core`, `spike/async-parallel` **giữ** vì `docs/perf.md` và ADR 0001 dẫn số đo và lệnh tái lập từ đó |
| Chuyển 10 ảnh chụp vào `docs/archive/` | **Không chuyển; thay bằng `docs/README.md`** (S19) | Tổng 133 lượt file dẫn tới các file này (đếm theo từng ảnh chụp, gồm code comment, specs, PLAN). 2 file đang được phiên khác sửa. Chỉ mục phân loại "sống / ảnh chụp" cho cùng lợi ích, không gãy link |
| Lịch sử trong `specs/language.md` sang `CHANGELOG.md` | **Hoãn → làm ở S21 (§12)** | Cả hai file đang được phiên khác sửa, chưa commit; làm bây giờ chắc chắn xung đột. Làm khi họ commit xong |
| Đổi thuật ngữ "seed" (131 chỗ) | **Không làm** | Phần lớn là tên biến/tham số (gồm `mutate --seed` RNG); đổi hàng loạt nhiều rủi ro, lợi ít. Chỗ gây hiểu sai (doc comment) đã sửa ở S1 |
| `trait Clock` cho `jobs`/drain | **Không làm** | Đổi interface `flow-core`; `specs/runtime.md` phải sửa trước. Test hiện ổn định; 10 chỗ `sleep` khởi động server (nguồn chập chờn thật) đã sửa ở S5 |
| Test đo song song bằng thời gian (H.4 nhóm 2) | **Giữ** | Chúng kiểm đúng tính chất "chạy song song"; thay bằng đếm đồng thời là đổi tiêu chí test (AGENTS §9) |
| `err()` trùng `pg.rs`↔`redis.rs` (6 dòng) | **Không làm** | Gom phải thêm API vào `flow-core`; không đáng |
| Trùng nội bộ `db_check.rs` | **Không làm** | Gate cần Postgres/Redis thật, máy dev không có ⇒ không kiểm được |
| `jobs_wasm.rs` chép kiểu của `jobs.rs` | **Giữ** | Cố ý: bản wasm chỉ giữ hình dạng kiểu để code sinh ra biên dịch được |
| Nhánh host/wasm lặp trong `flow-cli/src/main.rs`; `package::run` (26) | **`package::run` làm ở S22 (§12); `main.rs` vẫn không làm** | File đang được phiên khác sửa; `docs/20261217.md` đã có kế hoạch thu nhỏ shim |
| ~58 comment nhãn tiến trình | **Không làm hàng loạt** | Cần hiểu từng chỗ để viết lý do; sửa khi chạm file |
| `wide-directory` (gom thư mục `flow-tools/src`) | **Không làm** | Chỉ là dời file; chính deslop-please dặn không làm kiểu "mechanical move" |
| `.deslop.json`, `.deslop-please.allow` | **Làm** (người điều phối) | Cấu hình cho công cụ ngoài, không thêm dependency. Lần quét sau chỉ còn phát hiện mới/thật |

## 11. Kết quả đợt 3 (2026-12-21 20:26–20:50: S12–S20)

**Cách chạy:**
- Worktree `E:\work\oc-slop3`, nhánh `oc/slop3`, commit nền `c2862b3`.
- Model `opencode-go/deepseek-v4.1-flash` (đặt `OPENCODE_MODEL`). `run.sh` báo `→ done` cho cả 9 lần, không lần
  nào chuyển sang model dự phòng.
- 8 việc chạy thành 2 lượt × 4, vì các việc không trùng file. S20 phát sinh sau lượt quét lại.

| Việc | Opencode | Kết quả | Người điều phối sửa thêm |
|---|---|---|---|
| S12 tách `m0::check_registry` | 338 s, 13 bước | thành `check_module_file`, `check_api`, `check_api_params`, `check_api_returns`, `check_api_table`; hết cảnh báo complexity 51 | 1 lỗi biên dịch: `name` → `&name` (`m0.rs:626`); `cargo fmt` |
| S13 `e2e::build_and_run` | 33 s | hết khối build+chạy lặp | — |
| S14 `common::gate_setup`, `common::shown_path` | 23 s | `mutate`/`build_parity`, `apidoc`/`apitab` hết chép | — |
| S15 `perf::build_rust`, `bootstrap_check::cargo_build_bootstrap` | 40 s | trùng nội bộ hết | — |
| S16 `percent_encode` dùng chung; `read_body` → `read_body_bytes`; `within_deadline`/`abort_read` | 33 s | 3 khối `match timeout` còn 3 lệnh gọi ngắn | — |
| S17 `jobs::run_once` | 21 s | hết đoạn lặp | 1 lỗi biên dịch: `name: &str` → `&'static str` (vì `begin_trace` cần) |
| S18 `tools/wasm/cdp.mjs` (`findChrome`, `MIME`, `staticServer`, `listen`) | 44 s | `play`/`shot`/`perf3d` bỏ ~100 dòng chép; `dev.mjs` **cố ý giữ** (MIME riêng `.svg`, Chrome tuỳ chọn), có ghi chú | — |
| S19 xoá `spike/gui-actor`, sửa 2 chỗ dẫn; `docs/README.md` (chỉ mục sống / ảnh chụp) | 86 s | 4 file xoá; chỉ mục 29 dòng | xoá 2 thư mục rỗng còn sót |
| S20 `docs/borrow-check.md:3` trỏ crate đã xoá | ~20 s | → `compiler-v3/compiler/checker.flow` | — |

Hai lỗi biên dịch đều do opencode **không được build**: chúng sinh ra từ suy luận kiểu, không phải hiểu sai thiết kế.
Gate bắt được ngay.

**Gate trên worktree** (i7-14700K, Windows 11, Rust 1.90.0; log `E:\work\oc-logs\slop3\gates4.txt`), tất cả PASS:
- fmt (sau khi format), clippy `-D warnings`;
- test `flow-core`, `flow-std`, `flow-tools` 28/28;
- `selfhost-cli`, `bootstrap-check`;
- `check-m0`, `check-docs`;
- `api-doc` + `emit-api-table` (không đổi file sinh ra);
- `mutate --limit 12 --seed 1` (0 FAIL), `check-build-parity --no-build` (164);
- `e2e`, `game-check`, `gfx-check`, `wasm-check`;
- `perf --runs 1 --only hello_io` (chạy `build_rust` mới, build được cả Rust lẫn Flow).

**Trên cây chính** (log `gates5.txt`), tất cả PASS: fmt, clippy, test 3 crate, `check-m0`, `check-docs`, `mutate`,
`check-build-parity`, `e2e`, `game-check`, `gfx-check`, `wasm-check`.

**Cấu hình quét** (người điều phối):
- `.deslop.json`:
  - bỏ qua `dist/`, `bench/`, `ragnarokgame/`, file sinh tự động và 11 file ảnh chụp trong `docs/`;
  - tắt `em-dash`;
  - `together` nhắc cập nhật `docs/ai-guide.md` khi đổi `registry/*.toml`, và golden/snapshot khi đổi `codegen.flow`.
- `.deslop-please.allow`: chụp 37 nợ còn lại. Gồm 34 `time-in-test` (nhóm 2–4 H.4, đã chốt giữ ở §10) và 3
  `wide-directory`.
  - Dùng: `deslop-please --allow .deslop-please.allow` → `ok` (exit 0); phát hiện **mới** thì exit ≠ 0.
  - Sửa được một mục thì chạy lại `--update-allow .deslop-please.allow`.

**Số cuối ngày** (so với lần quét đầu lúc 05:20/05:55):

| Thước đo | Đầu | Cuối |
|---|---:|---:|
| deslop-please | 54 | 37 (đều nằm trong allow file; `module-cycle` 2 → 0, `field-leak` 6 → 0) |
| agent-sh/deslop toàn repo | 113 | 69 (có `.deslop.json`; `duplicate-code` 38 → 20, `complexity` 3 → 1) |
| clippy `cognitive_complexity` > 25 | 3 | 1 (`package::run` 26, cố ý không đụng; §10) |
| Hàm chết trong compiler Flow | 14 | 0 |

**Token đợt 3:**
- opencode (`opencode-go/deepseek-v4.1-flash`, 9 lần chạy):
  - input 222 160;
  - output 27 460;
  - reasoning 40 432 (S12 chiếm 35 981);
  - cache_read 1 284 557;
  - 60 bước.
- Claude Opus 5.5 (điều phối, từ 20:26, 41 lượt gọi):
  - input 84;
  - output 32 876;
  - cache_read 11 878 154;
  - cache_write 300 051.

**Còn lại** (đều đã chốt ở §10, không phải việc bỏ sót):
- Lịch sử trong spec → `CHANGELOG.md`: làm khi các phiên khác commit `specs/language.md`/`CHANGELOG.md`.
- `package::run` và nhánh host/wasm lặp trong `flow-cli/main.rs`: thuộc vùng phiên khác đang sửa.

## 12. Kết quả đợt 4 (2026-12-21 22:00–22:30: S21, S22)

Lý do làm lại hai việc §10 đã hoãn: các file "phiên khác đang sửa" đứng yên từ 2026-12-16 đến 12-21 03:03
(`stat`, đo lúc 22:00). Patch áp vào cây chính sau khi kiểm từng file không lệch so với commit nền.
`flow-cli/src/main.rs` vẫn không đụng vì `docs/20261217.md` có kế hoạch thu nhỏ shim riêng.

Worktree `E:\work\oc-slop4`, nhánh `oc/slop4`, commit nền `e33c00b`. Model `opencode-go/deepseek-v4.1-flash`,
2 việc chạy song song (khác file), cả hai `→ done`, không chuyển model dự phòng.

| Việc | Opencode | Kết quả | Người điều phối sửa thêm |
|---|---|---|---|
| S21 lịch sử spec → `CHANGELOG.md` | ~310 s, 25 bước | `specs/language.md` bỏ 29 cụm "trước 2026-12-xx"/"trước đây" và nhãn ngày ở tiêu đề (46 511 → 43 576 byte); `CHANGELOG.md` thêm mục "Lịch sử luật checker" 37 dòng, xếp theo ngày, ghi số mục spec | Đối chiếu từng dòng với spec cũ (không bịa); viết lại câu mở đầu cho đúng cả dòng "ra đời" |
| S22 tách `package::run` (26) | ~25 s, 4 bước | `struct Copier` (`file`/`tree`) thay bộ ba `copied`/`bytes`/`problems`; `run` gọi `preflight`, `prepare_dest`, `copy_crates`, `copy_trees`, `copy_lock_and_files`, `write_package_md`, `copy_binary`, `write_workspace_manifest` theo đúng thứ tự cũ | `rustfmt` một dòng |

**Gate trên cây chính** (i7-14700K, Windows 11, Rust 1.90.0), tất cả PASS: `cargo fmt --check`,
`cargo clippy -p flow-tools --all-targets -D warnings`, test `flow-tools` 28/28, `check-m0`, `check-docs`.

**Kiểm hành vi `package`:** `FLOW_SKIP_SUITE=1 cargo run -p flow-tools -- package --out <tmp> --skip-build` chạy trước
và sau refactor, so danh sách tệp + kích thước: cả hai 586 tệp, 10.1 MB; khác duy nhất `specs/language.md`
(do S21).

**Số sau đợt 4:**

| Thước đo | Sau đợt 3 | Sau đợt 4 |
|---|---:|---:|
| deslop-please (`--allow .deslop-please.allow`) | `ok` | `ok` |
| agent-sh/deslop toàn repo | 69 | 68 (`complexity` 1 → 0; còn `missing-path` 42, `duplicate-code` 20, `secret` 5, `test-cannot-fail` 1) |
| Cụm "trước 2026-12-xx"/"trước đây" trong `specs/language.md` (`grep -o "trước 20\|Trước 20\|rước đây" \| wc -l`) | 29 | 0 |

**Token đợt 4:**
- opencode (`opencode-go/deepseek-v4.1-flash`, 2 lần chạy): input 88 569; output 18 074; reasoning 40 031
  (S21 chiếm 36 803); cache_read 1 641 472; 29 bước.
- Claude Opus 5.5 (điều phối, từ 22:00, 32 lượt gọi): input 64; output 16 850; cache_read 3 220 888;
  cache_write 95 912.

**Còn lại:** chỉ các mục §10 chốt "không làm"/"giữ". Không còn việc hoãn.

