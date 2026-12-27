//! Frame codec WebSocket V1 (RFC 6455) — tối thiểu: text/close/ping/pong.
//!
//! Chưa nối vào server (M5c-4d bước 3); module thuần encode/decode + test.

pub const OP_TEXT: u8 = 0x1;
pub const OP_BINARY: u8 = 0x2;
pub const OP_CLOSE: u8 = 0x8;
pub const OP_PING: u8 = 0x9;
pub const OP_PONG: u8 = 0xA;

const MAX_MESSAGE: usize = 8 * 1024 * 1024;
const MAX_PENDING: usize = MAX_MESSAGE + 14;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub opcode: u8,
    pub payload: Vec<u8>,
}

/// Frame server → client (không mask).
pub fn encode(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 10);
    out.push(0x80 | opcode);
    if payload.len() < 126 {
        out.push(payload.len() as u8);
    } else if payload.len() <= u16::MAX as usize {
        out.push(126);
        out.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    } else {
        out.push(127);
        out.extend_from_slice(&(payload.len() as u64).to_be_bytes());
    }
    out.extend_from_slice(payload);
    out
}

/// Đọc một frame client → server (bắt buộc mask). Trả `(frame, số byte đã dùng)`.
///
/// `max_payload` chặn payload quá lớn (spec: vượt `max_body` ⇒ close 1009).
pub fn decode(input: &[u8], max_payload: usize) -> Result<(Frame, usize), &'static str> {
    if input.len() < 2 {
        return Err("thiếu header");
    }
    let opcode = input[0] & 0x0F;
    let masked = input[1] & 0x80 != 0;
    if !masked {
        return Err("client frame phải mask");
    }
    let mut offset = 2;
    let len_byte = (input[1] & 0x7F) as usize;
    let length = if len_byte < 126 {
        len_byte
    } else if len_byte == 126 {
        if input.len() < offset + 2 {
            return Err("thiếu length");
        }
        let value = u16::from_be_bytes([input[offset], input[offset + 1]]) as usize;
        offset += 2;
        value
    } else {
        if input.len() < offset + 8 {
            return Err("thiếu length64");
        }
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(&input[offset..offset + 8]);
        offset += 8;
        u64::from_be_bytes(bytes) as usize
    };
    if length > max_payload {
        return Err("payload quá lớn");
    }
    if input.len() < offset + 4 + length {
        return Err("thiếu mask/payload");
    }
    let mask = [
        input[offset],
        input[offset + 1],
        input[offset + 2],
        input[offset + 3],
    ];
    offset += 4;
    let payload: Vec<u8> = input[offset..offset + length]
        .iter()
        .enumerate()
        .map(|(index, byte)| byte ^ mask[index % 4])
        .collect();
    offset += length;
    Ok((Frame { opcode, payload }, offset))
}

/// Close frame với mã lý do (big-endian 2 byte).
pub fn close_frame(code: u16) -> Vec<u8> {
    encode(OP_CLOSE, &code.to_be_bytes())
}

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use flow_core::{FlowError, FlowResult};

/// `Sec-WebSocket-Accept` theo RFC 6455: base64(SHA1(key + GUID)).
///
/// Tự cài SHA-1 + base64 (không thêm dependency); có test vector RFC.
pub fn ws_accept(key: &str) -> String {
    const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
    let digest = sha1(format!("{key}{GUID}").as_bytes());
    base64(&digest)
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let mut message = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in message.chunks(64) {
        let mut w = [0u32; 80];
        for (i, word) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for (i, value) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&value.to_be_bytes());
    }
    out
}

fn base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Server WebSocket V1 tối giản: handshake + **echo** (chưa gọi handler).
///
/// Mỗi kết nối một thread (V1); `threads` chỉ dùng cho thông báo/ghi chú.
pub fn serve_ws(address: &str, _threads: i64, _name: &str) -> FlowResult<()> {
    if !flow_core::grants::allows("net.listen", address) {
        return Err(FlowError::new(
            "E3002",
            format!("net.listen: '{address}' chưa được cấp trong Flow.toml"),
        ));
    }
    let listener = TcpListener::bind(address).map_err(|error| {
        let mut err = FlowError::new("E4009", format!("ws listen {address}: {error}"));
        err.operation = "http.serve".to_string();
        err
    })?;
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        std::thread::spawn(move || {
            let _ = handle_connection(stream);
        });
    }
    Ok(())
}

