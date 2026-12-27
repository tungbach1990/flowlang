# Điều phối agent phụ (agy, opencode): số đo và bẫy đã gặp

**Từ 2026-12-22: agent phụ mặc định là Antigravity CLI `agy`** (mục 6); opencode (mục 1–5) chỉ còn là dự phòng khi
agy hết hạn mức Gemini, `tools/agy/run.sh` tự chuyển. Luật ngắn nằm ở `AGENTS.md` mục "Điều phối agent phụ". File này
giữ **bằng chứng**: số đo, bảng model, các lần treo, để `AGENTS.md` (nạp vào mọi phiên) không phình. Script ở
`tools/agy/` và `tools/opencode/` (`run.sh`, `sum-tokens.py`, `preamble.md`); bản chung mọi dự án ở `~/.claude/agy/`
và `~/.claude/opencode/`.

## 1. Model DeepSeek trên opencode (kiểm 2026-12-21, prompt `Reply OK`, `< /dev/null`)

Có **hai provider**, đừng lẫn:

| Model | Kết quả | Ghi chú |
|---|---|---|
| `opencode-go/deepseek-v4.1-flash` | chạy, ~3 s | **mặc định** (gói OpenCode Go); `cost` log ~0,002/lần |
| `opencode-go/deepseek-v4.1-flash-fast` | chạy, ~3 s | ~0,005/lần |
| `opencode-go/deepseek-v4-pro` | chạy, ~5 s | ~0,012/lần |
| `opencode/deepseek-v4.1-flash-free` | chạy, cost 0 | **dự phòng** khi hết quota Go; có giới hạn dùng (hết sau ~60 lần gọi đo đạc ngày 2026-12-21) |
| `opencode/deepseek-v4.1-flash`, `-fast`, `-ultra-fast`, `opencode/deepseek-v4-pro` | **HTTP 402** | nhánh `opencode/…` tính theo số dư API, không dùng gói Go |

Đơn vị `cost` theo log opencode, chưa đối chiếu với trang billing.

## 2. Độ trễ (đo 2026-12-21 03:30–03:45, mạng máy dev, trung vị)

`opencode run … --format json`, stdin đóng.

| Model | Prompt ngắn (5 lần) | Sinh ~300 từ (3 lần) | Token sinh | Tốc độ ước tính |
|---|---:|---:|---:|---:|
| `opencode/deepseek-v4.1-flash-free` | 3,8 s (3,2–4,2) | 45,3 s | 613 | ~15 tok/s |
| `opencode-go/deepseek-v4.1-flash` | 5,8 s (3,9–7,2) | 55,5 s | 588 | ~12 tok/s |
| `opencode-go/deepseek-v4.1-flash-fast` | 3,4 s (3,3–3,6) | 22,9 s | 628 | ~32 tok/s |
| `opencode-go/deepseek-v4-pro` | 5,8 s (4,6–7,2) | **184 s** | 565 | ~3 tok/s |

Tốc độ = token / (wall − wall ngắn). Mẫu nhỏ, chạy tuần tự; dùng để so thô. Opencode chỉ ghi text khi xong một khối
nên không đo được "token đầu tiên".

## 3. Khởi động và token đầu vào (đo 2026-12-21, `opencode-go/deepseek-v4.1-flash`, 3 lần/cấu hình, nhiễu ±1 s)

- `opencode --version` 0,4 s; `opencode models` 1,9 s; `run` ngắn 2,7–3,3 s. Sàn ~2,7 s là khởi động runtime + gọi
  model đặt tên phiên; tắt skill/plugin **không** giảm thời gian đáng kể.
- Token đầu vào mỗi lượt: 18 356 → **7 965** khi bật `OPENCODE_DISABLE_EXTERNAL_SKILLS=1` (−57 %) và
  `OPENCODE_DISABLE_CLAUDE_CODE=1`; `run.sh` đặt sẵn cả hai, vẫn ghi file đúng.
- `DISABLE_MODELS_FETCH`, `DISABLE_AUTOUPDATE`, `DISABLE_DEFAULT_PLUGINS`, `EXPERIMENTAL_DISABLE_FILEWATCHER`:
  không có khác biệt đo được.

## 4. Bẫy đã gặp

- **Model nhỏ đặt tên phiên tính tiền riêng** (2026-12-21 14:58): mặc định là `opencode/gpt-5.4-nano`, tính theo số
  dư API. Số dư trống thì stderr có `HTTP 402 … balance is empty` với `small=true agent=title` dù model chính chạy
  tốt; bản `run.sh` cũ coi đó là hết quota, dừng việc S5 sau 12 s và chuyển sang model free. Sửa: `run.sh` đặt
  `OPENCODE_CONFIG_CONTENT={"small_model":"<model đang chạy>"}` và bỏ dòng `small=true` khi dò quota. Kiểm: chạy
  `Reply OK` sau khi sửa, `rc=0`, 0 dòng `small=true` trong stderr.
