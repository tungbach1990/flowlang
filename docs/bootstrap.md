# Bootstrap — snapshot Rust của `flowc`

Từ 2026-12-11, bootstrap của Flow **không** bắt đầu từ `crates/flow-compiler` (seed Rust viết
tay) nữa, mà từ **snapshot Rust đã check-in**: `bootstrap/flowc/`. Cách làm giống `boot/` của
OCaml: repo giữ một bản Rust do chính compiler Flow sinh ra, đủ để dựng compiler đầu tiên từ
một checkout sạch chỉ với Rust toolchain.

## 1. Vì sao

| Trước | Sau |
|---|---|
| `flow.exe` phát hành là binary do Flow build, nhưng muốn có nó phải có seed Rust | Checkout sạch + Rust toolchain là dựng được `flowc` |
| "Self-host" chứng minh bằng fixed point stage1→2→3 **bên trong** một lần chạy gate | Fixed point chứng minh **từ snapshot**, không cần seed |
| Sửa một API phải sửa cả `flow-compiler` (Rust) lẫn `compiler-v3` (Flow) | Sửa một chỗ; snapshot chỉ sinh lại khi cần |

Điều **không** đổi: `crates/flow-core` và `crates/flow-std` (runtime, FFI, tokio, Win32, wasm
ABI) vẫn là Rust vĩnh viễn — xem `specs/bootstrap-gaps.md`.

## 2. Thành phần

```
bootstrap/flowc/Cargo.toml   # manifest: feature flow-core/flow-std mà Rust sinh ra cần
bootstrap/flowc/main.rs      # Rust do compiler Flow sinh ra, ~1031 KB — KHÔNG sửa tay
```

`main.rs` là `flowc` (CLI). Tập feature trong `Cargo.toml` do compiler suy từ **API id/flag của
AST** (`FeatureFlags`), không dò chuỗi Rust:

| Crate | Feature | Suy từ |
|---|---|---|
| `flow-core` | `async`, `cron`, `time`, `alloc-stats`, `arc-strings` | `has_async`/service → `async`; job `cron` → `cron`; API `core.time.*` → `time`; `[observability]` → `alloc-stats`; `arc-strings` chỉ còn trong snapshot: từ 2026-12-23 feature rỗng, `FlowString` luôn bọc `Arc`, compiler-v3 không bật nữa |
| `flow-std` | `http`, `desktop`, `gui`, `vision`, `obs`, `async`, `db-*` | API prefix (`http.`/`ws.`, `desktop.`, `gui.`, `vision.`, `pg.`, `redis.`); service → `http`+`async`; `--obs-address` → `obs` |

Cùng tập feature được dùng trực tiếp khi `flowc` dựng `Cargo.toml` (không còn marker/needle).
`flow-cli build` (host) chuyển nguyên việc dựng project + cargo cho `flowc build`; đổi bảng feature
trong `compiler-v3/cli/main.flow` ⇒ cần build lại compiler.

## 3. Chuỗi bootstrap và cách kiểm

```powershell
cargo run -p flow-tools -- bootstrap-check
```

Gate làm hai việc độc lập:

**A. Fixed point từ snapshot** (không dùng seed):
1. `cargo build bootstrap/flowc` → `flowc0`
2. `flowc0 emit compiler-v3/cli/main.flow` → `S1` (2026-12-17: 1 325 750 byte)
3. build `S1` → `flowc1`
4. `flowc1 emit` cùng nguồn → `S2`
5. **PASS chỉ khi `S1 == S2` từng byte**

**B. (đã bỏ 2026-12-11)** Bước "seed còn hiểu source compiler" không còn chạy: snapshot giờ được
sinh lại **từ `flowc`**, nên seed không là mắt xích của chuỗi. Từ 2026-12-16 `checker-parity` chỉ
kiểm `flowc` hiện tại với kỳ vọng trong `checks/negative/`; fixed point của snapshot do
`bootstrap-check` giữ, còn snapshot chỉ cần sinh lại khi codegen đổi (đổi luật checker không bắt
buộc sinh lại snapshot).

(`bootstrap` 6,9 s · `gen1` · hai lần emit · nhánh seed). Lần đầu (cache nguội) ~60–90 s.

## 4. Nâng snapshot (khi nào, làm sao)

