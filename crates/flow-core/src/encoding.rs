//! Mã hoá, băm thuần Rust và sinh byte ngẫu nhiên bảo mật (không `unsafe`).
//!
//! Gồm hex, base64 chuẩn RFC 4648 (nghiêm ngặt), SHA-256 (FIPS 180-4),
//! HMAC-SHA256 (RFC 2104), sinh byte ngẫu nhiên từ CSPRNG hệ thống (`getrandom`)
//! và mã hoá/giải mã phần trăm URL (RFC 3986).

use crate::{FlowError, FlowResult};

const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";
const HEX_UPPER: &[u8; 16] = b"0123456789ABCDEF";
const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const RANDOM_MAX_BYTES: usize = 1024 * 1024;

/// Hằng khởi tạo SHA-256 theo FIPS 180-4 §5.3.3.
const SHA256_INIT: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

/// Hằng vòng SHA-256 theo FIPS 180-4 §4.2.2.
const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn push_hex(out: &mut String, table: &[u8; 16], byte: u8) {
    if let Some(&hi) = table.get(usize::from(byte >> 4)) {
        out.push(char::from(hi));
    }
    if let Some(&lo) = table.get(usize::from(byte & 0x0f)) {
        out.push(char::from(lo));
    }
}

fn push_b64(out: &mut String, index: u8) {
    if let Some(&ch) = B64_ALPHABET.get(usize::from(index)) {
        out.push(char::from(ch));
    }
}

fn b64_value(byte: u8, pos: usize) -> FlowResult<u8> {
    match byte {
        b'A'..=b'Z' => Ok(byte - b'A'),
        b'a'..=b'z' => Ok(byte - b'a' + 26),
        b'0'..=b'9' => Ok(byte - b'0' + 52),
        b'+' => Ok(62),
        b'/' => Ok(63),
        _ => Err(FlowError::new(
            "E4005",
            format!("bytes.from_base64: ký tự base64 không hợp lệ tại vị trí {pos}"),
        )),
    }
}

/// Đổi dãy byte sang chuỗi hex chữ thường.
pub fn to_hex(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().saturating_mul(2));
    for &byte in data {
        push_hex(&mut out, HEX_LOWER, byte);
    }
    out
}

/// Giải mã chuỗi hex (chấp nhận cả chữ hoa lẫn thường).
/// Độ dài lẻ hoặc ký tự không hợp lệ trả `E4005` kèm vị trí.
pub fn from_hex(text: &str) -> FlowResult<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return Err(FlowError::new(
            "E4005",
            format!(
                "bytes.from_hex: chuỗi hex có độ dài lẻ ({} byte), thiếu ký tự tại vị trí {}",
                bytes.len(),
                bytes.len()
            ),
        ));
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for (pair_idx, pair) in bytes.chunks_exact(2).enumerate() {
        let [hi_byte, lo_byte] = *pair else {
            continue;
        };
        let pos = pair_idx * 2;
        let hi = hex_value(hi_byte).ok_or_else(|| {
            FlowError::new(
                "E4005",
                format!("bytes.from_hex: ký tự hex không hợp lệ tại vị trí {pos}"),
            )
        })?;
        let lo = hex_value(lo_byte).ok_or_else(|| {
            FlowError::new(
                "E4005",
                format!(
                    "bytes.from_hex: ký tự hex không hợp lệ tại vị trí {}",
                    pos + 1
                ),
            )
        })?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

/// Mã hoá dãy byte sang base64 chuẩn RFC 4648 (có đệm `=`).
pub fn to_base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3).saturating_mul(4));
    let chunks = data.chunks_exact(3);
    let remainder = chunks.remainder();
    for chunk in chunks {
        let [b0, b1, b2] = *chunk else {
            continue;
        };
        push_b64(&mut out, b0 >> 2);
        push_b64(&mut out, ((b0 & 0x03) << 4) | (b1 >> 4));
        push_b64(&mut out, ((b1 & 0x0f) << 2) | (b2 >> 6));
        push_b64(&mut out, b2 & 0x3f);
    }
    match *remainder {
        [b0] => {
            push_b64(&mut out, b0 >> 2);
            push_b64(&mut out, (b0 & 0x03) << 4);
            out.push_str("==");
        }
        [b0, b1] => {
            push_b64(&mut out, b0 >> 2);
            push_b64(&mut out, ((b0 & 0x03) << 4) | (b1 >> 4));
            push_b64(&mut out, (b1 & 0x0f) << 2);
            out.push('=');
        }
        _ => {}
    }
    out
}

