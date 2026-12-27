//! `gfx.*` — vẽ 3D trên nền WebGL2 (PLAN §P5B).
//!
//! Cùng triết lý với `web.*` 2D: **phần vẽ nằm ở JS** (`compiler-v3/cli/web/thread-glue.js`),
//! Rust chỉ là mặt tiền mỏng gọi `__flowGfx*`. Nhờ vậy wasm không phải kéo `web-sys` WebGL
//! bindings và giữ được kích thước nhỏ.
//!
//! Mô hình vẽ: **instanced, một draw call mỗi khung hình** — cùng mục tiêu với renderer 2D
//! (một atlas, một draw call). `gfx.draw` chỉ ghi vào batch; `gfx.flush` mới vẽ.
//!
//! Trên host mọi API trả `E2015` (giống `web.*`).
//!
//! Transform là `list<float>` 16 phần tử column-major (output của `math.mat4_*`).

use flow_core::{FlowError, FlowResult};

/// Kiểm một transform 16 phần tử; trả mảng để truyền sang JS.
fn transform(values: &[f64]) -> FlowResult<[f64; 16]> {
    if values.len() != 16 {
        return Err(FlowError::new(
            "E4005",
            format!(
                "gfx: transform cần 16 phần tử (mat4), thấy {}",
                values.len()
            ),
        ));
    }
    let mut out = [0.0f64; 16];
    out.copy_from_slice(values);
    Ok(out)
}

