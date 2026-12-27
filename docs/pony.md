# Rà "ponytail" — code nào không cần tồn tại (2026-12-21)

Ảnh chụp một lần rà. Câu hỏi duy nhất: **cái gì xoá được, gộp được, hoặc không cần viết**.
Không bàn style, không bàn lỗi logic (đã có `docs/slop.md`, `docs/20261216.md`).

## Cách rà

Thang ponytail, dừng ở bậc đầu tiên đúng:

1. Có cần tồn tại không?
2. Repo đã có sẵn chưa?
3. Thư viện chuẩn có làm được không?
4. Nền tảng có tính năng sẵn không?
5. Dependency đã cài có làm được không?
6. Một dòng có đủ không?
7. Chỉ khi cả sáu đều không thì mới viết code tối thiểu.

**Phạm vi:**
- Cây làm việc lúc 22:20 ngày 2026-12-21, HEAD `07a1d93` cộng các thay đổi chưa commit.
- Rà `crates/`, `compiler-v3/`, `tools/`, các thư mục phụ (`bench/`, `checks/`, `templates/`, `packages/`) và `docs/`.
- Lệnh dùng: `git ls-files … | wc -l`, `wc -l`, `grep -rn` (trích dẫn ở từng mục).
- Chưa chạy gate nào cho các đề xuất dưới đây: đây là lời khuyên, chưa sửa code.

**Kích thước** (dòng, gồm file chưa commit, bỏ `target/`):

| Vùng | File | Dòng |
|---|---:|---:|
| `crates/flow-std` | 61 | 16 298 |
| `crates/flow-tools` | 33 | 10 618 |
| `crates/flow-core` | 31 | 6 630 |
| `crates/flow-cli` | 6 | 3 202 |
| `compiler-v3` | 37 | 19 824 |
| `bootstrap` (snapshot sinh ra) | 3 | 22 597 |
| `docs` | 30 | 12 413 |

## Kết luận ngắn

Code runtime và compiler gọn. Phần thừa nằm ở **ba chỗ**:
- **Giàn giáo của việc đã xong:** cờ rollout `arc-strings`, gate `selfhost` thời V2, `gui_actor` chưa nối.
- **Hai đường làm cùng một việc:** crate `flow-cli` chuyển tiếp sang `flowc`; 7 chỗ tự đọc `registry/`.
- **Vài dòng code chết** được giữ sống bằng `#[allow(dead_code)]`.

Làm hết mục P1–P5: bớt khoảng **1 000 dòng** Rust, không đổi hành vi. P6 (bỏ `flow-cli`) bớt thêm
~3 100 dòng nhưng cần chủ dự án quyết.

Phần bổ sung (P8–P12) lấy từ các công cụ quét. Việc **gấp nhất toàn file** là P8: `serde_json`
1.0.154 có advisory tràn stack khi parse JSON không tin cậy. Phiên bản này bị ghim cả trong
`crates/runtime.lock`, tức mọi chương trình Flow build ra đều dính.

## Đề xuất (xếp theo lợi / chi phí)

### P1. Bỏ cờ rollout `arc-strings`: `FlowString` luôn là `Arc<str>`

**Bậc thang:** 1, không cần tồn tại nữa.

**Bằng chứng:**
- Commit `07a1d93` đã chốt "Flow string = FlowString (Arc<String>) mặc định".
- Codegen luôn bật cờ: `compiler-v3/cli/main.flow` gọi `feature_add(out, "arc-strings")` ở 4 chỗ (dòng 283, 303, 327, 354).
- `crates/flow-core/src/flow_string.rs` (206 dòng) gần như toàn là nhánh `#[cfg(not(feature = "arc-strings"))]`: alias `String` và bản `ToRust`/`ToFlow` thứ hai.
- `cfg` theo cờ này: 28 chỗ ở `flow_string.rs`, 1 ở `lib.rs`, 2 ở `flow-std/src/json.rs`.

**Hại thật:** `crates/flow-core/Cargo.toml` để `default = []`. Vì vậy `cargo test -p flow-core` và
`cargo test -p flow-std` mặc định chạy nhánh `String`, **nhánh mà chương trình sinh ra không bao giờ
dùng**. Test xanh nhưng không kiểm đường chạy thật.

**Làm:**
1. `flow_string.rs` chỉ còn `pub use crate::flow_string_arc::*;` (hoặc gộp hẳn `flow_string_arc.rs` vào).
2. Xoá `arc-strings` khỏi `[features]` của `flow-core` và `flow-std`.
3. Xoá các `#[cfg(feature = "arc-strings")]` trong `json.rs` và `lib.rs`.
4. Xoá 4 lời gọi `feature_add(out, "arc-strings")` trong `main.flow`, rồi sinh lại snapshot `bootstrap/flowc/` (`docs/bootstrap.md`).

**Kiểm:**
- test `flow-core`, `flow-std`;
- `golden`, `selfhost-cli`, `bootstrap-check`, `e2e`, `wasm-check`.

**Bớt:** ~200 dòng, 1 feature, 31 `cfg`.

### P2. Xoá code chết đang được `allow(dead_code)` che

**Bậc thang:** 1.

| Chỗ | Là gì | Làm |
|---|---|---|
| `crates/flow-tools/src/perf.rs:599` | `fn unused(_: PathBuf) {}`, hàm rỗng chỉ để import `PathBuf` khỏi bị cảnh báo | xoá hàm; bỏ `PathBuf` khỏi `use` nếu không còn dùng |
| `crates/flow-std/src/fs.rs:338` | `fn absolute`, không ai gọi | xoá |
| `crates/flow-tools/src/determinism.rs:84` | `pub fn programs()`, "dùng cho test/tài liệu" nhưng không ai gọi | xoá |
| `crates/flow-std/src/gui.rs:481` | trường `kind: u8`, "GUI-3 dùng để…" (việc tương lai) | xoá; thêm lại khi làm GUI-3 |

**Kiểm:** `cargo clippy --workspace -- -D warnings`, test `flow-std`, `flow-tools`.

### P3. Gate `selfhost` là bản cũ của `selfhost-cli`

**Bậc thang:** 2, repo đã có.

**Bằng chứng:**
- `crates/flow-tools/src/selfhost.rs` (402 dòng) có doc mở đầu "seed Rust → flowc-v2 → stage2 → stage3". V2 đã xoá từ 2026-12-06.
- Nó dựng cùng chuỗi seed → stage1 → stage2 → stage3 trên `compiler-v3/cli/main.flow` như `selfhost_cli.rs`.
- Nó thêm một so sánh: golden của stage2 với stage1. `selfhost-cli` đã kiểm Rust của ba stage giống từng byte, còn `golden` kiểm output so với golden, nên phần thêm này đã có người làm.
- `ci.rs` không gọi `selfhost`, chỉ gọi `selfhost-cli`.

**Làm:**
1. Xoá `selfhost.rs` và `Cmd::Selfhost`.
2. Xoá dòng `flow-tools selfhost` trong `AGENTS.md` và README nếu có.

**Kiểm:** `selfhost-cli`, `golden`.

**Bớt:** 402 dòng, 1 gate trùng.

### P4. Một hàm đọc `registry/` cho cả `flow-tools`

**Bậc thang:** 2.

**Bằng chứng:**
- `grep -rn 'join("registry")' crates/flow-tools/src` cho 7 chỗ tự `read_dir` rồi parse `[[api]]`: `apidoc.rs:12`, `apitab.rs:17`, `coverage.rs:25`, `m0.rs:89`, `m0.rs:120`, `package.rs:356`, `registry_data.rs:17`.
- `registry_data::all_apis(root) -> Vec<(String, toml::Value)>` đã làm đúng việc này.

**Hại thật:**
- Vòng đọc file nào cũng nuốt lỗi.
- `read_to_string(...).unwrap_or_default()` trên `types.toml`/`rules.toml` (`registry_data.rs:118,293`, `m0.rs:439`) biến "thiếu file" thành "registry rỗng". Đây đúng chỗ `AGENTS.md` §6 cấm ("không nuốt lỗi im lặng").

