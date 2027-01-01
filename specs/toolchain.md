# Toolchain Rust — `flow build` không cần Rust có sẵn

Flow biên dịch chương trình bằng cách sinh Rust rồi gọi `cargo`. Máy đích **không** phải cài Rust hay
Visual Studio: lần `flow build`/`flow run` đầu tiên, `flow` tự tải đúng phiên bản đã ghim vào cache riêng.
Cài đặt nằm ở `compiler-v3/cli/toolchain.flow` (viết bằng Flow). `flow check` không cần bộ dịch.

## 1. Thứ tự chọn `cargo`

1. **`FLOW_TOOLCHAIN`** — biến môi trường trỏ tới thư mục toolchain (`<dir>/bin/cargo`). Dùng khi cơ quan
   có bản Rust nội bộ. Người đặt biến tự chịu trách nhiệm về phiên bản và linker.
2. **Chỉ trong repo dev** (không có `lib/crates`): `cargo` trong `PATH`, vì `rust-toolchain.toml` đã ghim.
3. **Bộ dịch do Flow quản lý** — `<cache>/toolchain/<id>/`; chưa có thì tải rồi cài.

Bản phát hành **không** dùng Rust có sẵn trên máy: phiên bản lệch sinh lỗi khó hiểu, và bản MSVC còn đòi
Visual Studio. Bộ dịch tự tải không đụng `PATH`, registry, `~/.cargo` hay `~/.rustup` của người dùng, và dùng
`CARGO_HOME` riêng nên `~/.cargo/config.toml` không ảnh hưởng tới build.

`<cache>` là `%LOCALAPPDATA%\flow` trên Windows, `~/.cache/flow` trên Linux (theo `XDG_CACHE_HOME`). Bộ công cụ
C không đọc được đường dẫn ngoài ASCII hoặc có dấu cách (`dlltool` gọi `as` không bọc nháy), nên khi
`%LOCALAPPDATA%` có một trong hai (tên người dùng `Nguyễn An`, `Nguyen An`) thì
`<cache>` là `%ProgramData%\flow-<SID>`: thư mục chỉ người đó, SYSTEM và Administrators có quyền; chủ sở hữu là
người khác ⇒ `E5001`. Vị trí được ghi ở `%LOCALAPPDATA%\flow\cache-dir.txt`. `FLOW_TARGET_DIR` do người dùng đặt
thì phải tự chọn đường dẫn ASCII không dấu cách.

## 2. Thành phần ghim

| Thành phần | Phiên bản | Nền | Ghi chú |
|---|---|---|---|
| Rust | 1.101.0, profile `minimal` | `x86_64-pc-windows-gnu`, `x86_64-unknown-linux-gnu` | khớp `rust-toolchain.toml` |
| `rustup` | 1.29.4 | cả hai | chạy dưới tên `rustup`, không phải `rustup-init`: không tự cài vào máy |
| w64devkit | 2.12.1 | Windows | `gcc` (linker + biên dịch C cho `ring`), `ar`, `dlltool` |
| `wasm-bindgen` | 0.2.130 | cả hai | chỉ tải khi `--target web`; khớp version crate trong `runtime.lock` |

Rust 1.90.0 → 1.101.0 (2026-12-28, bản 0.9.9): theo bản ổn định mới nhất. `rustup`, w64devkit và `wasm-bindgen` giữ nguyên. Người
dùng lên 0.9.9 tải bộ dịch mới ở lần build đầu; bản cũ nằm lại trong `<cache>/toolchain/1.90.0-r1` tới khi `flow cache clean`.

Windows dùng `-gnu` vì `-msvc` bắt cài Visual Studio Build Tools. Đổi phiên bản nào thì sửa bảng này trước (kèm lý
do), rồi sửa URL + SHA-256 trong `toolchain.flow` và tăng hậu tố `-rN` của `install_id()`: id mới là thư mục
mới, không bao giờ trộn hai bản. `flow cache clean` xoá bản cũ.