/// Giải mã base64 chuẩn RFC 4648 nghiêm ngặt:
/// độ dài phải chia hết cho 4, `=` chỉ ở cuối, và bit thừa trước đệm phải bằng 0.
pub fn from_base64(text: &str) -> FlowResult<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return Err(FlowError::new(
            "E4005",
            format!(
                "bytes.from_base64: độ dài phải chia hết cho 4, thấy {}",
                bytes.len()
            ),
        ));
    }
    let chunk_count = bytes.len() / 4;
    let mut out = Vec::with_capacity(chunk_count.saturating_mul(3));
    for (chunk_idx, chunk) in bytes.chunks_exact(4).enumerate() {
        let [c0, c1, c2, c3] = *chunk else {
            continue;
        };
        let base_pos = chunk_idx * 4;
        let is_last = chunk_idx + 1 == chunk_count;
        let v0 = b64_value(c0, base_pos)?;
        let v1 = b64_value(c1, base_pos + 1)?;
        match (c2, c3) {
            (b'=', b'=') => {
                if !is_last {
                    return Err(FlowError::new(
                        "E4005",
                        format!(
                            "bytes.from_base64: ký tự '=' không được nằm giữa chuỗi (vị trí {})",
                            base_pos + 2
                        ),
                    ));
                }
                if v1 & 0x0f != 0 {
                    return Err(FlowError::new(
                        "E4005",
                        format!(
                            "bytes.from_base64: bit thừa phải bằng 0 trước '==' (vị trí {})",
                            base_pos + 1
                        ),
                    ));
                }
                out.push((v0 << 2) | (v1 >> 4));
            }
            (_, b'=') => {
                if !is_last {
                    return Err(FlowError::new(
                        "E4005",
                        format!(
                            "bytes.from_base64: ký tự '=' không được nằm giữa chuỗi (vị trí {})",
                            base_pos + 3
                        ),
                    ));
                }
                let v2 = b64_value(c2, base_pos + 2)?;
                if v2 & 0x03 != 0 {
                    return Err(FlowError::new(
                        "E4005",
                        format!(
                            "bytes.from_base64: bit thừa phải bằng 0 trước '=' (vị trí {})",
                            base_pos + 2
                        ),
                    ));
                }
                out.push((v0 << 2) | (v1 >> 4));
                out.push(((v1 & 0x0f) << 4) | (v2 >> 2));
            }
            (b'=', _) => {
                return Err(FlowError::new(
                    "E4005",
                    format!(
                        "bytes.from_base64: ký tự '=' sai vị trí (vị trí {})",
                        base_pos + 2
                    ),
                ));
            }
            _ => {
                let v2 = b64_value(c2, base_pos + 2)?;
                let v3 = b64_value(c3, base_pos + 3)?;
                out.push((v0 << 2) | (v1 >> 4));
                out.push(((v1 & 0x0f) << 4) | (v2 >> 2));
                out.push(((v2 & 0x03) << 6) | v3);
            }
        }
    }
    Ok(out)
}

struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: SHA256_INIT,
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        while !data.is_empty() {
            let space = 64 - self.buf_len;
            let take = space.min(data.len());
            if let (Some(dst), Some(src)) = (
                self.buf.get_mut(self.buf_len..self.buf_len + take),
                data.get(..take),
            ) {
                dst.copy_from_slice(src);
            }
            self.buf_len += take;
            data = data.get(take..).unwrap_or(&[]);
            if self.buf_len == 64 {
                sha256_compress(&mut self.state, &self.buf);
                self.buf_len = 0;
            }
        }
    }

    fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total_len.wrapping_mul(8);
        if let Some(slot) = self.buf.get_mut(self.buf_len) {
            *slot = 0x80;
        }
        self.buf_len += 1;

        if self.buf_len > 56 {
            if let Some(tail) = self.buf.get_mut(self.buf_len..) {
                tail.fill(0);
            }
            sha256_compress(&mut self.state, &self.buf);
            self.buf.fill(0);
        } else if let Some(mid) = self.buf.get_mut(self.buf_len..56) {
            mid.fill(0);
        }

        if let Some(len_slot) = self.buf.get_mut(56..64) {
            len_slot.copy_from_slice(&bit_len.to_be_bytes());
        }
        sha256_compress(&mut self.state, &self.buf);

        let mut out = [0u8; 32];
        for (dst, &word) in out.chunks_exact_mut(4).zip(self.state.iter()) {
            dst.copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

fn sha256_compress(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut w = [0u32; 64];
    for (dst, chunk) in w.iter_mut().take(16).zip(block.chunks_exact(4)) {
        if let [b0, b1, b2, b3] = *chunk {
            *dst = u32::from_be_bytes([b0, b1, b2, b3]);
        }
    }
    for i in 16..64 {
        let w15 = w.get(i - 15).copied().unwrap_or(0);
        let w2 = w.get(i - 2).copied().unwrap_or(0);
        let w16 = w.get(i - 16).copied().unwrap_or(0);
        let w7 = w.get(i - 7).copied().unwrap_or(0);
        let s0 = w15.rotate_right(7) ^ w15.rotate_right(18) ^ (w15 >> 3);
        let s1 = w2.rotate_right(17) ^ w2.rotate_right(19) ^ (w2 >> 10);
        if let Some(slot) = w.get_mut(i) {
            *slot = w16.wrapping_add(s0).wrapping_add(w7).wrapping_add(s1);
        }
    }

    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (&ki, &wi) in SHA256_K.iter().zip(w.iter()) {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let temp1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(ki)
            .wrapping_add(wi);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = s0.wrapping_add(maj);

        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }

    let added = [a, b, c, d, e, f, g, h];
    for (slot, delta) in state.iter_mut().zip(added) {
        *slot = slot.wrapping_add(delta);
    }
}

/// Băm SHA-256 theo FIPS 180-4, trả 32 byte thô (dùng `to_hex` để lấy chuỗi hex).
pub fn sha256(data: &[u8]) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize().to_vec()
}

/// HMAC-SHA256 theo RFC 2104 (khoá > 64 byte được băm SHA-256 trước), trả 32 byte thô.
pub fn hmac_sha256(key: &[u8], value: &[u8]) -> Vec<u8> {
    let mut key_block = [0u8; 64];
    if key.len() > 64 {
        let mut hasher = Sha256::new();
        hasher.update(key);
        let hashed = hasher.finalize();
        if let Some(dst) = key_block.get_mut(..32) {
            dst.copy_from_slice(&hashed);
        }
    } else if let Some(dst) = key_block.get_mut(..key.len()) {
        dst.copy_from_slice(key);
    }

    let mut ipad = [0u8; 64];
    let mut opad = [0u8; 64];
    for ((i_slot, o_slot), &kb) in ipad.iter_mut().zip(opad.iter_mut()).zip(key_block.iter()) {
        *i_slot = kb ^ 0x36;
        *o_slot = kb ^ 0x5c;
    }

    let mut inner = Sha256::new();
    inner.update(&ipad);
    inner.update(value);
    let inner_digest = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(&opad);
    outer.update(&inner_digest);
    outer.finalize().to_vec()
}

