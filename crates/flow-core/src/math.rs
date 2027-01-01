//! `math.*` — vector 3 và ma trận 4×4 cho game 3D (PLAN §P5).
//!
//! Vì sao không thêm kiểu `vec3`/`mat4` ngay: biểu diễn bằng `list<float>` (3 hoặc 16 phần tử)
//! là **đủ** để làm game 3D vòng đầu, không phải đổi type system/codegen, và vẫn chạy được trên
//! host để test. Ma trận theo **column-major** giống OpenGL để đẩy thẳng sang GPU.
//!
//! Sai kích thước → `E4005` (không panic). Mọi hàm thuần, không cấp phát ngoài list trả về.

use crate::{FlowError, FlowResult};

fn dims(values: &[f32], want: usize, what: &str) -> FlowResult<()> {
    if values.len() != want {
        return Err(FlowError::new(
            "E4005",
            format!("math.{what} cần {want} phần tử, thấy {}", values.len()),
        ));
    }
    Ok(())
}

fn check_vec3(values: &[f32], what: &str) -> FlowResult<()> {
    dims(values, 3, what)
}

fn check_mat4(values: &[f32], what: &str) -> FlowResult<()> {
    dims(values, 16, what)
}

const MAT4_IDENTITY: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// Đọc phần tử thứ `i` của slice đã kiểm kích thước; thiếu thì trả `0.0` (không panic).
/// Mọi hàm `math.*` nhận list đều gọi `check_vec3`/`check_mat4` trước, nên với input đúng
/// kích thước nhánh `0.0` không xảy ra; helper chỉ để không còn index có thể panic.
fn at(values: &[f32], i: usize) -> f32 {
    values.get(i).copied().unwrap_or(0.0)
}

/// `math.vec3(x, y, z)`.
pub fn vec3(x: f64, y: f64, z: f64) -> Vec<f64> {
    vec![x, y, z]
}

/// Cộng hai vector 3.
pub fn add(a: &[f64], b: &[f64]) -> FlowResult<Vec<f64>> {
    let a = to_f32(a, "add")?;
    let b = to_f32(b, "add")?;
    check_vec3(&a, "add")?;
    check_vec3(&b, "add")?;
    Ok((0..3).map(|i| (at(&a, i) + at(&b, i)) as f64).collect())
}

/// Trừ hai vector 3 (`a - b`).
pub fn sub(a: &[f64], b: &[f64]) -> FlowResult<Vec<f64>> {
    let a = to_f32(a, "sub")?;
    let b = to_f32(b, "sub")?;
    check_vec3(&a, "sub")?;
    check_vec3(&b, "sub")?;
    Ok((0..3).map(|i| (at(&a, i) - at(&b, i)) as f64).collect())
}

/// Nhân vector 3 với một số.
pub fn scale(a: &[f64], k: f64) -> FlowResult<Vec<f64>> {
    let a = to_f32(a, "scale")?;
    check_vec3(&a, "scale")?;
    if !k.is_finite() {
        return Err(FlowError::new(
            "E4005",
            "math.scale: có giá trị không hữu hạn",
        ));
    }
    let k = k as f32;
    Ok(a.iter().map(|v| (v * k) as f64).collect())
}

/// Tích vô hướng hai vector 3.
pub fn dot(a: &[f64], b: &[f64]) -> FlowResult<f64> {
    let a = to_f32(a, "dot")?;
    let b = to_f32(b, "dot")?;
    check_vec3(&a, "dot")?;
    check_vec3(&b, "dot")?;
    Ok((at(&a, 0) * at(&b, 0) + at(&a, 1) * at(&b, 1) + at(&a, 2) * at(&b, 2)) as f64)
}

/// Tích có hướng hai vector 3.
pub fn cross(a: &[f64], b: &[f64]) -> FlowResult<Vec<f64>> {
    let a = to_f32(a, "cross")?;
    let b = to_f32(b, "cross")?;
    check_vec3(&a, "cross")?;
    check_vec3(&b, "cross")?;
    Ok(vec![
        (at(&a, 1) * at(&b, 2) - at(&a, 2) * at(&b, 1)) as f64,
        (at(&a, 2) * at(&b, 0) - at(&a, 0) * at(&b, 2)) as f64,
        (at(&a, 0) * at(&b, 1) - at(&a, 1) * at(&b, 0)) as f64,
    ])
}

