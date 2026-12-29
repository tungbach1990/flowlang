//! WebSocket hai phía (RFC 6455, `specs/websocket.md`): codec frame, kết nối (`WsConn`) cho handler
//! của server lẫn cho `ws.connect`, và phòng broadcast.
//!
//! Mỗi kết nối là **task tokio**, không giữ thread khi rảnh: handler chạy trong một task, việc
//! ghi socket nằm ở task thứ hai đọc từ hàng đợi có trần (`Outbox`). Nhờ tách như vậy, gửi cho
//! một client từ kết nối/job/handler khác chỉ là xếp vào hàng đợi, không đụng socket.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::task::Poll;
use std::time::{Duration, Instant};

use flow_core::{FlowError, FlowResult};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;

use crate::http::{Headers, HttpRequest};
use crate::ws_hub::{WsEvent, WsHub};

pub const OP_CONTINUE: u8 = 0x0;
pub const OP_TEXT: u8 = 0x1;
pub const OP_BINARY: u8 = 0x2;
pub const OP_CLOSE: u8 = 0x8;
pub const OP_PING: u8 = 0x9;
pub const OP_PONG: u8 = 0xA;

/// Trần một message (gộp mọi mảnh), cả hai chiều.
pub const MAX_MESSAGE: usize = 8 * 1024 * 1024;
/// Trần payload của frame điều khiển (RFC 6455 §5.5).
const MAX_CONTROL: usize = 125;
/// Hàng đợi gửi của một kết nối; quá mức này là client đọc chậm.
const MAX_QUEUED: usize = 4 * 1024 * 1024;
/// `conn.send` chờ hàng đợi vơi tối đa chừng này rồi ngắt client.
const SEND_WAIT: Duration = Duration::from_secs(10);
/// Socket không nhận thêm byte nào trong chừng này thì coi như chết.
const WRITE_STALL: Duration = Duration::from_secs(15);
/// Nhịp server ping, và hạn im lặng trước khi ngắt một kết nối đang chờ đọc.
const PING_EVERY: Duration = Duration::from_secs(30);
const DEAD_AFTER: Duration = Duration::from_secs(90);
/// Chờ đầu kia đóng nốt sau close frame (RFC 6455 §7.1.1), tránh RST làm mất frame cuối.
const CLOSE_LINGER: Duration = Duration::from_secs(1);
/// Kết nối của `ws.connect` bị bỏ thì chờ gửi nốt hàng đợi tối đa chừng này: chương trình có thể
/// thoát ngay sau đó.
const FLUSH_WAIT: Duration = Duration::from_secs(5);
/// `owner` của kết nối do `ws.connect` mở: không thuộc service nào nên shutdown của service không đóng.
const NO_OWNER: u64 = u64::MAX;
/// Gộp các frame nhỏ thành một lần ghi tới chừng này byte.
const WRITE_BATCH: usize = 64 * 1024;

// ---------------------------------------------------------------- codec

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Mảnh cuối của message.
    pub fin: bool,
    pub opcode: u8,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// Chưa đủ byte: đọc thêm rồi thử lại.
    Incomplete,
    /// Payload quá trần ⇒ close 1009.
    TooBig,
    /// Sai giao thức (không mask, bit dự phòng, opcode lạ…) ⇒ close 1002.
    Protocol,
}

/// Frame không mask (chiều server → client).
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
pub fn decode(input: &[u8], max_payload: usize) -> Result<(Frame, usize), DecodeError> {
    decode_from(input, max_payload, true)
}

/// Như [`decode`]; `masked` = chiều đang đọc phải có mask (client → server) hay phải không có
/// (server → client). Sai chiều là lỗi giao thức (RFC 6455 §5.1).
fn decode_from(
    input: &[u8],
    max_payload: usize,
    masked: bool,
) -> Result<(Frame, usize), DecodeError> {
    let (first, second) = match input {
        [first, second, ..] => (*first, *second),
        _ => return Err(DecodeError::Incomplete),
    };
    let fin = first & 0x80 != 0;
    let opcode = first & 0x0F;
    let control = opcode & 0x08 != 0;
    // Bit dự phòng chỉ hợp lệ khi đã thoả thuận extension — ở đây không thoả thuận gì.
    if first & 0x70 != 0 || (second & 0x80 != 0) != masked {
        return Err(DecodeError::Protocol);
    }
    if !matches!(
        opcode,
        OP_CONTINUE | OP_TEXT | OP_BINARY | OP_CLOSE | OP_PING | OP_PONG
    ) {
        return Err(DecodeError::Protocol);
    }
    let mut offset = 2;
    let length = match second & 0x7F {
        126 => {
            let Some(raw) = input.get(offset..offset + 2) else {
                return Err(DecodeError::Incomplete);
            };
            offset += 2;
            u64::from(u16::from_be_bytes([raw[0], raw[1]]))
        }
        127 => {
            let Some(raw) = input.get(offset..offset + 8) else {
                return Err(DecodeError::Incomplete);
            };
            offset += 8;
            raw.iter()
                .fold(0u64, |value, byte| (value << 8) | u64::from(*byte))
        }
        short => u64::from(short),
    };
    if control && (!fin || length > MAX_CONTROL as u64) {
        return Err(DecodeError::Protocol);
    }
    if length > max_payload as u64 {
        return Err(DecodeError::TooBig);
    }
    let length = length as usize;
    let mut mask = [0u8; 4];
    if masked {
        let Some(key) = input.get(offset..offset + 4) else {
            return Err(DecodeError::Incomplete);
        };
        mask.copy_from_slice(key);
        offset += 4;
    }
    let Some(body) = input.get(offset..offset + length) else {
        return Err(DecodeError::Incomplete);
    };
    let payload = body
        .iter()
        .enumerate()
        .map(|(index, byte)| byte ^ mask[index % 4])
        .collect();
    Ok((
        Frame {
            fin,
            opcode,
            payload,
        },
        offset + length,
    ))
}

/// Đổi một frame của [`encode`] thành frame client → server: bật bit mask, chèn khoá, XOR payload.
fn mask_frame(frame: &[u8], key: [u8; 4]) -> Vec<u8> {
    let head = match frame.get(1) {
        Some(126) => 4,
        Some(127) => 10,
        _ => 2,
    };
    let (header, payload) = frame.split_at(head.min(frame.len()));
    let mut out = Vec::with_capacity(frame.len() + 4);
    out.extend_from_slice(header);
    if let Some(second) = out.get_mut(1) {
        *second |= 0x80;
    }
    out.extend_from_slice(&key);
    out.extend(
        payload
            .iter()
            .enumerate()
            .map(|(index, byte)| byte ^ key[index % 4]),
    );
    out
}