Đo 2026-12-24 (Windows 11, i7-14700K, mạng cáp quang, cache trống, `flow run examples/hello.flow` của gói):
**61 s** từ lúc chưa có gì tới lúc in `Hello, Flow`, gồm tải ~230 MB; bộ dịch chiếm 1 486 MB đĩa.

## 3. Offline

`--offline` (và biến `FLOW_OFFLINE=1`) cấm mọi lần tải: chưa có bộ dịch ⇒ `E5001`. Chuẩn bị máy không có mạng:
chạy `flow run` và `flow vendor` một lần lúc có mạng, hoặc chép nguyên `<cache>` từ máy cùng nền.

## 4. An toàn khi tải và cài

- Tải bằng `curl` (có sẵn từ Windows 10 1803), chỉ HTTPS kể cả khi bị chuyển hướng; theo `HTTPS_PROXY`.
- SHA-256 của `rustup`, w64devkit và `wasm-bindgen` **ghim trong binary `flow`**, so trước khi chạy hay giải nén;
  lệch ⇒ xoá tệp và `E5001`. Rust tải bởi `rustup`, nó tự kiểm hash theo manifest của static.rust-lang.org.
- Hai tiến trình cùng cài: khoá `<id>.lock` chứa pid, bên sau chờ; khoá của tiến trình đã chết được dọn.
- `ready` ghi sau cùng, khi `cargo`, `rustc`, `gcc` đã chạy được. Bị ngắt giữa chừng ⇒ lần sau cài lại từ đầu.
- Tiến độ in ra stderr; stdout của `flow run` chỉ có output của chương trình.

## 5. Giới hạn

- Cần mạng ở lần build đầu (trừ khi có `FLOW_TOOLCHAIN`), để tải bộ dịch và thư viện từ crates.io.
- Không cross-compile: build cho Linux phải chạy trên Linux. Linux cần `cc` của hệ thống (thiếu ⇒ `E5001` kèm
  lệnh cài) và `curl` để tải bộ dịch. Linux arm64 chưa hỗ trợ (`E5001`, dùng `FLOW_TOOLCHAIN`).
- Trên `windows-gnu`, `thread_local!` của std cấp phát ở lần dùng đầu: không dùng nó trong global allocator
  (`crates/flow-core/src/alloc.rs`). Rust 1.101 truy cập biến khởi tạo `const` trực tiếp, nhưng luật này vẫn giữ.
- Repo dev dùng MSVC, gói dùng `-gnu`: gate thường không phủ nền thứ hai. `flow-tools package` chạy thử
  `hello.flow` bằng bộ dịch tự tải.

## 6. Đóng gói phát hành — một thư mục, không cần repo

```bash
cargo run -p flow-tools -- package                 # build flowc3 rồi đóng gói vào dist/
cargo run -p flow-tools -- package --skip-build    # dùng target/selfhost-cli/flowc3.exe có sẵn
cargo run -p flow-tools -- package --out E:/ship   # đổi thư mục đích
```

Kết quả: `dist/flow-<version>/` (~9 MB, ~270 tệp), tự xoá bản cũ cùng tên. Lệnh tự chạy thử gói trong
một thư mục trống và hỏng nếu output sai hoặc có file lạ rơi vào đó.

### 6.1 Người dùng thấy gì, phần nào nằm trong `lib/`

Người dùng phổ thông không cần biết Flow dịch qua Rust. Vì vậy gốc gói chỉ có thứ họ dùng, mọi phần nội
bộ nằm trong `lib/`:

| Ở gốc gói | Nội dung |
|---|---|
| `flow.exe` | CLI do **Flow tự build** (snapshot → flowc1 → flowc2 → flowc3) |
| `README.md` | hướng dẫn dùng, sinh bởi `flow-tools package` (không phải README của repo) |
| `docs/` | chỉ `ai-guide.md`, `formal.md`, `packages.md`, `api-reference.md`, `api-examples.md` (danh sách cho phép `DOCS`); link trong tài liệu gửi đi mà trỏ ra ngoài gói là lỗi đóng gói |
| `specs/` | trừ `api-contract.md`, `bootstrap-gaps.md`, `kpi.md`, `toolchain.md` |
| `demos/`, `examples/`, `packages/` | mã Flow mẫu (`demos/orders-api` cần `packages/`) |
| `licenses/` | license của Flow và `THIRD-PARTY-NOTICES` |

| Trong `lib/` | Vì sao phải có |
|---|---|
| `lib/crates/flow-core`, `flow-std` | runtime (Rust) mà chương trình sinh ra liên kết vào. Compiler là 100 % Flow, runtime thì không |
| `lib/crates/*/tests/` | `flow-std` khai `[[test]]`; thiếu file ⇒ cargo không đọc được manifest |
| `lib/crates/runtime.lock` | chép thành `Cargo.lock` của project sinh ra |
| `lib/crates/vendor-manifest.toml` | manifest khớp `runtime.lock` cho `flow vendor` (`__CRATES__` điền lúc chạy) |
| `lib/Cargo.toml` | workspace tối thiểu hai crate kế thừa `version`/`edition`/dependency |
| `lib/templates/web`, `service` | template của `flow build --target web` và `flow init --service` |

`flow.exe` tìm từng tài nguyên (`find_resource`, `compiler-v3/cli/main.flow`) theo thứ tự `FLOW_HOME` →
cạnh chính nó → đi lên tối đa 5 cấp; mỗi chỗ thử đường dẫn trong `lib/` trước, rồi đường dẫn của repo.
Thiếu ⇒ `E5001`. `registry/` không nằm trong gói vì dữ liệu đã nhúng trong binary.

### 6.2 Khác biệt lúc chạy giữa gói và repo

Có `lib/crates` nghĩa là đang chạy bản phát hành. Khi đó:

- Project Rust sinh ra nằm ở `<cache>/flow/target/<phiên bản>/projects/<tên>` thay vì `target/flow-build/`
  của thư mục hiện tại, và không ghi `build/main.rs`. Muốn xem mã sinh ra: `flow emit`.
- `flow vendor` dùng `vendor-manifest.toml`, chạy được ở mọi thư mục.

`flow build`/`flow run` tự tải bộ dịch theo §1, không dùng Rust có sẵn trên máy.

`package` chỉ đóng gói cho nền đang chạy; gói Linux dựng theo §6.5.

### 6.3 Kiểm gói trước khi gửi

Chép gói ra ngoài repo, bỏ `FLOW_HOME`, rồi từ một thư mục trống:

```bash
flow --version
flow init --name thu && flow check src/main.flow && flow run src/main.flow
flow build src/main.flow --release --out thu.exe     # thư mục chỉ thêm đúng thu.exe
```

### 6.4 Không nằm trong gói (mọi nền)

- `target/`, `build/`, `dist/` cũ; `Cargo.lock` của repo (mô tả cả workspace dev).
- Mã nguồn compiler, `registry/`, `tests/`, tài liệu phát triển trong `docs/`, `AGENTS.md`, `PLAN.md`, `tools/`.

### 6.5 Gói Linux x64: `tools/release/linux.sh`

```bash
sh tools/release/linux.sh [commit]                          # → dist/flow-<version>-linux-x64.tar.gz
SMOKE_IMAGE=almalinux:8 sh tools/release/linux.sh [commit]  # chạy thử gói trên bản Linux khác
```

Không có Docker thì lấy gói từ CI: job `linux-package` (`ubuntu:20.04`) dựng bằng đúng script này và giữ artifact `flow-linux-x64`
14 ngày (`gh run download <run> -n flow-linux-x64 -D dist`).

