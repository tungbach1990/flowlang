//! `gfx.*` — vẽ 3D trên nền WebGL2 (specs/wasm.md §12).
//!
//! Phần chạm WebGL nằm ở JS (`compiler-v3/cli/web/thread-glue.js`), nên wasm không phải kéo `web-sys`. Rust kiểm tham số,
//! soát dữ liệu lưới, nhớ vật liệu trùng và gom đỉnh sprite; phần đó chạy được trên mọi nền nên có unit test.
//!
//! Tham số sai là `E4005` trên mọi nền, xét **trước** khi báo `E2015` (host không có WebGL).
//!
//! Ma trận là `list<float>` 16 phần tử column-major (kết quả của `math.mat4_*`).

use flow_core::{FlowError, FlowResult};

fn invalid(what: &str, reason: impl std::fmt::Display) -> FlowError {
    FlowError::new("E4005", format!("gfx.{what}: {reason}"))
}

/// Kiểm một transform 16 phần tử; trả mảng để truyền sang JS.
fn transform(values: &[f64]) -> FlowResult<[f64; 16]> {
    values.try_into().map_err(|_| {
        FlowError::new(
            "E4005",
            format!(
                "gfx: transform cần 16 phần tử (mat4), thấy {}",
                values.len()
            ),
        )
    })
}

fn vec3(values: &[f64], what: &str) -> FlowResult<[f64; 3]> {
    values.try_into().map_err(|_| {
        FlowError::new(
            "E4005",
            format!("gfx.{what} cần vector 3 phần tử, thấy {}", values.len()),
        )
    })
}

/// Cường độ đèn: `[]` là giá trị mặc định, còn lại 3 số từ 0 trở lên (được quá 1).
fn intensity(values: &[f64], name: &str, fallback: f64) -> FlowResult<[f64; 3]> {
    if values.is_empty() {
        return Ok([fallback; 3]);
    }
    let out = vec3(values, "light")?;
    if out.iter().all(|v| v.is_finite() && *v >= 0.0) {
        return Ok(out);
    }
    Err(invalid(
        "light",
        format!("{name} phải là 3 số từ 0 trở lên"),
    ))
}

fn unit(what: &str, name: &str, value: f64) -> FlowResult<()> {
    if (0.0..=1.0).contains(&value) {
        return Ok(());
    }
    Err(invalid(
        what,
        format!("{name} phải trong 0..1, thấy {value}"),
    ))
}

fn finite(what: &str, values: &[f64]) -> FlowResult<()> {
    if values.iter().all(|v| v.is_finite()) {
        return Ok(());
    }
    Err(invalid(what, "có số vô hạn hoặc NaN"))
}

// ---------------------------------------------------------------- dữ liệu lưới

/// Tên và cỡ (byte) của từng phần trong một đỉnh. Mọi cỡ chia hết cho 4 nên đỉnh luôn thẳng hàng như WebGL đòi.
const PARTS: [(&str, usize); 5] = [
    ("pos", 12),
    ("normal", 4),
    ("uv", 8),
    ("uv2", 4),
    ("color", 4),
];

/// Bố cục một đỉnh: tổng cỡ và vị trí từng phần theo thứ tự của [`PARTS`]; -1 là không có.
#[derive(Debug, PartialEq)]
struct Layout {
    stride: usize,
    offsets: [i32; 5],
}

fn mesh_layout(text: &str) -> FlowResult<Layout> {
    let mut layout = Layout {
        stride: 0,
        offsets: [-1; 5],
    };
    for name in text.split(' ') {
        let Some(part) = PARTS.iter().position(|(known, _)| *known == name) else {
            return Err(invalid(
                "mesh",
                format!("layout có tên lạ {name:?}; dùng pos, normal, uv, uv2, color cách nhau một dấu cách"),
            ));
        };
        if layout.offsets[part] >= 0 {
            return Err(invalid("mesh", format!("layout có hai lần {name:?}")));
        }
        layout.offsets[part] = layout.stride as i32;
        layout.stride += PARTS[part].1;
    }
    if layout.offsets[0] < 0 {
        return Err(invalid("mesh", "layout thiếu pos"));
    }
    Ok(layout)
}

