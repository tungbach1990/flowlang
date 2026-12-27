# game-3d

Game 3D nhỏ chạy trên web, **toàn bộ bằng Flow**: đi bằng WASD, hứng hộp vàng, điểm hiện trên HUD.

```powershell
flow build demos/game-3d/main.flow --target web --release --out dist
# mở dist/index.html qua HTTP (không dùng file://); cần "web.canvas" + "web.gpu"
```

## Nội dung

- Camera nhìn chéo từ trên xuống, bám theo người chơi (`gfx.camera` mỗi khung).
- Người chơi: hộp xanh (một `gfx.draw`); 10 hộp vàng (mười `gfx.draw`, cùng mesh + material).
- HUD bằng `web.text` (lớp 2D có sẵn), điểm tăng khi đứng gần hộp (< 1.6 đơn vị).

## Đo được

Chrome headless, GPU thật (`ANGLE / NVIDIA RTX 2060`), canvas 784×505: **59,7 FPS**, 1 092 instance
mỗi khung (`node tools/wasm/perf3d.mjs dist 3`). Ảnh chụp màn hình cho thấy hộp xanh ở giữa và 10 hộp
vàng quanh sân.

## Giới hạn (biết trước, không phải bug)

- **Không có sin/cos** trong module `math` ⇒ vị trí 10 hộp viết thành bảng hằng, không xếp vòng tròn.
- `float(i)` (đổi int→float) hiện chỉ dùng được trong hàm trả `result` — codegen bọc `ok(...)?`; vì
  vậy demo tránh `float(int)`.
- Chưa có va chạm, chưa có trọng lực, chưa có nhiều màn.