Cần Docker, chạy được từ Windows (Git Bash) và Linux. Mã lấy từ commit (mặc định `HEAD`), không lấy cây đang sửa. Ba bước,
bước nào hỏng thì không có file ra (`tools/release/linux.Dockerfile`):

1. **Dựng `flow` trong Alpine**: file tĩnh (musl), nên không phụ thuộc glibc của máy người dùng. Đánh đổi: `flow check` chậm hơn
   bản glibc khoảng hai lần (đo 2026-12-27, container Ubuntu 20.04 trên i7-14700K: `demos/pm-web` 57–62 ms so với 23–24 ms,
   `compiler-v3/cli/main.flow` 2,9–3,1 s so với 1,5–1,9 s).
2. **Đóng gói trong Debian** bằng `flow-tools package --skip-build`, gồm trọn `suite` chạy bằng chính file đó.
3. **Chạy thử như người dùng** (`tools/release/smoke.sh`) trên `SMOKE_IMAGE` (mặc định `ubuntu:20.04`), không phải root, không có
   Rust: `init`, `check`, `run`, `test`, `build --release`, server cùng `ws.connect`, `build --target web`.

File nén không mang giờ và chủ file, nên cùng nội dung thì cùng byte. Layout như §6.1, `flow` thay cho `flow.exe`. Chương trình do
`flow build` tạo ra liên kết với **glibc của máy build**: chép sang máy có glibc cũ hơn thì có thể không chạy. Trên bản Linux dùng
musl (Alpine), `flow check` chạy được, còn `flow build` báo `E5001`: bộ dịch tự tải là bản glibc, phải cài Rust và đặt
`FLOW_TOOLCHAIN`.

## Dữ liệu nhúng lúc build (0.3.3)

`crates/flow-compiler/build.rs` quét `registry/*.toml` và nhúng vào seed:

| Nguồn | Ẩn vào | Dùng cho |
|---|---|---|
| `registry/<module>.toml` | `MODULES` | danh sách module dựng sẵn (`use`), API dispatch |
| `registry/types.toml` | `TYPES_TOML` | `Ty::rust`, `known_type` (kiểu opaque) |
| (feature) | — | suy từ AST/API id trong `flowc`; `flow-cli build` giao host build cho `flowc` |

Thêm file mới trong `registry/` là build lại (có `cargo:rerun-if-changed`). Bản Flow nhận cùng dữ
liệu qua `flow-tools emit-registry` → `compiler-v3/compiler/registry_data.flow`.
## Quy trình phát hành (bắt buộc `suite` xanh)

Bộ test một cửa nằm ở `tests/suite/` và chạy bằng `cargo run -p flow-tools -- suite`:

| Tầng | Nội dung | Số ca | Thời gian |
|---|---|---:|---:|
| selfbuild | seed → flowc1 → 2 → 3 → **4**; `flowc3` và `flowc4` phát Rust giống từng byte | 1 | 185 s |
| unit | một khái niệm ngôn ngữ mỗi ca | 31 | 4 s |
| function | tính năng dùng API thật (fs, json, log, quyền, `?`, move) | 86 | 12 s |
| syntax | cú pháp, khai báo, kiểu | 46 | 2 s |
| borrow | move, `inout`, alias, bắt biến | 49 | 2 s |
| logic | số học, chuỗi, bytes, collection, json, contract, parallel | 47 | 4 s |
| security | capability, path traversal, SQL, bí mật | 23 | 3 s |
| migration | chương trình của bản cũ, phải còn chạy y như xưa | 10 | 2 s |
| rust | `cargo test` của `flow-core`, `flow-std`, `flow-cli` | — | 89 s |
| perf | Flow không chậm hơn Rust quá 10% | 12 | 54 s |

Đo 2027-01-01, i7-14700K, Windows x64, cache ấm; các ca chạy song song. Quy ước từng tầng: `tests/suite/README.md`.
Bản Linux (§6.5) chạy cả tầng `rust` và `perf` trong Docker: **chưa chạy thử** từ khi thêm hai tầng này.