/// Độ dài Euclid của vector 3.
pub fn length(a: &[f64]) -> FlowResult<f64> {
    let a = to_f32(a, "length")?;
    check_vec3(&a, "length")?;
    Ok(((at(&a, 0) * at(&a, 0) + at(&a, 1) * at(&a, 1) + at(&a, 2) * at(&a, 2)).sqrt()) as f64)
}

/// Vector đơn vị cùng hướng; vector 0 trả nguyên (không chia cho 0 → không ra NaN).
pub fn normalize(a: &[f64]) -> FlowResult<Vec<f64>> {
    let a = to_f32(a, "normalize")?;
    check_vec3(&a, "normalize")?;
    let len = (at(&a, 0) * at(&a, 0) + at(&a, 1) * at(&a, 1) + at(&a, 2) * at(&a, 2)).sqrt();
    if len == 0.0 {
        return Ok(vec![0.0, 0.0, 0.0]);
    }
    Ok(a.iter().map(|v| (v / len) as f64).collect())
}

/// Ma trận đơn vị 4×4 (column-major).
pub fn mat4_identity() -> Vec<f64> {
    MAT4_IDENTITY.to_vec()
}

/// Nhân hai ma trận 4×4: `a * b` (áp dụng `b` trước `a`, như OpenGL).
pub fn mat4_mul(a: &[f64], b: &[f64]) -> FlowResult<Vec<f64>> {
    let a = to_f32(a, "mat4_mul")?;
    let b = to_f32(b, "mat4_mul")?;
    check_mat4(&a, "mat4_mul")?;
    check_mat4(&b, "mat4_mul")?;
    let mut out = Vec::with_capacity(16);
    for col in 0..4 {
        for row in 0..4 {
            let mut sum = 0.0f32;
            for k in 0..4 {
                sum += at(&a, k * 4 + row) * at(&b, col * 4 + k);
            }
            out.push(sum);
        }
    }
    Ok(out.into_iter().map(|v| v as f64).collect())
}

/// Ma trận tịnh tiến.
pub fn mat4_translate(x: f64, y: f64, z: f64) -> Vec<f64> {
    let mut out = MAT4_IDENTITY;
    out[12] = x;
    out[13] = y;
    out[14] = z;
    out.to_vec()
}

/// Ma trận tỉ lệ.
pub fn mat4_scale(x: f64, y: f64, z: f64) -> Vec<f64> {
    let mut out = MAT4_IDENTITY;
    out[0] = x;
    out[5] = y;
    out[10] = z;
    out.to_vec()
}

/// Ma trận quay quanh trục Y (radian thuận chiều kim đồng hồ khi nhìn từ +Y xuống).
pub fn mat4_rotate_y(radians: f64) -> Vec<f64> {
    let (s, c) = (radians as f32).sin_cos();
    let mut out = MAT4_IDENTITY;
    out[0] = c as f64;
    out[2] = -(s as f64);
    out[8] = s as f64;
    out[10] = c as f64;
    out.to_vec()
}

/// Ma trận phối cảnh (giống `gluPerspective`), `fov_y` theo radian.
pub fn mat4_perspective(fov_y: f64, aspect: f64, near: f64, far: f64) -> FlowResult<Vec<f64>> {
    if !(fov_y.is_finite() && aspect.is_finite() && near.is_finite() && far.is_finite()) {
        return Err(FlowError::new(
            "E4005",
            "math.mat4_perspective: có giá trị không hữu hạn",
        ));
    }
    let pi = std::f64::consts::PI;
    if fov_y <= 0.0 || fov_y >= pi || aspect == 0.0 || near <= 0.0 || far <= near {
        return Err(FlowError::new(
            "E4005",
            "math.mat4_perspective cần 0 < fov_y < PI, aspect != 0, near > 0, far > near",
        ));
    }
    let f = 1.0 / ((fov_y as f32) / 2.0).tan();
    let mut out = [0.0f64; 16];
    out[0] = f as f64 / aspect;
    out[5] = f as f64;
    out[10] = (far + near) / (near - far);
    out[11] = -1.0;
    out[14] = (2.0 * far * near) / (near - far);
    Ok(out.to_vec())
}