/// Close frame với mã lý do (big-endian 2 byte).
pub fn close_frame(code: u16) -> Vec<u8> {
    encode(OP_CLOSE, &code.to_be_bytes())
}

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

// ---------------------------------------------------------------- hàng đợi gửi

struct Outbox {
    queue: VecDeque<Arc<Vec<u8>>>,
    /// Byte đã xếp hàng nhưng chưa ghi xong ra socket.
    queued: usize,
    /// `Some(mã)`: không nhận message mới; gửi hết hàng đợi rồi gửi close frame.
    closing: Option<u16>,
    /// Bỏ luôn hàng đợi và đóng socket (đầu kia chậm/đứt).
    dead: bool,
    /// Đã ghi xong và đóng socket; chỉ `ws.connect` chờ cờ này.
    finished: bool,
}

/// Phần của kết nối mà mọi thread đều chạm được (broadcast, shutdown).
pub(crate) struct Shared {
    id: u64,
    /// Service sở hữu kết nối, để shutdown đóng đúng nhóm.
    owner: u64,
    /// Kết nối do `ws.connect` mở: frame gửi đi phải mask, frame nhận về thì không.
    client: bool,
    out: Mutex<Outbox>,
    space: Condvar,
    wake_writer: tokio::sync::Notify,
    wake_reader: tokio::sync::Notify,
    born: Instant,
    /// Lần cuối thấy byte từ đầu kia (ms từ `born`).
    seen_ms: AtomicU64,
    /// Đang chờ trong `next`/`recv`: chỉ khi đó im lặng mới có nghĩa là đầu kia chết.
    reading: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

fn fail(operation: &str, code: &str, message: impl std::fmt::Display) -> FlowError {
    let mut error = FlowError::new(code, format!("{operation}: {message}"));
    error.operation = operation.to_string();
    error
}

fn closed_error(operation: &str) -> FlowError {
    fail(operation, "E4001", "kết nối đã đóng")
}

/// Chờ đồng bộ mà không giữ worker của tokio (worker khác nhận phần việc còn lại).
fn waiting<T>(wait: impl FnOnce() -> T) -> T {
    match tokio::runtime::Handle::try_current() {
        Ok(handle) if handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread => {
            tokio::task::block_in_place(wait)
        }
        _ => wait(),
    }
}

impl Shared {
    fn new(owner: u64, client: bool) -> Shared {
        Shared {
            id: next_id(),
            owner,
            client,
            out: Mutex::new(Outbox {
                queue: VecDeque::new(),
                queued: 0,
                closing: None,
                dead: false,
                finished: false,
            }),
            space: Condvar::new(),
            wake_writer: tokio::sync::Notify::new(),
            wake_reader: tokio::sync::Notify::new(),
            born: Instant::now(),
            seen_ms: AtomicU64::new(0),
            reading: AtomicBool::new(false),
        }
    }

    fn touch(&self) {
        self.seen_ms
            .store(self.born.elapsed().as_millis() as u64, Ordering::Release);
    }

    pub(crate) fn id(&self) -> i64 {
        self.id as i64
    }

    /// Chờ `work`, hoặc bỏ dở khi kết nối đang đóng (`None`).
    pub(crate) async fn until_closing<F: std::future::Future>(&self, work: F) -> Option<F::Output> {
        let closing = async {
            while !self.is_closing() {
                self.wake_reader.notified().await;
            }
        };
        unless(work, closing).await
    }

    fn silent_for(&self) -> Duration {
        self.born
            .elapsed()
            .saturating_sub(Duration::from_millis(self.seen_ms.load(Ordering::Acquire)))
    }

    fn is_closing(&self) -> bool {
        let out = lock(&self.out);
        out.dead || out.closing.is_some()
    }

    /// Đóng có trật tự: hàng đợi được gửi hết rồi mới tới close frame. Lần gọi đầu quyết định mã.
    pub(crate) fn close(&self, code: u16) {
        {
            let mut out = lock(&self.out);
            if out.closing.is_none() {
                out.closing = Some(code);
            }
        }
        self.wake_all();
    }

    fn kill(&self) {
        {
            let mut out = lock(&self.out);
            out.dead = true;
            out.queue.clear();
        }
        self.wake_all();
    }

    fn wake_all(&self) {
        self.space.notify_all();
        self.wake_writer.notify_one();
        self.wake_reader.notify_one();
    }

    /// Frame đúng chiều của kết nối: phía client mask bằng khoá ngẫu nhiên mới cho **từng** frame
    /// (RFC 6455 §5.3), phía server dùng chung một bản cho cả phòng.
    fn seal(&self, frame: Arc<Vec<u8>>) -> FlowResult<Arc<Vec<u8>>> {
        if !self.client {
            return Ok(frame);
        }
        let mut key = [0u8; 4];
        for (slot, byte) in key.iter_mut().zip(flow_core::encoding::random(4)?) {
            *slot = byte;
        }
        Ok(Arc::new(mask_frame(&frame, key)))
    }

    /// Chờ writer gửi nốt và đóng socket, tối đa `FLUSH_WAIT`.
    fn wait_finished(&self) {
        let deadline = Instant::now() + FLUSH_WAIT;
        waiting(|| {
            let mut out = lock(&self.out);
            while !out.finished {
                let now = Instant::now();
                if now >= deadline {
                    return;
                }
                out = self
                    .space
                    .wait_timeout(out, deadline - now)
                    .unwrap_or_else(|poison| poison.into_inner())
                    .0;
            }
        });
    }

    /// Xếp hàng, chờ tối đa `SEND_WAIT` khi đầu kia đọc chậm. Chỉ chủ của kết nối gọi.
    fn send(&self, operation: &str, frame: Arc<Vec<u8>>) -> FlowResult<()> {
        let frame = self.seal(frame)?;
        let deadline = Instant::now() + SEND_WAIT;
        let mut out = lock(&self.out);
        loop {
            if out.dead || out.closing.is_some() {
                return Err(closed_error(operation));
            }
            // Hàng đợi rỗng thì luôn nhận: một message lớn hơn trần vẫn phải gửi được.
            if out.queued == 0 || out.queued + frame.len() <= MAX_QUEUED {
                break;
            }
            let now = Instant::now();
            if now >= deadline {
                drop(out);
                self.kill();
                return Err(fail(
                    operation,
                    "E4002",
                    "đầu kia không đọc kịp, đã ngắt kết nối",
                ));
            }
            out = waiting(|| self.space.wait_timeout(out, deadline - now))
                .unwrap_or_else(|poison| poison.into_inner())
                .0;
        }
        out.queued += frame.len();
        out.queue.push_back(frame);
        drop(out);
        self.wake_writer.notify_one();
        Ok(())
    }

