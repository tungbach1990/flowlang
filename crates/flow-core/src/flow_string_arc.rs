//! `FlowString`: biểu diễn `string` của Flow, clone O(1).
//!
//! Giá trị dài 16 byte. Chuỗi ≤ 14 byte nằm ngay trong giá trị;
//! dài hơn thì một khối heap duy nhất gồm đầu 12 byte (số tham chiếu, độ dài, sức chứa) rồi tới chữ. Hằng chuỗi trong
//! mã nguồn trỏ thẳng vào vùng dữ liệu tĩnh của binary, không cấp phát và không đếm tham chiếu. Chuyển đổi với
//! API Rust (`String`/`&str`) nằm ở biên `From`/`Deref`.

use std::alloc::{alloc, dealloc, handle_alloc_error, realloc, Layout};
use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::fmt;
use std::ops::Deref;
use std::ptr::NonNull;
use std::sync::atomic::{fence, AtomicU32, Ordering};
use std::sync::Arc;

/// Số byte lưu ngay trong giá trị.
const INLINE: usize = 14;

#[repr(C)]
struct Head {
    refs: AtomicU32,
    len: u32,
    cap: u32,
}

const HEAD: usize = std::mem::size_of::<Head>();

/// Khối heap có đếm tham chiếu. Chữ chỉ được sửa khi `refs == 1`.
struct Block(NonNull<Head>);

// SAFETY: chữ bất biến khi có hơn một chủ, số đếm là atomic (cùng luật với `Arc<str>`).
unsafe impl Send for Block {}
unsafe impl Sync for Block {}

impl Block {
    fn layout(cap: usize) -> Layout {
        assert!(cap <= i32::MAX as usize - 64, "chuỗi quá dài");
        // SAFETY: align 4 hợp lệ, HEAD + cap ≤ i32::MAX nên không vượt isize::MAX cả trên wasm32.
        unsafe { Layout::from_size_align_unchecked(HEAD + cap, std::mem::align_of::<Head>()) }
    }

    /// Khối mới chứa `head` + `tail`, sức chứa `cap` ≥ tổng độ dài.
    fn with(head: &[u8], tail: &[u8], cap: usize) -> Self {
        let len = head.len() + tail.len();
        debug_assert!(cap >= len);
        let layout = Self::layout(cap);
        // SAFETY: layout khác 0 byte; ghi đúng `len` ≤ `cap` byte vào vùng vừa xin, không chồng nguồn.
        unsafe {
            let raw = alloc(layout);
            let Some(at) = NonNull::new(raw.cast::<Head>()) else {
                handle_alloc_error(layout)
            };
            at.as_ptr().write(Head {
                refs: AtomicU32::new(1),
                len: len as u32,
                cap: cap as u32,
            });
            let text = raw.add(HEAD);
            std::ptr::copy_nonoverlapping(head.as_ptr(), text, head.len());
            std::ptr::copy_nonoverlapping(tail.as_ptr(), text.add(head.len()), tail.len());
            Self(at)
        }
    }

    #[inline]
    fn head(&self) -> &Head {
        // SAFETY: khối sống khi còn `Block` trỏ tới.
        unsafe { self.0.as_ref() }
    }

    #[inline]
    fn bytes(&self) -> &[u8] {
        // SAFETY: `len` byte đầu sau `Head` luôn đã được ghi.
        unsafe {
            std::slice::from_raw_parts(
                self.0.as_ptr().cast::<u8>().add(HEAD),
                self.head().len as usize,
            )
        }
    }