/// Ma trận nhìn từ `eye` tới `target`, `up` là hướng "lên".
pub fn mat4_look_at(eye: &[f64], target: &[f64], up: &[f64]) -> FlowResult<Vec<f64>> {
    let eye = to_f32(eye, "mat4_look_at")?;
    let target = to_f32(target, "mat4_look_at")?;
    let up = to_f32(up, "mat4_look_at")?;
    check_vec3(&eye, "mat4_look_at")?;
    check_vec3(&target, "mat4_look_at")?;
    check_vec3(&up, "mat4_look_at")?;
    let mut z = [
        at(&eye, 0) - at(&target, 0),
        at(&eye, 1) - at(&target, 1),
        at(&eye, 2) - at(&target, 2),
    ];
    let z_len = (z[0] * z[0] + z[1] * z[1] + z[2] * z[2]).sqrt();
    if z_len == 0.0 {
        return Err(FlowError::new(
            "E4005",
            "math.mat4_look_at: eye trùng target",
        ));
    }
    for value in z.iter_mut() {
        *value /= z_len;
    }
    let mut x = [
        at(&up, 1) * z[2] - at(&up, 2) * z[1],
        at(&up, 2) * z[0] - at(&up, 0) * z[2],
        at(&up, 0) * z[1] - at(&up, 1) * z[0],
    ];
    let x_len = (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt();
    if x_len == 0.0 {
        return Err(FlowError::new(
            "E4005",
            "math.mat4_look_at: up song song hướng nhìn",
        ));
    }
    for value in x.iter_mut() {
        *value /= x_len;
    }
    let y = [
        z[1] * x[2] - z[2] * x[1],
        z[2] * x[0] - z[0] * x[2],
        z[0] * x[1] - z[1] * x[0],
    ];
    Ok(vec![
        x[0] as f64,
        y[0] as f64,
        z[0] as f64,
        0.0,
        x[1] as f64,
        y[1] as f64,
        z[1] as f64,
        0.0,
        x[2] as f64,
        y[2] as f64,
        z[2] as f64,
        0.0,
        -((x[0] * at(&eye, 0) + x[1] * at(&eye, 1) + x[2] * at(&eye, 2)) as f64),
        -((y[0] * at(&eye, 0) + y[1] * at(&eye, 1) + y[2] * at(&eye, 2)) as f64),
        -((z[0] * at(&eye, 0) + z[1] * at(&eye, 1) + z[2] * at(&eye, 2)) as f64),
        1.0,
    ])
}

fn to_f32(values: &[f64], what: &str) -> FlowResult<Vec<f32>> {
    if values.iter().any(|value| !value.is_finite()) {
        return Err(FlowError::new(
            "E4005",
            format!("math.{what}: có giá trị không hữu hạn"),
        ));
    }
    Ok(values.iter().map(|value| *value as f32).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn vector_ops() {
        let a = vec3(1.0, 2.0, 3.0);
        let b = vec3(4.0, 5.0, 6.0);
        assert_eq!(add(&a, &b).expect("add"), vec![5.0, 7.0, 9.0]);
        assert_eq!(sub(&b, &a).expect("sub"), vec![3.0, 3.0, 3.0]);
        assert_eq!(scale(&a, 2.0).expect("scale"), vec![2.0, 4.0, 6.0]);
        assert_eq!(dot(&a, &b).expect("dot"), 32.0);
        assert_eq!(cross(&a, &b).expect("cross"), vec![-3.0, 6.0, -3.0]);
        assert!(close(length(&a).expect("len"), 3.7416573867739413));
        let unit = normalize(&a).expect("normalize");
        assert!(close(length(&unit).expect("len"), 1.0));
    }

    #[test]
    fn normalize_zero_is_zero_not_nan() {
        let zero = vec3(0.0, 0.0, 0.0);
        assert_eq!(normalize(&zero).expect("normalize"), vec![0.0, 0.0, 0.0]);
    }

    #[test]
    fn wrong_dimensions_are_errors() {
        let two = vec![1.0, 2.0];
        let three = vec3(1.0, 2.0, 3.0);
        assert!(add(&two, &three).is_err());
        assert!(mat4_mul(&three, &three).is_err());
        assert!(length(&two).is_err());
    }

    #[test]
    fn identity_multiplication_is_identity() {
        let m = mat4_translate(1.0, 2.0, 3.0);
        let out = mat4_mul(&mat4_identity(), &m).expect("mul");
        assert!(out.iter().zip(m.iter()).all(|(a, b)| close(*a, *b)));
    }

    #[test]
    fn translate_then_scale_applies_in_order() {
        // scale(2) * translate(1,0,0) đặt gốc tại (2,0,0).
        let s = mat4_scale(2.0, 2.0, 2.0);
        let t = mat4_translate(1.0, 0.0, 0.0);
        let m = mat4_mul(&s, &t).expect("mul");
        assert!(close(m[12], 2.0));
        assert!(close(m[13], 0.0));
        assert!(close(m[14], 0.0));
    }

    #[test]
    fn rotate_y_turns_positive_x_toward_negative_z() {
        let r = mat4_rotate_y(std::f64::consts::FRAC_PI_2);
        // Cột 0 = ảnh của trục X: (cos, 0, -sin) = (0, 0, -1).
        assert!(close(r[0], 0.0));
        assert!(close(r[2], -1.0));
        assert!(close(r[10], 0.0));
    }

    #[test]
    fn perspective_rejects_bad_planes() {
        assert!(mat4_perspective(1.0, 1.5, 0.0, 10.0).is_err());
        assert!(mat4_perspective(1.0, 1.5, 1.0, 0.5).is_err());
        let m = mat4_perspective(1.0, 1.5, 0.1, 100.0).expect("ok");
        assert!(close(m[11], -1.0));
    }

    #[test]
    fn scale_rejects_non_finite_factor() {
        let v = vec3(1.0, 2.0, 3.0);
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(scale(&v, bad).expect_err("non-finite k").code, "E4005");
        }
    }

    #[test]
    fn perspective_rejects_non_finite_and_out_of_range_fov() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let err = mat4_perspective(bad, 1.5, 0.1, 100.0).expect_err("fov");
            assert_eq!(err.code, "E4005");
            let err = mat4_perspective(1.0, bad, 0.1, 100.0).expect_err("aspect");
            assert_eq!(err.code, "E4005");
            let err = mat4_perspective(1.0, 1.5, bad, 100.0).expect_err("near");
            assert_eq!(err.code, "E4005");
            let err = mat4_perspective(1.0, 1.5, 0.1, bad).expect_err("far");
            assert_eq!(err.code, "E4005");
        }
        let pi = std::f64::consts::PI;
        for bad_fov in [0.0, -0.5, pi, pi + 0.1, 60.0] {
            let err = mat4_perspective(bad_fov, 1.5, 0.1, 100.0).expect_err("fov range");
            assert_eq!(err.code, "E4005");
        }
        let err = mat4_perspective(1.0, 0.0, 0.1, 100.0).expect_err("zero aspect");
        assert_eq!(err.code, "E4005");
    }

    #[test]
    fn look_at_rejects_degenerate_input() {
        let eye = vec3(0.0, 0.0, 5.0);
        assert!(mat4_look_at(&eye, &eye, &vec3(0.0, 1.0, 0.0)).is_err());
        assert!(mat4_look_at(&eye, &vec3(0.0, 0.0, 0.0), &vec3(0.0, 0.0, -1.0)).is_err());
        let m = mat4_look_at(&eye, &vec3(0.0, 0.0, 0.0), &vec3(0.0, 1.0, 0.0)).expect("ok");
        assert!(close(m[14], -5.0), "dịch theo -z: {:?}", m);
    }

    #[test]
    fn empty_vec3_lists_are_errors_not_panics() {
        let empty: Vec<f64> = Vec::new();
        let three = vec3(1.0, 2.0, 3.0);
        assert_eq!(add(&empty, &three).expect_err("add").code, "E4005");
        assert_eq!(sub(&empty, &three).expect_err("sub").code, "E4005");
        assert_eq!(scale(&empty, 2.0).expect_err("scale").code, "E4005");
        assert_eq!(dot(&empty, &three).expect_err("dot").code, "E4005");
        assert_eq!(cross(&empty, &three).expect_err("cross").code, "E4005");
        assert_eq!(length(&empty).expect_err("length").code, "E4005");
        assert_eq!(normalize(&empty).expect_err("normalize").code, "E4005");
    }

    #[test]
    fn empty_mat4_lists_are_errors_not_panics() {
        let empty: Vec<f64> = Vec::new();
        let id = mat4_identity();
        assert_eq!(mat4_mul(&empty, &id).expect_err("mul a").code, "E4005");
        assert_eq!(mat4_mul(&id, &empty).expect_err("mul b").code, "E4005");
        assert_eq!(
            mat4_look_at(&empty, &empty, &empty)
                .expect_err("look_at")
                .code,
            "E4005"
        );
    }
}