/// Soát độ dài và chỉ số, trả hộp bao `[min x, y, z, max x, y, z]`.
fn mesh_bounds(vertices: &[u8], indices: &[u8], layout: &Layout) -> FlowResult<[f64; 6]> {
    if !vertices.len().is_multiple_of(layout.stride) {
        return Err(invalid(
            "mesh",
            format!(
                "vertices dài {} byte, không chia hết cho cỡ một đỉnh ({} byte)",
                vertices.len(),
                layout.stride
            ),
        ));
    }
    if indices.is_empty() || !indices.len().is_multiple_of(12) {
        return Err(invalid(
            "mesh",
            format!(
                "indices dài {} byte, phải là bội của 12 (ba số u32 một tam giác) và không rỗng",
                indices.len()
            ),
        ));
    }
    let count = vertices.len() / layout.stride;
    let highest = indices
        .as_chunks::<4>()
        .0
        .iter()
        .map(|raw| u32::from_le_bytes(*raw))
        .max()
        .unwrap_or(0);
    if highest as usize >= count {
        return Err(invalid(
            "mesh",
            format!("chỉ số {highest} vượt số đỉnh ({count})"),
        ));
    }
    let mut bounds = [f32::INFINITY; 6];
    bounds[3..].fill(f32::NEG_INFINITY);
    let at = layout.offsets[0] as usize;
    for vertex in vertices.chunks_exact(layout.stride) {
        for axis in 0..3 {
            let raw = &vertex[at + axis * 4..at + axis * 4 + 4];
            let value = f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
            bounds[axis] = bounds[axis].min(value);
            bounds[axis + 3] = bounds[axis + 3].max(value);
        }
    }
    Ok(bounds.map(f64::from))
}

// ---------------------------------------------------------------- vật liệu

/// Mọi tham số của `gfx.material`, đã kiểm.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
struct Paint {
    color: [f64; 4],
    texture: i64,
    lightmap: i64,
    alpha: u32,
    cutoff: f64,
    double_sided: bool,
    lit: bool,
}

fn alpha_mode(name: &str) -> FlowResult<u32> {
    match name {
        "opaque" => Ok(0),
        "mask" => Ok(1),
        "blend" => Ok(2),
        "add" => Ok(3),
        _ => Err(invalid(
            "material",
            format!("alpha phải là opaque/mask/blend/add, thấy {name:?}"),
        )),
    }
}