**Làm:**
1. Chuyển `all_apis` sang `common.rs`, trả `Result`.
2. 6 chỗ còn lại gọi nó.
3. Thiếu `types.toml`/`rules.toml` thì báo FAIL.

**Kiểm:** `check-m0`, `api-doc`, `emit-api-table`, `emit-registry` (file sinh ra không đổi), `check-examples`, `package`.

**Bớt:** ~100 dòng; hết một lớp lỗi im lặng.

### P5. `gui_actor` chưa nối vào đâu

**Trạng thái (2026-12-22):** đã xoá ở đợt 5.

**Bậc thang:** 1.

**Bằng chứng:**
- `crates/flow-std/src/gui_actor.rs` (301 dòng) mở đầu bằng `#![allow(dead_code)]`.
- Không API nào trong `registry/` trỏ tới nó; chỉ `crates/flow-std/tests/gui_actor.rs` dùng.
- Việc nối vẫn là mục chưa làm: `docs/async-core-progress.md:300`, "M3b: nối `gui.*` sang `gui_actor`".

**Hai đường:**
- (a) **Xoá** module và test. Bằng chứng PoC đã ghi ở `docs/async-core-progress.md` §M0b; code còn trong git history. Thêm lại khi làm M3b.
- (b) Làm M3b ngay.

Đừng giữ trạng thái giữa: 301 dòng được build và test nhưng không chương trình Flow nào chạm tới.

**Khuyên:** (a), trừ khi M3b nằm trong kế hoạch gần.

**Kiểm:**
- test `flow-std --features gui,async`;
- sửa dòng `gui_actor` trong `specs/robustness.md:45` (bảng ngoại lệ panic).

### P6. Crate `flow-cli` chỉ còn là shim, và gói phát hành không có nó

**Bậc thang:** 2. **Chủ dự án quyết**, vì đụng nhiều module.

**Bằng chứng:**
- `crates/flow-cli/src/main.rs` (874 dòng): `check`, `emit`, `build`, `inspect`, `diff`, `ai`, `fmt` đều gọi `require_flowc()` / `flowc_binary()` rồi chuyển tiếp.
- `flowc` (`compiler-v3/cli/main.flow`) tự xử lý mọi lệnh này, kể cả `api` (dòng 1896).
- Phần duy nhất chỉ `flow-cli` có: `toolchain.rs` (452 dòng), tự tìm/cài `cargo` theo `specs/toolchain.md` §1. `main.flow:13` ghi rõ "Còn thiếu (giữ ở flow-cli Rust): tự tải toolchain".
- Nhưng `package.rs` (`copy_binary`) ship **`flowc3` làm `flow.exe`**, không ship `flow-cli`. Tức là tính năng tự cài toolchain mà `specs/toolchain.md` hứa **không tới tay người dùng gói**.
- `flow-cli/src/registry.rs` (223 dòng) là bộ parse registry thứ hai, trùng `registry_data.flow` của `flowc`.
- Test `crates/flow-cli/tests/cli.rs` (1 586 dòng) kiểm qua lớp chuyển tiếp này.

**Hai đường:**
- (a) Port `toolchain` sang Flow trong `flowc`. Phần lõi là `process.run` + checksum; registry đã có `process.*`/`fs.*`.
  Sau đó xoá `flow-cli`, trỏ `flow_bin` của `flow-tools` và test CLI sang `flowc3`.
  Bớt ~3 100 dòng Rust; spec toolchain thành sự thật cho người dùng gói.
- (b) Nếu không muốn port: sửa `specs/toolchain.md` thành "cần `cargo` có sẵn hoặc `FLOW_TOOLCHAIN`" và xoá `toolchain.rs`. `flow-cli` vẫn còn nhưng chỉ là shim.

Khuyên **(a)**, theo kế hoạch "thu nhỏ shim" đã có ở `docs/20261217.md` (B4).

**Kiểm:** `e2e`, `selfhost-cli`, `check-docs`, `package` + chạy `flow.exe build` trên máy không có `cargo` trong PATH.

### P7. Vặt (mỗi mục < 10 dòng)

- `.gitignore` còn dòng `compiler-src/target/` và chú thích "Output của compiler V2 (build/main.rs)". V2 đã xoá. Bỏ dòng `compiler-src/`, sửa chú thích.
- `docs/v2-m5-port-plan.md` (69 dòng) là kế hoạch port sang compiler V2, nay đã xoá.
  - Có 5 file dẫn tới nó: `README.md`, `docs/README.md` và 3 ảnh chụp.
  - Xoá file và 2 link sống; ảnh chụp giữ nguyên, vì chúng đã ghi "đường dẫn có thể chết".

## Bổ sung: quét bằng công cụ vừa cài (2026-12-21 23:00)

Chạy trên cây làm việc. Máy i7-14700K, Windows 11, có mạng (safe-anything tra OSV.dev).

| Công cụ | Lệnh | Kết quả thô |
|---|---|---|
| safe-anything 1.2.1 | `safe-anything . --json` | 1 093 file, 758 package: 4 HIGH `secret.url-credentials`, 8 MEDIUM `dependency.known-vulnerability`; 2,4 s |
| rust-anything 6.3.0 | `rust-anything analyze . -o plan.md` (chỉ đọc) | 1 609 dòng JS trong 2 unit (`compiler-v3/cli/web/`, `tools/wasm/`), cả hai "caution", 0 test |
| SkillSpector 2.14.0 | `skillspector scan <AGENTS.md + tools/opencode> --no-llm` | điểm 0, không phát hiện |
| clippy | `cargo clippy -p flow-std -p flow-core --lib -- -W clippy::indexing_slicing` | 148 chỗ index có thể panic (`math.rs` 73, `ws.rs` 35, `web.rs` 15, `grants.rs` 12…) |
| skill `security-audit` (Cloudflare) | chỉ dùng chế độ hướng dẫn: đối chiếu `AGENTS.md` §5–6 với code | — |

**Không chạy:**
- Audit đầy đủ của `security-audit`: theo README mất 18–40 phút với nhiều sub-agent. Chạy khi chủ dự án yêu cầu.
- `/review` của gstack: skill này cần một diff, mà cây đang trộn việc của nhiều phiên.

### P8. Nâng `serde_json` 1.0.154 → 1.0.157 (có lỗ hổng thật)

**Trạng thái (2026-12-22):** đã làm ở đợt 5.

**Bậc thang:** không áp dụng. Đây là sửa lỗ hổng, thuộc mục "không được lười" của ponytail.

**Bằng chứng:**
- safe-anything báo 3 advisory cho `serde_json 1.0.154`. Nặng nhất là **RUSTSEC-2026-0650: phân tích `Value` từ dữ liệu không tin cậy có thể tràn stack.**
- `json.parse` của Flow gọi thẳng `serde_json::from_str` (`crates/flow-std/src/json.rs:12`) trên dữ liệu người dùng: body HTTP, file, WebSocket.
- Một payload lồng sâu có thể làm sập chương trình Flow thay vì trả `E4005`.
- Phiên bản bị ghim ở 4 nơi:
  - `Cargo.lock`;
  - `crates/runtime.lock` (khoá dependency giao cho mọi chương trình người dùng build ra);
  - `bootstrap/flowc/Cargo.lock`;
  - `bench/perf/rust/Cargo.lock`.
- Chưa tái hiện tràn stack trên máy này: con số mức độ ở trên lấy từ advisory, chưa đo.

**Làm:**
1. `cargo update -p serde_json --precise 1.0.157` (cần mạng). Không phải thêm dependency mới, nên không vướng luật §3.
2. Chạy `flow-tools runtime-lock` (sinh lại `crates/runtime.lock`) và `flow-tools notices`.
3. Nâng bản trong `bootstrap/flowc/Cargo.lock` cùng lúc sinh lại snapshot.
4. Thêm một test vào `flow-std`: `json.parse` với 100 000 dấu `[` phải trả `Err`, không được panic hay tràn stack.

