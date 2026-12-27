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