/// Mọi tham số của `gfx.sprite`, đã kiểm.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
struct Standing {
    image: i64,
    at: [f64; 3],
    x: f64,
    y: f64,
    frame: i64,
    scale: f64,
    rotate: f64,
    flip: bool,
    color: [f64; 4],
    bias: f64,
    sharp: bool,
    cast: bool,
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;

    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = __flowGfxClear)]
        fn js_clear(red: f64, green: f64, blue: f64, alpha: f64);
        /// Dữ liệu lên GPU ngay trong lời gọi; `vertices`/`indices` là view vào bộ nhớ wasm.
        #[wasm_bindgen(js_name = __flowGfxMesh)]
        fn js_mesh(
            vertices: &[u8],
            indices: &[u8],
            stride: f64,
            offsets: &[i32],
            bounds: &[f64],
        ) -> f64;
        #[wasm_bindgen(js_name = __flowGfxTexture)]
        fn js_texture(url: &str, path: &str, repeat: bool, smooth: bool, mipmap: bool) -> f64;
        #[wasm_bindgen(js_name = __flowGfxTextureState)]
        fn js_texture_state(texture: f64) -> String;
        /// Trả handle; -1 = `texture` không tồn tại, -2 = `lightmap` không tồn tại.
        #[wasm_bindgen(js_name = __flowGfxMaterial)]
        #[allow(clippy::too_many_arguments)]
        fn js_material(
            red: f64,
            green: f64,
            blue: f64,
            opacity: f64,
            texture: f64,
            lightmap: f64,
            alpha: u32,
            cutoff: f64,
            double_sided: bool,
            lit: bool,
        ) -> f64;
        #[wasm_bindgen(js_name = __flowGfxMaterialUv)]
        fn js_material_uv(material: f64, u: f64, v: f64) -> bool;
        #[wasm_bindgen(js_name = __flowGfxCamera)]
        #[allow(clippy::too_many_arguments)]
        fn js_camera(
            eye_x: f64,
            eye_y: f64,
            eye_z: f64,
            target_x: f64,
            target_y: f64,
            target_z: f64,
            fov: f64,
            near: f64,
            far: f64,
        );
        #[wasm_bindgen(js_name = __flowGfxLight)]
        fn js_light(values: &[f64]);
        #[wasm_bindgen(js_name = __flowGfxShadow)]
        fn js_shadow(x: f64, y: f64, z: f64, radius: f64, strength: f64, size: f64);
        #[wasm_bindgen(js_name = __flowGfxFog)]
        fn js_fog(red: f64, green: f64, blue: f64, near: f64, far: f64);
        /// 1 = vật đặc, 2 = vật vẽ theo thứ tự gọi, -1 = lưới không tồn tại, -2 = vật liệu không tồn tại.
        #[wasm_bindgen(js_name = __flowGfxDraw)]
        #[allow(clippy::too_many_arguments)]
        fn js_draw(
            mesh: f64,
            material: f64,
            cast: bool,
            m0: f64,
            m1: f64,
            m2: f64,
            m3: f64,
            m4: f64,
            m5: f64,
            m6: f64,
            m7: f64,
            m8: f64,
            m9: f64,
            m10: f64,
            m11: f64,
            m12: f64,
            m13: f64,
            m14: f64,
            m15: f64,
        ) -> i32;
        /// Kết quả như [`js_draw`].
        #[wasm_bindgen(js_name = __flowGfxDrawBatch)]
        fn js_draw_batch(mesh: f64, material: f64, flat: &[f64], cast: bool) -> i32;
        /// Trả handle, hoặc -1/-2 như [`js_draw`].
        #[wasm_bindgen(js_name = __flowGfxInstances)]
        fn js_instances(mesh: f64, material: f64, flat: &[f64], cast: bool) -> f64;
        /// Kết quả như [`js_draw`]; -3 = nhóm không tồn tại.
        #[wasm_bindgen(js_name = __flowGfxDrawInstances)]
        fn js_draw_instances(instances: f64) -> i32;
        /// `verts`: 10 từ 32 bit mỗi đỉnh, 4 đỉnh mỗi hình; `batches`: `[ảnh, hình đầu, số hình, thứ tự, có hình đổ bóng]`.
        #[wasm_bindgen(js_name = __flowGfxFlush)]
        fn js_flush(verts: &[u32], batches: &[u32]);
        #[wasm_bindgen(js_name = __flowGfxFreeMesh)]
        fn js_free_mesh(mesh: f64) -> bool;
        #[wasm_bindgen(js_name = __flowGfxFreeTexture)]
        fn js_free_texture(texture: f64) -> bool;
        #[wasm_bindgen(js_name = __flowGfxFreeInstances)]
        fn js_free_instances(instances: f64) -> bool;
    }

    thread_local! {
        /// Vật liệu đã tạo theo bit của mọi tham số: gọi lại mỗi khung không tạo thêm.
        static MATERIALS: RefCell<BTreeMap<[u64; 10], i64>> = const { RefCell::new(BTreeMap::new()) };
        /// Đỉnh sprite của lần `flush` tới: `at` (3 f32), lệch theo màn hình (2 f32), uv (2 f32), màu (4 u8), bias (f32), cờ (f32: 1 = sharp, 2 = cast).
        static SPRITES: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
        static SPRITE_BATCHES: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
        /// Số lời gọi vẽ vật trong suốt kể từ lần `flush` trước: chỗ chen của sprite trong thứ tự gọi.
        static ORDERED: Cell<u32> = const { Cell::new(0) };
    }

    /// Đổi mã trả về của các hàm vẽ thành kết quả; vật trong suốt thì tăng số thứ tự.
    fn drawn(what: &str, code: f64) -> FlowResult<f64> {
        if code >= 0.0 {
            return Ok(code);
        }
        let thing = match code as i64 {
            -1 => "lưới",
            -2 => "vật liệu",
            _ => "nhóm bản sao",
        };
        Err(invalid(what, format!("{thing} không tồn tại hoặc đã xoá")))
    }

    fn ordered(what: &str, code: i32) -> FlowResult<()> {
        if drawn(what, f64::from(code))? == 2.0 {
            ORDERED.with(|count| count.set(count.get() + 1));
        }
        Ok(())
    }

    fn freed(what: &str, done: bool) -> FlowResult<()> {
        if done {
            return Ok(());
        }
        Err(invalid(what, "handle không tồn tại hoặc đã xoá"))
    }

    pub fn clear(color: (f64, f64, f64, f64)) -> FlowResult<()> {
        js_clear(color.0, color.1, color.2, color.3);
        Ok(())
    }

    // Hai lưới dựng sẵn luôn có handle 0 và 1; JS tạo chúng khi vẽ lần đầu.
    pub fn mesh_box() -> FlowResult<i64> {
        Ok(0)
    }

    pub fn mesh_plane() -> FlowResult<i64> {
        Ok(1)
    }

    pub fn mesh(
        vertices: &[u8],
        indices: &[u8],
        layout: &Layout,
        bounds: &[f64; 6],
    ) -> FlowResult<i64> {
        let id = js_mesh(
            vertices,
            indices,
            layout.stride as f64,
            &layout.offsets,
            bounds,
        );
        Ok(id as i64)
    }

    pub fn texture(path: &str, repeat: bool, smooth: bool, mipmap: bool) -> FlowResult<i64> {
        let target = crate::web::image_url("gfx.texture", path)?;
        Ok(js_texture(&target, path, repeat, smooth, mipmap) as i64)
    }

    pub fn texture_state(texture: i64) -> String {
        js_texture_state(texture as f64)
    }

    pub fn material(paint: &Paint) -> FlowResult<i64> {
        let [red, green, blue, opacity] = paint.color;
        let key = [
            red.to_bits(),
            green.to_bits(),
            blue.to_bits(),
            opacity.to_bits(),
            paint.texture as u64,
            paint.lightmap as u64,
            u64::from(paint.alpha),
            paint.cutoff.to_bits(),
            u64::from(paint.double_sided),
            u64::from(paint.lit),
        ];
        if let Some(id) = MATERIALS.with(|known| known.borrow().get(&key).copied()) {
            return Ok(id);
        }
        let id = js_material(
            red,
            green,
            blue,
            opacity,
            paint.texture as f64,
            paint.lightmap as f64,
            paint.alpha,
            paint.cutoff,
            paint.double_sided,
            paint.lit,
        ) as i64;
        if id < 0 {
            let name = if id == -1 { "texture" } else { "lightmap" };
            return Err(invalid(
                "material",
                format!("{name} không tồn tại hoặc đã xoá"),
            ));
        }
        MATERIALS.with(|known| known.borrow_mut().insert(key, id));
        Ok(id)
    }

    pub fn material_uv(material: i64, u: f64, v: f64) -> FlowResult<()> {
        if js_material_uv(material as f64, u, v) {
            return Ok(());
        }
        Err(invalid("material_uv", "vật liệu không tồn tại"))
    }

    pub fn camera(
        eye: &[f64; 3],
        target: &[f64; 3],
        fov: f64,
        near: f64,
        far: f64,
    ) -> FlowResult<()> {
        js_camera(
            eye[0], eye[1], eye[2], target[0], target[1], target[2], fov, near, far,
        );
        Ok(())
    }

    pub fn light(
        direction: &[f64; 3],
        diffuse: &[f64; 3],
        ambient: &[f64; 3],
        baked: f64,
    ) -> FlowResult<()> {
        let mut values = [baked; 10];
        values[..3].copy_from_slice(direction);
        values[3..6].copy_from_slice(diffuse);
        values[6..9].copy_from_slice(ambient);
        js_light(&values);
        Ok(())
    }

    pub fn shadow(center: &[f64; 3], radius: f64, strength: f64, size: i64) -> FlowResult<()> {
        js_shadow(
            center[0],
            center[1],
            center[2],
            radius,
            strength,
            size as f64,
        );
        Ok(())
    }

    pub fn fog(color: (f64, f64, f64, f64), near: f64, far: f64) -> FlowResult<()> {
        js_fog(color.0, color.1, color.2, near, far);
        Ok(())
    }

    pub fn draw(mesh: i64, material: i64, matrix: &[f64; 16], cast: bool) -> FlowResult<()> {
        let m = matrix;
        let code = js_draw(
            mesh as f64,
            material as f64,
            cast,
            m[0],
            m[1],
            m[2],
            m[3],
            m[4],
            m[5],
            m[6],
            m[7],
            m[8],
            m[9],
            m[10],
            m[11],
            m[12],
            m[13],
            m[14],
            m[15],
        );
        ordered("draw", code)
    }

    pub fn draw_batch(mesh: i64, material: i64, matrices: &[f64], cast: bool) -> FlowResult<()> {
        let code = js_draw_batch(mesh as f64, material as f64, matrices, cast);
        ordered("draw_batch", code)
    }

    pub fn instances(mesh: i64, material: i64, matrices: &[f64], cast: bool) -> FlowResult<i64> {
        let id = js_instances(mesh as f64, material as f64, matrices, cast);
        Ok(drawn("instances", id)? as i64)
    }

    pub fn draw_instances(instances: i64) -> FlowResult<()> {
        ordered("draw_instances", js_draw_instances(instances as f64))
    }

    pub fn sprite(sprite: &Standing) -> FlowResult<()> {
        let Some(cell) =
            crate::web::sheet_cell("gfx.sprite", sprite.image, sprite.frame, sprite.flip)?
        else {
            return Ok(()); // ảnh chưa tải xong, như `web.sprite`
        };
        let corners =
            crate::web::cell_corners(sprite.x, sprite.y, cell.width, cell.height, sprite.rotate);
        let order = ORDERED.with(Cell::get);
        let flags = f32::from(u8::from(sprite.sharp) + 2 * u8::from(sprite.cast));
        let color = u32::from_le_bytes(sprite.color.map(|c| (c * 255.0).round() as u8));
        SPRITES.with(|verts| {
            let mut verts = verts.borrow_mut();
            let first = (verts.len() / 40) as u32;
            for ((x, y), (u, v)) in corners.into_iter().zip(cell.uv) {
                let [at_x, at_y, at_z] = sprite.at;
                // Điểm ảnh có `y` đi xuống, trục lên của màn hình thì đi lên.
                let place = [at_x, at_y, at_z, x * sprite.scale, -y * sprite.scale, u, v];
                verts.extend(place.map(|value| (value as f32).to_bits()));
                verts.push(color);
                verts.push((sprite.bias as f32).to_bits());
                verts.push(flags.to_bits());
            }
            SPRITE_BATCHES.with(|batches| {
                let mut batches = batches.borrow_mut();
                if let Some([texture, _, count, last, cast]) = batches.last_chunk_mut::<5>() {
                    if *texture == cell.texture as u32 && *last == order {
                        *count += 1;
                        *cast |= u32::from(sprite.cast);
                        return;
                    }
                }
                batches.extend([cell.texture as u32, first, 1, order, u32::from(sprite.cast)]);
            });
        });
        Ok(())
    }

    /// Atlas 2D vừa dựng lại: uv của sprite chưa vẽ không còn đúng.
    pub fn forget_sprites() {
        SPRITES.with(|verts| verts.borrow_mut().clear());
        SPRITE_BATCHES.with(|batches| batches.borrow_mut().clear());
    }

    pub fn flush() -> FlowResult<()> {
        SPRITES.with(|verts| {
            SPRITE_BATCHES.with(|batches| js_flush(&verts.borrow(), &batches.borrow()));
        });
        forget_sprites();
        ORDERED.with(|count| count.set(0));
        Ok(())
    }

    pub fn free_mesh(mesh: i64) -> FlowResult<()> {
        freed("free_mesh", js_free_mesh(mesh as f64))
    }

    pub fn free_texture(texture: i64) -> FlowResult<()> {
        freed("free_texture", js_free_texture(texture as f64))
    }

    pub fn free_instances(instances: i64) -> FlowResult<()> {
        freed("free_instances", js_free_instances(instances as f64))
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) use imp::forget_sprites;

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::*;

    fn unsupported<T>(what: &str) -> FlowResult<T> {
        Err(FlowError::new(
            "E2015",
            format!("gfx.{what} chỉ có trên web (wasm); chạy `flow build --target web`"),
        ))
    }

    pub fn clear(_color: (f64, f64, f64, f64)) -> FlowResult<()> {
        unsupported("clear")
    }

    pub fn mesh_box() -> FlowResult<i64> {
        unsupported("mesh_box")
    }

    pub fn mesh_plane() -> FlowResult<i64> {
        unsupported("mesh_plane")
    }

    pub fn mesh(
        _vertices: &[u8],
        _indices: &[u8],
        _layout: &Layout,
        _bounds: &[f64; 6],
    ) -> FlowResult<i64> {
        unsupported("mesh")
    }

    pub fn texture(_path: &str, _repeat: bool, _smooth: bool, _mipmap: bool) -> FlowResult<i64> {
        unsupported("texture")
    }

    pub fn texture_state(_texture: i64) -> String {
        "failed".to_string()
    }

    pub fn material(_paint: &Paint) -> FlowResult<i64> {
        unsupported("material")
    }

    pub fn material_uv(_material: i64, _u: f64, _v: f64) -> FlowResult<()> {
        unsupported("material_uv")
    }

    pub fn camera(
        _eye: &[f64; 3],
        _target: &[f64; 3],
        _fov: f64,
        _near: f64,
        _far: f64,
    ) -> FlowResult<()> {
        unsupported("camera")
    }

    pub fn light(
        _direction: &[f64; 3],
        _diffuse: &[f64; 3],
        _ambient: &[f64; 3],
        _baked: f64,
    ) -> FlowResult<()> {
        unsupported("light")
    }

    pub fn shadow(_center: &[f64; 3], _radius: f64, _strength: f64, _size: i64) -> FlowResult<()> {
        unsupported("shadow")
    }

    pub fn fog(_color: (f64, f64, f64, f64), _near: f64, _far: f64) -> FlowResult<()> {
        unsupported("fog")
    }

    pub fn draw(_mesh: i64, _material: i64, _matrix: &[f64; 16], _cast: bool) -> FlowResult<()> {
        unsupported("draw")
    }

    pub fn draw_batch(
        _mesh: i64,
        _material: i64,
        _matrices: &[f64],
        _cast: bool,
    ) -> FlowResult<()> {
        unsupported("draw_batch")
    }

    pub fn instances(
        _mesh: i64,
        _material: i64,
        _matrices: &[f64],
        _cast: bool,
    ) -> FlowResult<i64> {
        unsupported("instances")
    }

    pub fn draw_instances(_instances: i64) -> FlowResult<()> {
        unsupported("draw_instances")
    }

    pub fn sprite(_sprite: &Standing) -> FlowResult<()> {
        unsupported("sprite")
    }

    pub fn flush() -> FlowResult<()> {
        unsupported("flush")
    }

    pub fn free_mesh(_mesh: i64) -> FlowResult<()> {
        unsupported("free_mesh")
    }

    pub fn free_texture(_texture: i64) -> FlowResult<()> {
        unsupported("free_texture")
    }

    pub fn free_instances(_instances: i64) -> FlowResult<()> {
        unsupported("free_instances")
    }
}