**Kiểm:** `runtime-lock --check`, `notices --check`, test `flow-std`, `e2e`, `bootstrap-check`.

### P9. Máy quét không đọc `crates/runtime.lock`

**Bậc thang:** 5, dùng công cụ đã có.

**Bằng chứng:** safe-anything chỉ nhận file tên `Cargo.lock`. `crates/runtime.lock` (danh sách dependency của mọi chương trình người dùng build ra) **không được quét**. P8 phải tra tay mới thấy file này cũng dính.

**Làm:** chạy safe-anything trên một bản chép của `crates/runtime.lock` đặt tên `Cargo.lock` (vài dòng script), hoặc so phiên bản trực tiếp với `Cargo.lock` của workspace. Không viết bộ quét riêng.

### P10. Báo nhầm: ghi lý do để lần quét sau sạch

Các phát hiện sau đã đọc tận nơi, đều không phải lỗi:

| Phát hiện | Vì sao không phải lỗi | Làm |
|---|---|---|
| 4 × `secret.url-credentials` (`pg.rs:1545,1848`, `redis.rs:638,649`) | Nằm trong `#[cfg(test)]` (bắt đầu ở `pg.rs:1528`, `redis.rs:631`); connection string giả để test hàm parse | Thêm `// safe-anything:ignore secret.url-credentials` ngay trên 4 dòng đó |
| `chrono` "không còn bảo trì" (RUSTSEC-2026-0543) | Chỉ dùng ở `time.rs` (62 dòng, `strftime`) và `schedule.rs`; `croner` cũng cần nó nên chưa bỏ được | Giữ; xem lại khi `croner` bỏ `chrono` |
| `paste`, `ttf-parser` "không còn bảo trì" | Dependency bắc cầu, không có lỗ hổng, chỉ là cảnh báo ngừng bảo trì | Giữ |
| 35 chỗ index trong `ws.rs` | `decode` (`ws.rs:37-86`) kiểm `input.len()` trước mọi lần index, kể cả độ dài 64-bit và `max_payload`. An toàn, nhưng chỉ chứng minh được bằng đọc tay | Tuỳ chọn: đổi sang `input.get(..)` để clippy tự xác nhận |

### P11. Không chuyển phần JS sang Rust

**Bậc thang:** 1.

rust-anything xếp cả hai unit JS ở mức "caution", điểm sẵn sàng 35 và 18:
- `compiler-v3/cli/web/thread-glue.js` (925 dòng) là keo nối luồng wasm chạy **trong trình duyệt**, nên bắt buộc phải là JS.
- `tools/wasm/*.mjs` là script dev chạy Chrome qua giao thức CDP, chỉ phục vụ gate, không nằm trên đường nóng.

Chuyển sang Rust chỉ thêm code mà không bớt rủi ro. Cả hai đều 0 test riêng; chúng đã được `wasm-check`, `game-check` và `gfx-check` phủ gián tiếp, nên không cần thêm test riêng.

### P12. `index` có thể panic trong `math.rs`

**Bằng chứng:** 73 trên 148 cảnh báo `indexing_slicing` nằm ở `crates/flow-core/src/math.rs`.

**Làm:**
1. Trước khi sửa: đọc xem index đến từ hằng số nội bộ (an toàn) hay từ đối số của chương trình Flow.
2. Nếu từ đối số: kiểm biên một lần ở đầu hàm.
3. Ghi kết quả vào `specs/robustness.md` §4, giống cách đã làm cho `json.rs`/`grants.rs`.

**Chưa kết luận:** lần rà này chưa đọc từng chỗ trong 73 chỗ.

### Góc nhìn `codebase-design` (mattpocock): khẳng định P6

Theo cách đo "module sâu", tức giao diện nhỏ mà che được nhiều việc, `flow-cli` là module **nông**:
- mỗi lệnh của nó là một hàm chuyển tiếp sang `flowc`, có cùng cờ và cùng đầu ra;
- tức giao diện to bằng phần cài đặt.

Phần sâu duy nhất là `toolchain.rs`. Kết luận trùng P6: chuyển phần sâu đó vào `flowc`, bỏ lớp nông.

## Security audit đầy đủ (2026-12-22): chặn tràn stack và lỗ capability

Mục tiêu do chủ dự án đặt: chương trình đã qua `flow check` không được tràn stack, panic trên dữ
liệu ngoài, hay vượt capability. Checker (gồm borrow checker) phải ép được những luật đó.

### Cách chạy

- **Công cụ:** skill `security-audit` (cloudflare), chế độ unit review.
  - Người điều phối là Claude Sonnet 5.5 (`claude -p`).
  - Người rà là opencode `opencode-go/deepseek-v4.1-flash`, effort high, 4 phiên song song, khoảng 48 phiên.
  - Commit `07a1d938`, cây làm việc có thay đổi chưa commit. Máy: Windows 11 Pro for Workstations.
- **Kết quả nằm ngoài repo:** `E:\work\audit-flow\run-1\FINAL-REPORT.md` (40 phát hiện) và
  `report/findings.json` (SARIF ở `report/audit.sarif`).
- **Các bước đã chạy:** unit review 15/15 unit, kiểm lần hai, cross-unit vòng 1, entry-point,
  history lens, variant search (10 trên 24 ứng viên), chain step.
- **Phần `.flow` của compiler:** planner coi `*.flow` là "không phải code". Bốn phiên rà riêng ở chế độ guidance
  (lexer/parser, checker, codegen/IR, load/manifest/CLI), kết quả ở `compiler/replies/`.
  Phần này **không** qua kiểm lần hai. Các khẳng định quan trọng nhất đã được kiểm lại bằng PoC ở mục S3.
- **Chỗ chưa phủ:**
  - Dependency check (OSV) **không chạy**: `scan-deps.cjs` dừng vì
    `spike/gui-actor/Cargo.toml` được git theo dõi nhưng không có trên đĩa. Lỗ serde_json vẫn ở P8.
  - Bỏ khỏi phạm vi: `bench`, `spike`, `ragnarokgame`, `demos`, `tools/matrix`, `tools/wasm`,
    `crates/flow-tools`, `manual-test`.
  - Không chạy: cross-unit vòng 2 (6 mục còn treo), lifecycle pass.
- **Token:** chưa đo (run-agents không ghi `step_finish` theo định dạng mà `sum-tokens.py` đọc được).
- Mức nghiêm trọng là do model chấm. Đọc code ở dòng được trích trước khi sửa.

### Kết luận ngắn

1. **Tràn stack chưa bị chặn ở đâu cả.** Đệ quy không đáy qua `flow check` sạch và chết bằng
   `thread 'main' has overflowed its stack` (PoC S1). Parser, checker và codegen cũng đệ quy không giới hạn
   độ sâu, nên nguồn độc có thể làm sập chính compiler.
2. **Checker có ba lỗ capability đã tái hiện được** (S3). Một lỗ cho quyền đọc mọi file mà spec
   không cho phép: `"fs.read" = true`.
3. **Runtime kiểm scope theo chuỗi** nên symlink vượt được. Lỗi này đã ghi ở `specs/capabilities.md` §1.
   Ngoài ra `fs.mkdir` và `vision.find` hoàn toàn không gọi `require()`.
4. **Phục vụ nhiều service trên một process đang trộn route** giữa các service (Host header, WS, gRPC).
5. **Nhiều chỗ đọc dữ liệu ngoài không giới hạn kích thước:** HTTP body, WS buffer, stdout của process,
   worker HTTP bị client chậm giữ.

### S1. Tràn stack: hiện trạng và hướng chặn

**Trạng thái (2026-12-22):** đệ quy runtime chặn bằng `E4005` ở đợt 5 (xem "Đã sửa"); parser chặn ở đợt 2.

**PoC (đã chạy 2026-12-22, `target/selfhost-cli/flowc3.exe`):**

```text
fn f(n: int) -> int {
    return f(n + 1)
}
print(str(f(0)))
```

- `flowc3 check` trả `ok`.
- `flowc3 run` in `thread 'main' has overflowed its stack` rồi `E4001: chương trình thoát với mã -1073741571`
  (0xC00000FD, STATUS_STACK_OVERFLOW).