/// `math.sin(x)` — sin của góc (radian).
pub fn sin(x: f64) -> f64 {
    x.sin()
}

/// `math.cos(x)` — cos của góc (radian).
pub fn cos(x: f64) -> f64 {
    x.cos()
}

/// `math.sqrt(x)` — căn bậc hai; số âm trả `NaN` (không panic, để caller tự kiểm).
pub fn sqrt(x: f64) -> f64 {
    if x < 0.0 {
        return f64::NAN;
    }
    x.sqrt()
}

/// `math.atan2(y, x)` — góc của vector (y, x) trong (-π, π], dùng để xoay về phía mục tiêu.
pub fn atan2(y: f64, x: f64) -> f64 {
    y.atan2(x)
}

fn rng_state() -> FlowResult<&'static std::sync::atomic::AtomicU64> {
    use std::sync::atomic::AtomicU64;
    use std::sync::OnceLock;

    static RNG_STATE: OnceLock<AtomicU64> = OnceLock::new();
    if let Some(state) = RNG_STATE.get() {
        return Ok(state);
    }
    let mut seed = [0u8; 8];
    getrandom::getrandom(&mut seed).map_err(|err| {
        FlowError::new(
            "E4001",
            format!("math.random_int: không lấy được hạt giống ngẫu nhiên từ hệ thống: {err}"),
        )
    })?;
    Ok(RNG_STATE.get_or_init(|| AtomicU64::new(u64::from_le_bytes(seed))))
}