    /// Xếp hàng không chờ (broadcast). Client quá chậm bị ngắt thay vì làm chậm cả phòng.
    fn offer(&self, frame: &Arc<Vec<u8>>) -> bool {
        if let Ok(frame) = self.seal(Arc::clone(frame)) {
            let mut out = lock(&self.out);
            if out.dead || out.closing.is_some() {
                return false;
            }
            if out.queued == 0 || out.queued + frame.len() <= MAX_QUEUED {
                out.queued += frame.len();
                out.queue.push_back(frame);
                drop(out);
                self.wake_writer.notify_one();
                return true;
            }
        }
        self.kill();
        false
    }

    /// Frame điều khiển runtime tự gửi (pong/ping): chen lên đầu, bỏ qua nếu đang đóng.
    fn control(&self, frame: Vec<u8>) {
        let Ok(frame) = self.seal(Arc::new(frame)) else {
            self.kill();
            return;
        };
        {
            let mut out = lock(&self.out);
            // Đầu kia dồn ping mà không đọc pong: hàng đợi đầy thì bỏ pong, không để phình.
            if out.dead || out.closing.is_some() || out.queued > MAX_QUEUED {
                return;
            }
            out.queued += frame.len();
            out.queue.push_front(frame);
        }
        self.wake_writer.notify_one();
    }

    fn next_batch(&self) -> Batch {
        let mut out = lock(&self.out);
        if out.dead {
            return Batch::Dead;
        }
        let Some(first) = out.queue.pop_front() else {
            return match out.closing {
                Some(code) => Batch::Close(code),
                None => Batch::Empty,
            };
        };
        if first.len() >= WRITE_BATCH || out.queue.is_empty() {
            return Batch::Data(first);
        }
        let mut merged = first.as_ref().clone();
        while let Some(next) = out.queue.front() {
            if merged.len() + next.len() > WRITE_BATCH {
                break;
            }
            merged.extend_from_slice(next);
            out.queue.pop_front();
        }
        Batch::Data(Arc::new(merged))
    }

    fn written(&self, bytes: usize) {
        {
            let mut out = lock(&self.out);
            out.queued = out.queued.saturating_sub(bytes);
        }
        self.space.notify_all();
    }
}

enum Batch {
    Data(Arc<Vec<u8>>),
    Close(u16),
    Empty,
    Dead,
}

/// Hai nửa của kết nối: TCP ở server; TCP hoặc TLS ở `ws.connect`.
type ReadHalf = Box<dyn AsyncRead + Send + Unpin>;
type WriteHalf = Box<dyn AsyncWrite + Send + Unpin>;

/// Chờ một bước ghi, tối đa `WRITE_STALL`. Hạn theo **tiến độ** chứ không theo cả message: message
/// lớn trên đường chậm vẫn đi hết, miễn còn nhích.
async fn write_step<T>(
    half: &mut WriteHalf,
    mut step: impl FnMut(
        Pin<&mut (dyn AsyncWrite + Send + Unpin)>,
        &mut std::task::Context<'_>,
    ) -> Poll<std::io::Result<T>>,
) -> std::io::Result<T> {
    let progress = std::future::poll_fn(|cx| step(Pin::new(&mut **half), cx));
    tokio::time::timeout(WRITE_STALL, progress)
        .await
        .map_err(|_| std::io::Error::from(std::io::ErrorKind::TimedOut))?
}

async fn write_all(half: &mut WriteHalf, mut bytes: &[u8]) -> std::io::Result<()> {
    while !bytes.is_empty() {
        match write_step(half, |io, cx| io.poll_write(cx, bytes)).await? {
            0 => return Err(std::io::ErrorKind::WriteZero.into()),
            count => bytes = &bytes[count..],
        }
    }
    // TLS giữ byte đã mã hoá trong đệm tới khi flush.
    write_step(half, |io, cx| io.poll_flush(cx)).await
}

/// Đọc một lượt vào cuối `out`; 0 = hết. Bỏ dở giữa chừng không mất byte: `out` chỉ đổi khi đọc xong.
async fn read_some(half: &mut ReadHalf, out: &mut Vec<u8>) -> std::io::Result<usize> {
    std::future::poll_fn(|cx| {
        let mut chunk = [0u8; 16 * 1024];
        let mut buffer = ReadBuf::new(&mut chunk);
        match Pin::new(&mut **half).poll_read(cx, &mut buffer) {
            Poll::Ready(Ok(())) => {
                out.extend_from_slice(buffer.filled());
                Poll::Ready(Ok(buffer.filled().len()))
            }
            Poll::Ready(Err(error)) => Poll::Ready(Err(error)),
            Poll::Pending => Poll::Pending,
        }
    })
    .await
}

async fn writer_loop(mut half: WriteHalf, shared: Arc<Shared>) {
    loop {
        match shared.next_batch() {
            Batch::Data(bytes) => {
                if write_all(&mut half, &bytes).await.is_err() {
                    shared.kill();
                    return;
                }
                shared.written(bytes.len());
            }
            Batch::Close(code) => {
                if let Ok(frame) = shared.seal(Arc::new(close_frame(code))) {
                    let _ = write_all(&mut half, &frame).await;
                }
                // Gửi FIN (và close_notify của TLS): đầu kia biết là hết dữ liệu.
                let _ = write_step(&mut half, |io, cx| io.poll_shutdown(cx)).await;
                return;
            }
            Batch::Dead => return,
            Batch::Empty => {
                if tokio::time::timeout(PING_EVERY, shared.wake_writer.notified())
                    .await
                    .is_ok()
                {
                    continue;
                }
                if shared.reading.load(Ordering::Acquire) && shared.silent_for() > DEAD_AFTER {
                    shared.kill();
                    return;
                }
                shared.control(encode(OP_PING, b""));
            }
        }
    }
}

// ---------------------------------------------------------------- phòng

#[derive(Default)]
struct Hub {
    conns: BTreeMap<u64, Arc<Shared>>,
    rooms: BTreeMap<String, BTreeSet<u64>>,
    joined: BTreeMap<u64, BTreeSet<String>>,
}

impl Hub {
    fn leave(&mut self, id: u64, room: &str) {
        if let Some(joined) = self.joined.get_mut(&id) {
            joined.remove(room);
        }
        if let Some(members) = self.rooms.get_mut(room) {
            members.remove(&id);
            if members.is_empty() {
                self.rooms.remove(room);
            }
        }
    }
}

/// Thứ tự khoá: `hub` rồi mới tới `Shared::out`. `Shared` không bao giờ khoá ngược lên hub.
fn hub() -> MutexGuard<'static, Hub> {
    static HUB: OnceLock<Mutex<Hub>> = OnceLock::new();
    lock(HUB.get_or_init(|| Mutex::new(Hub::default())))
}