Nâng khi: `compiler-v3` đổi cú pháp/API mà snapshot hiện tại **không hiểu** (flowc3 from snapshot báo
lỗi seed-style), hoặc khi muốn snapshot phản ánh codegen mới nhất. Từ 2026-12-11 không còn "gate B"
để nhắc — dấu hiệu là `selfhost-cli` đỏ ở stage build flowc1.
```powershell
# 1. Sinh lại từ compiler đang dùng (flowc3), rồi **copy file đã hợp nhất**:
#    `--emit-rust` in Rust của *từng unit* (nhiều header @generated) — không dùng làm snapshot.
flow build compiler-v3/cli/main.flow --out /tmp/flowc-check.exe

# `flowc` ghi file đã hợp nhất vào `target/flow-build/<sanitize(dir entry)>_<stem>/src/main.rs`
# (2026-12-15: thêm dir để hai entry `main.flow` ở thư mục khác nhau không đè nhau). Lệnh trên
# chạy từ gốc repo với đường dẫn tương đối nên thư mục là `compiler_v3_cli_main`.
Copy-Item target/flow-build/compiler_v3_cli_main/src/main.rs bootstrap/flowc/main.rs -Force
# Kiểm nhanh: bản CLI phải có chuỗi "lệnh lạ"
Select-String -Path bootstrap/flowc/main.rs -Pattern 'lệnh lạ' -Quiet

# 2. Kiểm: fixed point từ snapshot vẫn đúng
cargo run -p flow-tools -- bootstrap-check

# 3. Commit snapshot CÙNG thay đổi source compiler, cùng một commit
```

Nếu tập feature đổi, sửa `bootstrap/flowc/Cargo.toml` trong cùng commit; gate A sẽ đỏ nếu
manifest thiếu feature (build `S1` hỏng).

## 5. Giới hạn đã biết

- **Snapshot không trùng byte với bản seed tự sinh.** Hai codegen còn lệch nhau (ví dụ seed phát
  `(ran.stderr.clone()).clone()` nơi `flowc` phát `(ran.stderr).clone()` — nhóm C của
  `specs/bootstrap-gaps.md`). Vì vậy gate so `S1` với `S2`, **không** so snapshot với `S1`.
- Snapshot là Rust **sinh tự động**: review nó như artifact, không review từng dòng. Muốn đọc
  logic thì đọc `compiler-v3/**`.
- Snapshot chỉ phủ phần compiler; muốn build chương trình Flow cần thêm `crates/` trong cùng
  checkout (đường dẫn tương đối `../../crates/`).
- Không có snapshot cho nền khác: `bootstrap/flowc` build cho host hiện tại.

## 6. Golden của codegen thuộc về `flowc`, không phải seed (2026-12-11)

Cho tới hôm nay, "đúng" của codegen được canh bằng cách so Rust sinh ra với **seed Rust**
(`crates/flow-compiler`). Chặn đường: seed đã đóng băng (PLAN §17.4), nên bất kỳ thay đổi codegen
có chủ ý — ví dụ tham số mượn suy ra của P2 bước 5 — sẽ làm `flowc` khác seed, và gate sẽ đỏ dù
thay đổi đúng.

Đổi baseline:

| | Trước | Sau |
|---|---|---|
| Golden | `crates/flow-compiler/tests/golden/*.rs` do **seed** sinh | `tests/golden-v3/*.rs` do **flowc** sinh |
| Sinh lại | `FLOW_UPDATE_GOLDEN=1 cargo test -p flow-compiler` | `cargo run -q -p flow-tools -- golden --write` |
| `e2e` canh | flowc vs seed | flowc vs `tests/golden-v3/` |

Golden seed vẫn còn và vẫn chạy (`cargo test -p flow-compiler`, 16 file) — nó là đối chứng lịch
sử, sẽ bị xoá cùng seed ở P1.2.

Quy tắc từ giờ: đổi codegen có chủ ý ⇒ chạy `flow-tools golden --write` **trong cùng commit**, và
`flow-tools e2e` phải xanh. Không sửa tay file golden.

## P1.2 — chuyển mắt xích đầu từ seed sang snapshot (2026-12-11)

Trước: `seed Rust → flowc1 → flowc2 → flowc3`. Sau: **`snapshot bootstrap/flowc` → flowc1 → flowc2 → flowc3**.

Vì sao: seed đóng băng (PLAN §17.4) nên **không hiểu cú pháp mới** của `compiler-v3`. Ba lần liên
tiếp (lượt 29–34) viết tính năng mới trong compiler đều chết ở stage 1 vì seed, dù `flowc3` hiểu.
Bỏ seed khỏi chuỗi thì `compiler-v3` được tự do dùng ngôn ngữ mà chính nó hỗ trợ.

