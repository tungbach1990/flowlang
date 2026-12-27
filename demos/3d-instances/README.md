# 3d-instances

1 000 hộp, **một** draw call, transform gửi trong **một** lời gọi `gfx.draw_batch`.

```powershell
flow build demos/3d-instances/main.flow --target web --release --out dist
# mở dist/index.html qua HTTP (cần "web.canvas" + "web.gpu")
```

## Vì sao có demo này

`gfx.draw` gọi wasm→JS **một lần cho mỗi vật**. Với hàng nghìn vật, chi phí đó thành nghẽn thật:
đo trên RTX 2060, 100 000 instance bằng `gfx.draw` được 47,4 FPS, bằng `gfx.draw_batch` được **53,1**
(xem `docs/perf.md`).

## Cách dùng

```flow
gfx.draw_batch(mesh, material, transforms)?   // transforms: 16 float mỗi instance, nối tiếp
gfx.flush()?
```

- `transforms` phải có độ dài **bội của 16**; sai → `E4005`.
- Dựng mảng bằng `list.push` từng float — bản thân vòng lặp đó cũng tốn CPU; nếu cần hơn nữa thì phải
  có API nhận mảng phẳng từ nơi khác (chưa có).