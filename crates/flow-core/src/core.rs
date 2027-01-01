//! Helper runtime cho API `core.*` mà codegen gọi trực tiếp.
//!
//! Codegen hiện inline phần lớn `str.*`; riêng `str.chars` gọi hàm này để lexer
//! viết bằng Flow có truy cập ký tự O(1) (thay vì `str.char_at` O(n)).

use crate::{FlowError, FlowResult};

/// `str.split(text, separator)`.
pub fn str_split(text: &str, separator: &str) -> Vec<crate::FlowString> {
    // Một byte ASCII là trường hợp hay gặp nhất; tìm theo ký tự nhanh hơn nhiều so với bộ tìm chuỗi con.
    if let [byte @ 0..=127] = separator.as_bytes() {
        let pieces = text.bytes().filter(|one| one == byte).count() + 1;
        let mut out = Vec::with_capacity(pieces);
        out.extend(text.split(char::from(*byte)).map(crate::FlowString::from));
        return out;
    }
    text.split(separator).map(crate::FlowString::from).collect()
}

/// Tách string thành từng scalar Unicode, mỗi phần tử là 1 string.
pub fn str_chars(text: &str) -> Vec<crate::FlowString> {
    text.chars().map(crate::FlowString::from).collect()
}

// ---------------------------------------------------------------- `bytes` (PLAN P4.6)
// Wrapper mỏng: registry yêu cầu API của module `core` có rust `flow_core::core::*` và tên
// hàm dạng `bytes_<x>`, nên phần cài đặt nằm ở `crate::bytes`, còn đây là cửa vào cho codegen.

pub fn bytes_new() -> Vec<u8> {
    crate::bytes::new()
}

pub fn bytes_from_string(text: &str) -> Vec<u8> {
    crate::bytes::from_string(text)
}

pub fn bytes_to_string(value: &[u8]) -> FlowResult<String> {
    crate::bytes::to_string(value)
}

#[inline]
pub fn bytes_len(value: &[u8]) -> i64 {
    crate::bytes::len(value)
}

pub fn bytes_push(value: &mut Vec<u8>, byte: i64) -> FlowResult<()> {
    crate::bytes::push(value, byte)
}

#[inline]
pub fn bytes_push_u16(value: &mut Vec<u8>, number: i64) -> FlowResult<()> {
    crate::bytes::push_u16(value, number)
}

#[inline]
pub fn bytes_push_u32(value: &mut Vec<u8>, number: i64) -> FlowResult<()> {
    crate::bytes::push_u32(value, number)
}

#[inline]
pub fn bytes_push_f32(value: &mut Vec<u8>, number: f64) -> FlowResult<()> {
    crate::bytes::push_f32(value, number)
}

#[inline]
pub fn bytes_u16(value: &[u8], at: i64) -> FlowResult<i64> {
    crate::bytes::u16(value, at)
}

#[inline]
pub fn bytes_u32(value: &[u8], at: i64) -> FlowResult<i64> {
    crate::bytes::u32(value, at)
}

#[inline]
pub fn bytes_f32(value: &[u8], at: i64) -> FlowResult<f64> {
    crate::bytes::f32(value, at)
}

pub fn bytes_concat(a: &[u8], b: &[u8]) -> Vec<u8> {
    crate::bytes::concat(a, b)
}

pub fn bytes_slice(value: &[u8], start: i64, end: i64) -> FlowResult<Vec<u8>> {
    crate::bytes::slice(value, start, end)
}

pub fn bytes_equal(a: &[u8], b: &[u8]) -> bool {
    crate::bytes::equal(a, b)
}

pub fn bytes_to_text(value: &[u8]) -> String {
    crate::bytes::to_text(value)
}

