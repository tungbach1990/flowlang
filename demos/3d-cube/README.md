# 3d-cube

Khung 3D đầu tiên trên WebGL2: một hộp quay + sàn phẳng, **một draw call mỗi loại lưới**
(instanced), cùng triết lý với renderer 2D (một atlas, một draw call).

```powershell
flow build demos/3d-cube/main.flow --target web --release --out dist
# mở dist/index.html qua HTTP (không dùng file://)
```

Đo trên máy dev (2026-12-11): wasm release **108 219 B** (chưa min-size), build 3 s khi cache ấm.

## API dùng

| Nhóm | API |
|---|---|
| Nền | `gfx.clear(color)` — xoá màu **và** depth |
| Tài nguyên | `gfx.mesh_box()`, `gfx.mesh_plane()`, `gfx.material(r, g, b)` |
| Cảnh | `gfx.camera(eye, target, fov)`, `gfx.light(dir)` |
| Vẽ | `gfx.draw(mesh, material, mat4)`, `gfx.flush()` |

Toán tử ma trận lấy từ module `math` (column-major, như OpenGL).

## Cần nhớ

- `gfx.*` chỉ có trên wasm; chạy trên host trả `E2015`.
- Phần vẽ nằm ở `compiler-v3/cli/web/thread-glue.js` (WebGL2), Rust chỉ là mặt tiền — nhờ vậy
  wasm không phải kéo `web-sys` WebGL bindings.
- Mỗi khung hình: `gfx.clear` → `gfx.camera`/`gfx.light` → nhiều `gfx.draw` → `gfx.flush`.
  `draw` sau `flush` thì phải `flush` lần nữa mới hiện trong khung này.
- `math.*` **không** trả `result` (trừ `mat4_mul`, `mat4_perspective`, `mat4_look_at`) nên
  đừng viết `?` sau `math.vec3`, `math.mat4_rotate_y`, `math.mat4_translate`, `math.mat4_scale`.
## Bằng chứng đã đo (2026-12-11)

Gate `flow-tools gfx-check` build demo rồi chụp **hai** khung hình bằng CDP
(`tools/wasm/shot.mjs`), đòi ba điều: không lỗi console, có `gfx.flush` chạy, hai khung khác
nhau > 1 % byte.

```powershell
cargo run -p flow-tools -- gfx-check
```

```text
  trang: {"canvas":[784,505],"gl":"ok","gfx":"function","stats":{"flushes":89,"instances":178},"err":""}
  ảnh 1: 3132 B, ảnh 2: 3535 B, khác 93.3% byte
PASS: gfx-check (3d-cube vẽ được, khung hình thay đổi)
```

Đọc số: **89 lần flush** và **178 instance** trong ~1,8 s ⇒ 2 instance/khung (một hộp + một sàn),
khung hình khác nhau 93 % byte ⇒ cảnh đang quay. Ảnh: `target/gfx-check.png`.

Giới hạn của phép đo: Chrome headless chạy `--disable-gpu` nên đây là **SwiftShader** — chứng minh
"vẽ đúng và có animation", **không** phải số FPS trên GPU thật.