- **Hết quota không báo lỗi trong luồng JSON:** opencode âm thầm thử lại tới hết timeout; chỉ stderr có
  `Free usage limit reached` hoặc `HTTP 402`. `run.sh` canh `<log>.err` (`--print-logs --log-level ERROR`), thấy là
  dừng và chuyển model dự phòng; đứng im `OPENCODE_IDLE` giây (mặc định 300) cũng dừng.
- **stdin mở thì treo:** chạy từ Bash tool/pipe mà không `< /dev/null` thì `opencode run` chờ input (treo 150 s).
- **Đứng im ~10 phút ở bước tổng kết** của phiên dài: 4/9 lần chạy ngày 2026-12-20 (trước khi đăng nhập). Sau đăng
  nhập, 1 lần thử lại đúng việc từng treo (T5a) xong `rc=0` trong 827 s nhưng tốn 65 bước, 382 383 input, 20 093
  output, 103 528 reasoning (lần cũ 10 bước, 55 318 input). `run.sh` có `timeout 1200`; không nối phiên cũ bằng `-s`.
- **Opencode tự chạy `cargo`/gate** thì treo ở shell (viết cú pháp PowerShell vào bash) → cấm trong `preamble.md`.
- **Test do opencode viết phải đọc lại:** từng đặt tên biến trùng tên hàm làm test fail (lộ lỗi L9 thật,
  `docs/20261221.md`).
- **Opencode không build nên có thể để lại lỗi kiểu:** đợt S12–S20 có 2/9 việc không biên dịch (`String` thay `&str`, thiếu `&'static`). Luôn `cargo build` trước khi chạy gate dài.
- **Lỗi nhỏ phải soát:** đợt dọn slop (S4) thêm `.clone()` trên `&'static str` (clippy `clone_on_copy`).

## 5. Các đợt đã chạy

| Đợt | Việc | Kết quả | Doc |
|---|---|---|---|
| 2026-12-20 | T1–T5: borrow, codegen, `E5003`, dòng lỗi runtime, gate `mutate` | qua gate, áp vào cây chính | `docs/20261221.md` §7 |
| 2026-12-21 | S1–S7: dọn slop (đường dẫn chết, hàm chết, vòng module, test `sleep`) | xem doc | `docs/slop.md` §7–8 |
| 2026-12-21 | S9–S11: gộp helper `flow-tools`, tách `e2e::run`, cắt vòng `api`↔`api_async` | 3/3 qua gate, không sửa thêm ngoài `fmt` | `docs/slop.md` §9 |
| 2026-12-21 | S12–S20: tách `m0`, gộp chép `flow-tools`/`flow-std`/`jobs`/`tools/wasm`, xoá `spike/gui-actor`, `docs/README.md` | 9/9 qua gate; 2 lỗi biên dịch nhỏ (kiểu tham số) người điều phối sửa | `docs/slop.md` §11 |
| 2026-12-21 | S21–S22: lịch sử `specs/language.md` → `CHANGELOG.md`; tách `package::run` | 2/2 qua gate; người điều phối sửa câu mở đầu CHANGELOG và `fmt` | `docs/slop.md` §12 |
| 2026-12-22 | A–G: vá capability và panic theo `docs/pony.md` (security audit) | 7/7 qua gate; người điều phối hoàn lại việc đưa E3001 lên đầu `check_call` (làm đổi ca âm) và sửa mã thoát sai trong test mới | `docs/pony.md` "Đã sửa" |
| 2026-12-22 | H–O: trần lồng parser, `json.set`, WS buffer, pg timeout, P2/P3/P4/P7 | 8/8 qua gate; người điều phối tách bộ đếm một ngôi/lambda (bản đầu báo nhầm `a - b - c` dài), dời doc comment, sửa AGENTS.md | `docs/pony.md` "Đã sửa" |
| 2026-12-22 | P–Y: redirect HTTP, URL redis, gRPC unary, tên Windows trong scope, khoá `[limits]` lạ, duration tràn, `math.rs` | 7/7 qua gate, không cần sửa thêm ngoài `fmt` | `docs/pony.md` "Đã sửa" |
| 2026-12-22 | S5, H16, P37: chọn service theo listener, trần body HTTP client, trần output `process.run` | 3/3 qua gate; người điều phối sửa lỗi biên dịch ở `send_async` (đưa `FlowError` vào `network_error`), cho `http.download` ghi stream vào `.part` thay vì trần 64 MiB, sửa clippy `is_none_or` | `docs/pony.md` "Đã sửa" |
| 2026-12-22 | R1–R3, G5: trần stack `E4005` trong `checkpoint`, thân sync chạy thread 32 MiB, spec; xoá `gui_actor` | 4/4 qua gate; người điều phối thêm `run_large_stack` cho wasm, gọn `from_panic`, `allow(unconditional_recursion)` cho test, tự `cargo update` serde_json, sửa lỗi build web có sẵn (crate `main_wasm` trùng tên làm `game-check` phục vụ nhầm wasm) | `docs/pony.md` "Đợt 5" |
| 2026-12-22 | T1–T5 (agy `gemini-helium-high`): L9, gợi ý E2001, đầu ra CLI, gRPC `blocking_call`, `stateless_op` pg | 5/5 sửa đúng thiết kế; người điều phối lọc tên mangle khỏi gợi ý, chuyển test E2001 sang `function/` (`flow test` của `e2e` đòi build được), bỏ một mục thừa trong `SESSION_FNS`, tự thêm hạn ghi monitor | `docs/pony.md` "Đợt 6" |