/// Sinh `count` byte ngẫu nhiên bảo mật từ CSPRNG của hệ điều hành / trình duyệt (`getrandom`).
/// `count < 0` hoặc vượt 1 MiB trả `E4005`; nguồn entropy lỗi trả `E4001`.
pub fn random(count: i64) -> FlowResult<Vec<u8>> {
    if count < 0 {
        return Err(FlowError::new(
            "E4005",
            format!("bytes.random: số byte phải >= 0, thấy {count}"),
        ));
    }
    let Ok(len) = usize::try_from(count) else {
        return Err(FlowError::new(
            "E4005",
            format!("bytes.random: số byte ({count}) vượt trần {RANDOM_MAX_BYTES} byte"),
        ));
    };
    if len > RANDOM_MAX_BYTES {
        return Err(FlowError::new(
            "E4005",
            format!("bytes.random: số byte ({count}) vượt trần {RANDOM_MAX_BYTES} byte"),
        ));
    }
    if len == 0 {
        return Ok(Vec::new());
    }
    let mut out = vec![0u8; len];
    getrandom::getrandom(&mut out).map_err(|err| {
        FlowError::new(
            "E4001",
            format!("bytes.random: không lấy được byte ngẫu nhiên từ hệ thống: {err}"),
        )
    })?;
    Ok(out)
}

/// Mã hoá phần trăm URL theo RFC 3986: giữ `A-Za-z0-9-._~`, còn lại thành `%XX` hoa.
pub fn url_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for &byte in text.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push('%');
            push_hex(&mut out, HEX_UPPER, byte);
        }
    }
    out
}

