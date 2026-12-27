# Ma trận môi trường

Cùng một bộ kiểm, chạy trên từng môi trường. Mục tiêu: **cùng một source Flow chạy được ở
Windows và Linux** (`specs/platform.md`).

## Cách chạy tại máy dev (Windows)

```powershell
# chỉ những gì có sẵn (PowerShell + Git Bash)
powershell -File tools/matrix/run-all.ps1

# thêm Ubuntu + Alpine trong Docker (cần Docker Desktop đang chạy)
powershell -File tools/matrix/run-all.ps1 -WithDocker
```

Bộ kiểm mỗi môi trường (`tools/matrix/run.sh`, chạy được cả `sh` của Alpine):

1. `flow-tools selfhost-cli --quick` (dựng `flowc`, các bước sau cần nó)
2. `cargo test -q --workspace`
3. `cargo build -q -p flow-cli`
4. `flow test` (20 chương trình conformance)
5. `flow build examples/hello.flow` (build thật bằng cargo)

Log: `target/matrix/<môi-trường>-<bước>.log`.

## Kết quả (đo ngày 2026-12-05, máy dev Windows)

| Môi trường | cargo test | flow test | build hello | Ghi chú |
|---|---|---|---|---|
| PowerShell (Windows, msvc) | ✅ | ✅ | ✅ | 4/4 |
| Git Bash (`C:\Program Files\Git\bin\bash.exe`) | ✅ | ✅ | ✅ | 4/4 |
| Docker `rust:1-bookworm` (Ubuntu, glibc) | ✅ | ✅ | ✅ | 4/4 |
| Docker `rust:1-alpine` (musl) | ✅ | ✅ | ✅ | 4/4 — musl chạy được |
| macOS (GitHub Actions) | ⏳ | ⏳ | ⏳ | **chưa kiểm** — repo chưa có remote |

macOS: `cargo check -p flow-std --target x86_64-apple-darwin` đã xanh (cross-check trên máy
dev), tức là biên dịch được; chạy thật phải chờ CI có remote.

## Bộ gate đầy đủ trên Linux (2026-12-26, bản 0.5.0)

Container `flow-matrix-ubuntu` (Debian bookworm, x64, Rust 1.90.0, 20 CPU của i7-14700K), mã lấy bằng `git archive` nên không
dính file của máy Windows. Lệnh: `cargo build -p flow-tools -p flow-cli`, rồi `flow-tools <gate>`.

| Gate | Kết quả |
|---|---|
| `selfhost-cli` | PASS: ba tầng giống byte (1 793 268, bằng Windows), build 59/59 chương trình |
| `bootstrap-check`, `golden`, `determinism` | PASS |
| `checker-parity` | 338/338 |
| `check-build-parity` | 190/190 chương trình build được |
| `suite` | 92/92 |
| `e2e`, `check-m0`, `check-docs`, `check-demos`, `check-examples`, `check-packages` | PASS |
| `cargo test --workspace` | đạt |

Lỗi chỉ lộ trên Linux, đã sửa: `selfhost-cli` ghi `flowc3.exe` nên mọi gate sau báo thiếu `flowc`; `vision.find` và
`vision.pixel_search` ở bản stub lệch chữ ký nên `examples/desktop.flow` và `demos/screenshot-monitor` không build được
(test canh: `crates/flow-std/tests/platform_stubs.rs`).

Chưa chạy trên Linux ở lần này: `clippy`, `cargo test --all-features`, `wasm-check`, `game-check`, Alpine, gói phát hành.

## Bộ gate đầy đủ trên Linux (2026-12-27, bản 0.7.0)

Cùng container và cách làm như trên, giới hạn 14 CPU.

| Gate | Kết quả |
|---|---|
| `selfhost-cli --quick`, `bootstrap-check` | PASS: ba tầng giống byte (2 172 288, bằng Windows) |
| `golden`, `determinism`, `check-m0`, `check-docs`, `check-examples`, `check-demos`, `check-packages`, `e2e` | PASS |
| `checker-parity` | 357/357 |
| `check-build-parity` | 202/202 chương trình build được, 289 ca âm bị chặn |
| `suite` | 110/110 |
| `cargo test --workspace --no-fail-fast` | 338 đạt, 1 hỏng: `obs_flush` (test chập chờn, đã sửa ở 0.8.0, xem `release.md`) |

Lỗi chỉ lộ trên Linux, đã sửa: `path.join(["/root", …])` làm mất `/` ở đầu, nên mọi cache của Flow nằm trong thư mục project.
`check-packages` (thêm từ 0.6.0, lần đầu chạy trên Linux) bắt được. Test canh: `tests/suite/function/path-join-root`.

Chạy thêm sau khi CI GitHub lần đầu chỉ ra lỗi (sau bản 0.7.0): `clippy` trên Linux (có và không `--all-features`) sạch;
Alpine (musl) đạt 5/5 bước của `tools/matrix/run.sh`.

Chưa chạy trên Linux ở lần này: `cargo test --all-features`, `wasm-check`, `game-check`, gói phát hành.

## Gói phát hành Linux x64 (2026-12-27, bản 0.8.1)

Lệnh: `sh tools/release/linux.sh`. `suite` 113 ca đạt với `flow` tĩnh trong Debian bookworm. Sau đó dùng gói như người mới
(`tools/release/smoke.sh`): không phải root, không có Rust, chỉ thêm `curl` và `gcc`.

| Bản Linux | `init`, `run`, `test` | `build --release` | Server + `ws.connect` | `build --target web` |
|---|---|---|---|---|
| Ubuntu 20.04 | đạt | đạt | đạt | đạt |
| Ubuntu 24.04 | đạt | đạt | đạt | đạt |
| Debian 12 | đạt | đạt | đạt | đạt |
| AlmaLinux 8 | đạt | đạt | đạt | đạt |
| Alpine 3.20 (musl) | chỉ `flow check`; `flow build` báo `E5001` | – | – | – |

Lỗi chỉ lộ trên Linux, đã sửa: `flow` không tự cài được bộ dịch (`could not create home directory … File exists`).

## Phát hiện từ lần đo đầu

- **`flow-std` không build được trên Linux**: `pub mod gui;` vô điều kiện nhưng `gui.rs` gọi
  Win32 (crate `windows` chỉ có trên Windows). Đã gate theo `target_os`.
- **3 test CLI giả định cache cargo ấm**: chúng ép `--offline` cho project sinh ra, nên trên
  máy/container sạch thì cargo không phân giải được phụ thuộc (gặp `pin-project-lite` bị yank).
  Đã bỏ `--offline` khỏi các test đó và thêm một test riêng kiểm đường offline *sau khi* cache
  ấm.
- **2 test cũ khẳng định E2015 lúc biên dịch theo nền** — trái hợp đồng mới; đã đổi thành
  "type-check được ở mọi nền".
- **Alpine dùng `pkgconf`, không phải `pkg-config`** (tên gói khác).

## Chưa làm

- Smoke X11 thật (`Xvfb` + `xterm` + `wmctrl`/`xdotool`) cho backend `desktop` trên Linux —
  bước tiếp theo; hiện backend Linux mới chỉ `cargo check`, **chưa chạy lần nào**.
- macOS chỉ cross-check biên dịch.