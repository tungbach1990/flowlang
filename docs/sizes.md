# Dung lượng sau build

Số đo thật trên máy dev (Windows x64, rustc 1.90, `flow 0.2.0`), không phải ước
lượng. Đo lại bằng lệnh ghi kèm.

## 1. Binary do script người dùng sinh (hello.flow)

```bash
cargo run -p flow-cli -- build examples/hello.flow --out target/size-hello-debug.exe
cargo run -p flow-cli -- build examples/hello.flow --release --out target/size-hello-release.exe
cargo run -p flow-cli -- build examples/hello.flow --min-size --out target/size-hello-min.exe
```

| Profile | Flags | Byte | ~KB |
|---|---|---:|---:|
| debug | (mặc định) | 199 680 | 195 |
| release | `--release` (lto thin, codegen-units 1) | 146 944 | 143 |
| min-size | `--min-size` (`opt-level=z`, LTO, strip, `panic=abort`) | 124 928 | 122 |

Ví dụ dùng module nhiều hơn (`examples/json.flow`, debug): **516 096 B** (~504 KB)
— kéo theo `flow-std` + serde_json.

## 2. Compiler: CLI seed và các stage self-host

Đo sau `cargo build --release -p flow-cli`, `flow build compiler-v3/cli/main.flow`,
và `cargo run -p flow-tools -- selfhost` (stage2/stage3 build bằng Cargo trong
`build/` + `target/selfhost/stage3/`).

| Bản | Profile | Byte | ~KB | Ghi chú |
|---|---|---:|---:|---|
| `flow` CLI (Rust seed) | debug | 5 678 080 | 5 545 | clap + pest + toml + reqwest (default feature) |
| `flow` CLI (Rust seed) | release | 2 588 672 | 2 528 | |
| `flowc-v2` (stage1) | debug | 2 027 008 | 1 980 | compiler V2 (Flow) do seed build |
| `flowc-stage2` | debug | 2 019 840 | 1 973 | Rust do V2 sinh, build bằng Cargo |
| `flowc-stage2` | release | 1 875 456 | 1 832 | |
| `flowc-stage3` | debug | 2 019 840 | 1 973 | stage2 tự emit rồi build |
| `flowc-stage3` | release | 1 875 456 | 1 832 | |

Source Rust của compiler V2 do stage1 sinh: **221 147 B** (~216 KB).

**Fixed point (kiểm bằng SHA-256):** source stage2 == source stage3
(`CE30E8CB…C553B900`), nên kích thước stage2 và stage3 trùng nhau. Hash của
*binary* stage2/stage3 khác nhau vì Rust nhúng đường dẫn build vào debug
info/build-id — không phải khác mã nguồn. Muốn so byte-for-byte binary phải
build cùng một thư mục với cùng đường dẫn tuyệt đối.

## 3. Ghi chú

- Số tuyệt đối phụ thuộc rustc, feature `flow-std` được bật (script dùng module
  nào) và OS; luôn đo lại khi đổi toolchain/dependency.
- Binary do compiler V2 sinh hiện **chưa nhúng** `[permissions]`/`[limits]`, nên
  chạy không bị kiểm scope (xem `specs/bootstrap-gaps.md`).
- `--min-size` không bật `no_std`; mục tiêu là giảm dung lượng, không phải
  zero-dependency.

## Application Runtime V1 (M6, đo trên Windows x64, 2026-12)

Đo bằng `Get-ChildItem … Length` trên binary do `flow build` sinh ra (machine dev, không
phải benchmark tối ưu). Cột "trước V1" là số liệu của M0–M5 ghi trong tài liệu này.

| Binary | Profile | Trước V1 | V1 | Ghi chú |
|---|---|---|---|---|
| `hello` | debug | 198.656 B | **479.232 B** | runtime + collector + exporter |
| `hello` | release | — | **274.432 B** | |
| `hello` | min-size | 124.416 B | **183.296 B** | +47 % |
| `files` (fs + span) | min-size | — | **221.696 B** | |
| `api_service` (HTTP + job) | min-size | — | **243.200 B** | server + monitoring feature tắt |

Startup latency (`ready_ms` trong dòng lifecycle `running`, 5 lần chạy mỗi binary):

| Binary | ready_ms |
|---|---|
| `hello` | 0, 0, 0, 0, 0 |
| `files` | 1, 1, 1, 1, 1 |
| `api_service` | 25 (lần đầu, gồm bind + spawn worker) |

Idle/peak RSS (sampled bằng `WorkingSet64`):

| Binary | RSS |
|---|---|
| `hello` (peak, sampled) | 4.096.000 B |
| `files` (peak, sampled) | 4.210.688 B |
| `api_service` (idle 0,7 s) | 5.435.392 B (**5,2 MB**), 10 thread |

Giới hạn của phép đo: RSS lấy mẫu nên có thể bỏ lỡ đỉnh rất ngắn; `api_service` là chương
trình dài hạn nên số idle đáng tin hơn peak của script.