    /// Nối `tail` rồi `next` tại chỗ nếu là chủ duy nhất và còn chỗ cho cả hai; `false` là chưa làm gì, gọi
    /// [`Block::push_grow`]. Hai đoạn một lượt vì độ dài nằm trong bộ nhớ: mỗi lần ghi rồi đọc lại nó là một
    /// lần chờ, lâu hơn cả phép chép vài byte.
    #[inline(always)]
    fn push_in_place(&mut self, tail: &[u8], next: &[u8]) -> bool {
        let head = self.head();
        let (len, room) = (head.len as usize, head.cap.wrapping_sub(head.len) as usize);
        // Acquire: thấy mọi lần đọc của chủ cũ vừa thả xong (như `Arc::get_mut`).
        if tail.len() > room
            || next.len() > room - tail.len()
            || head.refs.load(Ordering::Acquire) != 1
        {
            return false;
        }
        // SAFETY: chủ duy nhất và còn `room` ≥ `tail.len() + next.len()` byte sau `len`; hai đoạn nguồn là mượn
        // riêng nên không chồng lên khối này.
        unsafe {
            let raw = self.0.as_ptr();
            let end = raw.cast::<u8>().add(HEAD + len);
            std::ptr::copy_nonoverlapping(tail.as_ptr(), end, tail.len());
            std::ptr::copy_nonoverlapping(next.as_ptr(), end.add(tail.len()), next.len());
            (*raw).len = (len + tail.len() + next.len()) as u32;
        }
        true
    }

    /// Phần ít gặp của phép nối: khối đang dùng chung thì chép ra khối riêng, hết chỗ thì nới gấp đôi.
    #[cold]
    #[inline(never)]
    fn push_grow(&mut self, tail: &[u8]) {
        let (len, cap) = (self.head().len as usize, self.head().cap as usize);
        let need = len + tail.len();
        if self.head().refs.load(Ordering::Acquire) != 1 {
            *self = Self::with(self.bytes(), tail, need.max(2 * len));
            return;
        }
        let grown = need.max(2 * cap);
        let layout = Self::layout(grown);
        // SAFETY: chủ duy nhất; khối được xin với `layout(cap)`; `tail` là mượn riêng nên không nằm trong khối này.
        unsafe {
            let raw = realloc(self.0.as_ptr().cast(), Self::layout(cap), layout.size());
            let Some(at) = NonNull::new(raw.cast::<Head>()) else {
                handle_alloc_error(layout)
            };
            self.0 = at;
            (*at.as_ptr()).cap = grown as u32;
        }
        let done = self.push_in_place(tail, &[]);
        debug_assert!(done);
    }
}

impl Clone for Block {
    #[inline]
    fn clone(&self) -> Self {
        // Trần như `Arc`: rò tới 2 tỉ tham chiếu là lỗi chương trình, dừng trước khi số đếm quay vòng.
        if self.head().refs.fetch_add(1, Ordering::Relaxed) > i32::MAX as u32 {
            std::process::abort();
        }
        Self(self.0)
    }
}

impl Drop for Block {
    #[inline]
    fn drop(&mut self) {
        if self.head().refs.fetch_sub(1, Ordering::Release) == 1 {
            fence(Ordering::Acquire);
            let layout = Self::layout(self.head().cap as usize);
            // SAFETY: chủ cuối cùng; khối được xin với đúng layout này.
            unsafe { dealloc(self.0.as_ptr().cast(), layout) };
        }
    }
}

/// Chữ của một `&'static str` (độ dài nằm ở `Repr::Static` để cả giá trị vẫn 16 byte).
#[derive(Clone, Copy)]
struct Lit(NonNull<u8>);

// SAFETY: trỏ vào dữ liệu tĩnh bất biến.
unsafe impl Send for Lit {}
unsafe impl Sync for Lit {}

#[derive(Clone)]
enum Repr {
    /// Byte sau `len` luôn bằng 0; [`small_key`] dựa vào điều này.
    Small(u8, [u8; INLINE]),
    Static(u32, Lit),
    Heap(Block),
}

const _: () = assert!(std::mem::size_of::<usize>() != 8 || std::mem::size_of::<FlowString>() == 16);

#[derive(Clone)]
pub struct FlowString(Repr);

/// Chép chuỗi ≤ [`INLINE`] byte, phần thừa bằng 0. Đọc đầu và cuối (chồng nhau ở giữa) thay cho `memcpy` có độ dài
/// lúc chạy: lời gọi đó đắt hơn cả phép chép.
#[inline]
fn small(bytes: &[u8]) -> [u8; INLINE] {
    debug_assert!(bytes.len() <= INLINE);
    let len = bytes.len();
    let all: u128 = if let (Some(head), Some(tail)) = (bytes.first_chunk(), bytes.last_chunk()) {
        u128::from(u64::from_le_bytes(*head))
            | u128::from(u64::from_le_bytes(*tail)) << (8 * (len - 8))
    } else if let (Some(head), Some(tail)) = (bytes.first_chunk(), bytes.last_chunk()) {
        u128::from(u32::from_le_bytes(*head))
            | u128::from(u32::from_le_bytes(*tail)) << (8 * (len - 4))
    } else if let [first, .., last] = bytes {
        u128::from(*first)
            | u128::from(bytes[len / 2]) << (8 * (len / 2))
            | u128::from(*last) << (8 * (len - 1))
    } else {
        bytes.first().copied().map_or(0, u128::from)
    };
    let mut buf = [0u8; INLINE];
    buf.copy_from_slice(&all.to_le_bytes()[..INLINE]);
    buf
}