/// Xoá nền bằng màu CSS (`#rgb` / `#rrggbb` / `#rrggbbaa`) và xoá độ sâu.
pub fn clear(color: &str) -> FlowResult<()> {
    imp::clear(crate::web::parse_color(color)?)
}

/// Lưới hộp dựng sẵn (cạnh 1, tâm ở gốc).
pub fn mesh_box() -> FlowResult<i64> {
    imp::mesh_box()
}

/// Lưới mặt phẳng dựng sẵn 10 x 10 trên mặt XZ, nhìn thấy từ phía trên.
pub fn mesh_plane() -> FlowResult<i64> {
    imp::mesh_plane()
}

/// Lưới tam giác từ byte thô.
pub fn mesh(vertices: &[u8], indices: &[u8], layout: &str) -> FlowResult<i64> {
    let layout = mesh_layout(layout)?;
    let bounds = mesh_bounds(vertices, indices, &layout)?;
    imp::mesh(vertices, indices, &layout, &bounds)
}

/// Bắt đầu nạp một ảnh làm texture, trả handle (từ 1) ngay.
pub fn texture(path: &str, repeat: bool, smooth: bool, mipmap: bool) -> FlowResult<i64> {
    if path.is_empty() {
        return Err(invalid("texture", "đường dẫn rỗng"));
    }
    imp::texture(path, repeat, smooth, mipmap)
}