// Mã hoá/băm/ngẫu nhiên cài ở `crate::encoding`; tên ở đây theo id trong registry.
pub use crate::encoding::{
    from_base64 as bytes_from_base64, from_hex as bytes_from_hex, hmac_sha256 as bytes_hmac_sha256,
    random as bytes_random, sha256 as bytes_sha256, to_base64 as bytes_to_base64,
    to_hex as bytes_to_hex, url_decode as str_url_decode, url_encode as str_url_encode,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn str_split_matches_str_split_for_any_separator() {
        for text in ["", "a b  c ", " ", "é b", "a, b,c"] {
            for separator in [" ", ", ", "é", "\n", ""] {
                let want: Vec<String> = text.split(separator).map(str::to_string).collect();
                assert_eq!(str_split(text, separator), want, "{text:?} / {separator:?}");
            }
        }
    }

    #[test]
    fn str_chars_splits_by_scalar() {
        assert_eq!(str_chars("hé"), vec!["h".to_string(), "é".to_string()]);
        assert!(str_chars("").is_empty());
    }

    #[test]
    fn time_ms_clamps_the_past_to_zero() {
        assert_eq!(time_ms(1500), std::time::Duration::from_millis(1500));
        assert_eq!(time_ms(0), std::time::Duration::ZERO);
        assert_eq!(time_ms(-7), std::time::Duration::ZERO);
        assert_eq!(time_ms(i64::MIN), std::time::Duration::ZERO);
    }
}

// `core.time.*` — uỷ quyền cho module `time` (feature "time").
#[cfg(feature = "time")]
pub use crate::time::{format as time_format, parse as time_parse};

/// `time.ms(value)`: khoảng chờ tính lúc chạy; số âm (giờ hẹn đã qua) là 0.
pub fn time_ms(value: i64) -> std::time::Duration {
    std::time::Duration::from_millis(u64::try_from(value).unwrap_or(0))
}

/// `path.join(parts)` — ghép đường dẫn bằng separator của nền đang chạy, bỏ phần rỗng. Phần đầu tuyệt đối thì kết quả
/// tuyệt đối.
pub fn path_join(parts: &[String]) -> String {
    let mut out = std::path::PathBuf::new();
    for part in parts {
        if part.is_empty() {
            continue;
        }
        if out.as_os_str().is_empty() {
            // Phần đầu giữ nguyên dấu phân cách: trên Linux `/home/a` mà mất `/` thì thành đường dẫn tương đối.
            out.push(part);
            continue;
        }
        // Ghép tương đối: `push` với đường dẫn tuyệt đối sẽ thay toàn bộ, nên cắt dấu phân
        // cách đầu để hành vi giống mọi ngôn ngữ khác.
        out.push(part.trim_start_matches(['/', '\\']));
    }
    out.to_string_lossy().into_owned()
}

