# Flow — luật phát triển

Áp dụng cho mọi thay đổi trong repo này, kể cả do AI viết.

0. **Sinh code Flow → đọc `docs/ai-guide.md` trước** (cú pháp chuẩn, bảng "muốn X viết Y",
   lỗi hay mắc; mọi khối ```flow trong đó được `flow-tools check-docs` kiểm bằng `flow check`).
1. Hành vi công khai phải theo `specs/language.md`; đổi hành vi thì sửa spec trước.
2. `registry/*.toml` là source of truth của API. Đổi public API mà không cập nhật registry là lỗi build.
3. Không thêm dependency khi chưa được duyệt (ghi lý do vào PR/commit message).
4. Mỗi API cần ít nhất một test hành vi; mỗi lỗi compiler cần một mã lỗi ổn định trong `specs/errors.md`.
5. Thao tác bên ngoài phải đi qua capability check; không có đường tắt.
6. Không nuốt lỗi im lặng. Không `unwrap` trên dữ liệu từ bên ngoài.
7. Codegen phải deterministic: build hai lần ra cùng byte, không timestamp, không thứ tự `HashMap`.
8. `unsafe` phải cô lập trong `flow-core`/`flow-std` và có comment giải thích; script không bao giờ chạm `unsafe`.
9. Không sửa tiêu chí test để code xanh. Test đỏ là tín hiệu, không phải chướng ngại.
10. CI tối thiểu: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test --workspace`, golden + determinism + registry conformance.
11. **Docs đi kèm mọi thay đổi.** Xong feature/sửa lỗi là docs phải xong **trong cùng commit**,
    không có "để sau". Tiêu chuẩn: **AI/người vào repo ngay sau đó đọc docs là làm được việc**,
    không phải hỏi lại, không phải đọc code để đoán. Bảng bắt buộc ở mục dưới.

## Docs hoá sau mỗi thay đổi (bắt buộc)

Đổi gì thì sửa đúng chỗ này — không thêm chỗ thứ hai để khỏi lệch:

| Thay đổi | Phải sửa |
|---|---|
| Hành vi ngôn ngữ (cú pháp, luật checker, move/clone, mã lỗi) | `specs/language.md`, `specs/types.md`, `specs/errors.md` |
| API thêm/đổi chữ ký/tham số | `registry/*.toml` → `flow-tools api-doc` + `emit-api-table` → `docs/ai-guide.md` (bảng "Muốn X viết Y", thêm khối ```flow nếu là API dùng thường) |
| API mới | ví dụ chạy được ở `docs/api-examples.md` (mục `## <api id>`) và ít nhất một demo dùng nó |
| Sản phẩm mẫu | `demos/<tên>/` = `main.flow` + `Flow.toml` + `README.md`; `flow-tools check-demos` phủ đủ API |
| Module mới | tên module ở **cả** `docs/ai-guide.md` §0 và `specs/language.md` (dạng `` `tên` ``; `check-m0` bắt) |
| Capability mới | `registry/capabilities.toml` + `specs/capabilities.md` (`check-m0` bắt) |
| Nền/platform (wasm, GUI, Linux) | `specs/wasm.md` / `specs/platform.md` |
| Số đo hiệu năng | `docs/perf.md` + spec của nền đó: **máy đo, lệnh chạy, số trước/sau** |
| CLI (cờ mới, output mới, `--version`) | `README.md` mục "Dùng thử" + `docs/ai-guide.md` nếu người viết code cần biết |
| Đóng gói/phát hành | `specs/toolchain.md` + `README.md` của gói gửi đi |
| Panic/`unwrap`/kiểm biên, hiệu năng gate | `specs/robustness.md` (bảng ngoại lệ + số đo) |
| Chỗ chưa làm được | `specs/bootstrap-gaps.md` hoặc mục "Còn thiếu" của spec liên quan |

Cách viết để AI dùng được ngay:

- Câu mệnh lệnh, ví dụ ```flow **chạy được thật** (đã `flow check`), ghi rõ sai thì ra mã lỗi nào.
- Nêu cả **giới hạn** và **cái không làm được** — đừng chỉ khoe cái làm được.
- Số phải là số đo thật kèm máy đo và lệnh tái lập; chưa đo thì ghi **"chưa đo"**, không ước lượng.
- Không chép lại nội dung đã có: trỏ về spec gốc (một nguồn sự thật).

Gate giữ docs khỏi lệch (chạy trước khi commit): `flow-tools check-m0` (registry ↔
`api-reference.md` ↔ danh sách module), `flow-tools check-docs` (mọi khối ```flow trong
`ai-guide.md` phải `flow check` sạch), `flow-tools e2e`, `flow-tools selfhost-cli`, `flow-tools wasm-check`, `flow-tools game-check`, `flow-tools checker-parity`, `flow-tools check-packages`, `flow-tools perf-check`, `flow-tools bootstrap-check`, `flow-tools suite`.

Bổ sung cho giai đoạn M0:

- `cargo run -p flow-tools -- check-m0` là check chạy được của M0: registry, capability, grammar rule, ví dụ.
- `specs/bootstrap-gaps.md` phải khớp với thực tế `compiler-v3/` (compiler self-host duy nhất từ 2026-12-06; V2 `compiler-src/` đã xoá); khung compiler không chạy được thứ gì thì ghi vào đó, không im lặng.
- Đổi `PLAN.md` khi và chỉ khi quyết định kỹ thuật thay đổi, kèm lý do.

Bổ sung cho Application Runtime V1 (PLAN §19):

- Đổi hành vi runtime (lifecycle, service, cancellation, failure mapping, shutdown, contract
  version) → sửa `specs/runtime.md` trước. Đổi hình dạng dữ liệu quan sát (span, metric family,
  redaction, exporter) → sửa `specs/observability.md` trước.
- Đổi trạng thái một gate/milestone → cập nhật bảng §19.2 **kèm bằng chứng lệnh** trong cùng
  thay đổi; không đánh dấu xong bằng lời.
- API mới trên bề mặt runtime phải bump `runtime_contract_version` và cập nhật compiler
  self-host (`compiler-v3/**`); nếu snapshot `bootstrap/flowc/` không hiểu cú pháp mới thì sinh
  lại snapshot trong cùng milestone (`docs/bootstrap.md`).
- Instrumentation là bắt buộc: thêm API `traced` mà không có wrapper/field policy là lỗi
  conformance, không phải việc để sau.

## Điều phối agent phụ: agy (mặc định từ 2026-12-22), opencode dự phòng

Việc nhỏ, có thiết kế chốt sẵn, kiểm được bằng gate → giao cho **Antigravity CLI `agy`** (headless) để tiết kiệm
token model chính. Số đo, điều khoản, bẫy đã gặp: `docs/opencode.md` (mục 6 cho agy). Bản chung mọi dự án: `~/.claude/AGENTS.md`.

- **Model:** `gemini-4-neon-medium` (người dùng chốt 2026-12-25; đổi bằng `AGY_MODEL`; việc đánh giá/lập kế hoạch: `gemini-4-neon-high`). Hết hạn mức Gemini → `tools/agy/run.sh` tự chạy lại
  bằng opencode (`tools/opencode/run.sh`, `opencode-go/deepseek-v4.1-flash`; không dùng `opencode/…` trả phí).
- **Phân vai:** người điều phối viết thiết kế chốt (file, hàm, đoạn code); agent phụ **chỉ sửa file** (lệnh shell bị
  chặn bằng `permissions.deny`), không build/test, không commit; người điều phối chạy gate và đọc diff trước khi
  nhận. Một việc nhỏ một phiên.
- **Chạy:** worktree riêng (`git worktree add -b oc/<tên> <dir> HEAD` + commit nền chứa thay đổi chưa commit);
  `& "C:\Program Files\Git\usr\bin\bash.exe" tools/agy/run.sh <worktree> <task.md> <log-prefix>` (Git Bash, không
  phải WSL hay PowerShell; `run.sh` tự ghép `tools/agy/preamble.md`). Hai việc sửa cùng một file thì chạy tuần tự.
- **Không giao:** thiết kế mơ hồ, việc đụng nhiều module, việc cần chủ dự án quyết, file luật (`AGENTS.md`), code
  không được phép gửi ra ngoài (nội dung gửi agy được Google dùng cải thiện model).
- **Không** đưa email/thông tin cá nhân vào prompt. Cuối đợt báo token từng model (`tools/agy/sum-tokens.py`;
  phần chạy dự phòng: `tools/opencode/sum-tokens.py`).