/// `loading`, `ready` hoặc `failed` (kể cả handle đã xoá).
pub fn texture_state(texture: i64) -> String {
    imp::texture_state(texture)
}

/// Vật liệu. Kiểm tham số **trước** khi hỏi nền tảng, để lỗi nhập liệu giống nhau trên mọi nền.
#[allow(clippy::too_many_arguments)]
pub fn material(
    red: f64,
    green: f64,
    blue: f64,
    texture: i64,
    lightmap: i64,
    alpha: &str,
    cutoff: f64,
    opacity: f64,
    double_sided: bool,
    lit: bool,
) -> FlowResult<i64> {
    for (name, value) in [
        ("red", red),
        ("green", green),
        ("blue", blue),
        ("cutoff", cutoff),
        ("opacity", opacity),
    ] {
        unit("material", name, value)?;
    }
    if texture < 0 || lightmap < 0 {
        return Err(invalid(
            "material",
            "texture và lightmap là handle của gfx.texture, hoặc 0 khi không có",
        ));
    }
    imp::material(&Paint {
        color: [red, green, blue, opacity],
        texture,
        lightmap,
        alpha: alpha_mode(alpha)?,
        cutoff,
        double_sided,
        lit,
    })
}

/// Dịch uv của vật liệu; giá trị lúc `gfx.flush` là giá trị được dùng.
pub fn material_uv(material: i64, u: f64, v: f64) -> FlowResult<()> {
    finite("material_uv", &[u, v])?;
    imp::material_uv(material, u, v)
}

