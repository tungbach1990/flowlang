//! `bytes` — dãy byte tuỳ ý (protobuf, file nhị phân, hash, nén).
//!
//! Vì sao cần kiểu riêng: `string` của Flow là UTF-8 **hợp lệ**, nên payload nhị phân không
//! đi qua được. `bytes` là kiểu move (như `list`/`map`), in ra `<bytes N>` để log không làm
//! hỏng terminal.

use crate::{FlowError, FlowResult};

/// Tạo buffer rỗng.
pub fn new() -> Vec<u8> {
    Vec::new()
}

/// Byte từ string (UTF-8).
pub fn from_string(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}

/// String từ byte; không phải UTF-8 hợp lệ → `E4005`.
pub fn to_string(data: &[u8]) -> FlowResult<String> {
    String::from_utf8(data.to_vec())
        .map_err(|_| FlowError::new("E4005", "bytes không phải UTF-8 hợp lệ"))
}

/// Số byte (khác `len(string)` — cái đó đếm ký tự).
pub fn len(data: &[u8]) -> i64 {
    data.len() as i64
}

/// Thêm một byte; ngoài 0..=255 → `E4005`.
pub fn push(data: &mut Vec<u8>, value: i64) -> FlowResult<()> {
    if !(0..=255).contains(&value) {
        return Err(FlowError::new(
            "E4005",
            format!("bytes.push cần byte trong 0..255, thấy {value}"),
        ));
    }
    data.push(value as u8);
    Ok(())
}

/// Thêm `N` byte little-endian của một số nguyên không dấu; ngoài khoảng → `E4005`.
#[inline]
fn push_int<const N: usize>(
    data: &mut Vec<u8>,
    bytes: Option<[u8; N]>,
    number: i64,
    name: &str,
) -> FlowResult<()> {
    match bytes {
        Some(bytes) => {
            data.extend_from_slice(&bytes);
            Ok(())
        }
        None => Err(out_of_range(number, N, name)),
    }
}

#[cold]
fn out_of_range(number: i64, width: usize, name: &str) -> FlowError {
    let max = (1i64 << (width * 8)) - 1;
    FlowError::new(
        "E4005",
        format!("bytes.{name} cần số trong 0..{max}, thấy {number}"),
    )
}

#[inline]
pub fn push_u16(data: &mut Vec<u8>, number: i64) -> FlowResult<()> {
    let bytes = u16::try_from(number).ok().map(u16::to_le_bytes);
    push_int(data, bytes, number, "push_u16")
}

#[inline]
pub fn push_u32(data: &mut Vec<u8>, number: i64) -> FlowResult<()> {
    let bytes = u32::try_from(number).ok().map(u32::to_le_bytes);
    push_int(data, bytes, number, "push_u32")
}

/// Thêm một `f32` little-endian. Số hữu hạn mà vượt cỡ `f32` → `E4005`, không lặng lẽ thành vô cực.
pub fn push_f32(data: &mut Vec<u8>, number: f64) -> FlowResult<()> {
    let narrow = number as f32;
    if number.is_finite() && !narrow.is_finite() {
        return Err(FlowError::new(
            "E4005",
            format!("bytes.push_f32: {number} vượt cỡ f32"),
        ));
    }
    data.extend_from_slice(&narrow.to_le_bytes());
    Ok(())
}

/// `N` byte từ vị trí `at`; thiếu byte → `E4005`.
#[inline]
fn read<const N: usize>(data: &[u8], at: i64, name: &str) -> FlowResult<[u8; N]> {
    let part = usize::try_from(at)
        .ok()
        .and_then(|start| data.get(start..)?.first_chunk::<N>());
    match part {
        Some(part) => Ok(*part),
        None => Err(too_short(data.len(), at, N, name)),
    }
}

#[cold]
fn too_short(size: usize, at: i64, width: usize, name: &str) -> FlowError {
    FlowError::new(
        "E4005",
        format!("bytes.{name} cần {width} byte tại {at}, buffer dài {size}"),
    )
}

#[inline]
pub fn u16(data: &[u8], at: i64) -> FlowResult<i64> {
    Ok(i64::from(u16::from_le_bytes(read(data, at, "u16")?)))
}