/// `path.dir(p)` — thư mục cha; không có thì trả chuỗi rỗng.
pub fn path_dir(p: &str) -> String {
    std::path::Path::new(p)
        .parent()
        .map(|parent| parent.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `path.base(p)` — tên file cuối cùng.
pub fn path_base(p: &str) -> String {
    std::path::Path::new(p)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `path.ext(p)` — phần sau dấu `.` cuối; không có thì trả chuỗi rỗng.
pub fn path_ext(p: &str) -> String {
    std::path::Path::new(p)
        .extension()
        .map(|ext| ext.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod path_tests {
    use super::*;

    #[test]
    fn joins_with_platform_separator_and_skips_empty() {
        let joined = path_join(&["a".into(), "".into(), "b".into(), "c.txt".into()]);
        assert!(joined.ends_with("c.txt"), "{joined}");
        assert!(joined.contains('b'), "{joined}");
        #[cfg(windows)]
        assert!(joined.contains('\\'), "{joined}");
    }

    #[test]
    fn join_keeps_root_of_first_part_only() {
        let join = |parts: &[&str]| {
            let owned: Vec<String> = parts.iter().map(|p| p.to_string()).collect();
            path_join(&owned).replace('\\', "/")
        };
        assert_eq!(join(&["/home/a", ".cache", "flow"]), "/home/a/.cache/flow");
        assert_eq!(join(&["", "/tmp", "/x"]), "/tmp/x");
        assert_eq!(join(&["/", "a"]), "/a");
        assert_eq!(join(&["out", "/x.txt"]), "out/x.txt");
        assert_eq!(join(&[]), "");
    }

    #[test]
    fn splits_dir_base_ext() {
        let path = "out/report/data.json";
        assert_eq!(path_dir(path).replace('\\', "/"), "out/report");
        assert_eq!(path_base(path), "data.json");
        assert_eq!(path_ext(path), "json");
        assert_eq!(path_ext("noext"), "");
        // Rust bỏ dấu phân cách cuối: "/a/b/" → "b" (ghi rõ để không ai kỳ vọng "").`n        assert_eq!(path_base("/a/b/"), "b");
    }
}

/// `str.join(xs, sep)` — ngược của `str.split`.
pub fn str_join(parts: &[String], sep: &str) -> String {
    parts.join(sep)
}

const STR_REPEAT_MAX_BYTES: usize = 64 * 1024 * 1024;

/// `str.upper(text)` — đổi sang chữ hoa theo Unicode.
pub fn str_upper(text: &str) -> String {
    text.to_uppercase()
}

/// `str.lower(text)` — đổi sang chữ thường theo Unicode.
pub fn str_lower(text: &str) -> String {
    text.to_lowercase()
}

/// `str.starts_with(text, prefix)` — kiểm tra `text` có bắt đầu bằng `prefix`.
pub fn str_starts_with(text: &str, prefix: &str) -> bool {
    text.starts_with(prefix)
}

/// `str.ends_with(text, suffix)` — kiểm tra `text` có kết thúc bằng `suffix`.
pub fn str_ends_with(text: &str, suffix: &str) -> bool {
    text.ends_with(suffix)
}

/// `str.index_of(text, needle)` — vị trí đầu tiên tính theo ký tự Unicode (scalar);
/// `needle` rỗng trả `Some(0)`.
pub fn str_index_of(text: &str, needle: &str) -> Option<i64> {
    text.find(needle)
        .map(|at| text[..at].chars().count() as i64)
}

/// `str.lines(text)` — tách thành các dòng, nhận cả `\n` và `\r\n`.
pub fn str_lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

/// `str.repeat(text, count)` — lặp `text` `count` lần; `count < 0` hoặc vượt 64 MB trả `E4005`.
pub fn str_repeat(text: &str, count: i64) -> FlowResult<String> {
    if count < 0 {
        return Err(FlowError::new(
            "E4005",
            format!("str.repeat: số lần lặp phải >= 0, thấy {count}"),
        ));
    }
    if text.is_empty() || count == 0 {
        return Ok(String::new());
    }
    let Ok(n) = usize::try_from(count) else {
        return Err(FlowError::new(
            "E4005",
            format!(
                "str.repeat: kết quả vượt trần {STR_REPEAT_MAX_BYTES} byte (độ dài {} × {count})",
                text.len()
            ),
        ));
    };
    match text.len().checked_mul(n) {
        Some(total) if total <= STR_REPEAT_MAX_BYTES => Ok(text.repeat(n)),
        Some(total) => Err(FlowError::new(
            "E4005",
            format!(
                "str.repeat: kết quả {total} byte vượt trần {STR_REPEAT_MAX_BYTES} byte (độ dài {} × {count})",
                text.len()
            ),
        )),
        None => Err(FlowError::new(
            "E4005",
            format!(
                "str.repeat: kết quả vượt trần {STR_REPEAT_MAX_BYTES} byte (độ dài {} × {count} tràn số)",
                text.len()
            ),
        )),
    }
}

/// `list.range(start, end)` — tạo list `[start, end)` (`end` không gồm).
pub fn list_range(start: i64, end: i64) -> Vec<i64> {
    (start..end).collect()
}

/// `list.contains(xs, value)` — kiểm tra `xs` có chứa `value` không.
pub fn list_contains<T: PartialEq>(xs: &[T], value: &T) -> bool {
    xs.contains(value)
}

/// `list.reverse(xs)` — đảo ngược list, trả list mới.
pub fn list_reverse<T: Clone>(xs: &[T]) -> Vec<T> {
    let mut out = xs.to_vec();
    out.reverse();
    out
}

/// Thứ tự tổng quát và tất định cho `list.sort` (gồm cả `f64` theo IEEE 754 `total_cmp`).
pub trait FlowOrd {
    fn flow_cmp(&self, other: &Self) -> std::cmp::Ordering;
}

impl FlowOrd for i64 {
    #[inline]
    fn flow_cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.cmp(other)
    }
}

impl FlowOrd for i32 {
    #[inline]
    fn flow_cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.cmp(other)
    }
}

impl FlowOrd for u8 {
    #[inline]
    fn flow_cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.cmp(other)
    }
}

impl FlowOrd for bool {
    #[inline]
    fn flow_cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.cmp(other)
    }
}

impl FlowOrd for () {
    #[inline]
    fn flow_cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.cmp(other)
    }
}

