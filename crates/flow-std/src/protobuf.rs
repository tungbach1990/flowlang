//! Protobuf wire format + khung gRPC — nền cho module `grpc` (PLAN §P4).
//!
//! Trạng thái: **hạ tầng, chưa có API Flow nào dùng**. Đây là bước 4.4 của plan gRPC
//! (`docs/claudereview.md`): codec tự viết, không thêm dependency (`prost`) — wire format
//! proto3 chỉ có varint/zigzag/length-delimited/fixed, đủ nhỏ để tự làm và tự kiểm.
//!
//! Người dùng **không** gọi trực tiếp: code do `compiler-v3/proto` sinh ra sẽ gọi các hàm
//! này. Vì vậy module này không nằm trong `registry/*.toml`.
//!
//! Phạm vi: proto3 scalar, `repeated` (không packed đặc biệt — packed là mặc định cho
//! scalar số, ta ghi đúng dạng packed), `map`, message lồng nhau ở mức byte. Không hỗ trợ
//! proto2 `required`/`group`, không hỗ trợ `Any`/extension.

/// Wire type theo proto3.
pub const WIRE_VARINT: u8 = 0;
pub const WIRE_FIXED64: u8 = 1;
pub const WIRE_LEN: u8 = 2;
pub const WIRE_FIXED32: u8 = 5;

/// Một field đọc ra từ buffer.
#[derive(Debug, Clone, PartialEq)]
pub struct Field<'a> {
    pub number: u32,
    pub wire: u8,
    /// Varint: giá trị thô (chưa zigzag). Fixed/len: `value()` trả 0, dùng `bytes()`.
    pub varint: u64,
    pub bytes: &'a [u8],
}

/// Ghi message theo wire format proto3.
#[derive(Debug, Default, Clone)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub fn new() -> Writer {
        Writer { buf: Vec::new() }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    fn tag(&mut self, number: u32, wire: u8) {
        let key = ((number as u64) << 3) | (wire as u64);
        put_varint(&mut self.buf, key);
    }

    /// `int32`/`int64`/`uint32`/`uint64`/`bool`/`enum`.
    pub fn varint(&mut self, number: u32, value: u64) {
        // proto3 không ghi field mang giá trị mặc định (0/false/enum 0).
        if value == 0 {
            return;
        }
        self.tag(number, WIRE_VARINT);
        put_varint(&mut self.buf, value);
    }

    pub fn int(&mut self, number: u32, value: i64) {
        self.varint(number, value as u64);
    }

    pub fn boolean(&mut self, number: u32, value: bool) {
        self.varint(number, u64::from(value));
    }

    /// `sint32`/`sint64`: zigzag.
    pub fn sint(&mut self, number: u32, value: i64) {
        if value == 0 {
            return;
        }
        self.tag(number, WIRE_VARINT);
        put_varint(&mut self.buf, zigzag(value));
    }

    /// `fixed32`/`sfixed32`.
    pub fn fixed32(&mut self, number: u32, value: u32) {
        if value == 0 {
            return;
        }
        self.tag(number, WIRE_FIXED32);
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    /// `fixed64`/`sfixed64`.
    pub fn fixed64(&mut self, number: u32, value: u64) {
        if value == 0 {
            return;
        }
        self.tag(number, WIRE_FIXED64);
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    pub fn float(&mut self, number: u32, value: f32) {
        if value == 0.0 {
            return;
        }
        self.tag(number, WIRE_FIXED32);
        self.buf.extend_from_slice(&value.to_bits().to_le_bytes());
    }

    pub fn double(&mut self, number: u32, value: f64) {
        if value == 0.0 {
            return;
        }
        self.tag(number, WIRE_FIXED64);
        self.buf.extend_from_slice(&value.to_bits().to_le_bytes());
    }

    /// `string`/`bytes`/message lồng nhau. Chuỗi rỗng vẫn ghi (khác số 0): proto3 coi
    /// string rỗng là mặc định nên bỏ qua, trừ khi caller muốn ghi tường minh.
    pub fn bytes(&mut self, number: u32, value: &[u8]) {
        if value.is_empty() {
            return;
        }
        self.tag(number, WIRE_LEN);
        put_varint(&mut self.buf, value.len() as u64);
        self.buf.extend_from_slice(value);
    }

    pub fn string(&mut self, number: u32, value: &str) {
        self.bytes(number, value.as_bytes());
    }

    /// Ghi message con đã encode sẵn (kể cả rỗng — message rỗng vẫn có mặt nếu caller
    /// muốn phân biệt "không có" với "có nhưng rỗng").
    pub fn message(&mut self, number: u32, inner: &[u8]) {
        self.tag(number, WIRE_LEN);
        put_varint(&mut self.buf, inner.len() as u64);
        self.buf.extend_from_slice(inner);
    }

    /// `repeated` scalar dạng packed (mặc định của proto3 cho kiểu số).
    pub fn packed_varint(&mut self, number: u32, values: &[u64]) {
        if values.is_empty() {
            return;
        }
        let mut inner = Vec::new();
        for value in values {
            put_varint(&mut inner, *value);
        }
        self.message(number, &inner);
    }
}

/// Đọc message theo wire format proto3.
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Reader<'a> {
        Reader { data, pos: 0 }
    }

    /// Field tiếp theo, `None` khi hết buffer.
    pub fn next_field(&mut self) -> Result<Option<Field<'a>>, String> {
        if self.pos >= self.data.len() {
            return Ok(None);
        }
        let key = self.read_varint()?;
        let raw_number = key >> 3;
        if raw_number == 0 || raw_number > 0x1FFF_FFFF {
            return Err(format!(
                "protobuf: field number {raw_number} ngoài 1..=536870911"
            ));
        }
        let number = raw_number as u32;
        let wire = (key & 0x7) as u8;
        let field = match wire {
            WIRE_VARINT => Field {
                number,
                wire,
                varint: self.read_varint()?,
                bytes: &[],
            },
            WIRE_FIXED64 => {
                let bytes = self.take(8)?;
                Field {
                    number,
                    wire,
                    varint: u64::from_le_bytes(bytes.try_into().map_err(|_| "fixed64")?),
                    bytes,
                }
            }
            WIRE_FIXED32 => {
                let bytes = self.take(4)?;
                Field {
                    number,
                    wire,
                    varint: u64::from(u32::from_le_bytes(bytes.try_into().map_err(|_| "fixed32")?)),
                    bytes,
                }
            }
            WIRE_LEN => {
                let length = self.read_varint()? as usize;
                let bytes = self.take(length)?;
                Field {
                    number,
                    wire,
                    varint: 0,
                    bytes,
                }
            }
            other => return Err(format!("protobuf: wire type {other} không hỗ trợ")),
        };
        Ok(Some(field))
    }

    fn read_varint(&mut self) -> Result<u64, String> {
        let mut out: u64 = 0;
        let mut shift = 0;
        loop {
            let byte = *self
                .data
                .get(self.pos)
                .ok_or_else(|| "protobuf: varint bị cắt".to_string())?;
            self.pos += 1;
            out |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(out);
            }
            shift += 7;
            if shift >= 64 {
                return Err("protobuf: varint quá dài".to_string());
            }
        }
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(length)
            .ok_or_else(|| "protobuf: độ dài tràn".to_string())?;
        if end > self.data.len() {
            return Err("protobuf: buffer bị cắt".to_string());
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }
}