fn too_big(operation: &str, length: usize) -> FlowResult<()> {
    if length <= MAX_MESSAGE {
        return Ok(());
    }
    let mut error = FlowError::new(
        "E6021",
        format!("{operation}: message {length} byte vượt {MAX_MESSAGE} byte"),
    );
    error.operation = operation.to_string();
    Err(error)
}

fn many_frame(ids: &[i64], frame: Vec<u8>) -> i64 {
    let frame = Arc::new(frame);
    // Giữ khoá hub suốt vòng, như `broadcast_frame`.
    let hub = hub();
    ids.iter()
        .filter_map(|id| hub.conns.get(&u64::try_from(*id).ok()?))
        .filter(|conn| conn.offer(&frame))
        .count() as i64
}

/// `ws.send_many` — gửi cùng một text tới các kết nối trong `ids`; đóng gói một lần, mọi kết nối dùng chung.
/// Trả số kết nối đã nhận vào hàng đợi; id không còn thì bỏ qua.
pub fn send_many(ids: &[i64], message: &str) -> FlowResult<i64> {
    too_big("ws.send_many", message.len())?;
    Ok(many_frame(ids, encode(OP_TEXT, message.as_bytes())))
}

/// `ws.send_many_bytes` — như [`send_many`] với message nhị phân.
pub fn send_many_bytes(ids: &[i64], data: &[u8]) -> FlowResult<i64> {
    too_big("ws.send_many_bytes", data.len())?;
    Ok(many_frame(ids, encode(OP_BINARY, data)))
}

fn broadcast_frame(room: &str, frame: Vec<u8>, except: i64) -> i64 {
    let frame = Arc::new(frame);
    // Giữ khoá hub suốt vòng: mọi client trong phòng thấy các message theo cùng một thứ tự.
    let hub = hub();
    let Some(members) = hub.rooms.get(room) else {
        return 0;
    };
    let mut sent = 0;
    for id in members {
        if i64::try_from(*id) == Ok(except) {
            continue;
        }
        if hub.conns.get(id).is_some_and(|conn| conn.offer(&frame)) {
            sent += 1;
        }
    }
    sent
}

/// `ws.broadcast` — gửi text tới mọi kết nối trong phòng, trừ `except`. Trả số kết nối đã nhận
/// vào hàng đợi.
pub fn broadcast(room: &str, message: &str, except: i64) -> FlowResult<i64> {
    too_big("ws.broadcast", message.len())?;
    Ok(broadcast_frame(
        room,
        encode(OP_TEXT, message.as_bytes()),
        except,
    ))
}

/// `ws.broadcast_bytes` — như [`broadcast`] với message nhị phân.
pub fn broadcast_bytes(room: &str, data: &[u8], except: i64) -> FlowResult<i64> {
    too_big("ws.broadcast_bytes", data.len())?;
    Ok(broadcast_frame(room, encode(OP_BINARY, data), except))
}

/// `ws.count` — số kết nối đang ở trong phòng.
pub fn count(room: &str) -> i64 {
    hub()
        .rooms
        .get(room)
        .map(|members| members.len() as i64)
        .unwrap_or(0)
}

/// Đóng mọi kết nối của một service (shutdown): close 1001, `recv` đang chờ trả về ngay.
pub(crate) fn close_owner(owner: u64) {
    for conn in hub().conns.values() {
        if conn.owner == owner {
            conn.close(1001);
        }
    }
}

fn next_id() -> u64 {
    static IDS: AtomicU64 = AtomicU64::new(0);
    IDS.fetch_add(1, Ordering::Relaxed) + 1
}

// ---------------------------------------------------------------- đọc

pub(crate) enum Message {
    Text(String),
    Binary(Vec<u8>),
}

struct Reader {
    half: ReadHalf,
    pending: Vec<u8>,
    /// Message đang gộp từ nhiều mảnh: opcode của mảnh đầu + dữ liệu đã có.
    partial: Option<(u8, Vec<u8>)>,
    /// Message dài hơn thì đóng 1009 (`max_ws_message` của service).
    limit: usize,
}

/// Chờ `first`, hoặc bỏ dở khi `second` xong trước. `None` = `second` thắng.
///
/// Tự viết vì `tokio::select!` cần feature `macros` (không bật thêm chỉ cho một chỗ).
async fn unless<A, B>(first: A, second: B) -> Option<A::Output>
where
    A: std::future::Future,
    B: std::future::Future,
{
    let mut first = std::pin::pin!(first);
    let mut second = std::pin::pin!(second);
    std::future::poll_fn(|cx| {
        if let Poll::Ready(value) = first.as_mut().poll(cx) {
            return Poll::Ready(Some(value));
        }
        second.as_mut().poll(cx).map(|_| None)
    })
    .await
}

impl Reader {
    /// Đọc thêm byte; `false` = hết (EOF, lỗi socket hoặc kết nối đang đóng).
    async fn fill(&mut self, shared: &Shared) -> bool {
        loop {
            if shared.is_closing() {
                return false;
            }
            let read = read_some(&mut self.half, &mut self.pending);
            match unless(read, shared.wake_reader.notified()).await {
                Some(Ok(0)) | Some(Err(_)) => return false,
                Some(Ok(_)) => {
                    shared.touch();
                    return true;
                }
                None => {}
            }
        }
    }