/// Khoá của chuỗi nằm trong giá trị: so khoá cho cùng kết quả như so từng byte. Hai số phủ đủ 14 byte (chồng nhau 2
/// byte); độ dài phân biệt `"a"` với `"a\0"`.
#[inline]
fn small_key(len: u8, buf: &[u8; INLINE]) -> (u64, u64, u8) {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n] = *buf;
    (
        u64::from_be_bytes([a, b, c, d, e, f, g, h]),
        u64::from_be_bytes([g, h, i, j, k, l, m, n]),
        len,
    )
}

impl FlowString {
    #[inline]
    pub fn new(text: &str) -> Self {
        let bytes = text.as_bytes();
        if bytes.len() <= INLINE {
            Self(Repr::Small(bytes.len() as u8, small(bytes)))
        } else {
            Self(Repr::Heap(Block::with(bytes, &[], bytes.len())))
        }
    }

    /// Hằng chuỗi: không cấp phát, clone chỉ chép 16 byte.
    #[inline]
    pub const fn from_static(text: &'static str) -> Self {
        assert!(text.len() <= u32::MAX as usize, "hằng chuỗi quá dài");
        // SAFETY: con trỏ của một `&str` không bao giờ null.
        let at = unsafe { NonNull::new_unchecked(text.as_ptr().cast_mut()) };
        Self(Repr::Static(text.len() as u32, Lit(at)))
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        let bytes = match &self.0 {
            // SAFETY: `len` ≤ INLINE ở mọi chỗ dựng Small.
            Repr::Small(len, buf) => unsafe { buf.get_unchecked(..*len as usize) },
            // SAFETY: `from_static` lấy cả con trỏ lẫn độ dài từ cùng một `&'static str`.
            Repr::Static(len, at) => unsafe {
                std::slice::from_raw_parts(at.0.as_ptr(), *len as usize)
            },
            Repr::Heap(block) => block.bytes(),
        };
        // SAFETY: byte luôn chép nguyên từ `&str` (new, push_str).
        unsafe { std::str::from_utf8_unchecked(bytes) }
    }

    /// `str.trim`. Không có gì để cắt thì trả bản sao O(1), không dựng chuỗi mới.
    #[inline]
    pub fn trimmed(&self) -> Self {
        let whole = self.as_str();
        let kept = whole.trim();
        if kept.len() == whole.len() {
            return self.clone();
        }
        Self::new(kept)
    }

    pub fn into_string(self) -> String {
        self.as_str().to_string()
    }

    pub fn into_arc(self) -> Arc<str> {
        Arc::from(self.as_str())
    }

    /// Đường hay gặp (khối riêng còn chỗ) chép thẳng tại nơi gọi; còn lại rẽ vào `push_slow`.
    #[inline]
    pub fn push_str(&mut self, text: &str) {
        if let Repr::Heap(block) = &mut self.0 {
            if block.push_in_place(text.as_bytes(), &[]) {
                return;
            }
        }
        self.push_slow(text);
    }

    /// `x += a` rồi `x += b` liền nhau.
    #[inline]
    pub fn push_two(&mut self, first: &str, second: &str) {
        if let Repr::Heap(block) = &mut self.0 {
            if block.push_in_place(first.as_bytes(), second.as_bytes()) {
                return;
            }
        }
        self.push_slow(first);
        self.push_slow(second);
    }