fn next_u64() -> FlowResult<u64> {
    use std::sync::atomic::Ordering;

    let state = rng_state()?;
    // SplitMix64: không dùng cho mật khẩu/token hay mục đích bảo mật (dùng `bytes.random`).
    let mut z = state
        .fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed)
        .wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    Ok(z ^ (z >> 31))
}

/// `math.random_int(min, max)` — số nguyên ngẫu nhiên trong `[min, max]` (gồm cả hai đầu).
///
/// `min > max` trả `E4005`; lỗi lấy hạt giống từ hệ thống trả `E4001`.
/// Dùng SplitMix64 (hạt giống từ `getrandom` trên cả native và wasm) kết hợp lấy mẫu loại bỏ
/// nên không lệch phân bố.
/// **Không dùng cho mật khẩu, token, khoá hay bất kỳ mục đích bảo mật nào — dùng `bytes.random`.**
pub fn random_int(min: i64, max: i64) -> FlowResult<i64> {
    if min > max {
        return Err(FlowError::new(
            "E4005",
            format!("math.random_int: min ({min}) lớn hơn max ({max})"),
        ));
    }
    let span = (max as i128 - min as i128 + 1) as u128;
    if span == 1 {
        return Ok(min);
    }
    if span == (u64::MAX as u128) + 1 {
        return Ok((min as i128 + next_u64()? as i128) as i64);
    }
    let n = span as u64;
    // Loại bỏ `threshold` giá trị đầu để phần còn lại chia hết cho `n` (không lệch modulo).
    let threshold = n.wrapping_neg() % n;
    let offset = loop {
        let value = next_u64()?;
        if value >= threshold {
            break value % n;
        }
    };
    Ok((min as i128 + offset as i128) as i64)
}

#[cfg(test)]
mod extra_tests {
    use super::*;

    #[test]
    fn trig_and_root() {
        assert!((cos(0.0) - 1.0).abs() < 1e-9);
        assert!((sqrt(9.0) - 3.0).abs() < 1e-9);
        assert!(sqrt(-1.0).is_nan());
        assert!((atan2(1.0, 1.0) - std::f64::consts::FRAC_PI_4).abs() < 1e-9);
    }

    #[test]
    fn random_int_single_value_and_invalid_range() {
        assert_eq!(random_int(42, 42).expect("single"), 42);
        assert_eq!(random_int(i64::MIN, i64::MIN).expect("min"), i64::MIN);
        assert_eq!(random_int(i64::MAX, i64::MAX).expect("max"), i64::MAX);
        assert_eq!(random_int(5, 4).expect_err("min > max").code, "E4005");
    }

    #[test]
    fn random_int_covers_small_range_without_escaping() {
        let mut seen = [false; 7];
        for _ in 0..10_000 {
            let value = random_int(-3, 3).expect("range");
            assert!((-3..=3).contains(&value), "ngoài khoảng: {value}");
            seen[(value + 3) as usize] = true;
        }
        assert!(seen.iter().all(|flag| *flag), "thiếu giá trị: {seen:?}");
    }

    #[test]
    fn random_int_full_i64_range_does_not_panic() {
        for _ in 0..64 {
            assert!(random_int(i64::MIN, i64::MAX).is_ok());
        }
    }
}