    /// Message kế tiếp; `None` = kết nối đã đóng (close frame đã được xếp hàng khi cần).
    async fn message(&mut self, shared: &Shared) -> Option<Message> {
        loop {
            if shared.is_closing() {
                return None;
            }
            let room = self.limit - self.partial.as_ref().map_or(0, |(_, data)| data.len());
            let frame = match decode_from(&self.pending, room, !shared.client) {
                Ok((frame, used)) => {
                    self.pending.drain(..used);
                    frame
                }
                Err(DecodeError::Incomplete) => {
                    if !self.fill(shared).await {
                        // Đầu kia biến mất không gửi close: không còn ai để gửi nốt hàng đợi.
                        if !shared.is_closing() {
                            shared.kill();
                        }
                        return None;
                    }
                    continue;
                }
                Err(DecodeError::TooBig) => {
                    shared.close(1009);
                    return None;
                }
                Err(DecodeError::Protocol) => {
                    shared.close(1002);
                    return None;
                }
            };
            let (opcode, data) = match frame.opcode {
                OP_PING => {
                    shared.control(encode(OP_PONG, &frame.payload));
                    continue;
                }
                OP_PONG => continue,
                OP_CLOSE => {
                    shared.close(close_code(&frame.payload));
                    return None;
                }
                OP_CONTINUE => {
                    let Some((opcode, mut data)) = self.partial.take() else {
                        shared.close(1002);
                        return None;
                    };
                    data.extend_from_slice(&frame.payload);
                    (opcode, data)
                }
                opcode => {
                    // Message mới chen giữa một message chưa xong là sai giao thức.
                    if self.partial.is_some() {
                        shared.close(1002);
                        return None;
                    }
                    (opcode, frame.payload)
                }
            };
            if !frame.fin {
                self.partial = Some((opcode, data));
                continue;
            }
            if opcode == OP_BINARY {
                return Some(Message::Binary(data));
            }
            match String::from_utf8(data) {
                Ok(text) => return Some(Message::Text(text)),
                Err(_) => {
                    shared.close(1007);
                    return None;
                }
            }
        }
    }
}

/// Mã dùng để đáp close của đầu kia: lặp lại mã hợp lệ, còn lại coi là sai giao thức.
fn close_code(payload: &[u8]) -> u16 {
    match payload {
        [] => 1000,
        [high, low, ..] => {
            let code = u16::from_be_bytes([*high, *low]);
            // 1004–1006 và 1015 là mã dành riêng, không được xuất hiện trong frame.
            if (1000..=4999).contains(&code) && !matches!(code, 1004..=1006 | 1015) {
                code
            } else {
                1002
            }
        }
        [_] => 1002,
    }
}

/// Mã đóng do chương trình chọn.
pub(crate) fn valid_close(operation: &str, code: i64) -> FlowResult<u16> {
    u16::try_from(code)
        .ok()
        .filter(|code| (1000..=4999).contains(code) && !matches!(code, 1004..=1006 | 1015))
        .ok_or_else(|| {
            let detail = format!("mã {code} không hợp lệ (1000..=4999, trừ 1004–1006 và 1015)");
            fail(operation, "E4005", detail)
        })
}

// ---------------------------------------------------------------- WsConn

/// Kết nối WebSocket: trao cho handler của server, hoặc do [`connect`] mở. Mọi method nhận `&self`,
/// nên handler khai `conn: WsConn`, `borrow conn` hay `inout conn` đều dùng như nhau.
pub struct WsConn {
    shared: Arc<Shared>,
    reader: Arc<tokio::sync::Mutex<Reader>>,
    request: HttpRequest,
    /// `Some` khi do [`connect`] mở: không có handler nào đóng giúp khi biến ra khỏi phạm vi.
    _closer: Option<ClientCloser>,
}

/// Đóng kết nối của [`connect`] khi `WsConn` bị bỏ, và chờ tin đã `send` đi hết.
struct ClientCloser(Arc<Shared>);

impl Drop for ClientCloser {
    fn drop(&mut self) {
        self.0.close(1000);
        self.0.wait_finished();
    }
}

impl WsConn {
    async fn message(&self) -> Option<Message> {
        self.shared.touch();
        self.shared.reading.store(true, Ordering::Release);
        let next = async { self.reader.lock().await.message(&self.shared).await };
        // Kết nối của server được đóng khi service dừng; của `ws.connect` thì phải tự nghe lệnh huỷ.
        let message = if self.shared.client {
            flow_core::runtime::cancellable(next).await
        } else {
            next.await
        };
        self.shared.reading.store(false, Ordering::Release);
        message
    }

    /// `conn.next()` — message text kế tiếp; `None` khi kết nối đóng.
    pub async fn next(&self) -> FlowResult<Option<String>> {
        match self.message().await {
            Some(Message::Text(text)) => Ok(Some(text)),
            Some(Message::Binary(_)) => {
                // Bên này chỉ hiểu text: báo đầu kia đúng lý do thay vì đoán encoding.
                self.shared.close(1003);
                Ok(None)
            }
            None => Ok(None),
        }
    }

    /// `conn.next_bytes()` — message kế tiếp dạng byte, nhận cả binary lẫn text.
    pub async fn next_bytes(&self) -> FlowResult<Option<Vec<u8>>> {
        Ok(self.message().await.map(|message| match message {
            Message::Text(text) => text.into_bytes(),
            Message::Binary(data) => data,
        }))
    }

    /// `conn.recv()` — như [`WsConn::next`] nhưng kết nối đóng trả chuỗi rỗng.
    pub async fn recv(&self) -> FlowResult<String> {
        Ok(self.next().await?.unwrap_or_default())
    }

    pub fn send(&self, message: &str) -> FlowResult<()> {
        too_big("ws.send", message.len())?;
        self.shared
            .send("ws.send", Arc::new(encode(OP_TEXT, message.as_bytes())))
    }

    pub fn send_bytes(&self, data: &[u8]) -> FlowResult<()> {
        too_big("ws.send_bytes", data.len())?;
        self.shared
            .send("ws.send_bytes", Arc::new(encode(OP_BINARY, data)))
    }

    pub fn close(&self, code: i64) -> FlowResult<()> {
        self.shared.close(valid_close("ws.close", code)?);
        Ok(())
    }

    pub fn id(&self) -> i64 {
        self.shared.id as i64
    }

    pub fn join(&self, room: &str) {
        let id = self.shared.id;
        let mut hub = hub();
        // Kết nối đã gỡ khỏi hub thì không được sống lại trong phòng.
        if hub.conns.contains_key(&id) {
            hub.rooms.entry(room.to_string()).or_default().insert(id);
            hub.joined.entry(id).or_default().insert(room.to_string());
        }
    }

    pub fn leave(&self, room: &str) {
        hub().leave(self.shared.id, room);
    }

    /// Request bắt tay: đọc cookie, header, query để xác thực.
    pub fn request(&self) -> HttpRequest {
        self.request.clone()
    }
}

/// Bản đồng bộ của `recv`/`next`/`next_bytes`, cho chỗ codegen không `.await` được (lambda).
pub fn recv_blocking(conn: &WsConn) -> FlowResult<String> {
    flow_core::runtime::block_on(conn.recv())
}

pub fn next_blocking(conn: &WsConn) -> FlowResult<Option<String>> {
    flow_core::runtime::block_on(conn.next())
}

