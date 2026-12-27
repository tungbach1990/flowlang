# Compiler V3 (viết bằng Flow)

Compiler self-host duy nhất của Flow: `compiler-v3/cli/main.flow` (CLI) và
`compiler-v3/compiler/*.flow` (lexer, parser, checker, codegen, module loader, manifest).
Sinh Rust rồi dùng `rustc` làm backend (`PLAN.md` §17).

## Kiểm tra nhanh

```powershell
# dựng CLI từ source (cần bootstrap/flowc hoặc bản flowc3 đang có)
target/selfhost-cli/flowc3.exe build compiler-v3/cli/main.flow --release --out flowc3.exe

# test của compiler
cd compiler-v3; ../target/selfhost-cli/flowc3.exe test
```

## Gate

- `cargo run -q -p flow-tools -- selfhost-cli` — snapshot → flowc1 → flowc2 → flowc3, kiểm fixed point.
- `cargo run -q -p flow-tools -- bootstrap-check` — dựng snapshot từ `bootstrap/flowc/` và kiểm fixed point.
- `cargo run -q -p flow-tools -- checker-parity` — các ca âm trong `checks/negative/` đúng mã lỗi.
- `cargo run -q -p flow-tools -- check-build-parity` — check sạch ⇒ emit + build được.
- `cargo run -q -p flow-tools -- golden` — Rust sinh khớp `tests/golden-v3/`.
- Snapshot `bootstrap/flowc/main.rs` do chính compiler sinh; xem `docs/bootstrap.md`.