/// Đọc payload của một field `repeated` dạng packed: dãy varint **không có tag**.
pub fn packed_varints(data: &[u8]) -> Result<Vec<u64>, String> {
    let mut reader = Reader::new(data);
    let mut out = Vec::new();
    while reader.pos < data.len() {
        out.push(reader.read_varint()?);
    }
    Ok(out)
}

/// Zigzag: `-1 → 1`, `1 → 2`.
pub fn zigzag(value: i64) -> u64 {
    ((value << 1) ^ (value >> 63)) as u64
}

pub fn unzigzag(value: u64) -> i64 {
    ((value >> 1) as i64) ^ -((value & 1) as i64)
}

fn put_varint(buf: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            buf.push(byte);
            return;
        }
        buf.push(byte | 0x80);
    }
}

// ------------------------------------------------------------------ khung gRPC
//
// Một message gRPC = 5 byte header (1 byte cờ nén + 4 byte độ dài big-endian) + payload.
// gRPC-Web dùng **cùng** khung; trailer nằm trong body với cờ `0x80` (chưa hỗ trợ ở đây).

/// Cờ: message không nén.
pub const FRAME_UNCOMPRESSED: u8 = 0;
/// Cờ: trailer của gRPC-Web (`grpc-status`/`grpc-message`) — nằm trong body.
pub const FRAME_TRAILER: u8 = 0x80;

/// Bọc một message vào khung gRPC.
pub fn frame(message: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(message.len() + 5);
    out.push(FRAME_UNCOMPRESSED);
    out.extend_from_slice(&(message.len() as u32).to_be_bytes());
    out.extend_from_slice(message);
    out
}

/// Khung đọc được từ body.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame<'a> {
    pub compressed: bool,
    pub trailer: bool,
    pub payload: &'a [u8],
}

/// Tách các khung trong một body. `Err` khi body cắt giữa khung.
pub fn parse_frames(body: &[u8]) -> Result<Vec<Frame<'_>>, String> {
    let mut frames = Vec::new();
    let mut pos = 0;
    while pos < body.len() {
        if pos + 5 > body.len() {
            return Err("gRPC: header khung bị cắt".to_string());
        }
        let flags = body[pos];
        let length = u32::from_be_bytes(
            body[pos + 1..pos + 5]
                .try_into()
                .map_err(|_| "gRPC: độ dài khung")?,
        ) as usize;
        let start = pos + 5;
        let end = start
            .checked_add(length)
            .ok_or_else(|| "gRPC: độ dài khung tràn".to_string())?;
        if end > body.len() {
            return Err("gRPC: payload khung bị cắt".to_string());
        }
        frames.push(Frame {
            compressed: flags & 0x01 != 0,
            trailer: flags & FRAME_TRAILER != 0,
            payload: &body[start..end],
        });
        pos = end;
    }
    Ok(frames)
}