pub fn next_bytes_blocking(conn: &WsConn) -> FlowResult<Option<Vec<u8>>> {
    flow_core::runtime::block_on(conn.next_bytes())
}

// ---------------------------------------------------------------- vòng đời

pub type WsFuture = Pin<Box<dyn std::future::Future<Output = FlowResult<()>> + Send>>;

/// Handler do codegen sinh cho một route `@svc.ws(...)`.
pub type WsHandler = fn(WsConn) -> WsFuture;

/// Ai phục vụ kết nối của một route: handler riêng cho từng kết nối, hoặc hub chung của cả route.
#[derive(Clone)]
pub(crate) enum Target {
    Conn(WsHandler),
    Hub(Arc<crate::ws_hub::Hub>),
}

/// Poll handler bên trong `block_in_place`: code Flow gọi API đồng bộ (`pg.*`, `fs.*`, `send` chờ
/// client chậm…) thì tokio dời việc khác sang worker khác; lúc chờ `recv` thì không giữ thread nào.
struct BlockingPoll(WsFuture);

impl std::future::Future for BlockingPoll {
    type Output = FlowResult<()>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Self::Output> {
        tokio::task::block_in_place(|| self.0.as_mut().poll(cx))
    }
}

/// Gỡ kết nối khỏi hub ở mọi đường thoát.
struct Registered(u64);

impl Drop for Registered {
    fn drop(&mut self) {
        let mut hub = hub();
        let rooms = hub.joined.remove(&self.0).unwrap_or_default();
        for room in rooms {
            hub.leave(self.0, &room);
        }
        hub.conns.remove(&self.0);
    }
}

/// Một kết nối đã bắt tay xong, ở phía nào cũng vậy: đã vào hub, writer đang chạy.
struct Link {
    shared: Arc<Shared>,
    reader: Arc<tokio::sync::Mutex<Reader>>,
    writer: tokio::task::JoinHandle<()>,
    registered: Registered,
}

fn open(read: ReadHalf, write: WriteHalf, pending: Vec<u8>, shared: Shared, limit: usize) -> Link {
    let shared = Arc::new(shared);
    hub().conns.insert(shared.id, Arc::clone(&shared));
    Link {
        registered: Registered(shared.id),
        writer: tokio::spawn(writer_loop(write, Arc::clone(&shared))),
        reader: Arc::new(tokio::sync::Mutex::new(Reader {
            half: read,
            pending,
            partial: None,
            limit,
        })),
        shared,
    }
}

/// Chờ writer dừng (hết hàng đợi, socket đứng quá `WRITE_STALL`, hoặc bị `kill`), rồi đọc nốt tới khi
/// đầu kia đóng để close frame không bị RST nuốt mất.
async fn drain(writer: tokio::task::JoinHandle<()>, reader: &tokio::sync::Mutex<Reader>) {
    let _ = writer.await;
    let _ = tokio::time::timeout(CLOSE_LINGER, async {
        let mut reader = reader.lock().await;
        let mut sink = Vec::new();
        while let Ok(count) = read_some(&mut reader.half, &mut sink).await {
            if count == 0 {
                return;
            }
            sink.clear();
        }
    })
    .await;
}

/// Phục vụ một kết nối đã trả 101, tới khi handler xong và close frame đã đi.
///
/// `pending` là byte client gửi kèm ngay sau request bắt tay. `stopping` đọc lại cờ dừng của
/// service sau khi đăng ký, để kết nối tới đúng lúc shutdown không bị bỏ sót.
pub(crate) async fn run_connection(
    stream: TcpStream,
    request: HttpRequest,
    pending: Vec<u8>,
    target: Target,
    limit: usize,
    owner: u64,
    stopping: impl Fn() -> bool,
) {
    // Message nhỏ hai chiều: Nagle + delayed ACK cộng tới 40 ms mỗi lượt.
    let _ = stream.set_nodelay(true);
    // Lúc tắt, hub lưu và gửi nốt rồi mới tự đóng kết nối của nó: không để service đóng trước.
    let owner = match &target {
        Target::Conn(_) => owner,
        Target::Hub(_) => NO_OWNER,
    };
    let ip = stream
        .peer_addr()
        .map(|addr| addr.ip().to_string())
        .unwrap_or_default();
    let (read_half, write_half) = stream.into_split();
    let Link {
        shared,
        reader,
        writer,
        registered,
    } = open(
        Box::new(read_half),
        Box::new(write_half),
        pending,
        Shared::new(owner, false),
        limit,
    );
    let handler = match target {
        Target::Conn(handler) => handler,
        Target::Hub(hub) => {
            // Trình duyệt tự trả pong nên im lặng quá `DEAD_AFTER` là đã đứt; hub luôn chờ đọc.
            if let Some(budget) = hub.join(&shared, request, ip) {
                loop {
                    shared.touch();
                    shared.reading.store(true, Ordering::Release);
                    let message = reader.lock().await.message(&shared).await;
                    // Chờ quota là chờ handler, không phải đầu kia im lặng.
                    shared.reading.store(false, Ordering::Release);
                    let Some(message) = message else {
                        break;
                    };
                    if !hub.message(&shared, &budget, message).await {
                        break;
                    }
                }
                hub.leave(&shared);
            } else {
                shared.close(1001);
            }
            drop(registered);
            shared.close(1000);
            drain(writer, &reader).await;
            return;
        }
    };
    if stopping() {
        shared.close(1001);
    }
    let path = request.path.clone();
    let conn = WsConn {
        shared: Arc::clone(&shared),
        reader: Arc::clone(&reader),
        request,
        _closer: None,
    };
    let outcome =
        flow_core::runtime::catch_unwind_async(async move { BlockingPoll(handler(conn)).await })
            .await;
    let code = match outcome {
        Ok(Ok(())) => 1000,
        Ok(Err(error)) => {
            // Client tự ngắt giữa lúc đang gửi là chuyện thường, không phải lỗi của handler.
            if !shared.is_closing() {
                log_handler_error(&path, &error);
            }
            1011
        }
        Err(payload) => {
            if flow_core::runtime::fatal_kind(payload.as_ref())
                == Some(flow_core::runtime::FatalKind::Cancelled)
            {
                1001
            } else {
                let error = flow_core::runtime::log_panic("ws handler", payload.as_ref());
                if flow_core::runtime::fatal_kind(payload.as_ref()).is_some() {
                    log_handler_error(&path, &error);
                }
                1011
            }
        }
    };
    drop(registered);
    shared.close(code);
    drain(writer, &reader).await;
}

// ---------------------------------------------------------------- hub (`ws.hub_*`, method của WsHub)