    #[inline(never)]
    fn push_slow(&mut self, text: &str) {
        match &mut self.0 {
            Repr::Heap(block) => block.push_grow(text.as_bytes()),
            Repr::Static(..) => {
                let head = self.as_str();
                let need = head.len() + text.len();
                *self = if need <= INLINE {
                    let mut own = Self::new(head);
                    own.push_str(text);
                    own
                } else {
                    Self(Repr::Heap(Block::with(
                        head.as_bytes(),
                        text.as_bytes(),
                        need.max(2 * INLINE),
                    )))
                };
            }
            Repr::Small(len, buf) => {
                let (from, to) = (*len as usize, *len as usize + text.len());
                if to <= INLINE {
                    buf[from..to].copy_from_slice(text.as_bytes());
                    *len = to as u8;
                } else {
                    let own = Block::with(&buf[..from], text.as_bytes(), to.max(2 * INLINE));
                    self.0 = Repr::Heap(own);
                }
            }
        }
    }

    /// Nối nhiều đoạn một lần (`out = out + a + b`): xin chỗ đúng một lần cho cả cụm.
    pub fn push_all(&mut self, parts: &[&str]) {
        if let [part] = parts {
            return self.push_str(part);
        }
        let add: usize = parts.iter().map(|part| part.len()).sum();
        let len = self.len();
        if len + add > INLINE {
            // `reserve`: khối riêng đủ chỗ, để các `push_str` sau chỉ còn chép.
            self.reserve(len + add);
        }
        for part in parts {
            self.push_str(part);
        }
    }

    fn reserve(&mut self, need: usize) {
        if let Repr::Heap(block) = &mut self.0 {
            let cap = block.head().cap as usize;
            if need <= cap && block.head().refs.load(Ordering::Acquire) == 1 {
                return;
            }
        }
        let cap = need.max(2 * self.len()).max(2 * INLINE);
        self.0 = Repr::Heap(Block::with(self.as_str().as_bytes(), &[], cap));
    }

    pub fn push(&mut self, ch: char) {
        self.push_str(ch.encode_utf8(&mut [0u8; 4]));
    }
}

impl fmt::Write for FlowString {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.push_str(text);
        Ok(())
    }
}

/// `a + b + c` trên string: đo tổng độ dài rồi chép thẳng vào giá trị mới, nhiều nhất một lần cấp phát.
pub fn concat(parts: &[&str]) -> FlowString {
    let len: usize = parts.iter().map(|part| part.len()).sum();
    let mut out = FlowString::default();
    if len > INLINE {
        out.0 = Repr::Heap(Block::with(&[], &[], len));
    }
    for part in parts {
        out.push_str(part);
    }
    out
}

/// Chữ của một giá trị không phải string (`str(x)`, `"n = " + n`); số ngắn không cấp phát.
pub fn show<T: fmt::Display + ?Sized>(value: &T) -> FlowString {
    use fmt::Write;
    let mut out = FlowString::default();
    // `FlowString` ghi không bao giờ lỗi; lỗi chỉ có thể tới từ `Display` của `value`, khi đó
    // giữ phần đã ghi như `to_string` không làm được (nó panic).
    let _ = write!(out, "{value}");
    out
}

impl PartialEq for FlowString {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        if let (Repr::Small(len, buf), Repr::Small(other_len, other_buf)) = (&self.0, &other.0) {
            return small_key(*len, buf) == small_key(*other_len, other_buf);
        }
        self.as_str() == other.as_str()
    }
}

impl Eq for FlowString {}

impl PartialOrd for FlowString {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FlowString {
    #[inline]
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        if let (Repr::Small(len, buf), Repr::Small(other_len, other_buf)) = (&self.0, &other.0) {
            return small_key(*len, buf).cmp(&small_key(*other_len, other_buf));
        }
        self.as_str().cmp(other.as_str())
    }
}

impl std::hash::Hash for FlowString {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.as_str().hash(state)
    }
}

impl Default for FlowString {
    fn default() -> Self {
        Self::from_static("")
    }
}

impl Deref for FlowString {
    type Target = str;

    #[inline]
    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<str> for FlowString {
    #[inline]
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Borrow<str> for FlowString {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for FlowString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.as_str(), f)
    }
}