Quy trình, theo thứ tự:

1. `cargo run -p flow-tools -- suite` — đỏ thì dừng, không bump version.
2. Bump version (`Cargo.toml`, `flow_version()` trong `compiler-v3/compiler/manifest.flow` — nguồn duy nhất của `--version` và của so sánh `min_flow` (E5007), tài liệu nói "bản mới nhất").
3. `cargo run -p flow-tools -- suite` lại (version đổi thì selfbuild kiểm `--version` khớp).
4. `cargo run -p flow-tools -- package` — **tự chạy `suite` trước** (Linux: §6.5), rồi kiểm
   `runtime-lock --check` + `notices --check`, và từ chối đóng gói nếu đỏ;
   `FLOW_SKIP_SUITE=1` chỉ để debug, luôn in cảnh báo.
5. Kiểm gói theo §6.3 **trong một bản sao**, nén zip bản gốc. Tầng unit chạy bằng
   `<gói>/flow.exe test` với cwd = repo vì gói không còn kèm `tests/`.

Package Flow (`packages/`, `specs/packages.md`) có gate riêng: `cargo run -p flow-tools -- check-packages`
(`flow test` với cwd = từng package + build tất định `demos/orders-api` từ hai thư mục).

`flow test` (cả seed và `flowc`) chỉ chạy **tầng unit** — các tầng khác cần manifest và kỳ vọng
stderr riêng nên thuộc `suite`.
## 5. Bootstrap: dựng `flowc` từ snapshot (không cần binary Flow)

Từ 2026-12-11, dựng compiler đầu tiên **không** cần `flow.exe` nào có sẵn: repo giữ snapshot
Rust đã check-in ở `bootstrap/flowc/` (sinh tự động, không sửa tay). Yêu cầu duy nhất là
toolchain Rust pinned ở §2.

```powershell
cargo build --manifest-path bootstrap/flowc/Cargo.toml   # → flowc0
cargo run -p flow-tools -- bootstrap-check               # fixed point từ snapshot, 38 s (ấm)
```

Cách nâng snapshot, tập feature, và giới hạn: **`docs/bootstrap.md`** (một nguồn sự thật).
Bản thân `flow build` vẫn tự lo toolchain theo §1; mục này chỉ nói về đường bootstrap của chính Flow.
## 6. Cache build: `flow setup`

`flow build` biên dịch `flow-core`/`flow-std` (và tokio/reqwest nếu bật feature) vào target dùng
chung. Mặc định là **tuyệt đối, theo phiên bản**: `<cache>/target/<flow-version>` (với `<cache>` ở
§1); `FLOW_TARGET_DIR` ghi đè. Build dev dùng **bậc feature** (`base` → `+net` → thêm
`db-postgres`/`db-redis`/`vision`) nên số tổ hợp bị chặn; `--release`, `--min-size`, `--target web`
giữ tập feature chính xác. Lần đầu đó là giá "cold" — đo 2026-12-11: **10,19 s** so với **0,33 s**
khi đã warm (`docs/perf.md` §Cache build).

`flow setup` trả giá đó ngay lúc cài đặt, không phải ở lần build đầu của người dùng:

```powershell
flow setup                     # warm chương trình không dùng module nào (tổ hợp phổ biến nhất)
flow setup demos/api-server/main.flow   # warm đúng tổ hợp feature của file đó (lặp được nhiều file)
```

Đo: `flow setup` 10,31 s (một lần) → mọi lần build sau trong cùng bậc feature là 0,33–0,5 s.
Warm **sai bậc** không có tác dụng: cargo tính lại unit hash theo feature set. Với bậc dev hiện
tại, chương trình dùng `fs`/`json`/`log` và chương trình không bật `net` dùng chung bậc đáy.

Giới hạn: `setup` (chỉ có ở `flow-cli`, không có trong `flowc`) build cho **host hiện tại**, không
warm `wasm32-unknown-unknown`.