/// `hub.next(wait)`: mọi sự kiện đang chờ, dậy ngay khi có; hết `wait` mà không có gì thì danh sách rỗng.
pub fn hub_next(hub: &WsHub, wait: Duration) -> FlowResult<Vec<WsEvent>> {
    hub.next(wait)
}

/// `hub.send(id, message)`: `false` = kết nối không còn. Id là chung cho cả chương trình nên không cần tới hub.
pub fn hub_send(_hub: &WsHub, id: i64, message: &str) -> FlowResult<bool> {
    Ok(send_many(&[id], message)? == 1)
}

pub fn hub_send_bytes(_hub: &WsHub, id: i64, data: &[u8]) -> FlowResult<bool> {
    Ok(send_many_bytes(&[id], data)? == 1)
}

pub fn hub_send_many(_hub: &WsHub, ids: &[i64], message: &str) -> FlowResult<i64> {
    send_many(ids, message)
}

pub fn hub_send_many_bytes(_hub: &WsHub, ids: &[i64], data: &[u8]) -> FlowResult<i64> {
    send_many_bytes(ids, data)
}

/// `hub.close(id, code)`: gửi nốt tin đang chờ rồi đóng; kết nối không còn thì thôi.
pub fn hub_close(hub: &WsHub, id: i64, code: i64) -> FlowResult<()> {
    hub.close(id, code)
}

/// `hub.request(id)`: lời bắt tay (header, cookie, query) để xác thực; còn đọc được trong lượt nhận `close`.
pub fn hub_request(hub: &WsHub, id: i64) -> Option<HttpRequest> {
    hub.request(id)
}

// ---------------------------------------------------------------- client

/// Header do bắt tay quản lý, không nhận từ người gọi.
const HANDSHAKE_HEADERS: &[&str] = &[
    "connection",
    "upgrade",
    "content-length",
    "transfer-encoding",
    "sec-websocket-key",
    "sec-websocket-version",
    "sec-websocket-accept",
    "sec-websocket-extensions",
];

/// `ws.connect` — mở kết nối tới server WebSocket (`ws://` hoặc `wss://`).
///
/// Bắt tay bằng client HTTP của `http.*` (TLS rustls, proxy theo biến môi trường) nên không thêm
/// dependency; sau `101` thì hai chiều chạy đúng như kết nối phía server.
pub async fn connect(url: &str, timeout: Duration, headers: &Headers) -> FlowResult<WsConn> {
    const OPERATION: &str = "ws.connect";
    let target = client_url(OPERATION, url)?;
    let scope = crate::http::network_key(&target)
        .ok_or_else(|| fail(OPERATION, "E4005", "URL không có host"))?;
    if !flow_core::grants::allows("network.http", &scope) {
        return Err(crate::http::outside_scope(OPERATION, &scope));
    }
    for name in headers.keys() {
        if HANDSHAKE_HEADERS
            .iter()
            .any(|reserved| name.eq_ignore_ascii_case(reserved))
        {
            return Err(fail(
                OPERATION,
                "E4005",
                format!("header '{name}' do bắt tay quản lý, không đặt tay"),
            ));
        }
    }
    let key = base64(&flow_core::encoding::random(16)?);
    let mut request = client()?
        .get(target.clone())
        .header("connection", "Upgrade")
        .header("upgrade", "websocket")
        .header("sec-websocket-version", "13")
        .header("sec-websocket-key", key.as_str());
    request = crate::http::with_headers(OPERATION, request, headers)?;

    let host = target.host_str().unwrap_or_default().to_string();
    let handshake = async {
        // Bỏ URL khỏi lỗi: query hay chứa token.
        let network =
            |error: reqwest::Error| crate::http::network_error(OPERATION, error.without_url());
        let response = request.send().await.map_err(network)?;
        accept_response(OPERATION, &response, &key, headers)?;
        response.upgrade().await.map_err(network)
    };
    let stream = tokio::time::timeout(timeout, handshake)
        .await
        .unwrap_or_else(|_| {
            let mut error = fail(OPERATION, "E4002", format!("{host} không trả lời kịp"));
            error.retryable = true;
            Err(error)
        })?;

    let (read_half, write_half) = tokio::io::split(stream);
    let Link {
        shared,
        reader,
        writer,
        registered,
    } = open(
        Box::new(read_half),
        Box::new(write_half),
        Vec::new(),
        Shared::new(NO_OWNER, true),
        MAX_MESSAGE,
    );
    let (ending, last) = (Arc::clone(&shared), Arc::clone(&reader));
    tokio::spawn(async move {
        drain(writer, &last).await;
        drop(registered);
        lock(&ending.out).finished = true;
        ending.space.notify_all();
    });
    Ok(WsConn {
        _closer: Some(ClientCloser(Arc::clone(&shared))),
        shared,
        reader,
        request: HttpRequest {
            method: "GET".to_string(),
            path: target.path().to_string(),
            query: target.query().unwrap_or_default().to_string(),
            body: String::new(),
            headers: headers.clone(),
            raw: None,
        },
    })
}

/// Bản đồng bộ của [`connect`], cho chỗ codegen không `.await` được.
pub fn connect_blocking(url: &str, timeout: Duration, headers: &Headers) -> FlowResult<WsConn> {
    flow_core::runtime::block_on(connect(url, timeout, headers))
}

/// Client riêng: không theo redirect (đích mới có thể ngoài quyền, và chuẩn không bắt buộc), chỉ
/// HTTP/1.1 vì bắt tay `Upgrade` không có ở HTTP/2.
fn client() -> FlowResult<&'static reqwest::Client> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .http1_only()
                .tcp_nodelay(true)
                .build()
                .map_err(|error| error.to_string())
        })
        .as_ref()
        .map_err(|message| {
            fail(
                "ws.connect",
                "E4001",
                format!("không tạo được client: {message}"),
            )
        })
}

/// `ws://`/`wss://` → URL `http`/`https` tương ứng cho lời bắt tay.
fn client_url(operation: &str, url: &str) -> FlowResult<reqwest::Url> {
    let bad = |reason: String| fail(operation, "E4005", reason);
    let mut parsed =
        reqwest::Url::parse(url).map_err(|error| bad(format!("URL không hợp lệ: {error}")))?;
    let scheme = match parsed.scheme() {
        "ws" => "http",
        "wss" => "https",
        other => {
            return Err(bad(format!(
                "URL phải bắt đầu bằng ws:// hoặc wss://, thấy '{other}'"
            )))
        }
    };
    parsed
        .set_scheme(scheme)
        .map_err(|()| bad("URL không hợp lệ".to_string()))?;
    Ok(parsed)
}