impl fmt::Debug for FlowString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl From<&str> for FlowString {
    #[inline]
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

impl From<char> for FlowString {
    fn from(ch: char) -> Self {
        Self::new(ch.encode_utf8(&mut [0u8; 4]))
    }
}

impl From<String> for FlowString {
    fn from(text: String) -> Self {
        Self::new(&text)
    }
}

impl From<&String> for FlowString {
    fn from(text: &String) -> Self {
        Self::new(text)
    }
}

impl From<Arc<str>> for FlowString {
    fn from(text: Arc<str>) -> Self {
        Self::new(&text)
    }
}

impl From<FlowString> for String {
    fn from(text: FlowString) -> Self {
        text.into_string()
    }
}

impl FromIterator<char> for FlowString {
    fn from_iter<I: IntoIterator<Item = char>>(iter: I) -> Self {
        Self::from(iter.into_iter().collect::<String>())
    }
}

impl<'a> FromIterator<&'a str> for FlowString {
    fn from_iter<I: IntoIterator<Item = &'a str>>(iter: I) -> Self {
        Self::from(iter.into_iter().collect::<String>())
    }
}

impl PartialEq<str> for FlowString {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for FlowString {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl PartialEq<String> for FlowString {
    fn eq(&self, other: &String) -> bool {
        self.as_str() == other.as_str()
    }
}

impl From<std::borrow::Cow<'_, str>> for FlowString {
    fn from(text: std::borrow::Cow<'_, str>) -> Self {
        Self::new(&text)
    }
}

/// Biên Flow↔Rust cho `list<string>`: clone FlowString là O(1), String cấp phát khi thật cần.
pub fn to_strings(values: &[FlowString]) -> Vec<String> {
    values
        .iter()
        .map(|value| value.as_str().to_string())
        .collect()
}

pub fn from_strings(values: Vec<String>) -> Vec<FlowString> {
    values.into_iter().map(FlowString::from).collect()
}

pub fn to_string_map(values: &BTreeMap<FlowString, FlowString>) -> BTreeMap<String, String> {
    values
        .iter()
        .map(|(key, value)| (key.as_str().to_string(), value.as_str().to_string()))
        .collect()
}

pub fn from_string_map(values: BTreeMap<String, String>) -> BTreeMap<FlowString, FlowString> {
    values
        .into_iter()
        .map(|(key, value)| (FlowString::from(key), FlowString::from(value)))
        .collect()
}

pub fn to_option_string(value: &Option<FlowString>) -> Option<String> {
    value.as_ref().map(|text| text.as_str().to_string())
}

pub fn from_option_string(value: Option<String>) -> Option<FlowString> {
    value.map(FlowString::from)
}

/// Biên Flow→Rust: `FlowString` → `String`; container đệ quy; giá trị Rust đã đúng kiểu giữ nguyên.
///
/// Nhờ trait này codegen chỉ cần gọi `.to_rust()` trên đối số có kiểu chứa `string`; kiểu đích do
/// chữ ký hàm Rust quyết định, không phải sinh từng nhánh chuyển đổi trong codegen.
pub trait ToRust {
    type Out;
    fn to_rust(self) -> Self::Out;
}

impl ToRust for FlowString {
    type Out = String;
    fn to_rust(self) -> String {
        self.into_string()
    }
}

impl ToRust for String {
    type Out = String;
    fn to_rust(self) -> String {
        self
    }
}

impl ToRust for i64 {
    type Out = i64;
    fn to_rust(self) -> i64 {
        self
    }
}

impl ToRust for f64 {
    type Out = f64;
    fn to_rust(self) -> f64 {
        self
    }
}

impl ToRust for bool {
    type Out = bool;
    fn to_rust(self) -> bool {
        self
    }
}

impl ToRust for () {
    type Out = ();
    fn to_rust(self) {}
}

impl<T: ToRust> ToRust for Vec<T> {
    type Out = Vec<T::Out>;
    fn to_rust(self) -> Vec<T::Out> {
        self.into_iter().map(ToRust::to_rust).collect()
    }
}

/// Tham số `borrow` là `&Vec`/`&BTreeMap` trong Rust sinh ra: chép phần tử thay vì move khỏi tham chiếu.
impl<T: ToRust + Clone> ToRust for &Vec<T> {
    type Out = Vec<T::Out>;
    fn to_rust(self) -> Vec<T::Out> {
        self.iter().cloned().map(ToRust::to_rust).collect()
    }
}

impl<K: ToRust + Clone, V: ToRust + Clone> ToRust for &BTreeMap<K, V>
where
    K::Out: Ord,
{
    type Out = BTreeMap<K::Out, V::Out>;
    fn to_rust(self) -> BTreeMap<K::Out, V::Out> {
        self.iter()
            .map(|(key, value)| (key.clone().to_rust(), value.clone().to_rust()))
            .collect()
    }
}

impl<T: ToRust> ToRust for Option<T> {
    type Out = Option<T::Out>;
    fn to_rust(self) -> Option<T::Out> {
        self.map(ToRust::to_rust)
    }
}

impl<T: ToRust, E> ToRust for Result<T, E> {
    type Out = Result<T::Out, E>;
    fn to_rust(self) -> Result<T::Out, E> {
        self.map(ToRust::to_rust)
    }
}

impl<K: ToRust, V: ToRust> ToRust for BTreeMap<K, V>
where
    K::Out: Ord,
{
    type Out = BTreeMap<K::Out, V::Out>;
    fn to_rust(self) -> BTreeMap<K::Out, V::Out> {
        self.into_iter()
            .map(|(key, value)| (key.to_rust(), value.to_rust()))
            .collect()
    }
}

/// Biên Rust→Flow: `String` → `FlowString`; container đệ quy.
pub trait ToFlow {
    type Out;
    fn to_flow(self) -> Self::Out;
}

impl ToFlow for FlowString {
    type Out = FlowString;
    fn to_flow(self) -> FlowString {
        self
    }
}

impl ToFlow for String {
    type Out = FlowString;
    fn to_flow(self) -> FlowString {
        FlowString::from(self)
    }
}

impl ToFlow for i64 {
    type Out = i64;
    fn to_flow(self) -> i64 {
        self
    }
}

impl ToFlow for f64 {
    type Out = f64;
    fn to_flow(self) -> f64 {
        self
    }
}

impl ToFlow for bool {
    type Out = bool;
    fn to_flow(self) -> bool {
        self
    }
}

impl ToFlow for () {
    type Out = ();
    fn to_flow(self) {}
}

impl<T: ToFlow> ToFlow for Vec<T> {
    type Out = Vec<T::Out>;
    fn to_flow(self) -> Vec<T::Out> {
        self.into_iter().map(ToFlow::to_flow).collect()
    }
}

impl<T: ToFlow> ToFlow for Option<T> {
    type Out = Option<T::Out>;
    fn to_flow(self) -> Option<T::Out> {
        self.map(ToFlow::to_flow)
    }
}

impl<T: ToFlow, E> ToFlow for Result<T, E> {
    type Out = Result<T::Out, E>;
    fn to_flow(self) -> Result<T::Out, E> {
        self.map(ToFlow::to_flow)
    }
}

impl<K: ToFlow, V: ToFlow> ToFlow for BTreeMap<K, V>
where
    K::Out: Ord,
{
    type Out = BTreeMap<K::Out, V::Out>;
    fn to_flow(self) -> BTreeMap<K::Out, V::Out> {
        self.into_iter()
            .map(|(key, value)| (key.to_flow(), value.to_flow()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trimmed_matches_str_trim() {
        for text in [
            "",
            " ",
            "a",
            " a",
            "a\t",
            "\u{3000}é ",
            "một chuỗi dài hơn mười bốn byte",
            "  một chuỗi dài hơn mười bốn byte\n",
        ] {
            assert_eq!(FlowString::new(text).trimmed().as_str(), text.trim());
        }
    }

    #[test]
    fn short_strings_copy_and_compare_like_str() {
        let mut texts: Vec<String> = Vec::new();
        for len in 0..=17 {
            let text: String = ('a'..='z').take(len).collect();
            for (from, to) in [("", ""), ("a", "\0"), ("b", "é"), ("h", "zz"), ("c", "")] {
                texts.push(text.replace(from, to));
            }
            texts.push(text.clone() + "\0");
        }
        for a in &texts {
            let left = FlowString::new(a);
            assert_eq!(left.as_str(), a);
            let mut grown = FlowString::new("");
            for ch in a.chars() {
                grown.push(ch);
            }
            assert_eq!(grown, left);
            for b in &texts {
                let right = FlowString::new(b);
                assert_eq!(left.cmp(&right), a.cmp(b), "{a:?} và {b:?}");
                assert_eq!(left == right, a == b, "{a:?} và {b:?}");
            }
        }
    }

    #[test]
    fn cheap_clone_shares_storage_and_behaves_like_string() {
        let long = FlowString::from("một chuỗi dài hơn hai mươi hai byte");
        let shared = long.clone();
        assert!(std::ptr::eq(long.as_str(), shared.as_str()));
        let mut grown = FlowString::default();
        for ch in long.chars() {
            grown.push(ch);
        }
        assert_eq!(grown, long);
        let (short, long) = (FlowString::from("b"), FlowString::from("abc"));
        assert!(short > long);
        let text = FlowString::from("xin chào");
        let copy = text.clone();
        assert_eq!(copy.as_str(), "xin chào");
        assert_eq!(format!("{}", copy), "xin chào");
        assert_eq!(format!("{:?}", copy), "\"xin chào\"");
        assert_eq!(text, FlowString::from(String::from("xin chào")));
        assert_eq!(String::from(copy), "xin chào");
        let from_chars: FlowString = "abc".chars().collect();
        assert_eq!(from_chars, FlowString::from("abc"));
        let text = FlowString::from("abc");
        assert!(text == "abc");
        let owned = String::from("abc");
        assert!(text.eq(&owned));
    }

    /// Đi qua mọi nhánh: ngắn/dài, một chủ/nhiều chủ, vừa khít/phải nới; so với `String` thật.
    #[test]
    fn push_matches_std_string_across_sizes_and_owners() {
        let pieces = [
            "",
            "a",
            "ă",
            "mười bốn byte",
            "0123456789abcd",
            "một mẩu dài hơn hẳn phần nằm trong giá trị",
        ];
        let mut seed = 7usize;
        for _ in 0..2000 {
            let (mut mine, mut std, mut kept) = (FlowString::default(), String::new(), Vec::new());
            for _ in 0..12 {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let piece = pieces[(seed >> 33) % pieces.len()];
                if (seed >> 40) % 3 == 0 {
                    kept.push((mine.clone(), std.clone()));
                }
                mine.push_str(piece);
                std.push_str(piece);
                assert_eq!(mine.as_str(), std);
            }
            for (copy, want) in kept {
                assert_eq!(copy.as_str(), want, "sửa bản này không được đụng bản kia");
            }
        }
    }

    #[test]
    fn blocks_are_shared_across_threads() {
        let text = FlowString::from("chuỗi dùng chung giữa nhiều thread");
        let workers: Vec<_> = (0..4)
            .map(|n| {
                let text = text.clone();
                std::thread::spawn(move || {
                    for _ in 0..5000 {
                        let mut own = text.clone();
                        own.push_str(&n.to_string());
                        assert!(own.starts_with(text.as_str()));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .for_each(|worker| worker.join().unwrap());
        assert_eq!(text.as_str(), "chuỗi dùng chung giữa nhiều thread");
    }

    #[test]
    fn static_text_equals_heap_text_and_detaches_on_write() {
        const LIT: FlowString = FlowString::from_static("khoá");
        let heap = FlowString::from("khoá");
        assert_eq!(LIT, heap);
        assert_eq!(LIT.cmp(&heap), std::cmp::Ordering::Equal);
        let mut map: BTreeMap<FlowString, i64> = BTreeMap::new();
        map.insert(LIT, 1);
        assert_eq!(map.get(&heap), Some(&1));
        assert_eq!(map.insert(heap, 2), Some(1));
        let hashed: std::collections::HashSet<FlowString> =
            [LIT, FlowString::from("khoá")].into_iter().collect();
        assert_eq!(hashed.len(), 1);

        let mut grown = LIT;
        let before = grown.clone();
        grown.push_str("!");
        grown.push('?');
        assert_eq!(grown.as_str(), "khoá!?");
        assert_eq!(before.as_str(), "khoá");
        assert_eq!(LIT.into_string(), "khoá");
        assert_eq!(FlowString::default().as_str(), "");

        const LONG: FlowString =
            FlowString::from_static("một hằng dài hơn hẳn phần nằm trong giá trị");
        let mut long = LONG;
        assert!(
            std::ptr::eq(LONG.as_str(), long.as_str()),
            "hằng không được chép"
        );
        long.push_str("");
        long.push_str(" và thêm chữ");
        assert_eq!(
            long.as_str(),
            "một hằng dài hơn hẳn phần nằm trong giá trị và thêm chữ"
        );
        assert_eq!(
            LONG,
            FlowString::from("một hằng dài hơn hẳn phần nằm trong giá trị")
        );
    }

    #[test]
    fn container_roundtrip_maps_strings_at_boundary() {
        let list = from_strings(vec!["a".to_string(), "b".to_string()]);
        assert_eq!(to_strings(&list), vec!["a".to_string(), "b".to_string()]);
        let mut map: BTreeMap<FlowString, FlowString> = BTreeMap::new();
        map.insert(FlowString::from("k"), FlowString::from("v"));
        let std_map = to_string_map(&map);
        assert_eq!(std_map.get("k").map(String::as_str), Some("v"));
        assert_eq!(
            from_string_map(std_map).get("k"),
            Some(&FlowString::from("v"))
        );
        assert_eq!(
            to_option_string(&Some(FlowString::from("x"))),
            Some("x".to_string())
        );
        assert_eq!(from_option_string(None), None);
    }

    #[test]
    fn conversion_traits_are_recursive_at_boundaries() {
        let nested: Vec<Option<FlowString>> = vec![Some(FlowString::from("a")), None];
        let rust: Vec<Option<String>> = nested.to_rust();
        assert_eq!(rust, vec![Some("a".to_string()), None]);
        let back: Vec<Option<FlowString>> = rust.to_flow();
        assert_eq!(back[0], Some(FlowString::from("a")));
        let mut map: BTreeMap<FlowString, Vec<FlowString>> = BTreeMap::new();
        map.insert(FlowString::from("k"), vec![FlowString::from("v")]);
        let rust_map: BTreeMap<String, Vec<String>> = map.to_rust();
        assert_eq!(
            rust_map.get("k").map(Vec::as_slice),
            Some(&["v".to_string()][..])
        );
        let result: Result<FlowString, String> = Ok(FlowString::from("ok"));
        let rust_result: Result<String, String> = result.to_rust();
        assert_eq!(rust_result, Ok("ok".to_string()));
    }

    #[test]
    fn concat_matches_plain_strings_at_every_length() {
        // Quanh ranh giới 14 byte (nằm trong giá trị) và quá ranh giới (khối heap).
        for left in 0..18 {
            for right in 0..18 {
                let (a, b) = ("a".repeat(left), "é".repeat(right));
                let want = format!("{a}{b}!");
                assert_eq!(concat(&[&a, &b, "!"]).as_str(), want);
                let mut grown = FlowString::new(&a);
                let before = grown.clone();
                grown.push_all(&[&b, "!"]);
                assert_eq!(grown.as_str(), want);
                assert_eq!(before.as_str(), a, "bản chép không đổi theo");
            }
        }
        assert_eq!(concat(&[]).as_str(), "");
        let mut fixed = FlowString::from_static("một hằng dài hơn hẳn phần nằm trong giá trị");
        fixed.push_all(&[" và", " thêm"]);
        assert!(fixed.ends_with("giá trị và thêm"));
        fixed.push_all(&[]);
        assert!(fixed.ends_with(" thêm"));
    }

    #[test]
    fn repeated_appends_do_not_copy_the_whole_text() {
        let mut out = FlowString::new("khởi đầu dài hơn 14 byte");
        out.push_all(&["a", "b"]);
        let mut moves = 0;
        let mut at = out.as_ptr();
        for _ in 0..100_000 {
            out.push_all(&["ab", "c"]);
            if out.as_ptr() != at {
                at = out.as_ptr();
                moves += 1;
            }
        }
        // Sức chứa gấp đôi mỗi lần: cỡ log2(300 KB), không phải 100.000.
        assert!(moves < 40, "{moves}");
    }

    #[test]
    fn show_prints_like_format() {
        assert_eq!(show(&-12_i64).as_str(), "-12");
        assert_eq!(show(&1.5_f64).as_str(), "1.5");
        assert_eq!(show(&true).as_str(), "true");
        assert_eq!(show(&FlowString::from("chữ")).as_str(), "chữ");
        assert_eq!(show(&f64::MAX).as_str(), format!("{}", f64::MAX));
    }
}