## 6. Antigravity CLI (`agy`) headless — mặc định từ 2026-12-22

Lần thử đầu ghi ngay dưới; chọn model, chặn lệnh shell và dự phòng ở 6.1–6.3. `agy` 1.6.2 cài ở `%LOCALAPPDATA%\agy\bin` (không nằm trong PATH của Git
Bash), đăng nhập Google OAuth sẵn.

- **Điều khoản:** Section 6 của [Antigravity Additional Terms](https://antigravity.google/terms) cho phép chạy bản
  không sửa đổi "như tool/subagent từ harness khác" và headless; cấm lấy OAuth token ra dùng ngoài, biến harness thành
  proxy model thô, chia gói cho nhiều người. Section 5: nội dung gửi đi được dùng cải thiện model và có thể được người
  xem, nên chỉ giao phần code chấp nhận gửi ra ngoài.
- **Lệnh** (Git Bash; PowerShell 5.1 không có `<` và làm mất dấu `"` trong JSON nội tuyến):
  `cd <worktree>; agy -p "$(cat prompt.md)" --mode accept-edits --sandbox --output-format stream-json --print-timeout 10m --settings '{"trustedWorkspaces":["<worktree>"]}' < /dev/null > log.jsonl 2> log.err`.
  `--settings` chỉ áp cho phiên, không ghi vào `~/.gemini/antigravity-cli/settings.json`.
- **Việc thử:** sửa 3 dòng tiêu đề/mô tả trong `docs/release.md`, `docs/kpi.md`, `docs/README.md` (worktree
  `oc/agy1`). Kết quả: diff đúng từng chữ, không chạy lệnh shell nào (đọc 3 file → sửa 3 file → đọc lại kiểm),
  `check-m0` PASS trên cây chính.
- **Số đo (một lần, mạng máy dev):** 26 s wall (22,8 s theo `result.duration_seconds`); token input 26 311,
  output 1 314, thinking 658, cache_read 60 034. Model: mặc định của tài khoản; `init` không ghi tên model khi không
  đặt `--model`.
- **Ghi chú:** `init.permission_mode` vẫn báo `request-review` dù đặt `--mode accept-edits`, nhưng sửa file vẫn chạy.
  Token đọc từ sự kiện `result.usage` (cộng dồn cả phiên), không cần `sum-tokens.py`.
- **Chưa đo:** việc sửa code Rust/Flow, độ ổn định qua nhiều lần chạy, hạn mức gói (`agy usage`).

### 6.1 Chọn model (đo 2026-12-22, một lần mỗi model, mạng máy dev)

Prompt "viết đúng 150 từ tiếng Việt giải thích git rebase, không dùng tool", `--output-format json`:

| Model | `duration_seconds` | output token | số từ |
|---|---:|---:|---:|
| `gemini-4-hydrogen-medium` | **13,9** | 3 311 | 153 |
| `gemini-helium-medium` | 16,3 | 3 515 | 158 |
| `gemini-4-neon-medium` | 27,2 | 3 609 | 156 |
| `gemini-4-carbon-medium` | 41,6 | 4 001 | 157 |

**Từ 2026-12-25 người dùng chốt `gemini-4-neon-medium` làm mặc định** (đánh giá/lập kế hoạch: `gemini-4-neon-high`).
Lúc đầu chốt `gemini-4-hydrogen-medium` (nhanh nhất). Cùng ngày người dùng chốt lại **`gemini-helium-high`** làm
mặc định (`AGY_MODEL` để đổi); prompt "Reply OK" với helium-high: 2,4 s. Chưa đo helium-high trên việc sửa code,
chưa so chất lượng sửa code giữa các model.
Prompt "Reply OK" tốn ~17 300 token input mỗi lượt (system prompt + 60 tool của agy), gấp đôi opencode đã tối ưu
(7 965, mục 3). Hạn mức: `agy usage` báo hai nhóm (Gemini; Claude và GPT), mỗi nhóm có trần 5 giờ và trần tuần.

### 6.2 Chặn lệnh shell

`--settings '{"permissions":{"deny":["command(regex:.*)"]}}'` chặn được: yêu cầu chạy `cargo --version` trả
`BLOCKED: Permission denied ... matches a user-configured deny rule`. `tools/agy/run.sh` luôn đặt luật này, cùng
`trustedWorkspaces` = worktree, `--mode accept-edits --sandbox`, `--print-timeout 20m` (đổi bằng `AGY_TIMEOUT`).
Thử trên repo nháp (đổi `a - b` thành `a + b`): đúng, 15 s, input 25 457, output 784, thinking 339, cache 49 132.

### 6.3 Dự phòng sang opencode

Khi sự kiện `result` không phải `SUCCESS` và lỗi/stderr khớp `quota|limit reached|rate limit|resource exhausted|429|…`,
`run.sh` ghép `tools/opencode/preamble.md` + nhiệm vụ rồi `exec tools/opencode/run.sh` (log `<prefix>.opencode.json`).
Kiểm bằng `AGY_BIN` trỏ tới script giả in `Five Hour Limit reached`: chuyển đúng, opencode sửa đúng file.
Lần kiểm này lộ hai lỗi có sẵn của `tools/opencode/run.sh`, đã sửa:
- PATH ghép `$APPDATA/npm` khi `$APPDATA` ở dạng Windows → shim npm tìm `C:\Program Files\Git\Users\...` (mất ổ
  đĩa), opencode không chạy. Nay dùng `$(cygpath -u "$APPDATA")/npm`.
- opencode không chạy được (log rỗng) mà vẫn báo `done`. Nay báo `fail` và chuyển model dự phòng.

Chuỗi lỗi hạn mức thật của agy chưa gặp lần nào; regex đoán theo tên hạn mức trong `agy usage` ("Five Hour Limit",
"Weekly Limit" + "reached"/"exceeded") và lỗi HTTP thường gặp. Gặp chữ khác thì thêm vào `QUOTA_RE` trong `run.sh`.

### 6.4 Bẫy gặp khi chạy đợt đầu (2026-12-22)

- **PATH:** `bash.exe` gọi từ PowerShell (không `-l`) không có `/usr/bin` → `cat`, `sed`, `cygpath` "command not found",
  prompt rỗng (`Error: empty prompt`). `run.sh` nay tự `export PATH="/usr/bin:/mingw64/bin:$PATH"`.
- **MCP server cài sẵn:** agy tự gọi MCP `augment-context-engine` (cài trong `~/.gemini`); headless không hỏi được quyền
  `mcp` nên phiên kết thúc với `response` rỗng mà `status` vẫn `SUCCESS` (`denied_actions: [mcp]`). `mcp(regex:.*)` **không**
  khớp (`regex:` chỉ cho `command`); dùng `mcp(*)`. `run.sh` chặn `mcp(*)` và báo `EMPTY` khi `response` rỗng.
  Với `mcp(*)`, lời gọi MCP chỉ lỗi một bước rồi agy làm tiếp (phiên T2 lần 3 xong), nhưng vẫn tốn một lượt; từ
  2026-12-23 preamble cấm hẳn MCP. Phiên thử (tìm hàm + thư mục test, ghi 3 dòng): 0 lời gọi MCP, 24 `read_file`,
  99 s, input 189 742, output 5 782, thinking 4 198, cache_read 921 388, kết quả đúng. Server đó trỏ vào workspace
  của dự án khác và gửi code sang dịch vụ ngoài (Augment), nên không bật lại cho agy ở repo này. 2026-12-23: đã tắt (`agy mcp disable augment-context-engine`; bật lại: `agy mcp enable …`).
- **Target-dir dùng chung giữa worktree:** cargo dùng lại binary build ở worktree khác; trước 2026-12-24 `flow-tools`
  đọc gốc repo từ `env!` nên có thể chạy gate trên worktree cũ. Đã sửa (`docs/pony.md`, "Nợ công cụ"); vẫn nên chạy
  gate sau khi gộp ở chính cây master.
- **Chạy song song trong một worktree** được khi các phiên sửa file khác nhau; file docs chung (`docs/pony.md`) để người
  điều phối tự sửa. Không build trong worktree lúc agy đang sửa (build có thể đọc file sửa dở).
- Token đợt này (`tools/agy/sum-tokens.py`): 5 phiên thành công input 265 459, output 48 429, thinking 33 948,
  cache_read 959 387; 2 phiên T2 hỏng vì MCP input 114 801, output 3 864, thinking 2 379, cache_read 133 340.