/// Camera nhìn từ `eye` tới `target`, `fov` theo radian, thấy từ `near` tới `far`.
pub fn camera(eye: &[f64], target: &[f64], fov: f64, near: f64, far: f64) -> FlowResult<()> {
    let eye = vec3(eye, "camera")?;
    let target = vec3(target, "camera")?;
    if !(near > 0.0 && far > near && far.is_finite()) {
        return Err(invalid(
            "camera",
            format!("cần 0 < near < far, thấy near {near}, far {far}"),
        ));
    }
    imp::camera(&eye, &target, fov, near, far)
}

fn share(what: &str, name: &str, value: f64) -> FlowResult<()> {
    if (0.0..=1.0).contains(&value) {
        return Ok(());
    }
    Err(invalid(
        what,
        format!("{name} phải từ 0 tới 1, thấy {value}"),
    ))
}

/// Một đèn hướng (vector 3, không cần chuẩn hoá). `baked` là phần giữ lại của bóng vẽ sẵn trong lightmap.
pub fn light(direction: &[f64], diffuse: &[f64], ambient: &[f64], baked: f64) -> FlowResult<()> {
    let direction = vec3(direction, "light")?;
    let diffuse = intensity(diffuse, "diffuse", 0.75)?;
    let ambient = intensity(ambient, "ambient", 0.25)?;
    share("light", "baked", baked)?;
    imp::light(&direction, &diffuse, &ambient, baked)
}

/// Bóng của đèn hướng trong khoảng `radius` quanh `center`; `strength` 0 là tắt.
pub fn shadow(center: &[f64], radius: f64, strength: f64, size: i64) -> FlowResult<()> {
    let center = vec3(center, "shadow")?;
    finite("shadow", &center)?;
    if !(radius > 0.0 && radius.is_finite()) {
        return Err(invalid(
            "shadow",
            format!("radius phải lớn hơn 0, thấy {radius}"),
        ));
    }
    share("shadow", "strength", strength)?;
    if !(256..=8192).contains(&size) {
        return Err(invalid(
            "shadow",
            format!("size phải từ 256 tới 8192, thấy {size}"),
        ));
    }
    imp::shadow(&center, radius, strength, size)
}

/// Sương mù tuyến tính theo độ sâu; `far <= 0` là tắt.
pub fn fog(color: &str, near: f64, far: f64) -> FlowResult<()> {
    let color = crate::web::parse_color(color)?;
    finite("fog", &[near, far])?;
    if far > 0.0 && far <= near {
        return Err(invalid(
            "fog",
            format!("far phải lớn hơn near (hoặc <= 0 để tắt), thấy near {near}, far {far}"),
        ));
    }
    imp::fog(color, near, far)
}

/// Ghi một bản sao cho lần `gfx.flush` tới; `cast` = đổ bóng nắng.
pub fn draw(mesh: i64, material: i64, matrix: &[f64], cast: bool) -> FlowResult<()> {
    let m = transform(matrix)?;
    imp::draw(mesh, material, &m, cast)
}