/// Trailer gRPC-Web dạng `grpc-status: 0\r\ngrpc-message: ...\r\n` nằm trong body.
pub fn trailer_frame(status: i64, message: &str) -> Vec<u8> {
    let mut text = format!("grpc-status: {status}\r\n");
    if !message.is_empty() {
        text.push_str(&format!("grpc-message: {}\r\n", percent_encode(message)));
    }
    let mut out = Vec::with_capacity(text.len() + 5);
    out.push(FRAME_TRAILER);
    out.extend_from_slice(&(text.len() as u32).to_be_bytes());
    out.extend_from_slice(text.as_bytes());
    out
}

/// gRPC mã hoá `grpc-message` theo percent-encoding (chỉ giữ ký tự in được ASCII trừ `%`).
pub(crate) fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.as_bytes() {
        if (0x20..0x7f).contains(byte) && *byte != b'%' {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vector từ tài liệu protobuf: field 1 varint 150 → `08 96 01`.
    #[test]
    fn varint_matches_protobuf_encoding_guide() {
        let mut w = Writer::new();
        w.varint(1, 150);
        assert_eq!(w.into_bytes(), vec![0x08, 0x96, 0x01]);
    }

    /// proto3: field mang giá trị mặc định không được ghi.
    #[test]
    fn default_values_are_omitted() {
        let mut w = Writer::new();
        w.varint(1, 0);
        w.boolean(2, false);
        w.string(3, "");
        assert!(w.into_bytes().is_empty());
    }

    #[test]
    fn roundtrip_scalars_and_nested() {
        let mut inner = Writer::new();
        inner.string(1, "an");
        inner.varint(2, 42);
        let inner_bytes = inner.into_bytes();

        let mut w = Writer::new();
        w.varint(1, 7);
        w.sint(2, -3);
        w.message(3, &inner_bytes);
        w.packed_varint(4, &[1, 2, 300]);
        let buf = w.into_bytes();

        let mut r = Reader::new(&buf);
        let mut seen = Vec::new();
        while let Some(field) = r.next_field().expect("đọc được") {
            seen.push(field.number);
            match field.number {
                1 => assert_eq!(field.varint, 7),
                2 => assert_eq!(unzigzag(field.varint), -3),
                3 => {
                    let mut inner_reader = Reader::new(field.bytes);
                    let mut got_name = String::new();
                    let mut got_age = 0;
                    while let Some(f) = inner_reader.next_field().expect("inner") {
                        match f.number {
                            1 => got_name = String::from_utf8(f.bytes.to_vec()).expect("utf8"),
                            2 => got_age = f.varint as i64,
                            other => panic!("field lạ {other}"),
                        }
                    }
                    assert_eq!(got_name, "an");
                    assert_eq!(got_age, 42);
                }
                4 => {
                    let values = packed_varints(field.bytes).expect("packed");
                    assert_eq!(values, vec![1, 2, 300]);
                }
                other => panic!("field lạ {other}"),
            }
        }
        assert_eq!(seen, vec![1, 2, 3, 4]);
    }

    #[test]
    fn field_number_above_29_bits_is_an_error() {
        let mut buf = Vec::new();
        put_varint(&mut buf, (1u64 << 32) << 3);
        put_varint(&mut buf, 0);
        let mut r = Reader::new(&buf);
        assert!(r.next_field().is_err());
    }

    #[test]
    fn truncated_buffer_is_an_error_not_a_panic() {
        let mut w = Writer::new();
        w.string(1, "hello");
        let mut buf = w.into_bytes();
        buf.truncate(buf.len() - 1);
        let mut r = Reader::new(&buf);
        assert!(r.next_field().is_err());
    }

    #[test]
    fn zigzag_roundtrip() {
        for value in [-2_147_483_648i64, -3, -1, 0, 1, 2, 2_147_483_647] {
            assert_eq!(unzigzag(zigzag(value)), value);
        }
    }

    #[test]
    fn grpc_frame_roundtrip() {
        let message = b"\x08\x96\x01";
        let framed = frame(message);
        assert_eq!(framed[0], FRAME_UNCOMPRESSED);
        assert_eq!(&framed[1..5], &[0, 0, 0, 3]);
        let frames = parse_frames(&framed).expect("parse");
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].payload, message);
        assert!(!frames[0].compressed);
        assert!(!frames[0].trailer);
    }

    #[test]
    fn grpc_trailer_frame_marks_flag_and_percent_encodes() {
        let framed = trailer_frame(3, "lỗi 100%");
        assert_eq!(framed[0], FRAME_TRAILER);
        let frames = parse_frames(&framed).expect("parse");
        assert!(frames[0].trailer);
        let text = String::from_utf8(frames[0].payload.to_vec()).expect("utf8");
        assert!(text.contains("grpc-status: 3"), "{text}");
        assert!(text.contains("%25"), "{text}");
    }

    #[test]
    fn cut_frame_is_an_error() {
        let mut framed = frame(b"abc");
        framed.truncate(6);
        assert!(parse_frames(&framed).is_err());
    }
}