impl FlowOrd for String {
    #[inline]
    fn flow_cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.cmp(other)
    }
}

impl FlowOrd for &str {
    #[inline]
    fn flow_cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.cmp(other)
    }
}

impl FlowOrd for crate::FlowString {
    #[inline]
    fn flow_cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.cmp(other)
    }
}

impl FlowOrd for std::time::Duration {
    #[inline]
    fn flow_cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.cmp(other)
    }
}

impl FlowOrd for f64 {
    #[inline]
    fn flow_cmp(&self, other: &Self) -> std::cmp::Ordering {
        // IEEE 754 totalOrder: tất định với cả -0.0 và NaN, không panic.
        self.total_cmp(other)
    }
}

impl<T: FlowOrd> FlowOrd for Vec<T> {
    #[inline]
    fn flow_cmp(&self, other: &Self) -> std::cmp::Ordering {
        for (a, b) in self.iter().zip(other.iter()) {
            let ord = a.flow_cmp(b);
            if ord != std::cmp::Ordering::Equal {
                return ord;
            }
        }
        self.len().cmp(&other.len())
    }
}

impl<T: FlowOrd> FlowOrd for Option<T> {
    #[inline]
    fn flow_cmp(&self, other: &Self) -> std::cmp::Ordering {
        match (self, other) {
            (None, None) => std::cmp::Ordering::Equal,
            (None, Some(_)) => std::cmp::Ordering::Less,
            (Some(_), None) => std::cmp::Ordering::Greater,
            (Some(a), Some(b)) => a.flow_cmp(b),
        }
    }
}

impl<K: FlowOrd, V: FlowOrd> FlowOrd for std::collections::BTreeMap<K, V> {
    #[inline]
    fn flow_cmp(&self, other: &Self) -> std::cmp::Ordering {
        for ((k1, v1), (k2, v2)) in self.iter().zip(other.iter()) {
            let ord = k1.flow_cmp(k2).then_with(|| v1.flow_cmp(v2));
            if ord != std::cmp::Ordering::Equal {
                return ord;
            }
        }
        self.len().cmp(&other.len())
    }
}

/// `list.sort(xs)` — sắp xếp ổn định theo thứ tự tự nhiên, trả list mới.
pub fn list_sort<T: FlowOrd + Clone>(xs: &[T]) -> Vec<T> {
    let mut out = xs.to_vec();
    out.sort_by(FlowOrd::flow_cmp);
    out
}

/// `list.slice(xs, start, end)` — `end` không gồm; ngoài biên là `E2003`.
pub fn list_slice<T: Clone>(xs: &[T], start: i64, end: i64) -> FlowResult<Vec<T>> {
    let len = xs.len() as i64;
    if start < 0 || end < start || end > len {
        return Err(FlowError::new(
            "E4003",
            format!("list.slice: [{start}, {end}) ngoài khoảng 0..{len}"),
        ));
    }
    Ok(xs[start as usize..end as usize].to_vec())
}

/// `list.push(xs, x)` — codegen gọi dạng phương thức để `xs.flow_push(f(&xs))` vẫn được mượn hai pha.
///
/// Không dùng `Vec::push`: nó đưa địa chỉ của `xs` cho hàm cấp phát, nên khi hàm đó nằm ở codegen unit
/// khác, LLVM phải coi mọi phép ghi phần tử sau đó là có thể sửa `ptr`/`len` và nạp lại chúng ở mỗi vòng
/// lặp (`docs/perf.md`, mục `list.push`). Ở đây `grow` nhận và trả list **theo giá trị**.
pub trait ListPush<T> {
    fn flow_push(&mut self, value: T);
}