fn whole_matrices(what: &str, matrices: &[f64]) -> FlowResult<()> {
    if matrices.len().is_multiple_of(16) {
        return Ok(());
    }
    Err(invalid(
        what,
        format!("độ dài phải là bội của 16, thấy {}", matrices.len()),
    ))
}

/// Ghi **nhiều** bản sao trong **một** lời gọi: `matrices` là 16 float mỗi bản sao (nối tiếp).
/// Dùng khi cần hàng nghìn bản sao mỗi khung — mỗi lời gọi wasm→JS có chi phí thật.
pub fn draw_batch(mesh: i64, material: i64, matrices: &[f64], cast: bool) -> FlowResult<()> {
    whole_matrices("draw_batch", matrices)?;
    imp::draw_batch(mesh, material, matrices, cast)
}

/// Nhóm bản sao cố định: ma trận lên GPU một lần. `cast: false` thì chỉ nhận bóng nắng.
pub fn instances(mesh: i64, material: i64, matrices: &[f64], cast: bool) -> FlowResult<i64> {
    whole_matrices("instances", matrices)?;
    finite("instances", matrices)?;
    imp::instances(mesh, material, matrices, cast)
}

/// Ghi cả nhóm cho lần `gfx.flush` tới.
pub fn draw_instances(instances: i64) -> FlowResult<()> {
    imp::draw_instances(instances)
}

/// Hình 2D đứng trong cảnh 3D tại chân `at`.
#[allow(clippy::too_many_arguments)]
pub fn sprite(
    image: i64,
    at: &[f64],
    x: f64,
    y: f64,
    frame: i64,
    scale: f64,
    rotate: f64,
    flip: bool,
    alpha: f64,
    color: &str,
    bias: f64,
    sharp: bool,
    cast: bool,
) -> FlowResult<()> {
    let at = vec3(at, "sprite")?;
    finite("sprite", &at)?;
    finite("sprite", &[x, y, scale, rotate, alpha, bias])?;
    let (red, green, blue, own_alpha) = crate::web::parse_color(color)?;
    imp::sprite(&Standing {
        image,
        at,
        x,
        y,
        frame,
        scale,
        rotate,
        flip,
        color: [red, green, blue, own_alpha * alpha.clamp(0.0, 1.0)],
        bias,
        sharp,
        cast,
    })
}

/// Vẽ mọi thứ đã ghi.
pub fn flush() -> FlowResult<()> {
    imp::flush()
}

/// Xoá lưới khỏi GPU.
pub fn free_mesh(mesh: i64) -> FlowResult<()> {
    imp::free_mesh(mesh)
}

/// Xoá texture khỏi GPU; đang tải thì huỷ.
pub fn free_texture(texture: i64) -> FlowResult<()> {
    imp::free_texture(texture)
}

