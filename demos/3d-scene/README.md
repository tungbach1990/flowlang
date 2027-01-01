# 3d-scene

Cảnh 3D trên web: đất có texture lặp, nhà và cây đổ bóng nắng, ba căn nhà từ một file lưới (một căn lật gương), cây đục lỗ, ao nước chảy trong suốt,
sương mù, và hai người 2D đi vòng quanh nhà, **khuất sau nhà khi đi ra phía sau**.

```powershell
flow build demos/3d-scene/main.flow --target web --release --out dist
# mở dist/index.html qua HTTP (không dùng file://)
```

Phím `f` bật/tắt sương mù. Phím `r` xoá mọi thứ khỏi GPU rồi dựng lại, như khi đổi bản đồ.

## Đọc phần nào để học gì

| Muốn | Xem trong `main.flow` |
|---|---|
| Ghi lưới bằng `bytes.push_*` | `ground` (có `uv2` cho lightmap), `tree` |
| Tải lưới từ file | `frame` (`web.file_bytes`), `build` (tách đỉnh và chỉ số) |
| Vật liệu: lightmap, đục lỗ, trong suốt | `build` |
| Nhóm bản sao cố định | `gfx.instances` ở cuối `build`, `gfx.draw_instances` trong `draw` |
| Bóng nắng của nhà và cây, nhân vật đi vào bóng thì tối | `gfx.shadow` và `gfx.light(..., baked: 0.0)` trong `draw` |
| Nhân vật đổ bóng xuống đất và lên tường | `gfx.sprite(..., cast: true)` trong `draw` |
| Nhân vật nhiều lớp hình đứng trong cảnh, phóng to vẫn nét | `gfx.sprite(..., sharp: true)` trong `draw` |
| Viết tên trên đầu nhân vật | `on_screen` |
| Dọn GPU khi đổi cảnh | `clear` |

Texture sinh ngay trong chương trình (ảnh BMP dạng `data:`) để demo không kèm file ảnh; game thật thì để PNG/JPEG trong `assets/` và gọi
`gfx.texture("assets/ten.png")`.

`assets/house.bin` do công cụ native `export.flow` ghi ra (26 đỉnh, 14 tam giác, 796 byte). Sửa nhà thì chạy lại từ gốc repo:

```powershell
flow run demos/3d-scene/export.flow
```

## Quyền

- `web.canvas`, `web.gpu`: vẽ.
- `network.http = ["self/assets/**"]`: tải `house.bin`.
- `fs.write`: chỉ `export.flow` dùng.

## Kiểm

`flow-tools gfx-check` build demo này, chạy trong Chrome headless, dựng lại cảnh bốn lần và đòi bộ nhớ GPU không tăng, không lỗi console.
Giới hạn của `gfx`: `specs/wasm.md` §12.8.