fn vec3(values: &[f64], what: &str) -> FlowResult<[f64; 3]> {
    if values.len() != 3 {
        return Err(FlowError::new(
            "E4005",
            format!("gfx.{what} cần vector 3 phần tử, thấy {}", values.len()),
        ));
    }
    Ok([values[0], values[1], values[2]])
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::*;

    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = __flowGfxClear)]
        fn js_clear(red: f64, green: f64, blue: f64, alpha: f64);
        #[wasm_bindgen(js_name = __flowGfxMesh)]
        fn js_mesh(kind: f64) -> f64;
        #[wasm_bindgen(js_name = __flowGfxMaterial)]
        fn js_material(red: f64, green: f64, blue: f64) -> f64;
        #[wasm_bindgen(js_name = __flowGfxCamera)]
        fn js_camera(
            eye_x: f64,
            eye_y: f64,
            eye_z: f64,
            target_x: f64,
            target_y: f64,
            target_z: f64,
            fov: f64,
        );
        #[wasm_bindgen(js_name = __flowGfxLight)]
        fn js_light(x: f64, y: f64, z: f64);
        #[wasm_bindgen(js_name = __flowGfxDraw)]
        #[allow(clippy::too_many_arguments)]
        fn js_draw(
            mesh: f64,
            material: f64,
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
        );
        #[wasm_bindgen(js_name = __flowGfxDrawBatch)]
        fn js_draw_batch(mesh: f64, material: f64, flat: &[f64]);
        #[wasm_bindgen(js_name = __flowGfxFlush)]
        fn js_flush();
    }

    pub fn clear(color: &str) -> FlowResult<()> {
        let (red, green, blue, alpha) = super::super::web::parse_color(color)?;
        js_clear(red, green, blue, alpha);
        Ok(())
    }

    pub fn mesh_box() -> FlowResult<i64> {
        Ok(js_mesh(0.0) as i64)
    }

    pub fn mesh_plane() -> FlowResult<i64> {
        Ok(js_mesh(1.0) as i64)
    }

    pub fn material(red: f64, green: f64, blue: f64) -> FlowResult<i64> {
        Ok(js_material(red, green, blue) as i64)
    }

    pub fn camera(eye: &[f64; 3], target: &[f64; 3], fov: f64) -> FlowResult<()> {
        js_camera(eye[0], eye[1], eye[2], target[0], target[1], target[2], fov);
        Ok(())
    }

    pub fn light(direction: &[f64; 3]) -> FlowResult<()> {
        js_light(direction[0], direction[1], direction[2]);
        Ok(())
    }

    pub fn draw(mesh: i64, material: i64, matrix: &[f64; 16]) -> FlowResult<()> {
        let m = matrix;
        js_draw(
            mesh as f64,
            material as f64,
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
        Ok(())
    }

    pub fn draw_batch(mesh: i64, material: i64, matrices: &[f64]) -> FlowResult<()> {
        js_draw_batch(mesh as f64, material as f64, matrices);
        Ok(())
    }

    pub fn flush() -> FlowResult<()> {
        js_flush();
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::*;

    fn unsupported(what: &str) -> FlowError {
        FlowError::new(
            "E2015",
            format!("gfx.{what} chỉ có trên web (wasm); chạy `flow build --target web`"),
        )
    }

    pub fn clear(_color: &str) -> FlowResult<()> {
        Err(unsupported("clear"))
    }

    pub fn mesh_box() -> FlowResult<i64> {
        Err(unsupported("mesh_box"))
    }

    pub fn mesh_plane() -> FlowResult<i64> {
        Err(unsupported("mesh_plane"))
    }

    pub fn material(_red: f64, _green: f64, _blue: f64) -> FlowResult<i64> {
        Err(unsupported("material"))
    }

    pub fn camera(_eye: &[f64; 3], _target: &[f64; 3], _fov: f64) -> FlowResult<()> {
        Err(unsupported("camera"))
    }

    pub fn light(_direction: &[f64; 3]) -> FlowResult<()> {
        Err(unsupported("light"))
    }

    pub fn draw(_mesh: i64, _material: i64, _matrix: &[f64; 16]) -> FlowResult<()> {
        Err(unsupported("draw"))
    }

    pub fn draw_batch(_mesh: i64, _material: i64, _matrices: &[f64]) -> FlowResult<()> {
        Err(unsupported("draw_batch"))
    }

    pub fn flush() -> FlowResult<()> {
        Err(unsupported("flush"))
    }
}

/// Xoá nền bằng màu CSS (`#rgb` / `#rrggbb` / `#rrggbbaa`).
pub fn clear(color: &str) -> FlowResult<()> {
    imp::clear(color)
}

/// Mesh hộp đơn vị (cạnh 1, tâm ở gốc).
pub fn mesh_box() -> FlowResult<i64> {
    imp::mesh_box()
}

/// Mesh mặt phẳng đơn vị trên mặt XZ.
pub fn mesh_plane() -> FlowResult<i64> {
    imp::mesh_plane()
}

/// Vật liệu một màu (0..1 mỗi kênh). Kiểm khoảng **trước** khi hỏi nền tảng, để lỗi nhập
/// liệu giống nhau trên mọi nền (host cũng báo `E4005`, không phải `E2015`).
pub fn material(red: f64, green: f64, blue: f64) -> FlowResult<i64> {
    for (name, value) in [("red", red), ("green", green), ("blue", blue)] {
        if !(0.0..=1.0).contains(&value) {
            return Err(FlowError::new(
                "E4005",
                format!("gfx.material: {name} phải trong 0..1, thấy {value}"),
            ));
        }
    }
    imp::material(red, green, blue)
}

/// Camera nhìn từ `eye` tới `target`, `fov` theo radian.
pub fn camera(eye: &[f64], target: &[f64], fov: f64) -> FlowResult<()> {
    let eye = vec3(eye, "camera")?;
    let target = vec3(target, "camera")?;
    imp::camera(&eye, &target, fov)
}

/// Một đèn hướng (vector 3, không cần chuẩn hoá).
pub fn light(direction: &[f64]) -> FlowResult<()> {
    let dir = vec3(direction, "light")?;
    imp::light(&dir)
}

/// Ghi một instance vào batch của khung hình này.
pub fn draw(mesh: i64, material: i64, matrix: &[f64]) -> FlowResult<()> {
    let m = transform(matrix)?;
    imp::draw(mesh, material, &m)
}

/// Ghi **nhiều** instance trong **một** lời gọi: `matrices` là 16 float mỗi instance (nối tiếp).
/// Dùng khi cần hàng nghìn instance mỗi khung — mỗi lời gọi wasm→JS có chi phí thật.
pub fn draw_batch(mesh: i64, material: i64, matrices: &[f64]) -> FlowResult<()> {
    if !matrices.len().is_multiple_of(16) {
        return Err(FlowError::new(
            "E4005",
            format!(
                "gfx.draw_batch: độ dài phải là bội của 16, thấy {}",
                matrices.len()
            ),
        ));
    }
    imp::draw_batch(mesh, material, matrices)
}

/// Vẽ tất cả instance đã ghi bằng **một** draw call.
pub fn flush() -> FlowResult<()> {
    imp::flush()
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn host_stubs_report_e2015() {
        let error = mesh_box().expect_err("host phải trả E2015");
        assert_eq!(error.code, "E2015");
        assert!(error.message.contains("wasm"));
    }

    #[test]
    fn material_rejects_out_of_range() {
        let error = material(1.5, 0.0, 0.0).expect_err("phải lỗi");
        assert_eq!(error.code, "E4005");
    }
}
