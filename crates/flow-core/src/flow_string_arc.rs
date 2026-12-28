//! `FlowString`: kiểu `string` của Flow. Hằng chuỗi trong mã nguồn trỏ thẳng vào vùng dữ liệu tĩnh của
//! binary (không cấp phát); chuỗi tính lúc chạy nằm sau `Arc` nên clone là O(1). Chuyển đổi với API
//! Rust (`String`/`&str`) nằm ở biên `From`/`Deref`.

use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

#[derive(Clone)]
enum Repr {
    Static(&'static str),
    Shared(Arc<String>),
}

#[derive(Clone)]
pub struct FlowString(Repr);

impl FlowString {
    pub fn new(text: &str) -> Self {
        Self::owned(text.to_string())
    }

    /// Hằng chuỗi: không cấp phát, clone chỉ chép con trỏ.
    pub const fn from_static(text: &'static str) -> Self {
        Self(Repr::Static(text))
    }

    fn owned(text: String) -> Self {
        Self(Repr::Shared(Arc::new(text)))
    }

    pub fn as_str(&self) -> &str {
        match &self.0 {
            Repr::Static(text) => text,
            Repr::Shared(text) => text.as_str(),
        }
    }

    pub fn into_string(self) -> String {
        match self.0 {
            Repr::Static(text) => text.to_string(),
            Repr::Shared(text) => Arc::try_unwrap(text).unwrap_or_else(|shared| (*shared).clone()),
        }
    }

    /// Sửa tại chỗ trên bản riêng: hằng thì chép ra heap, chuỗi đang dùng chung thì tách.
    fn edit(&mut self, change: impl FnOnce(&mut String)) {
        let mut text = match std::mem::replace(&mut self.0, Repr::Static("")) {
            Repr::Static(text) => Arc::new(text.to_string()),
            Repr::Shared(text) => text,
        };
        change(Arc::make_mut(&mut text));
        self.0 = Repr::Shared(text);
    }

    pub fn into_arc(self) -> Arc<str> {
        Arc::from(self.as_str())
    }

    pub fn push_str(&mut self, text: &str) {
        self.edit(|owned| owned.push_str(text));
    }

    pub fn push(&mut self, ch: char) {
        self.edit(|owned| owned.push(ch));
    }
}

impl Default for FlowString {
    fn default() -> Self {
        Self::from_static("")
    }
}

impl Deref for FlowString {
    type Target = str;

    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<str> for FlowString {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Borrow<str> for FlowString {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

// So sánh theo nội dung: `"a"` tĩnh và `"a"` trên heap là một, kể cả khi làm khoá `BTreeMap`/`HashMap`
// (`Borrow<str>` đòi `Eq`/`Ord`/`Hash` trùng với `str`).
impl PartialEq for FlowString {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for FlowString {}

impl PartialOrd for FlowString {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FlowString {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.as_str().cmp(other.as_str())
    }
}

impl std::hash::Hash for FlowString {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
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
    fn from(text: &str) -> Self {
        Self::owned(text.to_string())
    }
}

impl From<char> for FlowString {
    fn from(ch: char) -> Self {
        Self::owned(ch.to_string())
    }
}

impl From<String> for FlowString {
    fn from(text: String) -> Self {
        Self::owned(text)
    }
}

impl From<&String> for FlowString {
    fn from(text: &String) -> Self {
        Self::owned(text.clone())
    }
}

impl From<Arc<str>> for FlowString {
    fn from(text: Arc<str>) -> Self {
        Self::owned(text.to_string())
    }
}

impl From<FlowString> for String {
    fn from(text: FlowString) -> Self {
        text.into_string()
    }
}

impl FromIterator<char> for FlowString {
    fn from_iter<I: IntoIterator<Item = char>>(iter: I) -> Self {
        Self::owned(iter.into_iter().collect::<String>())
    }
}

impl<'a> FromIterator<&'a str> for FlowString {
    fn from_iter<I: IntoIterator<Item = &'a str>>(iter: I) -> Self {
        Self::owned(iter.into_iter().collect::<String>())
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
        Self::owned(text.into_owned())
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
    fn cheap_clone_shares_storage_and_behaves_like_string() {
        let text = FlowString::from("xin chào");
        let copy = text.clone();
        assert_eq!(text.as_str().as_ptr(), copy.as_str().as_ptr());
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
}