impl<T> ListPush<T> for Vec<T> {
    #[inline(always)]
    fn flow_push(&mut self, value: T) {
        let len = self.len();
        if len == self.capacity() {
            *self = grow(std::mem::take(self));
        }
        // SAFETY: `grow` trả list cùng `len` và còn ít nhất một chỗ trống (hoặc panic, khi đó không tới đây),
        // nên `len < capacity`: ô `len` thuộc vùng đã cấp phát và chưa có giá trị nào cần drop. `set_len`
        // chỉ chạy sau khi ô đó đã được ghi.
        unsafe {
            self.as_mut_ptr().add(len).write(value);
            self.set_len(len + 1);
        }
    }
}

#[cold]
#[inline(never)]
fn grow<T>(mut xs: Vec<T>) -> Vec<T> {
    xs.reserve(1);
    xs
}

/// `list.pop(xs)` — bỏ phần tử cuối tại chỗ và trả nó.
pub fn list_pop<T>(xs: &mut Vec<T>) -> Option<T> {
    xs.pop()
}

/// `list.truncate(xs, count)` — giữ `count` phần tử đầu; `count` âm là `E4005`.
pub fn list_truncate<T>(xs: &mut Vec<T>, count: i64) -> FlowResult<()> {
    let keep = usize::try_from(count).map_err(|_| {
        FlowError::new(
            "E4005",
            format!("list.truncate cần count >= 0, thấy {count}"),
        )
    })?;
    xs.truncate(keep);
    Ok(())
}

/// `list.concat(a, b)` — nối hai list, không sửa list gốc.
pub fn list_concat<T: Clone>(a: &[T], b: &[T]) -> Vec<T> {
    let mut out = Vec::with_capacity(a.len() + b.len());
    out.extend_from_slice(a);
    out.extend_from_slice(b);
    out
}

/// `map.has(m, key)` — có key không, **không** clone giá trị.
pub fn map_has<T, K: std::borrow::Borrow<str> + Ord>(
    map: &std::collections::BTreeMap<K, T>,
    key: &str,
) -> bool {
    map.contains_key(key)
}

/// `map.remove(m, key)` — xoá tại chỗ, trả giá trị cũ.
pub fn map_remove<T, K: std::borrow::Borrow<str> + Ord>(
    map: &mut std::collections::BTreeMap<K, T>,
    key: &str,
) -> Option<T> {
    map.remove(key)
}

#[cfg(test)]
mod collection_tools_tests {
    use super::*;

    #[test]
    fn joins_and_sorts() {
        let parts: Vec<String> = vec!["a".into(), "b".into()];
        assert_eq!(str_join(&parts, "-"), "a-b");
        assert_eq!(list_sort(&[3, 1, 2]), vec![1, 2, 3]);
        assert_eq!(
            list_sort(&["b".to_string(), "a".to_string()]),
            vec!["a", "b"]
        );
    }

    #[test]
    fn push_grows_and_keeps_every_element() {
        let mut xs: Vec<i64> = Vec::new();
        for i in 0..10_000 {
            xs.flow_push(i);
        }
        assert_eq!(xs, (0..10_000).collect::<Vec<i64>>());

        // List đầy đúng `capacity`, phần tử sở hữu bộ nhớ, và đối số đọc chính list đó.
        let mut words = vec!["a".to_string()];
        words.shrink_to_fit();
        for _ in 0..50 {
            words.flow_push(format!("{}{}", words[0], words.len()));
        }
        assert_eq!(words.len(), 51);
        assert_eq!((words[0].as_str(), words[50].as_str()), ("a", "a50"));

        // Kiểu không chiếm chỗ: `capacity` luôn là `usize::MAX`, không bao giờ cấp phát.
        let mut units = Vec::new();
        units.flow_push(());
        units.flow_push(());
        assert_eq!(units.len(), 2);
    }

