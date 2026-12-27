# 3d-math

Nền số học cho game 3D: module `math` — vector 3 và ma trận 4×4 **column-major** (giống OpenGL
để đẩy thẳng sang GPU).

```powershell
flow run demos/3d-math/main.flow
```

```text
length = 5
normalize = 0,0,1
cross = 1,0,0
dot = 0
add+scale = 0,2,5
sub = 0,1,5
model[12] = 1
identity len = 16
full len = 16
```

## Vì sao `list<float>` chứ không phải kiểu `vec3`/`mat4`

Đây là **quyết định có chủ ý** cho vòng đầu (specs/wasm.md §11): thêm kiểu mới phải sửa type
system, codegen và cả hai compiler — trong khi `list<float>` 3/16 phần tử đã đủ để làm toán và
đẩy sang GPU. Khi phần vẽ (`gfx`) chạy ổn, có số đo FPS rồi thì mới cân nhắc thêm kiểu riêng.

## Cần nhớ

- Ma trận là 16 số, thứ tự **column-major**: `m[12..14]` là phần tịnh tiến.
- `math.mat4_mul(a, b)` = `a * b`, tức **áp dụng `b` trước** (như OpenGL).
- Vector phải đúng 3 phần tử, ma trận đúng 16; sai → `E4005`, không panic.
- `math.normalize` của vector 0 trả vector 0 (không chia cho 0).
- `print(str(v))` **không** in được `list<float>` — in từng phần tử (`str(v[0])`); đây là giới hạn
  của `str` với list, không phải của `math`.