- Rust không bắt được tràn stack: process chết hẳn, `panic=unwind` không giúp gì.
- Stack lớn 32 MB (`runtime.rs:962-969`) chỉ đẩy ngưỡng đi xa hơn.

| Nơi tràn | Bằng chứng | Hướng sửa |
|---|---|---|
| Chương trình Flow đệ quy | PoC trên; `specs/language.md:20` cho đệ quy tự do | Quyết định ngôn ngữ, **sửa spec trước**. Hai lựa chọn: (a) checker dựng đồ thị gọi ở `check_fns` (`checker.flow:4312`); chu trình phải có chú thích độ sâu, codegen sinh bộ đếm và trả `E4005` khi vượt. (b) Luôn sinh bộ đếm độ sâu cho hàm nằm trên chu trình, không cần chú thích. Khuyên (b): AI viết code không phải nhớ thêm cú pháp |
| Compiler: parser | `parser.flow` `parse_expr`/`parse_ty`/`parse_stmt`/`place_walk` không đếm độ sâu (c1) | Thêm `depth` vào `Ctx`, trần 256, quá thì `E1001`. Viết `place_walk` thành vòng lặp |
| Compiler: checker, codegen, IR | `check_expr`/`check_field`/`parse_ty` (`checker.flow:365, 1746, 2074`), `codegen.flow:766` (c2, c3) | Parser đã chặn độ sâu thì các tầng sau an toàn. Không cần sửa từng hàm |
| `json.set` | Đệ quy và deep-clone mỗi đoạn path, không trần độ sâu (`json.rs:247`, #27) | Trần độ sâu path; viết lặp |
| `serde_json` | RUSTSEC-2026-0650 | Xem P8 |

**Test cần có:** một test cho mỗi dòng. Ví dụ nguồn có 100 000 dấu `(` phải ra `E1001` chứ không
làm sập `flowc`. Chương trình đệ quy không đáy phải ra `E4005` chứ không tràn stack.

### S2. Panic trên dữ liệu ngoài

**PoC:** `let xs = [1, 2]`, `let i = 5`, `xs[i]`.
- `flow check` sạch.
- Khi chạy ra `E4001: index out of bounds: the len is 2 but the index is 5 (dòng 3)`. Runtime có bắt panic và có số dòng, nhưng chương trình vẫn dừng.

Theo c2, c3 và c4, codegen phát `a + b`, `a / b` và `v[i]` của Rust trần. Vậy chia cho 0, `i64::MIN / -1`
và tràn số trong bản debug đều panic. Bản `--min-size` dùng `panic=abort`, nên panic là chết hẳn
(`cli/main.flow:370`).

Hướng sửa:
- Codegen phát `checked_*` và `.get(i)` trả `E4005` có số dòng, tức `result` thay cho panic.
- Checker từ chối hằng chia cho 0 và chỉ số âm.
- Đây là đổi hành vi ngôn ngữ, nên sửa `specs/language.md` trước.

Panic khác trong runtime (audit, đã kiểm lần hai):

| # | Chỗ | Việc |
|---|---|---|
| 8 | `crates/flow-core/src/time.rs:12` | `time.format` với chuỗi strftime sai có thể panic. chrono `Display` trả `fmt::Error` và `to_string()` panic. Kiểm lần hai: chưa rõ. Sửa: dùng `write!` vào `String`, lỗi thì trả `E4005` |
| 40, 11 | `vision.rs:352` | `x + w` tràn số làm kiểm biên vùng ảnh sai rồi panic. Panic đó còn để lại trace root, `NOTES` và bộ đếm span trên worker HTTP dùng chung (`obs.rs:329`). Sửa: `checked_add`; `end_trace` trong guard `Drop` |
| 24 | `flow-core/src/parallel.rs:25` | Phần tử panic thì `Gate` không trả permit, làm worker gọi bị treo. Sửa: permit là guard `Drop` |
| 30 | `protobuf.rs:172` | `(key >> 3) as u32` cắt tag, nhận field number sai chuẩn. Sửa: từ chối field 0 hoặc lớn hơn 2^29-1 |

### S3. Capability: lỗ ở checker (đã dựng PoC)

PoC nằm ở scratchpad phiên này, mỗi PoC là một `Flow.toml` cộng `main.flow` gọi `fs.read_text("a.txt")`:

| PoC | `[permissions]` / mã | `flow check` | Chạy | Kết luận |
|---|---|---|---|---|
| p0 | (không có) | `E3001` | — | Đúng |
| p1 | `"fs.read" = []` | **ok** | `E3002 … ngoài scope` | Spec nói "danh sách rỗng = không cấp gì". Checker `grants_map` (`checker.flow:846-865`) đọc lại TOML thô và coi mọi giá trị khác `false` là đã cấp. Runtime vẫn chặn, nhưng lỗi lẽ ra phải bắt lúc check lại chỉ lộ ra lúc chạy |
| p2 | `"fs.read" = true` | **ok** | **đọc được file** | Capability scoped nhận `true` và chạy thành `Scope::Any`. Spec §2 chỉ nói scoped là danh sách glob; `manifest.flow:242` chỉ kiểm kiểu cho capability boolean. Một dòng `true` mở toàn bộ ổ đĩa, đúng loại lỗi AI hay viết |
| p3 | `let f = some(x => fs.read_text(x))` | **ok** | build `E5003` (Rust từ chối) | `check_lambda` (`checker.flow:2338`) không kiểm thân lambda khi không có ngữ cảnh kiểu. Lần này Rust chặn hộ; lambda trong vị trí khác có thể build được. `check` sạch mà build hỏng là vi phạm hợp đồng `E5003` |
| p4 | `enum fs { read_text(p: string) }` rồi `fs.read_text("a.txt")` | ok | không gọi API | **Bác** khẳng định của c3: codegen dựng variant enum, không gọi `fs::read_text`. Nhưng một tên vừa là API vừa là variant là bẫy đọc code. Nên từ chối enum hay module trùng tên module dựng sẵn (`E2006`) |

Sửa (xếp theo thứ tự):
1. **p2:** `manifest.flow` từ chối capability scoped mà giá trị không phải mảng, trả `E5004`.
   Thêm `checks/negative/` cho trường hợp này.
2. **p1:** checker lấy `grant_caps`/`grant_scopes` đã parse từ manifest, bỏ `grants_map`.
   Scoped mà rỗng thì báo `E3001` (hoặc cảnh báo) ngay lúc check.
3. **p3:** `check_lambda` luôn kiểm thân với tham số kiểu `unknown`, hoặc báo `E2003` khi lambda không có ngữ cảnh kiểu.
4. Chuyển khối E3001 (`checker.flow:3109`) lên **đầu** `check_call`, trước mọi nhánh return sớm.
   Hiện tại nó đúng nhờ thứ tự nhánh, không phải nhờ cấu trúc.
5. `cap_map` thiếu tên ngắn cho `core.*` trong khi `api_map` có (`checker.flow:840`).
   Chưa gây lỗ vì chưa có API `core.*` nào cần quyền. Sửa cho đối xứng.

### S4. Capability: lỗ ở runtime (audit, đã kiểm lần hai)

| # | Mức | Chỗ | Lỗi | Sửa |
|---|---|---|---|---|
| 1, 12, 15, 19 | high/medium | `grants.rs:174`, `fs.rs:21`, `http.rs:112`, `vision.rs:282` | Scope so trên chuỗi đã rút gọn theo từ vựng, còn OS đi theo symlink. Trên Windows, OS còn bỏ dấu cách và dấu chấm cuối thành phần trước khi xử lý `..`: `data/.. /secret` khớp scope nhưng mở file ngoài | Đã ghi là giới hạn ở `specs/capabilities.md` §1. Bước 1: `normalize_scope_path` từ chối thành phần có dấu chấm hoặc dấu cách cuối, cùng tên thiết bị Windows. Bước 2: `canonicalize` thư mục cha đã tồn tại rồi so lại scope; với file mới thì tạo bằng `create_new` trong thư mục cha đã canonicalize |
| 13 | medium | `fs.rs:95` | `fs.mkdir` không gọi `require("fs.write", path)` dù `registry/fs.toml:103` khai cần quyền | Thêm một dòng `require`. Thêm gate so registry `capabilities` với lời gọi `grants::allows` trong `flow-std` |
| 18, 20 | medium | `vision.rs:189`, `registry/vision.toml:25` | `vision.find` mở mọi đường dẫn ảnh, không cần `fs.read` | Khai `fs.read` trong registry và gọi `require` |
| 4 | high (kiểm lần hai: chưa rõ) | `http.rs:272` | Client HTTP đi theo redirect mà không kiểm lại `network.http` | Tắt redirect tự động; kiểm scope từng bước nhảy |
| 9 | high (chưa rõ) | `redis.rs:173` | Kiểm scope và driver parse URL khác nhau: `redis://attacker#@cache.internal` | Parse bằng `url::Url` một lần, kiểm và kết nối trên cùng kết quả |
| 36 | low | `pg.rs:620` | `pg.connect` sau `ready()` bỏ qua `E4010` khi service pg đã đăng ký | Kiểm trạng thái trước khi tìm service |
| 38 | low | `process.rs:200` | `process.which` nhận đường dẫn tuyệt đối hoặc `..` | Chỉ nhận tên trần |

Câu hỏi cho chủ dự án (c3, c4):
- `process.list`/`process.exists` và `os.cwd`/`os.exe_path` có `capabilities = []`. Có cố ý không?
- Capability boolean (clipboard, desktop, gui, web, …) chỉ được kiểm lúc compile. Đó là thiết kế
  hay thiếu sót? Nếu cố ý thì mọi lỗ ở checker (S3) trở thành lỗ runtime.

### S5. Nhiều service trên một process

| # | Chỗ | Lỗi | Sửa |
|---|---|---|---|
| 2 | `api.rs:94` | Header `Host` chọn service, nên client gọi được route của service bind ở địa chỉ khác (admin hoặc nội bộ) qua cổng public | Chọn service theo listener nhận kết nối, không theo `Host` |
| 3 | `api.rs:515` | WS upgrade trên listener A tới được handler WS của service B | Như trên |
| 14 | `grpc.rs:151` | Route gRPC khớp toàn cục, bỏ qua `GrpcRoute.service` | Như trên |
| 26 | `grpc.rs:91` | Unary bỏ qua frame rỗng đầu tiên và xử lý frame sau. Proxy kiểm frame đầu sẽ bị lừa | Unary phải đúng một frame |

### S6. Cạn tài nguyên do input ngoài

| # | Chỗ | Lỗi | Sửa |
|---|---|---|---|
| 5, 35 | `http.rs:646`, `obs_http.rs:148` | Worker HTTP blocking bị client chậm giữ, vài kết nối là treo cả server | Timeout đọc header và body; trần kết nối theo worker — **2026-12-22**: đọc đã có hạn (`HEADER_DEADLINE` 5 s, `BODY_DEADLINE` 15 s); monitor thêm hạn ghi `WRITE_DEADLINE`. Trần kết nối theo worker chưa làm |
| 6 | `ws.rs:315` | `WsConn::recv` nối frame lỗi hoặc quá cỡ vào buffer không giới hạn | Trần kích thước frame và message, quá thì đóng 1009 |
| 16 | `http.rs:238` | Client HTTP đọc toàn bộ body vào RAM | Trần mặc định, lấy từ `[limits]` |
| 37 | `process.rs:187` | `process.run` giữ toàn bộ stdout và stderr | Trần, quá thì cắt kèm cờ `truncated` |
| 17, 28 | `pg.rs:1415`, `pg.rs:298` | `BEGIN`/`COMMIT` và cancel không có timeout | Bọc `timeout` giống query thường |
| 25 | `api_async.rs:434` | Handler gRPC unary đồng bộ chạy thẳng trên worker tokio | `spawn_blocking` — **đã sửa 2026-12-22**: `blocking_call` + `obs::adopt` |
| 29 | `pg.rs:1134` | Query có trạng thái phiên bị coi là stateless và trả về pool | `DISCARD ALL` khi trả kết nối, hoặc phân loại chặt hơn — **đã sửa 2026-12-22**: `stateless_op` loại câu có `;` giữa, `set_config`, khoá advisory, `dblink_connect` |
| 39 | `desktop_linux.rs:157` | `desktop.click` nhận số lần click không trần | Trần |
| 10, 32 | `load.flow:575`, `ir.flow:143` | Phân tích move/borrow và `--ir` clone cả `Program` mỗi nút AST, nên compiler chạy bậc hai | Truyền tham chiếu và arena id (cùng loại với lỗi đã sửa ở commit trước) |
| c1 | `lexer.flow:126-248`, `fmt.flow` | Lexer dựng text token bằng `+` trong vòng lặp; fmt clone dòng mỗi ký tự | Lưu offset, cắt chuỗi một lần |

### S7. CI và chuỗi cung ứng

- **#7, #21, #22:** `.github/workflows/ci.yml:21`, `templates/service/.github/workflows/deploy.yml:11` và
  `compiler-v3/cli/service/github/deploy.yml:10` dùng action theo tag hoặc nhánh. Ghim theo SHA.
- **#23, #31:** thiếu `permissions:`. Thêm `permissions: contents: read`.
- **#33:** `flow setup` dùng thư mục tạm cố định (`flow-cli/src/main.rs:641`). Dùng `tempfile` hoặc tên ngẫu nhiên.
- Primitive X-16f857d791 và X-100706d68c: binary và thư mục build chỉ khoá theo stem đã sanitize,
  nên hai entry khác nhau ghi đè nhau. Thêm hash đường dẫn đầy đủ vào khoá.

### S8. Luật checker nên ép (trả lời "borrow checker check được security")

Borrow checker hiện lo move/clone. Các luật dưới dùng cùng chỗ đi qua AST và đều có mã lỗi ổn định.
Mỗi luật cần dòng trong `specs/errors.md` và một test ở `checks/negative/`.

| Luật | Mã | Chỗ thêm |
|---|---|---|
| Độ sâu lồng AST và kiểu ≤ 256; chuỗi place ≤ 64 | `E1001` | `parser.flow` `Ctx` |
| Hàm trên chu trình gọi có bộ đếm độ sâu (codegen) hoặc chú thích | `E4005` khi chạy | `check_fns` (`checker.flow:4312`) cùng codegen |
| Số học và chỉ số luôn có kiểm: hằng chia 0 hay chỉ số âm thì báo lúc check, phần còn lại trả `E4005` khi chạy | `E2003` / `E4005` | `check_binary` (`:1864`), `check_index` (`:2090`), `codegen.flow:1009-1206` |
| Hằng duration kiểm tràn khi đổi ra ms | `E2003` | `check_expr` DurationLit (`:1752`); `codegen.flow:1085 duration_millis` hiện có thể làm tràn số ngay trong compiler |
| Capability scoped phải là mảng; mảng rỗng là chưa cấp | `E5004` / `E3001` | `manifest.flow:242`, checker dùng `grant_caps` |
| Thân lambda luôn được kiểm | `E2003` / `E3001` | `check_lambda` |
| E3001 chạy trước mọi nhánh của `check_call` | `E3001` | `checker.flow:2634` |
| Tên enum, record hay alias không trùng module dựng sẵn; alias không trùng nhau | `E2006` | `check_types`, `load.flow:334` |
| Khoá lạ trong `[limits]`/`[runtime]`/`[observability]` | `E5004` | `manifest.flow:279` |
| `src` và dependency trong `Flow.toml` không ra ngoài gốc dự án | `E5004` | `load.flow:305` |
| Gate (không phải luật checker): mọi API có `capabilities` khác rỗng trong registry phải gọi `grants::allows` ở `flow-std` | gate `check-m0` | `crates/flow-tools/src/m0.rs` |

### Bác hoặc không phải lỗi bảo mật

- p4 ở trên: enum trùng tên API không vượt capability.
- `serve_ws` tách riêng chỉ test gọi (`ws.rs:195`).
- `process.kill` chạy không cần scope: `process.spawn` là boolean, nên ai có quyền đó đã chạy được lệnh bất kỳ.
- Danh sách đầy đủ ở mục "Refuted" của `FINAL-REPORT.md`.
- Một phát hiện trích `load.flow:7516`, dòng không tồn tại. Đừng tìm.

### Thứ tự làm

1. **Một dòng, rủi ro thấp:**
   - `fs.mkdir` thêm `require` (#13);
   - `vision.find` thêm `fs.read` (#18, #20);
   - manifest từ chối scoped `= true` (p2);
   - workflow ghim SHA cộng `permissions` (S7);
   - serde_json (P8).
2. **Checker:** p1, p3, đưa E3001 lên đầu `check_call`, gate registry ↔ `grants::allows`.
3. **Trần độ sâu parser** (`E1001`) và trần kích thước input mạng (S6).
4. **Chọn service theo listener** (S5).
5. **Quyết định ngôn ngữ, cần chủ dự án duyệt và sửa spec trước:** đệ quy (S1), số học và chỉ số có kiểm (S2),
   symlink và canonicalize (S4 #1).
6. **Chạy lại audit:**
   - sửa lỗi thiếu `spike/gui-actor` để dependency check chạy được;
   - thêm cách để unit review đọc `.flow`;
   - gộp kết quả bằng `final-report.cjs --also`.

### Đã sửa (đợt opencode 2026-12-22)

Kiểm trên worktree `oc/sec1`, máy dev Windows 11, `CARGO_TARGET_DIR` riêng. Gate đã chạy: `selfhost-cli` PASS,
`check-m0` OK, `checker-parity` 307/307, `e2e` OK, `check-build-parity` OK (249 ca âm bị chặn), `check-demos` 30/30,
`check-docs` OK, `cargo fmt --check` và `cargo clippy --workspace --all-targets -- -D warnings` sạch, `cargo test --workspace`.

| Mục | Sửa | Bằng chứng |
|---|---|---|
| p2 (S3) | `manifest.flow`: capability scoped mà không phải mảng → `E5004` | PoC p2 giờ ra `E5004`; test `scoped_capability_true_is_e5004` |
| p1 (S3) | Checker lấy quyền từ `grant_caps` của `manifest.parse`, bỏ đọc TOML thô | PoC p1 ra `E3001` lúc check; test `empty_scoped_capability_is_e3001` |
| p3 (S3) | `check_lambda` kiểm thân với tham số `unknown` | PoC p3 ra `E3001` lúc check; `checks/negative/lambda_body_cap.flow` |
| #13 (S4) | `fs.mkdir` gọi `require("fs.write")` | test `mkdir_tests` cấp `fs.write` |
| #18, #20 (S4) | `vision.find` cần `fs.read` (registry + runtime) | `check-demos` phủ 204/204 API |
| #40 (S2) | `region_of` dùng `checked_add` | test `region_of_rejects_overflowing_region` |
| #24 (S2) | `Gate::permit()` trả guard `Drop`; codegen `parallel` dùng guard thay `release()` | test `permit_releases_slot_on_panic`; golden `parallel.rs` sinh lại |
| #30 (S2) | `protobuf`: field number ngoài 1..=2^29-1 là lỗi | test `field_number_above_29_bits_is_an_error` |
| #38 (S4) | `process.which` chỉ nhận tên lệnh trần | |
| #7, #21–#23, #31 (S7) | Ghim `actions/checkout`, `dtolnay/rust-toolchain`, `Swatinem/rust-cache` theo SHA (lấy bằng `gh api` ngày 2026-12-22); `permissions: contents: read` | chưa chạy trên GitHub (repo chưa có remote) |

**Đợt 2 (2026-12-22, worktree `oc/sec2`):** gate `fmt`, `clippy -D warnings`, `check-m0` (trừ link `ragnarokgame/` chưa
commit), `selfhost-cli` PASS, `checker-parity` 308/308, `check-docs`, `e2e`, `check-build-parity` (250 ca âm),
`check-demos`, `golden` 16/16, `cargo test --workspace`; `emit-registry`/`api-doc` sinh lại không đổi byte.

| Mục | Sửa | Bằng chứng |
|---|---|---|
| S1 parser | Quét token trước khi parse: > 256 tầng ngoặc, > 256 `!`/`-` liền nhau, > 256 lambda lồng → `E1001`; kiểu lồng > 64 → `E1001` | `checks/negative/nest_too_deep.flow`; test `deep_nesting_is_e1001_not_stack_overflow` (100 000 dấu `(`) |
| #27 (S1) | `json.set` path tối đa 128 bước → `E4003` | test `path_depth_is_capped` |
| #6 (S6) | `WsConn::recv` và server test: payload quá lớn → close 1009, frame không mask → close 1002, buffer chờ tối đa 8 MiB + 14 | test `decode_rejects_oversize_length64` |
| #17, #28 (S6) | pg: COMMIT/ROLLBACK và `DISCARD ALL` có timeout (`connect_timeout` của pool, vì transaction không có timeout từng câu); cancel tối đa 5 s | chưa có test riêng (cần Postgres) |
| P2 | Xoá `perf::unused`, `fs::absolute`, `determinism::programs`, `GuiControl.kind` | clippy |
| P3 | Xoá gate `selfhost` (402 dòng); CI job `selfhost` chạy `selfhost-cli`; sửa `AGENTS.md`, `specs/bootstrap-gaps.md` | `selfhost-cli` PASS |
| P4 | `common::registry_apis`/`registry_file`: một chỗ đọc `registry/`, thiếu hay hỏng file là lỗi thay vì registry rỗng | `check-m0`, `emit-registry` không đổi byte |
| P7 | Bỏ `compiler-src/` khỏi `.gitignore`; xoá `docs/v2-m5-port-plan.md` và 2 link | |

**Đợt 3 (2026-12-22, worktree `oc/sec3`):** gate `fmt`, `clippy -D warnings`, `check-m0`, `selfhost-cli` PASS,
`checker-parity` 309/309, `check-docs`, `e2e`, `check-build-parity` (251 ca âm), `check-demos`, `golden` 16/16,
`check-packages`, `cargo test --workspace`.

| Mục | Sửa | Bằng chứng |
|---|---|---|
| #4 (S4) | HTTP client: mỗi redirect kiểm lại scope `network.http`, ngoài scope là `E3002`, tối đa 10 bước | chưa có test mạng riêng |
| #9 (S4) | redis: URL có `#`, khoảng trắng hay `\` bị từ chối trước khi kiểm scope | test `authority_rejects_fragment` |
| #26 (S5) | gRPC unary phải có đúng một message (message rỗng hợp lệ) | test `unary_rejects_empty_frame_before_message` |
| #1 bước 1 (S4) | `fs.*`: thành phần kết thúc bằng `.`/dấu cách hoặc tên thiết bị Windows luôn bị từ chối | test `ambiguous_segments_are_rejected` |
| S8 | Khoá lạ trong `[limits]`/`[runtime]` → `E5004` (khoá biết: `max_delete_entries`, `dry_run_required`, `max_concurrency`, `shutdown_timeout`, `keepalive_idle`, `max_workers`, `timeout`) | test `unknown_limits_key_is_e5004` |
| S8 | Hằng duration tràn i64 khi đổi ra ms → `E2003` lúc check (trước đây làm tràn số trong compiler) | `checks/negative/duration_overflow.flow` |
| P12 | `math.rs`: đọc phần tử qua `at()`; list sai độ dài không panic | test list rỗng |

**Đợt 4 (2026-12-22, worktree `oc/sec4`):** gate `fmt`, `clippy --workspace -D warnings`, `selfhost-cli` PASS,
`e2e`, `check-m0`, `cargo test --workspace`.

| Mục | Sửa | Bằng chứng |
|---|---|---|
| #2 (S5) | Chọn service theo listener nhận kết nối: transport gắn `x-flow-listener` = `local_addr()` (ghi đè giá trị client gửi), không theo `Host` (`specs/runtime.md` §3.1) | test `host_header_cannot_cross_service`, `client_listener_header_cannot_cross_service` |
| #16 (S6) | HTTP client đọc body response tối đa 64 MiB → `E4005`; `http.download` ghi từng chunk vào `<dest>.part` rồi rename (không gom vào RAM, tải hỏng không phá file đích) | chưa có test mạng riêng |
| #37 (S6) | `process.run` đọc stdout/stderr song song, tối đa 64 MiB mỗi luồng → kill tiến trình, `E4005`. Vá luôn lỗi cũ: bản trước chỉ đọc pipe sau khi tiến trình thoát nên output > ~64 KB làm treo | test stream sẵn có |

**Lỗi có sẵn, không do các đợt này** (kiểm trên `master` `b1d7423` cùng lệnh):
- `cargo test -p flow-std --lib --all-features`: 4 test đỏ (`pg::tests::disable_tls_rejected_for_remote_host`,
  `unknown_tls_mode_and_unknown_conn`, `unreachable_host_is_e4003_without_url`, `obs_http::tests::metrics_text_has_core_families`).
  CI không chạy `--all-features`. **Đã sửa 2026-12-24**, xem "Nợ test `--all-features`" cuối Đợt 7.
- `cargo clippy -p flow-std --all-features`: `gui_actor.rs:136` (`io::Error::other`). Module này là P5, đã xoá ở đợt 5.

**Không làm, có lý do:**
- **Đưa E3001 lên đầu `check_call`:** đã thử. Ca âm `checks/negative/api_process_args_type.flow` (kiểm kiểu đối số
  `process.run`, API cần `process.spawn`) đổi từ `E2003` sang `E3001`. Sửa ca âm cho xanh là trái luật §9, và các nhánh
  return sớm hiện không có API nào cần quyền (p4 đã bác). Giữ vị trí cũ. Muốn đổi thì cần quyết định thứ tự báo lỗi
  và cho ca âm có `Flow.toml` cấp quyền.
- **#8 `time.format`:** sửa đúng phải đổi kiểu trả từ `string` sang `result` (đổi API, registry, docs). Chưa làm.
- **P8 serde_json:** cần mạng (`cargo update`), chưa được duyệt (đã làm ở đợt 5).
- Còn lại của "Thứ tự làm": trần kích thước input mạng khác (S6 #5, #25, #29), WS và gRPC theo service (S5 #3, #14),
  `canonicalize` cho symlink (S4 #1 bước 2), `pg.connect` sau `ready()` (#36), gate registry ↔ `grants::allows` (S8),
  quyết định ngôn ngữ (bước 5), chạy lại audit (bước 6). P1, P5, P6 chưa làm.

**Đợt 5 (2026-12-22, worktree `oc/sec5`): quyết định ngôn ngữ (bước 5) và P5, P8.** Chủ dự án giao
người điều phối chọn phương án. Gate PASS: `fmt`, `clippy --workspace --all-targets -D warnings`,
`selfhost-cli`, `golden`, `check-m0`, `checker-parity` 309/309, `check-docs`, `e2e`, `check-build-parity`,
`check-demos` 30/30, `wasm-check`, `game-check`, `perf-check`, `check-packages`, `bootstrap-check`, `cargo test --workspace`.

| Mục | Quyết định / sửa | Bằng chứng |
|---|---|---|
| S1 đệ quy | `checkpoint()` (codegen đã gọi ở đầu mọi hàm Flow) đo stack bằng địa chỉ biến cục bộ, không `unsafe`, không dependency. Vượt trần → panic `E4005: đệ quy quá sâu …`; `from_panic` giữ mã đứng đầu nên ra `E4005` kèm `(dòng N)`. Thân chương trình sync cũng chạy trên thread 32 MiB (trần 31 MiB) như async; thread khác trần 768 KiB. Wasm chưa đo (`specs/runtime.md` "Trần stack") | PoC p5 (`fn f(n) { return f(n+1) }`): trước `0xC00000FD` không mã lỗi, nay `E4005: đệ quy quá sâu (stack đã dùng 31744 KiB, trần 31744 KiB) … (dòng 2)`, exit 1; test `deep_recursion_is_e4005_not_stack_overflow`, `shallow_calls_do_not_trip`, `from_panic_keeps_stack_e4005_code` |
| S2 số học | Giữ nguyên: profile sinh ra đã có `overflow-checks = true` (cả `release`, `min-size`), panic số học đã map `E4005`; chỉ số ngoài biên đã là `E4001`. Không thêm cú pháp | đọc `cargo_manifest` và `from_panic` |
| P5 | Xoá `flow-std/src/gui_actor.rs` + test (chưa nối vào `gui.*`; PoC còn trong git history). Hết luôn lỗi clippy `--all-features` ở `gui_actor.rs:136` | `cargo clippy` PASS |
| P8 | `serde_json` 1.0.154 → 1.0.157 trong `Cargo.lock`; sinh lại `crates/runtime.lock`, `THIRD-PARTY-NOTICES` (`bootstrap/flowc/Cargo.lock` đã ở 1.0.157) | `flow-tools runtime-lock`, `notices` |
| Lỗi build web (gặp khi gate) | `flow build --target web`: mọi demo `main.flow` cùng ra crate `main_wasm` trong target dùng chung; cargo thấy crate "fresh" thì không nâng lại `main_wasm.wasm`, nên `game-check` phục vụ wasm của `web-chat-client` (build trước đó bởi `wasm-check`). Lỗi có sẵn, master qua nhờ thứ tự build. Nay tên crate gắn đường dẫn như bản native (`build_bin_name`), file `pkg/` giữ tên qua `wasm-bindgen --out-name` | `game-check` PASS sau `wasm-check` |

**Hoãn, có lý do:**
- `canonicalize` cho symlink (S4 #1 bước 2): đổi ngữ nghĩa scope trên Windows (junction, ổ mạng), cần thiết kế và test riêng.
- `time.format` trả `result` (#8): đổi API, registry, docs, mọi demo dùng nó.
- P1 (`arc-strings`): cần sinh lại snapshot `bootstrap/flowc/`. P6 (`flow-cli`): đổi gói phát hành.
- WS/gRPC theo service (S5 #3, #14): cần codegen gắn route theo service.
- Client chậm (#5), gRPC `spawn_blocking` (#25), phân loại lỗi pg (#29), `pg.connect` sau `ready()` (#36), gate
  registry ↔ `grants::allows` (S8): mỗi mục là một đợt riêng.
- Bước 6 (chạy lại audit): chưa chạy.

**Đợt 6 (2026-12-22/23, worktree `oc/fix1` + `oc/fix2`, agent phụ `agy` `gemini-helium-high`): lỗi tồn đọng.**

| Mục | Sửa | Bằng chứng |
|---|---|---|
| L9 (`docs/20261221.md` §7.2) | `program_fn_values` (`load.flow`) bỏ qua tên cục bộ (`block_locals`: tham số, `let`, biến `for`/`parallel`/`if let`/`catch`) | ca `function/index-borrow` dùng lại tên `n` trùng hàm `n`; `suite` 75/75 |
| E2001 gợi ý tên | `suggest_name` + `edit_distance` (`checker.flow`), như `specs/errors.md` đã hứa; bỏ tên mangle `a__b` | ca `function/did-you-mean`; tay: `totl` → `'total'`, `totl_of` → `'total_of'`, `cont` → `'count'`, `xyz` không gợi ý |
| Đầu ra CLI | `flow run` không in đường dẫn exe; binary `flow` (gói phát hành) im lifecycle như `flowc*` (`specs/runtime.md` §1) | test `quiet_tool_exe_name_matches_compiler_names` |
| #25 | handler gRPC unary chạy qua `blocking_call`, trace theo `obs::adopt` | test `grpc_route` |
| #29 | `stateless_op` chặt hơn | test `only_stateless_statements_return_borrowed_connections` thêm 5 ca |
| #35 | monitor đặt `set_write_timeout(WRITE_DEADLINE)` | đọc code |

Gate trên trạng thái gộp: xem commit. Còn hoãn như "Hoãn, có lý do" ở Đợt 5, trừ #25, #29 (đã sửa) và #5 (còn trần kết nối theo worker).

**Đợt 7 (2026-12-23, worktree `oc/fix7`, agent phụ `agy` `gemini-helium-high`): #36, S5 #14, P1.**

| Mục | Sửa | Bằng chứng |
|---|---|---|
| #36 | `register_service()` của `pg.rs`/`redis.rs` kiểm `Runtime::registry_closed()` (mới) trước cờ `REGISTERED`: kết nối thứ hai mở sau `ready()` nay ra `E4010` như `specs/db.md` | test `registry_closed_reports_after_ready`; ca `function/pg-connect-after-ready`, `function/redis-connect-after-ready` (ra `E4010`). Giới hạn: hai ca suite cũng xanh trên code cũ, vì ca lỗi thật cần một `connect` thành công trước `ready()` (phải có Postgres/Redis chạy). Chưa có test tự động cho đúng ca đó |
| S5 #14 | `grpc::find`/`dispatch` nhận tên service; `api_async` lấy service theo listener (`api::service_for_listener`, cùng luật chọn theo port như HTTP). Gọi method của service khác qua cổng này → HTTP `404` | test `crates/flow-std/tests/grpc_service_scope.rs`: đỏ trên code cũ, xanh sau sửa; `specs/grpc.md` §9 |
| P1 | `flow_string.rs` chỉ còn `pub use crate::flow_string_arc::*`; bỏ `cfg` ở `lib.rs`, `json.rs`; compiler-v3 thôi bật `arc-strings`. Feature `arc-strings` giữ tên nhưng rỗng để snapshot `bootstrap/flowc` vẫn build, nên không phải sinh lại snapshot | `selfhost-cli`, `bootstrap-check`, `golden` PASS |
| Lỗi lộ ra từ P1 | Build wasm chưa bao giờ bật `arc-strings` (manifest wasm `default-features = false`), nên wasm vẫn chạy nhánh `String`. `thread::worker_reply` nhận `String`, giờ không khớp hàm worker sinh ra. Sửa: `worker_reply` nhận/trả `FlowString` | `wasm-check` PASS (`web-chat-client` 96 KB) |

Gate trên trạng thái của worktree (trước khi gộp), đều PASS: `fmt`, `clippy --workspace --all-targets -D warnings`, `cargo test --workspace`,
`selfhost-cli`, `check-m0`, `check-docs`, `golden`, `checker-parity` 309/309, `suite` 77 ca, `e2e`, `check-demos` 30/30,
`check-build-parity` 166, `check-packages`, `bootstrap-check`, `perf-check`, `wasm-check`, `game-check`.
Còn hoãn: trần kết nối theo worker (#5), WS theo service (S5 #3: cần codegen gắn service cho route WS), `canonicalize`
cho symlink, `time.format` trả `result` (#8), gate registry ↔ `grants::allows` (S8), P6, chạy lại audit (bước 6).

**Nợ test `--all-features` (2026-12-24).** CI chỉ chạy feature mặc định, nên test của `db-postgres`, `db-redis`,
`obs`, `vision` đỏ từ khi `grants::allows` từ chối khi chưa cấp quyền (đúng, an toàn) mà không ai thấy:

| Chỗ | Lỗi | Sửa |
|---|---|---|
| `pg.rs` 3 test TLS | chưa cấp `db.postgres` → dừng ở `E3002`, không tới nhánh TLS cần kiểm | `crate::init_test_grants()` (mới, `lib.rs`): một chuỗi quyền chung cho mọi unit test của crate vì `grants` là `OnceLock`; `fs.rs`, `process.rs` dùng lại |
| `tests/secrets.rs` (8 canary) | như trên; 6 ca **xanh giả**: dừng ở `E3002` nên không đi qua nhánh lỗi mà canary muốn chứng minh không lộ URL | cấp quyền cho mọi host trong file; thêm assert mã lỗi (`E4005`, `E4003`/`E4002`) để chắc mỗi ca tới đúng nhánh |
| `tests/obs_http.rs` (5) | test viết khi "grants chưa init = cho phép" | cấp `net.listen` `127.0.0.1:*`, `0.0.0.0:*`; `net_listen_scope_is_enforced` nay kiểm thật `E3002` ngoài scope |
| `obs_http::tests::metrics_text_has_core_families` | collector chưa init thì không có họ span | test gọi `obs::init` trước |
| `tests/vision.rs` (2) | ghi PNG cần `fs.write` | cấp `fs.read`, `fs.write` |
| `tests/gui_thread.rs` | clippy: `next_event` nhận `&`, không cần `&mut` | sửa lời gọi |
| `flow-core/src/time.rs` | clippy `--all-features`: import `Utc` thừa | bỏ |

Bằng chứng: `cargo clippy --workspace --all-targets --all-features -D warnings` sạch; `cargo test --workspace
--all-features` không test nào hỏng. CI: thêm bước `clippy + test --all-features` (Windows).

**Nợ công cụ: gate có thể kiểm nhầm worktree (2026-12-24).** Các worktree dùng chung target-dir (`.cargo/config.toml`
chép theo). Cargo băm artifact theo đường dẫn **tương đối** với workspace nên dùng lại binary `flow-tools`/`flow`
build ở worktree khác, còn `env!("CARGO_MANIFEST_DIR")` bên trong vẫn trỏ về worktree đó. Gặp thật: sau khi xoá
`oc-fix7`, `check-m0` ở master báo "đọc `E:\work\oc-fix7\registry`". Nếu worktree cũ còn trên đĩa, gate sẽ **xanh
trên cây khác**. Sửa: `flow-tools` `common::repo_root()` tìm gốc repo lúc chạy (biến `CARGO_MANIFEST_DIR` do cargo
đặt → thư mục hiện tại → `env!` cuối cùng); `m0.rs` dùng lại nó; `flow-cli` (`registry::dev_manifest_dir`, test
`cli.rs`) ưu tiên biến lúc chạy.

## Đã soi, **giữ** (không phải thừa)

| Thứ | Vì sao giữ |
|---|---|
| `trait Service` (`flow-core/src/runtime.rs:132`) | 6 impl thật: jobs, http, api, obs, pg, redis. Không phải "interface một implementation" |
| `registry_data.flow` (2 114 dòng) và `api_table.flow` (135 dòng) | Sinh tự động, phạm vi khác nhau (toàn bộ API cho `flow api` / 44 API dispatch cho codegen). Có gate giữ khớp |
| `bootstrap/flowc/main.rs` (22 597 dòng) | Snapshot bắt buộc để dựng `flowc` lần đầu |
| `bench/` (98 file) | `docs/perf.md`, ADR 0001, `api-server-comparison.md` dẫn lệnh tái lập từ đây. Xoá là mất khả năng tái lập số |
| Biến môi trường `FLOW_*` (10 biến) | Mỗi biến có lý do: URL DB test, offline, toolchain, wasm-bindgen. Không có "config cho giá trị không bao giờ đổi" |
| `jobs_wasm.rs`, test đo song song bằng thời gian | Đã chốt ở `docs/slop.md` §10 |
| `m0.rs` 1 740 dòng | To vì nhiều luật kiểm, mỗi luật một hàm (đã tách ở S12). Gộp đọc registry theo P4 là đủ |

## Nhắc khi viết code mới

- Không thêm cờ/feature "để rollout" mà không ghi ngày gỡ. P1 là ví dụ: rollout xong nhưng cờ vẫn còn.
- Đổi tên/thay thế một gate thì xoá gate cũ trong cùng commit (P3).
- PoC chép vào crate thật phải được nối vào API ngay, hoặc ở lại `spike/` (P5).
- Đọc `registry/` thì gọi hàm chung; thiếu file là lỗi, không phải "rỗng" (P4).