    #[test]
    fn push_drops_each_element_once() {
        let item = std::rc::Rc::new(());
        let mut xs = Vec::new();
        for _ in 0..100 {
            xs.flow_push(item.clone());
        }
        assert_eq!(std::rc::Rc::strong_count(&item), 101);
        xs.truncate(40);
        assert_eq!(std::rc::Rc::strong_count(&item), 41);
        drop(xs);
        assert_eq!(std::rc::Rc::strong_count(&item), 1);
    }

    #[test]
    fn pop_and_truncate_edit_in_place() {
        let mut xs = vec![1, 2, 3, 4];
        assert_eq!(list_pop(&mut xs), Some(4));
        assert!(list_truncate(&mut xs, 9).is_ok());
        assert_eq!(xs, vec![1, 2, 3]);
        assert!(list_truncate(&mut xs, 1).is_ok());
        assert_eq!(xs, vec![1]);
        let error = list_truncate(&mut xs, -1).err().map(|e| e.code);
        assert_eq!(error.as_deref(), Some("E4005"));
        assert!(list_truncate(&mut xs, 0).is_ok());
        assert_eq!(list_pop(&mut xs), None);
    }

    #[test]
    fn sorts_floats_and_containers_deterministically() {
        assert_eq!(
            list_sort(&[3.0_f64, -1.5, 0.0, 2.5]),
            vec![-1.5, 0.0, 2.5, 3.0]
        );

        let special = list_sort(&[0.0_f64, f64::NAN, -0.0, -1.5, 2.5]);
        assert_eq!(special[0], -1.5);
        assert_eq!(special[1].to_bits(), (-0.0_f64).to_bits());
        assert_eq!(special[2].to_bits(), 0.0_f64.to_bits());
        assert_eq!(special[3], 2.5);
        assert!(special[4].is_nan());

        assert_eq!(
            list_sort(&[Some(2.0_f64), None, Some(-1.0)]),
            vec![None, Some(-1.0), Some(2.0)]
        );

        assert_eq!(
            list_sort(&[crate::FlowString::from("b"), crate::FlowString::from("a")]),
            vec![crate::FlowString::from("a"), crate::FlowString::from("b")]
        );

        let d1 = std::time::Duration::from_millis(200);
        let d2 = std::time::Duration::from_millis(50);
        assert_eq!(list_sort(&[d1, d2]), vec![d2, d1]);

        let mut m1 = std::collections::BTreeMap::new();
        m1.insert(crate::FlowString::from("a"), 2.0_f64);
        let mut m2 = std::collections::BTreeMap::new();
        m2.insert(crate::FlowString::from("a"), 1.0_f64);
        assert_eq!(list_sort(&[m1.clone(), m2.clone()]), vec![m2, m1]);
    }

    #[test]
    fn slice_bounds_are_checked() {
        assert_eq!(list_slice(&[1, 2, 3], 1, 3).expect("slice"), vec![2, 3]);
        assert_eq!(list_slice(&[1], 2, 3).unwrap_err().code, "E4003");
        assert_eq!(list_slice(&[1], 1, 0).unwrap_err().code, "E4003");
    }

    #[test]
    fn concat_and_map_tools() {
        assert_eq!(list_concat(&[1, 2], &[3]), vec![1, 2, 3]);
        let mut map = std::collections::BTreeMap::new();
        map.insert("k".to_string(), 7);
        assert!(map_has(&map, "k"));
        assert_eq!(map_remove(&mut map, "k"), Some(7));
        assert!(!map_has(&map, "k"));
        assert_eq!(map_remove(&mut map, "k"), None);
    }

    #[test]
    fn contains_and_reverse() {
        assert!(list_contains(&[1, 2, 3], &2));
        assert!(!list_contains(&[1, 2, 3], &4));
        assert!(!list_contains::<i64>(&[], &1));
        assert!(list_contains(
            &["a".to_string(), "b".to_string()],
            &"b".to_string()
        ));
        assert!(!list_contains(
            &["a".to_string(), "b".to_string()],
            &"c".to_string()
        ));

        assert_eq!(list_reverse(&[1, 2, 3]), vec![3, 2, 1]);
        assert_eq!(list_reverse::<i64>(&[]), Vec::<i64>::new());
        assert_eq!(
            list_reverse(&["a".to_string(), "b".to_string(), "c".to_string()]),
            vec!["c".to_string(), "b".to_string(), "a".to_string()]
        );
    }
}