#[inline]
pub fn u32(data: &[u8], at: i64) -> FlowResult<i64> {
    Ok(i64::from(u32::from_le_bytes(read(data, at, "u32")?)))
}

#[inline]
pub fn f32(data: &[u8], at: i64) -> FlowResult<f64> {
    Ok(f64::from(f32::from_le_bytes(read(data, at, "f32")?)))
}

/// Nối hai buffer (trả buffer mới, không sửa tham số).
pub fn concat(left: &[u8], right: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(left.len() + right.len());
    out.extend_from_slice(left);
    out.extend_from_slice(right);
    out
}

/// Cắt `[start, end)`; biên sai → `E4005` (không panic, luật robustness).
pub fn slice(data: &[u8], start: i64, end: i64) -> FlowResult<Vec<u8>> {
    let total = data.len() as i64;
    if start < 0 || end < start || end > total {
        return Err(FlowError::new(
            "E4005",
            format!("bytes.slice cần 0 <= start <= end <= {total}, thấy {start}..{end}"),
        ));
    }
    Ok(data[start as usize..end as usize].to_vec())
}

/// So sánh nội dung hai buffer.
pub fn equal(left: &[u8], right: &[u8]) -> bool {
    left == right
}

/// In ra `<bytes N>` — log không bị phá bởi byte điều khiển.
pub fn to_text(data: &[u8]) -> String {
    format!("<bytes {}>", data.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_rejects_out_of_range() {
        let mut data = new();
        assert!(push(&mut data, 0).is_ok());
        assert!(push(&mut data, 255).is_ok());
        assert!(push(&mut data, 256).is_err());
        assert!(push(&mut data, -1).is_err());
        assert_eq!(len(&data), 2);
    }

    #[test]
    fn slice_checks_bounds_instead_of_panicking() {
        let data = from_string("abc");
        assert_eq!(slice(&data, 1, 3).expect("hợp lệ"), b"bc".to_vec());
        assert!(slice(&data, 0, 4).is_err());
        assert!(slice(&data, 2, 1).is_err());
        assert!(slice(&data, -1, 1).is_err());
    }

    #[test]
    fn numbers_are_little_endian_and_checked() {
        let mut data = new();
        push_f32(&mut data, 1.5).unwrap();
        push_u16(&mut data, 0x1234).unwrap();
        push_u32(&mut data, 0xffff_fffe).unwrap();
        assert_eq!(data, [0, 0, 0xc0, 0x3f, 0x34, 0x12, 0xfe, 0xff, 0xff, 0xff]);
        assert_eq!(f32(&data, 0).unwrap(), 1.5);
        assert_eq!(u16(&data, 4).unwrap(), 0x1234);
        assert_eq!(u32(&data, 6).unwrap(), 0xffff_fffe);
        for bad in [
            push_u16(&mut data, 65_536),
            push_u16(&mut data, -1),
            push_u32(&mut data, 1 << 32),
            push_f32(&mut data, 1e39),
        ] {
            assert_eq!(bad.unwrap_err().code, "E4005");
        }
        assert_eq!(len(&data), 10, "số sai không được ghi gì");
        for bad in [-1, 7, 10, i64::MAX] {
            assert_eq!(u32(&data, bad).unwrap_err().code, "E4005", "{bad}");
        }
        assert_eq!(f32(&data, 7).unwrap_err().code, "E4005");
        assert_eq!(u16(&data, 9).unwrap_err().code, "E4005");
    }

    #[test]
    fn roundtrip_string() {
        let data = from_string("xin chào");
        assert_eq!(to_string(&data).expect("utf8"), "xin chào");
        assert!(to_string(&[0xff, 0xfe]).is_err());
    }

    #[test]
    fn concat_does_not_mutate_inputs() {
        let a = from_string("ab");
        let b = from_string("cd");
        let joined = concat(&a, &b);
        assert_eq!(joined, b"abcd".to_vec());
        assert_eq!(len(&a), 2);
        assert_eq!(len(&b), 2);
        assert!(equal(&joined, &from_string("abcd")));
        assert!(!equal(&joined, &a));
    }

    #[test]
    fn to_text_hides_raw_bytes() {
        assert_eq!(to_text(&[0, 1, 2]), "<bytes 3>");
    }
}