/// Xoá nhóm bản sao khỏi GPU.
pub fn free_instances(instances: i64) -> FlowResult<()> {
    imp::free_instances(instances)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code<T: std::fmt::Debug>(result: FlowResult<T>) -> String {
        result.expect_err("phải lỗi").code.to_string()
    }

    fn paint(alpha: &str, cutoff: f64, opacity: f64, texture: i64) -> FlowResult<i64> {
        material(
            1.0, 1.0, 1.0, texture, 0, alpha, cutoff, opacity, false, true,
        )
    }

    /// Ba đỉnh `pos` và một tam giác.
    fn triangle() -> (Vec<u8>, Vec<u8>) {
        let floats = [0.0f32, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 3.0, -1.0];
        let vertices = floats.iter().flat_map(|v| v.to_le_bytes()).collect();
        let indices = [0u32, 1, 2].iter().flat_map(|v| v.to_le_bytes()).collect();
        (vertices, indices)
    }

    #[test]
    fn transform_requires_sixteen_elements() {
        assert!(transform(&[0.0; 16]).is_ok());
        assert!(transform(&[0.0; 15]).is_err());
        assert!(transform(&[]).is_err());
    }

    #[test]
    fn vec3_requires_three_elements() {
        assert!(vec3(&[1.0, 2.0, 3.0], "camera").is_ok());
        assert!(vec3(&[1.0, 2.0], "camera").is_err());
    }

    #[test]
    fn layout_offsets_follow_the_written_order() {
        let layout = mesh_layout("pos normal uv uv2 color").unwrap();
        assert_eq!(
            layout,
            Layout {
                stride: 32,
                offsets: [0, 12, 16, 24, 28]
            }
        );
        let layout = mesh_layout("uv pos").unwrap();
        assert_eq!(
            layout,
            Layout {
                stride: 20,
                offsets: [8, -1, 0, -1, -1]
            }
        );
        for bad in ["", "uv", "pos pos", "pos  uv", "pos tangent", " pos"] {
            assert_eq!(code(mesh_layout(bad)), "E4005", "{bad:?}");
        }
    }

    #[test]
    fn mesh_data_is_checked_and_measured() {
        let (vertices, indices) = triangle();
        let layout = mesh_layout("pos").unwrap();
        assert_eq!(
            mesh_bounds(&vertices, &indices, &layout).unwrap(),
            [0.0, 0.0, -1.0, 2.0, 3.0, 0.0]
        );
        let mut beyond = indices.clone();
        beyond[8] = 3;
        let bad: [(&[u8], &[u8]); 5] = [
            (&vertices[..35], &indices),
            (&vertices, &[]),
            (&vertices, &indices[..8]),
            (&vertices, &beyond),
            (&[], &indices),
        ];
        for (vertices, indices) in bad {
            assert_eq!(code(mesh(vertices, indices, "pos")), "E4005");
        }
    }

    /// K15: tham số sai là `E4005` trên mọi nền, không bị `E2015` che.
    #[test]
    fn bad_arguments_report_e4005_before_the_platform() {
        let eye = [0.0, 0.0, 5.0];
        let zero = [0.0; 3];
        let white = "#ffffff";
        let bad = [
            code(clear("đỏ")),
            code(material(
                1.5, 0.0, 0.0, 0, 0, "opaque", 0.5, 1.0, false, true,
            )),
            code(paint("glass", 0.5, 1.0, 0)),
            code(paint("mask", 1.5, 1.0, 0)),
            code(paint("blend", 0.5, -0.1, 0)),
            code(paint("opaque", 0.5, 1.0, -1)),
            code(material_uv(0, f64::NAN, 0.0)),
            code(texture("", true, true, true)),
            code(camera(&eye[..2], &zero, 0.9, 0.1, 100.0)),
            code(camera(&eye, &zero, 0.9, 0.0, 100.0)),
            code(camera(&eye, &zero, 0.9, 5.0, 5.0)),
            code(camera(&eye, &zero, 0.9, f64::NAN, 5.0)),
            code(light(&zero[..1], &[], &[], 1.0)),
            code(light(&zero, &[1.0], &[], 1.0)),
            code(light(&zero, &[], &[0.1, -0.1, 0.1], 1.0)),
            code(light(&zero, &[], &[], 1.5)),
            code(shadow(&zero[..2], 10.0, 0.6, 2048)),
            code(shadow(&[0.0, f64::NAN, 0.0], 10.0, 0.6, 2048)),
            code(shadow(&zero, 0.0, 0.6, 2048)),
            code(shadow(&zero, f64::INFINITY, 0.6, 2048)),
            code(shadow(&zero, 10.0, -0.1, 2048)),
            code(shadow(&zero, 10.0, 0.6, 255)),
            code(shadow(&zero, 10.0, 0.6, 8193)),
            code(fog("#12", 1.0, 2.0)),
            code(fog(white, 5.0, 5.0)),
            code(fog(white, f64::INFINITY, 0.0)),
            code(draw(0, 0, &zero, true)),
            code(draw_batch(0, 0, &[0.0; 17], true)),
            code(instances(0, 0, &[0.0; 15], true)),
            code(instances(0, 0, &[f64::NAN; 16], false)),
            code(sprite(
                2,
                &zero[..2],
                0.0,
                0.0,
                0,
                1.0,
                0.0,
                false,
                1.0,
                white,
                0.0,
                true,
                true,
            )),
            code(sprite(
                2, &zero, 0.0, 0.0, 0, 1.0, 0.0, false, 1.0, "trắng", 0.0, false, true,
            )),
            code(sprite(
                2,
                &zero,
                0.0,
                0.0,
                0,
                f64::NAN,
                0.0,
                false,
                1.0,
                white,
                0.0,
                true,
                true,
            )),
        ];
        assert!(bad.iter().all(|code| code == "E4005"), "{bad:?}");
    }

    #[test]
    fn host_reports_e2015() {
        let (vertices, indices) = triangle();
        let zero = [0.0; 3];
        let host = [
            code(clear("#fff")),
            code(mesh_box()),
            code(mesh_plane()),
            code(mesh(&vertices, &indices, "pos")),
            code(texture("a.png", true, true, true)),
            code(paint("add", 0.5, 1.0, 7)),
            code(material_uv(0, 0.5, 0.0)),
            code(camera(&zero, &zero, 0.9, 0.1, 100.0)),
            code(light(&zero, &[], &[2.0, 0.0, 0.0], 0.0)),
            code(shadow(&zero, 10.0, 0.0, 256)),
            code(fog("#fff", 5.0, 0.0)),
            code(draw(0, 0, &[0.0; 16], false)),
            code(draw_batch(0, 0, &[], true)),
            code(instances(0, 0, &[0.0; 32], false)),
            code(draw_instances(1)),
            code(sprite(
                2, &zero, 0.0, 0.0, 0, 1.0, 0.0, false, 1.0, "#fff", 0.0, true, true,
            )),
            code(flush()),
            code(free_mesh(2)),
            code(free_texture(1)),
            code(free_instances(1)),
        ];
        assert!(host.iter().all(|code| code == "E2015"), "{host:?}");
        assert_eq!(texture_state(1), "failed");
        assert!(mesh_box().unwrap_err().message.contains("wasm"));
    }
}