#[cfg(test)]
mod str_range_tests {
    use super::*;

    #[test]
    fn upper_lower_unicode_vietnamese() {
        assert_eq!(str_upper("đường phố"), "ĐƯỜNG PHỐ");
        assert_eq!(str_lower("ĐƯỜNG PHỐ"), "đường phố");
        assert_eq!(str_upper(""), "");
        assert_eq!(str_lower(""), "");
    }

    #[test]
    fn starts_and_ends_with() {
        assert!(str_starts_with("Đường phố", "Đường"));
        assert!(!str_starts_with("Đường phố", "đường"));
        assert!(str_starts_with("abc", ""));
        assert!(str_ends_with("Đường phố", "phố"));
        assert!(!str_ends_with("Đường phố", "PHỐ"));
        assert!(str_ends_with("abc", ""));
    }

    #[test]
    fn index_of_counts_unicode_scalars() {
        assert_eq!(str_index_of("Đường", "Đ"), Some(0));
        assert_eq!(str_index_of("Đường", "ờ"), Some(2));
        assert_eq!(str_index_of("Đường", "ng"), Some(3));
        assert_eq!(str_index_of("Đường", ""), Some(0));
        assert_eq!(str_index_of("", ""), Some(0));
        assert_eq!(str_index_of("Đường", "x"), None);
    }

    #[test]
    fn lines_handles_lf_and_crlf() {
        assert_eq!(str_lines("a\nb\r\nc\r\n"), vec!["a", "b", "c"]);
        assert_eq!(str_lines("một\r\nhai\nba"), vec!["một", "hai", "ba"]);
        assert!(str_lines("").is_empty());
        assert_eq!(str_lines("chỉ một dòng"), vec!["chỉ một dòng"]);
    }

    #[test]
    fn repeat_handles_bounds() {
        assert_eq!(str_repeat("ab", 0).expect("repeat 0"), "");
        assert_eq!(str_repeat("", 10).expect("repeat empty"), "");
        assert_eq!(str_repeat("ab", 3).expect("repeat 3"), "ababab");
        assert_eq!(str_repeat("Đ", 3).expect("repeat unicode"), "ĐĐĐ");

        let neg = str_repeat("ab", -1).unwrap_err();
        assert_eq!(neg.code, "E4005");
        assert!(neg.message.contains("str.repeat"), "{}", neg.message);
        assert!(neg.message.contains("-1"), "{}", neg.message);

        let empty_neg = str_repeat("", -2).unwrap_err();
        assert_eq!(empty_neg.code, "E4005");
        assert!(
            empty_neg.message.contains("str.repeat"),
            "{}",
            empty_neg.message
        );

        let over_count = (STR_REPEAT_MAX_BYTES as i64) + 1;
        let over = str_repeat("a", over_count).unwrap_err();
        assert_eq!(over.code, "E4005");
        assert!(over.message.contains("str.repeat"), "{}", over.message);
        let over_text = over_count.to_string();
        assert!(over.message.contains(&over_text), "{}", over.message);

        let overflow = str_repeat("ab", i64::MAX).unwrap_err();
        assert_eq!(overflow.code, "E4005");
        assert!(
            overflow.message.contains("str.repeat"),
            "{}",
            overflow.message
        );
    }

    #[test]
    fn range_empty_and_negative() {
        assert_eq!(list_range(0, 4), vec![0, 1, 2, 3]);
        assert!(list_range(3, 3).is_empty());
        assert!(list_range(5, 2).is_empty());
        assert_eq!(list_range(-3, 2), vec![-3, -2, -1, 0, 1]);
        assert_eq!(list_range(-5, -2), vec![-5, -4, -3]);
        assert!(list_range(-2, -5).is_empty());
    }
}

/// `core.now_ms`: mili-giây từ epoch (UTC). Dùng để đo thời gian, tính `dt` cho vòng lặp game/frame.
///
/// Khác `core.now()` (trả `datetime`): đây là số nguyên, cộng/trừ trực tiếp được.
pub fn now_ms() -> i64 {
    crate::now_millis()
}