/// Giải mã phần trăm URL, giữ nguyên `+`.
/// Chuỗi `%XX` sai hoặc kết quả không phải UTF-8 hợp lệ trả `E4005`.
pub fn url_decode(text: &str) -> FlowResult<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while let Some(&byte) = bytes.get(i) {
        if byte == b'%' {
            let Some(&hi_byte) = bytes.get(i + 1) else {
                return Err(FlowError::new(
                    "E4005",
                    format!("str.url_decode: chuỗi '%XX' bị cắt cụt tại vị trí {i}"),
                ));
            };
            let Some(&lo_byte) = bytes.get(i + 2) else {
                return Err(FlowError::new(
                    "E4005",
                    format!("str.url_decode: chuỗi '%XX' bị cắt cụt tại vị trí {i}"),
                ));
            };
            let hi = hex_value(hi_byte).ok_or_else(|| {
                FlowError::new(
                    "E4005",
                    format!(
                        "str.url_decode: ký tự hex không hợp lệ tại vị trí {}",
                        i + 1
                    ),
                )
            })?;
            let lo = hex_value(lo_byte).ok_or_else(|| {
                FlowError::new(
                    "E4005",
                    format!(
                        "str.url_decode: ký tự hex không hợp lệ tại vị trí {}",
                        i + 2
                    ),
                )
            })?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(byte);
            i += 1;
        }
    }
    String::from_utf8(out)
        .map_err(|_| FlowError::new("E4005", "str.url_decode: kết quả không phải UTF-8 hợp lệ"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip_all_bytes_and_lengths() {
        let all: Vec<u8> = (0u8..=255u8).collect();
        let encoded = to_hex(&all);
        assert_eq!(encoded.len(), 512);
        assert_eq!(encoded, encoded.to_ascii_lowercase());
        assert_eq!(from_hex(&encoded).expect("roundtrip all bytes"), all);
        assert_eq!(
            from_hex(&encoded.to_ascii_uppercase()).expect("roundtrip uppercase hex"),
            all
        );

        for len in 0..5 {
            let sample: Vec<u8> = (0..len).map(|i| (i * 53 + 7) as u8).collect();
            let hex = to_hex(&sample);
            assert_eq!(from_hex(&hex).expect("roundtrip hex length"), sample);
        }
    }

    #[test]
    fn from_hex_rejects_odd_and_invalid() {
        let odd = from_hex("abc").unwrap_err();
        assert_eq!(odd.code, "E4005");
        assert!(odd.message.contains("3"), "{}", odd.message);

        let bad = from_hex("0aZz").unwrap_err();
        assert_eq!(bad.code, "E4005");
        assert!(bad.message.contains("2"), "{}", bad.message);

        let bad_lo = from_hex("0a1g").unwrap_err();
        assert_eq!(bad_lo.code, "E4005");
        assert!(bad_lo.message.contains("3"), "{}", bad_lo.message);
    }

    #[test]
    fn base64_rfc4648_vectors() {
        let cases = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];
        for (input, expected) in cases {
            assert_eq!(to_base64(input.as_bytes()), expected);
            assert_eq!(
                from_base64(expected).expect("decode rfc4648"),
                input.as_bytes()
            );
        }
    }

    #[test]
    fn base64_roundtrip_all_bytes_and_lengths() {
        let all: Vec<u8> = (0u8..=255u8).collect();
        let encoded = to_base64(&all);
        assert_eq!(from_base64(&encoded).expect("roundtrip all bytes"), all);

        for len in 0..5 {
            let sample: Vec<u8> = (0..len).map(|i| (i * 71 + 19) as u8).collect();
            let b64 = to_base64(&sample);
            assert_eq!(from_base64(&b64).expect("roundtrip b64 length"), sample);
        }
    }

    #[test]
    fn from_base64_rejects_malformed() {
        for bad in ["Zg=", "Zh==", "Z===", "Zg==Zg==", "Zm9=", "Zg=a", "ab$d"] {
            let err = from_base64(bad).unwrap_err();
            assert_eq!(err.code, "E4005", "input={bad:?}: {}", err.message);
        }
    }

    #[test]
    fn sha256_fips_180_4_vectors() {
        assert_eq!(
            to_hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            to_hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let msg56 = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(msg56.len(), 56);
        assert_eq!(
            to_hex(&sha256(msg56)),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        let million_a = vec![b'a'; 1_000_000];
        assert_eq!(
            to_hex(&sha256(&million_a)),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn hmac_sha256_rfc4231_vectors() {
        // Test Case 1
        let key1 = [0x0bu8; 20];
        assert_eq!(
            to_hex(&hmac_sha256(&key1, b"Hi There")),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );

        // Test Case 2
        assert_eq!(
            to_hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );

        // Test Case 6 (khoá 131 byte > 64 byte)
        let key6 = [0xaau8; 131];
        let data6 = b"Test Using Larger Than Block-Size Key - Hash Key First";
        assert_eq!(
            to_hex(&hmac_sha256(&key6, data6)),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn url_encode_decode_vietnamese_and_errors() {
        let unreserved = "AZaz09-._~";
        assert_eq!(url_encode(unreserved), unreserved);

        let vn = "xin chào Việt Nam!";
        let encoded = url_encode(vn);
        assert_eq!(encoded, "xin%20ch%C3%A0o%20Vi%E1%BB%87t%20Nam%21");
        assert_eq!(url_decode(&encoded).expect("decode vn"), vn);

        assert_eq!(url_encode("a+b"), "a%2Bb");
        assert_eq!(url_decode("a+b%20c").expect("keep plus"), "a+b c");
        assert_eq!(url_decode("%c3%a0").expect("lowercase hex"), "à");

        for bad in ["%", "%2", "%zz", "%ff"] {
            let err = url_decode(bad).unwrap_err();
            assert_eq!(err.code, "E4005", "input={bad:?}: {}", err.message);
        }
    }

    #[test]
    fn random_lengths_uniqueness_and_bounds() {
        assert!(random(0).expect("random 0").is_empty());
        assert_eq!(random(16).expect("random 16").len(), 16);
        let a = random(32).expect("random 32 a");
        let b = random(32).expect("random 32 b");
        assert_eq!(a.len(), 32);
        assert_eq!(b.len(), 32);
        assert_ne!(a, b);

        let neg = random(-1).unwrap_err();
        assert_eq!(neg.code, "E4005");
        assert!(neg.message.contains("bytes.random"), "{}", neg.message);

        let over = random((RANDOM_MAX_BYTES as i64) + 1).unwrap_err();
        assert_eq!(over.code, "E4005");
        assert!(over.message.contains("bytes.random"), "{}", over.message);
    }
}
