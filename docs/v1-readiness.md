# Flow đã là v1.0 chưa? (đánh giá 2026-12-22, commit `0fc6697`)

Ảnh chụp; việc đã đóng sau đó ghi ở mục "Tiến độ sau ảnh chụp". Câu hỏi: bản hiện tại (`flow --version` = 0.4.0, sau 5 đợt vá security theo
`docs/pony.md`) có thể gắn nhãn **1.0** không.

"1.0" ở đây nghĩa là **cam kết ổn định**: cú pháp, API trong `registry/`, mã lỗi và hành vi runtime không
phá vỡ người dùng cho tới 2.0, và người ngoài repo cài gói về dùng được mà không cần người viết Flow ngồi cạnh.

## Kết luận

**Chưa.** Lõi (compiler tự host, registry, capability, runtime, gate) đủ chắc cho 1.0. Thiếu bốn nhóm
mà một cam kết ổn định cần có trước:

1. **Chưa có chính sách ổn định viết ra.** Chưa có chính sách đổi cú pháp/ngữ nghĩa giữa các bản (edition,
   deprecate trước một bản). Gắn 1.0 lúc này là hứa một điều chưa định nghĩa.
2. **Chẩn đoán còn hụt so với spec.** `specs/errors.md` E2001 hứa "gợi ý tên gần đúng", code chưa làm.
   Parser dừng ở lỗi đầu, chưa có tầng cảnh báo, cột lỗi trỏ đầu câu lệnh.
3. **Hệ sinh thái chưa khoá được.** Package chỉ theo đường dẫn, không resolver/lockfile, không `pub`
   (record/enum toàn cục, hai package trùng tên kiểu là `E2006`). Thêm `pub` sau 1.0 là thay đổi phá vỡ.
   > Cập nhật 2026-12-26 (0.6.0): đã có `pub`, `mod.Type`, package từ git và `Flow.lock` (`specs/packages.md`).
4. **Chưa kiểm ngoài một máy Windows.** CI (`.github/workflows/ci.yml`) chưa chạy thật lần nào vì repo
   chưa có remote; mọi gate dưới đây chạy trên một máy Windows; Linux chưa chạy.

Đề xuất: bản kế tiếp là **0.5.0** (đóng 5 đợt security), rồi đi theo "Tiêu chí ra 1.0" ở cuối.

## Bằng chứng đã chạy hôm nay

Máy: Windows 11, i7-14700K, Rust theo `rust-toolchain.toml`. Sau khi dọn cache build, chạy lại từ đầu:

| Lệnh | Kết quả |
|---|---|
| `cargo build --workspace` | OK |
| `flow-tools selfhost-cli` | PASS: flowc3 build sạch 58/58 chương trình, 30 demo check sạch (182 s) |
| `flow-tools check-m0` | 20 module, 204 API, 19 capability, 69 mã lỗi |
| `flow-tools check-docs` | 17 khối ```flow sạch |
| `flow-tools e2e` | 15 build+chạy, 1 log, 6 chỉ build, 4 parse, 3 GUI |
| `flow-tools wasm-check` / `game-check` | PASS / PASS (menu → play → trúng → over → chơi lại) |
| `flow-tools checker-parity` | 309/309 |
| `flow-tools check-packages` | 2 package + determinism + provenance |
| `flow-tools perf-check` | build compiler 4,45 s ≤ 12,0 s |
| `flow-tools bootstrap-check` | PASS |
| `flow-tools golden` / `check-demos` | 16/16 / 30 demo phủ 204/204 API |
| `flow-tools check-build-parity` | 164 chương trình check → Rust → build; 251 ca âm bị chặn |
| `flow-tools suite` | 74 ca (unit 25, function 38, migration 10, selfbuild 4 tầng giống nhau 1 607 483 byte) |
| `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings` | sạch |
| `cargo test --workspace` | 284 test đạt, 0 hỏng |
| `flow-tools package --skip-build` | `dist/flow-0.4.0`, 584 tệp, 10,2 MB; chép ra thư mục tạm: `--version`, `check examples/hello.flow`, `run examples/hello.flow` (1,26 s, cache ấm) đều đúng |

Quy mô: 18 719 dòng Flow trong `compiler-v3/`, 36 155 dòng Rust trong `crates/`.

## Đối chiếu từng mặt

| Mặt | Trạng thái | Ghi chú |
|---|---|---|
| Spec là nguồn sự thật | Đạt | `specs/language.md`, `types.md`, `errors.md`; AGENTS §1 |
| Tự host, deterministic | Đạt | fixed point 4 tầng; `bootstrap-check` |
| API ổn định qua registry | Đạt | 204 API, gate `check-m0`, `check-demos` phủ 100 % |
| Mã lỗi ổn định | Đạt | 69 mã; có luật deprecate mã lỗi |
| Capability + scope | Đạt | E3001/E3002/E3003; vá qua 5 đợt `docs/pony.md` |
| Lỗi runtime có dòng Flow | Đạt | `(dòng N)`; đệ quy sâu → `E4005` thay vì sập process |
| "check sạch ⇒ build sạch" | Đạt phần lớn | 164 chương trình + 251 ca âm; gate đột biến `flow-tools mutate` có nhưng opt-in |
| Đúng/sai của checker | **Còn lỗi đã biết** | L9 (`docs/20261221.md` §7.2) **vẫn tái lập hôm nay**: hàm `n` + biến cục bộ `let n` trong hàm khác ⇒ gọi `n(xs)` lần hai báo `E2004` sai; đổi tên biến thì `ok` |
| Chính sách tiến hoá ngôn ngữ | **Chưa** | chưa có edition/deprecate cho cú pháp |
| Chẩn đoán | **Chưa đủ** | không phục hồi parser, không did-you-mean (spec hứa), không `W####`, không trích đoạn `^` |
| Test trong ngôn ngữ | **Chưa** | `flow test` chỉ so golden; không `assert`/khối `test` |
| Package | **Một phần** | chỉ đường dẫn; `version` chưa ai đọc; không `pub` (Cập nhật 2026-12-26, 0.6.0: đã có `pub`, `mod.Type`, git + `Flow.lock`) |
| Tooling editor | **Chưa** | không LSP, không file tô màu |
| Đầu ra CLI gọn | **Một phần** | `flow --version` và `flow check` vẫn in 2–3 dòng lifecycle JSON ra stderr; `flow run` in đường dẫn exe ra stdout (nửa còn lại của L7) |
| Runtime V1 | **Một phần** | PLAN §19.2: M5 (dashboard/GUI trace) còn 🚧 |
| Nền | **Một phần** | gate chỉ chạy trên Windows; desktop/vision chỉ Windows x64; CI chưa chạy |
| Security | **Một phần** | còn lại theo `docs/pony.md` "Đợt 5": trần input mạng (#5, #25, #29), WS/gRPC theo service, symlink canonicalize, gate registry ↔ grants, chưa chạy lại audit (bước 6) |
| KPI token / thời gian review | chưa đo | không còn là cổng go/no-go (`docs/kpi.md`) |
| Generic, trait, FFI | Không có (cố ý) | `language.md` §11; giới hạn thư viện, không chặn 1.0 nhưng phải ghi trong cam kết |

## Tiến độ sau ảnh chụp

Phần trên giữ nguyên làm mốc. Đã đóng từ đó (bằng chứng ở `docs/pony.md` Đợt 6, Đợt 7):

| Ngày | Mục | Commit |
|---|---|---|
| 2026-12-22 | Tiêu chí 1 (L9): xong; ca `function/index-borrow` dùng lại tên `n` | `45f1822` |
| 2026-12-22 | Tiêu chí 3, phần did-you-mean cho E2001: xong (ca `function/did-you-mean`). Phục hồi parser, cột theo biểu thức: chưa | `45f1822` |
| 2026-12-22 | Tiêu chí 4 (đầu ra CLI): `flow run` không in đường dẫn exe; binary `flow` im lifecycle như `flowc*` | `45f1822` |
| 2026-12-22/23 | Tiêu chí 6, một phần: #25, #29, #35, #36, S5 #14 | `45f1822`, `00b791c` |
| 2026-12-24 | Test `--all-features` (pg, redis canary, obs, vision, gui) xanh lại; CI thêm bước `--all-features` trên Windows | xem `git log` |
| 2026-12-26 | Tiêu chí 2, nửa chính sách ổn định: `specs/language.md` §12. `pub`/phạm vi kiểu: chưa, chủ dự án quyết | bản 0.5.0 |
| 2026-12-26 | Tiêu chí 3, trích đoạn nguồn kèm `^`: xong. Phục hồi parser, cột theo biểu thức: chưa | bản 0.5.0 |
| 2026-12-26 | Tiêu chí 6: gate registry ↔ kiểm quyền lúc chạy (`check-m0`); symlink ghi rõ là giới hạn (`specs/capabilities.md`). Chưa chạy lại audit | bản 0.5.0 |
| 2026-12-26 | Tiêu chí 5, một phần: gate đầy đủ xanh trên Linux trong container (`docs/platform-matrix.md`). CI thật vẫn chờ remote | bản 0.5.0 |
| 2026-12-27 | Test trong ngôn ngữ: `requires`/`ensures` và property test trong `flow test` (`docs/formal.md`). `assert`/khối `test`: chưa | bản 0.7.0 |
| 2026-12-26 | Tiêu chí 2, nửa sau: ranh giới package (`pub`, `mod.Type`, `Flow.lock`) | bản 0.6.0 |
| 2026-12-27 | Tiêu chí 5: CI thật chạy Windows và Linux trên GitHub; gói Linux lấy từ CI. macOS không có gói, đã bỏ khỏi CI | bản 0.8.1 |
| 2026-12-29 | Tiêu chí 3: xong. Nhiều lỗi cú pháp một lần, cột chỉ vào biểu thức | bản 0.10.0 |
| 2026-12-29 | `service`/`@app.*` vào cam kết ổn định, JSON ↔ record | bản 0.10.0 |

Còn mở cho 1.0: chạy lại audit bảo mật (tiêu chí 6), viết chính sách ổn định cho nhánh 1.x (tiêu chí 2), quyết định M5 (tiêu chí 7).

## Tiêu chí ra 1.0 (đề xuất, mỗi mục kiểm được)

Phải xong trước khi gắn 1.0, theo thứ tự:

1. Sửa L9, thêm ca vào `tests/suite/function/`, bỏ chỗ né tên `nm` trong `index-borrow`.
2. Chốt **chính sách ổn định** trong `specs/language.md` (cái gì được đổi ở bản phụ, cái gì chờ 2.0, cách
   deprecate) và **chốt `pub`/phạm vi kiểu** (quyết định của chủ dự án; đổi sau 1.0 là phá vỡ).
   > Cập nhật 2026-12-26 (0.6.0): đã chốt ranh giới package (`pub`, `mod.Type`, `use … as`, git + `Flow.lock`).
3. Chẩn đoán tối thiểu: did-you-mean cho E2001 (cho khớp spec), phục hồi parser ít nhất ở ranh giới câu
   lệnh, cột theo biểu thức.
4. Đầu ra CLI: không in lifecycle JSON cho `--version`/`check`/script CLI, không in đường dẫn exe khi `run`.
5. Chạy CI thật trên Windows **và** Linux (cần remote), ghi bằng chứng vào `docs/platform-matrix.md`.
6. Đóng các mục security còn lại hoặc ghi rõ là giới hạn của 1.0; chạy lại audit (bước 6 `docs/pony.md`).
7. Đóng M5 của PLAN §19.2 hoặc hạ nó khỏi phạm vi 1.0 bằng quyết định ghi trong PLAN.

Nên có nhưng không chặn: `assert`/khối `test`, LSP + tô màu, resolver package theo version, tutorial cho người.