Đã làm:

| Việc | Chỗ sửa |
|---|---|
| Sinh lại snapshot từ `flowc3` | `bootstrap/flowc/main.rs` — **640 742 B** (trước 561 217 B) |
| `selfhost-cli` mắt xích đầu = snapshot | `crates/flow-tools/src/selfhost_cli.rs`: `build_snapshot()` + `FLOW_HOME` cho binary build ở thư mục tạm |
| Bỏ "stage B" (seed hiểu source) | `crates/flow-tools/src/bootstrap_check.rs` |
| Sửa lệnh nâng snapshot | `docs/bootstrap.md` §4 — `--emit-rust` in **từng unit**, phải copy file đã hợp nhất `target/flow-build/<sanitize(dir)>_<stem>/src/main.rs` (2026-12-15: thêm dir để tách entry cùng stem) |

Đo được (2026-12-11, máy dev): `suite` **51 ca / 59,8 s** (trước 90,9 s), `selfbuild` **41,6 s**
(trước 73,1 s) — vì không còn build seed cho mỗi lần chạy. `bootstrap-check` fixed point
**640 743 byte** giống từng byte. `selfhost-cli` PASS cả ba stage.

Đánh đổi: mất bảo đảm "seed vẫn dựng lại được compiler". Bù lại snapshot là Rust đã check-in nên
checkout sạch vẫn dựng được `flowc`; `bootstrap-check` giữ fixed point, `checker-parity` kiểm
`flowc` với kỳ vọng `checks/negative/`.
## 7. P1.4 bước 1: `flow build` dùng `flowc` (2026-12-11)

`flow-cli` (Rust) giờ phát Rust qua **`flowc`** — compiler self-host do chính Flow build — khi tìm
thấy nó:

1. biến môi trường `FLOWC` (đường dẫn tuyệt đối), hoặc
2. `target/selfhost-cli/flowc3.exe` (hoặc `flowc.exe`).

Không tìm thấy thì rơi về seed Rust `crates/flow-compiler` như trước.

```powershell
$env:FLOWC = (Resolve-Path target/selfhost-cli/flowc3.exe).Path
flow build demos/3d-math/main.flow --out out.exe    # phát Rust qua flowc
```

Giới hạn hiện tại (cố ý):
- Chỉ đường **native**: `flowc build --target web` trả đường dẫn dist chứ không phải text Rust, nên
  wasm vẫn dùng seed Rust.
- Không dùng `flowc` khi có `FLOW_OBS` trỏ địa chỉ cụ thể (flowc chưa nhận tham số đó).
- `flow check --ir`, `flow ai context` vẫn gọi seed Rust (chưa có lệnh tương ứng ở flowc).

Bằng chứng: `cargo test -p flow-cli` **38/38** (24 test build thật qua đường mới), `flow-tools e2e`
15 ví dụ chạy đúng, `flow build demos/3d-math` ra binary chạy đúng.
## 8. Seed Rust đã bị xoá (2026-12-11, lượt 98)

`crates/flow-compiler` **không còn tồn tại**. Từ đây:

- Compiler của Flow là `compiler-v3/**` (viết bằng Flow) + snapshot `bootstrap/flowc/main.rs`.
- `flow-cli` chỉ là lớp gọi `flowc`: `check`, `build` (native + wasm), `fmt`, `emit --ir`, `caps`,
  `inspect`, `diff`, `ai` — mọi lệnh đều chạy compiler self-host.
- Không tìm thấy `flowc` thì các lệnh báo lỗi rõ (`cần flowc … chạy cargo run -p flow-tools --
  selfhost-cli`), không còn nhánh "âm thầm dùng seed".

Hệ quả cho người dùng/CI:

```powershell
cargo run -p flow-tools -- selfhost-cli   # một lần, tạo target/selfhost-cli/flowc3.exe
flow build main.flow                      # từ đây mọi build đi qua flowc
```

`FLOW_OBS=<addr>` được truyền qua `flowc build --obs-address` (không còn cần đường seed).

Điều đã mất (đánh đổi có ý thức): trước đây seed là "bản độc lập" để đối chiếu chẩn đoán.
`checker-parity` (cập nhật 2026-12-16) chỉ chạy **`flowc3`** trên `checks/negative/` và so mã lỗi
với kỳ vọng ổn định; snapshot `bootstrap/flowc` do `bootstrap-check` / `selfhost-cli` kiểm fixed
point. Gate không còn đòi sinh lại snapshot mỗi lần đổi luật checker.