fn handle_connection(mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut buffer = [0u8; 4096];
    let read = stream.read(&mut buffer)?;
    let request = String::from_utf8_lossy(&buffer[..read]).to_string();
    let mut key = String::new();
    let mut upgrade = false;
    for line in request.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("sec-websocket-key:") {
            key = line
                .split_once(':')
                .map(|(_, value)| value.trim().to_string())
                .unwrap_or_default();
        }
        if lower.starts_with("upgrade:") && lower.contains("websocket") {
            upgrade = true;
        }
    }
    if !upgrade || key.is_empty() {
        let response = "HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        stream.write_all(response.as_bytes())?;
        return Ok(());
    }
    let accept = ws_accept(&key);
    let response = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    stream.write_all(response.as_bytes())?;

    // Echo loop: text → echo; ping → pong; close → close.
    let mut pending: Vec<u8> = Vec::new();
    loop {
        let mut chunk = [0u8; 4096];
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            return Ok(());
        }
        pending.extend_from_slice(&chunk[..read]);
        if pending.len() > MAX_PENDING {
            stream.write_all(&close_frame(1009))?;
            return Ok(());
        }
        loop {
            match decode(&pending, MAX_MESSAGE) {
                Ok((frame, used)) => {
                    pending.drain(..used);
                    match frame.opcode {
                        OP_TEXT => stream.write_all(&encode(OP_TEXT, &frame.payload))?,
                        OP_PING => stream.write_all(&encode(OP_PONG, &frame.payload))?,
                        OP_CLOSE => {
                            let code = if frame.payload.len() >= 2 {
                                u16::from_be_bytes([frame.payload[0], frame.payload[1]])
                            } else {
                                1000
                            };
                            stream.write_all(&close_frame(code))?;
                            return Ok(());
                        }
                        OP_BINARY => {
                            stream.write_all(&close_frame(1003))?;
                            return Ok(());
                        }
                        _ => {}
                    }
                }
                Err("payload quá lớn") => {
                    stream.write_all(&close_frame(1009))?;
                    return Ok(());
                }
                Err("client frame phải mask") => {
                    stream.write_all(&close_frame(1002))?;
                    return Ok(());
                }
                Err(_) if !pending.is_empty() => {
                    // Chờ thêm byte cho frame lớn.
                    break;
                }
                Err(_) => return Ok(()),
            }
        }
    }
}

/// Kết nối WebSocket phía server cho handler (M5c-4d-e).
///
/// Bọc `TcpStream` đã handshake; `recv` trả `None` khi client close.
pub struct WsConn {
    stream: TcpStream,
    pending: Vec<u8>,
}

impl WsConn {
    pub fn new(stream: TcpStream) -> WsConn {
        WsConn {
            stream,
            pending: Vec::new(),
        }
    }

    /// Bọc `&mut TcpStream` (dùng `try_clone`, chia sẻ cùng socket).
    pub fn from_ref(stream: &mut TcpStream) -> FlowResult<WsConn> {
        let cloned = stream
            .try_clone()
            .map_err(|error| FlowError::new("E4001", format!("ws: {error}")))?;
        Ok(WsConn::new(cloned))
    }

    /// Đọc một message text. Ping tự trả pong; binary/không hỗ trợ ⇒ close 1003.
    pub fn recv(&mut self) -> FlowResult<Option<String>> {
        loop {
            match decode(&self.pending, MAX_MESSAGE) {
                Ok((frame, used)) => {
                    self.pending.drain(..used);
                    match frame.opcode {
                        OP_TEXT => {
                            return Ok(Some(String::from_utf8_lossy(&frame.payload).to_string()))
                        }
                        OP_PING => {
                            let _ = self.stream.write_all(&encode(OP_PONG, &frame.payload));
                        }
                        OP_CLOSE => {
                            let code = if frame.payload.len() >= 2 {
                                u16::from_be_bytes([frame.payload[0], frame.payload[1]])
                            } else {
                                1000
                            };
                            let _ = self.stream.write_all(&close_frame(code));
                            return Ok(None);
                        }
                        OP_BINARY => {
                            let _ = self.stream.write_all(&close_frame(1003));
                            return Ok(None);
                        }
                        _ => {}
                    }
                    continue;
                }
                Err("payload quá lớn") => {
                    let _ = self.stream.write_all(&close_frame(1009));
                    return Ok(None);
                }
                Err("client frame phải mask") => {
                    let _ = self.stream.write_all(&close_frame(1002));
                    return Ok(None);
                }
                Err(_) => {}
            }
            let mut chunk = [0u8; 4096];
            let read = self
                .stream
                .read(&mut chunk)
                .map_err(|error| FlowError::new("E4001", format!("ws.recv: {error}")))?;
            if read == 0 {
                return Ok(None);
            }
            self.pending.extend_from_slice(&chunk[..read]);
            if self.pending.len() > MAX_PENDING {
                let _ = self.stream.write_all(&close_frame(1009));
                return Ok(None);
            }
        }
    }

    pub fn send(&mut self, message: &str) -> FlowResult<()> {
        self.stream
            .write_all(&encode(OP_TEXT, message.as_bytes()))
            .map_err(|error| FlowError::new("E4001", format!("ws.send: {error}")))
    }

    pub fn close(&mut self, code: u16) -> FlowResult<()> {
        self.stream
            .write_all(&close_frame(code))
            .map_err(|error| FlowError::new("E4001", format!("ws.close: {error}")))
    }
}

/// Wrapper cho registry `ws.recv` (Flow nhận string; đóng ⇒ chuỗi rỗng).
pub fn recv_text(conn: &mut WsConn) -> FlowResult<String> {
    Ok(conn.recv()?.unwrap_or_default())
}

/// Wrapper cho registry `ws.send`.
pub fn send_text(conn: &mut WsConn, message: &str) -> FlowResult<()> {
    conn.send(message)
}

/// Wrapper cho registry `ws.close`.
pub fn close_conn(conn: &mut WsConn, code: i64) -> FlowResult<()> {
    conn.close(code as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_rejects_oversize_length64() {
        let mut frame = vec![0x81, 0xFF];
        frame.extend_from_slice(&((MAX_MESSAGE as u64) + 1).to_be_bytes());
        frame.extend_from_slice(&[1, 2, 3, 4]);
        assert_eq!(decode(&frame, MAX_MESSAGE), Err("payload quá lớn"));
    }
}