/// Kiểm lời đáp bắt tay (RFC 6455 §4.1); sai bất kỳ điểm nào thì không coi là WebSocket.
fn accept_response(
    operation: &str,
    response: &reqwest::Response,
    key: &str,
    sent: &Headers,
) -> FlowResult<()> {
    let refuse = |reason: String| Err(fail(operation, "E6020", reason));
    let header = |name: &str| {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::trim)
            .unwrap_or_default()
    };
    let status = response.status().as_u16();
    if status != 101 {
        let hint = match header("location") {
            "" => String::new(),
            location => format!(", chuyển tới {location}"),
        };
        return refuse(format!("server từ chối bắt tay: HTTP {status}{hint}"));
    }
    if !header("upgrade").eq_ignore_ascii_case("websocket")
        || header("sec-websocket-accept") != ws_accept(key)
    {
        return refuse("lời đáp 101 không phải của server WebSocket".to_string());
    }
    if !header("sec-websocket-extensions").is_empty() {
        return refuse("server bật extension mà client không xin".to_string());
    }
    let chosen = header("sec-websocket-protocol");
    let offered = sent
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("sec-websocket-protocol"))
        .flat_map(|(_, value)| value.split(','))
        .any(|protocol| protocol.trim() == chosen);
    if !chosen.is_empty() && !offered {
        return refuse(format!(
            "server chọn subprotocol '{chosen}' mà client không xin"
        ));
    }
    Ok(())
}

pub(crate) fn log_handler_error(path: &str, error: &FlowError) {
    let mut fields = BTreeMap::new();
    fields.insert("code".to_string(), error.code.clone());
    fields.insert("operation".to_string(), format!("ws {path}"));
    flow_core::log_event("error", &error.message, &fields);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(first: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = vec![first, 0x80 | payload.len() as u8, 1, 2, 3, 4];
        out.extend(
            payload
                .iter()
                .enumerate()
                .map(|(index, byte)| byte ^ [1u8, 2, 3, 4][index % 4]),
        );
        out
    }

    #[test]
    fn accept_matches_rfc_vector() {
        assert_eq!(
            ws_accept("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    #[test]
    fn decode_rejects_oversize_length64() {
        let mut frame = vec![0x81, 0xFF];
        frame.extend_from_slice(&((MAX_MESSAGE as u64) + 1).to_be_bytes());
        frame.extend_from_slice(&[1, 2, 3, 4]);
        assert_eq!(decode(&frame, MAX_MESSAGE), Err(DecodeError::TooBig));
    }

    #[test]
    fn decode_reads_fin_and_unmasks() {
        let bytes = frame(0x01, b"abc");
        let (first, used) = decode(&bytes, 1024).expect("frame");
        assert_eq!(used, bytes.len());
        assert!(!first.fin, "0x01 là mảnh chưa cuối");
        assert_eq!((first.opcode, first.payload), (OP_TEXT, b"abc".to_vec()));
    }

    #[test]
    fn decode_rejects_protocol_errors() {
        let unmasked = encode(OP_TEXT, b"hi");
        assert_eq!(decode(&unmasked, 1024), Err(DecodeError::Protocol));
        // RSV1 bật mà không thoả thuận nén; opcode 3 không tồn tại; ping bị chia mảnh.
        for first in [0xC1, 0x83, 0x09] {
            assert_eq!(
                decode(&frame(first, b"x"), 1024),
                Err(DecodeError::Protocol)
            );
        }
        let mut long_ping = vec![0x89, 0xFE, 0, 126, 1, 2, 3, 4];
        long_ping.extend_from_slice(&[0; 126]);
        assert_eq!(decode(&long_ping, 1024), Err(DecodeError::Protocol));
    }

    #[test]
    fn decode_waits_for_the_whole_frame() {
        let bytes = frame(0x81, b"hello");
        for cut in 0..bytes.len() {
            assert_eq!(decode(&bytes[..cut], 1024), Err(DecodeError::Incomplete));
        }
    }

    #[test]
    fn client_frames_are_masked_and_server_frames_are_not() {
        for length in [0, 5, 125, 126, 65_535, 65_536] {
            let payload: Vec<u8> = (0..length).map(|index| (index % 251) as u8).collect();
            let plain = encode(OP_BINARY, &payload);
            let sealed = mask_frame(&plain, [7, 0, 255, 9]);
            assert_eq!(sealed.len(), plain.len() + 4);
            let (frame, used) = decode(&sealed, MAX_MESSAGE).expect("server đọc frame client");
            assert_eq!((used, frame.payload), (sealed.len(), payload.clone()));
            let (frame, _) = decode_from(&plain, MAX_MESSAGE, false).expect("client đọc");
            assert_eq!(frame.payload, payload);
            assert_eq!(
                decode_from(&sealed, MAX_MESSAGE, false),
                Err(DecodeError::Protocol),
                "server không được mask"
            );
        }
        let shared = Shared::new(1, true);
        let frame = Arc::new(encode(OP_TEXT, b"xin chao"));
        let first = shared.seal(Arc::clone(&frame)).expect("seal");
        let second = shared.seal(frame).expect("seal");
        assert_ne!(first, second, "khoá mask phải mới cho từng frame");
    }

    #[test]
    fn client_url_accepts_only_websocket_schemes() {
        let url = |text| client_url("ws.connect", text).map(|url| url.to_string());
        assert_eq!(url("ws://a.vn/x?y=1").unwrap(), "http://a.vn/x?y=1");
        assert_eq!(url("WSS://a.vn:8443").unwrap(), "https://a.vn:8443/");
        for wrong in ["http://a.vn", "https://a.vn", "/chat", "", "ws://"] {
            assert_eq!(url(wrong).unwrap_err().code, "E4005", "{wrong}");
        }
    }

    #[test]
    fn close_code_echoes_only_valid_codes() {
        assert_eq!(close_code(&[]), 1000);
        assert_eq!(close_code(&4000u16.to_be_bytes()), 4000);
        assert_eq!(close_code(&1005u16.to_be_bytes()), 1002);
        assert_eq!(close_code(&[3]), 1002);
    }

    #[test]
    fn slow_client_is_dropped_by_broadcast() {
        let shared = Shared::new(1, false);
        let frame = Arc::new(vec![0u8; MAX_QUEUED / 2]);
        assert!(shared.offer(&frame));
        assert!(shared.offer(&frame));
        assert!(!shared.offer(&frame), "quá trần hàng đợi thì ngắt");
        assert!(shared.is_closing());
        assert!(shared.send("ws.send", frame).is_err());
    }
}
