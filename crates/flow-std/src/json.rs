//! `json` — cây JSON bất biến. Chữ ký khớp `registry/json.toml`.
//!
//! `JsonValue` là `serde_json::Value`; map mặc định của serde_json là `BTreeMap`
//! nên key luôn theo thứ tự tăng dần — đúng yêu cầu của `json.stringify`.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::marker::PhantomData;

use flow_core::{FlowError, FlowResult, FlowString};
use serde::de::{DeserializeSeed, Error as _, SeqAccess, Visitor};
use serde_json::Value;

/// Hai trait mà code sinh ra cần nêu tên trong [`read_record`](crate::read_record).
pub use serde::de::{Deserializer, MapAccess};

pub type JsonValue = Value;

pub fn parse(text: &str) -> FlowResult<JsonValue> {
    serde_json::from_str(text).map_err(|e| FlowError::new("E4005", format!("json.parse: {e}")))
}

/// `a.b[0].c` — tách theo `.`, mỗi đoạn có thể kèm `[i]`; thiếu nhánh → none.
pub fn get_at(value: &JsonValue, path: &str) -> Option<JsonValue> {
    let mut current = value;
    for segment in path.split('.') {
        let (name, mut rest) = match segment.find('[') {
            Some(at) => (&segment[..at], &segment[at..]),
            None => (segment, ""),
        };
        if !name.is_empty() {
            current = current.get(name)?;
        }
        while !rest.is_empty() {
            let after = rest.strip_prefix('[')?;
            let close = after.find(']')?;
            let index: usize = after[..close].parse().ok()?;
            current = current.get(index)?;
            rest = &after[close + 1..];
        }
    }
    Some(current.clone())
}

/// `json.stringify` — giá trị Flow ghi được thành JSON compact. Record và enum không dữ liệu do codegen sinh
/// `impl`; khoá của record theo thứ tự khai báo, khoá của map theo thứ tự tăng dần.
pub trait ToJson {
    fn write_json(&self, out: &mut String);

    fn to_json(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out);
        out
    }
}

pub fn stringify<T: ToJson + ?Sized>(value: &T) -> String {
    value.to_json()
}

/// Chuỗi JSON có ngoặc kép. Phần lớn chuỗi không có ký tự cần escape nên chép thẳng.
pub fn write_text(out: &mut String, text: &str) {
    if text
        .bytes()
        .any(|byte| byte < 0x20 || byte == b'"' || byte == b'\\')
    {
        out.push_str(&serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string()));
        return;
    }
    out.push('"');
    out.push_str(text);
    out.push('"');
}

/// Object JSON của một record: tên khoá và giá trị theo thứ tự khai báo (gọi từ `impl` do codegen sinh).
pub fn write_record(out: &mut String, fields: &[(&str, &dyn ToJson)]) {
    out.push('{');
    for (index, (name, value)) in fields.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        write_text(out, name);
        out.push(':');
        value.write_json(out);
    }
    out.push('}');
}

fn write_display(out: &mut String, value: impl std::fmt::Display) {
    use std::fmt::Write;
    // Ghi vào `String` không bao giờ lỗi.
    let _ = write!(out, "{value}");
}

/// Tham số `borrow` trong Flow là tham chiếu ở Rust sinh ra.
impl<T: ToJson + ?Sized> ToJson for &T {
    fn write_json(&self, out: &mut String) {
        (**self).write_json(out);
    }
}

impl ToJson for JsonValue {
    fn write_json(&self, out: &mut String) {
        write_display(out, self);
    }
}

impl ToJson for str {
    fn write_json(&self, out: &mut String) {
        write_text(out, self);
    }
}

impl ToJson for String {
    fn write_json(&self, out: &mut String) {
        write_text(out, self);
    }
}

impl ToJson for FlowString {
    fn write_json(&self, out: &mut String) {
        write_text(out, self.as_str());
    }
}

impl ToJson for i64 {
    fn write_json(&self, out: &mut String) {
        write_display(out, self);
    }
}

impl ToJson for bool {
    fn write_json(&self, out: &mut String) {
        out.push_str(if *self { "true" } else { "false" });
    }
}

impl ToJson for f64 {
    fn write_json(&self, out: &mut String) {
        // JSON không có NaN/Infinity: in thành null thay vì bịa số.
        match serde_json::Number::from_f64(*self) {
            Some(number) => write_display(out, number),
            None => out.push_str("null"),
        }
    }
}

/// `none` là `null`.
impl<T: ToJson> ToJson for Option<T> {
    fn write_json(&self, out: &mut String) {
        match self {
            Some(value) => value.write_json(out),
            None => out.push_str("null"),
        }
    }
}

impl<T: ToJson> ToJson for Vec<T> {
    fn write_json(&self, out: &mut String) {
        out.push('[');
        for (index, item) in self.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            item.write_json(out);
        }
        out.push(']');
    }
}

fn write_map<'a, T: ToJson + 'a>(
    out: &mut String,
    entries: impl Iterator<Item = (&'a str, &'a T)>,
) {
    out.push('{');
    for (index, (key, value)) in entries.enumerate() {
        if index > 0 {
            out.push(',');
        }
        write_text(out, key);
        out.push(':');
        value.write_json(out);
    }
    out.push('}');
}

impl<T: ToJson> ToJson for BTreeMap<String, T> {
    fn write_json(&self, out: &mut String) {
        write_map(out, self.iter().map(|(key, value)| (key.as_str(), value)));
    }
}

impl<T: ToJson> ToJson for BTreeMap<FlowString, T> {
    fn write_json(&self, out: &mut String) {
        write_map(out, self.iter().map(|(key, value)| (key.as_str(), value)));
    }
}

/// Chỗ sai kiểu khi đọc JSON vào kiểu Flow: `path` dạng `items[2].gia` tính từ gốc (rỗng = chính gốc).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError {
    path: String,
    message: String,
}

impl DecodeError {
    fn new(message: String) -> Self {
        DecodeError {
            path: String::new(),
            message,
        }
    }

    fn wrong_type(want: &str, value: &JsonValue) -> Self {
        Self::new(format!("cần {want}, thấy {}", kind_of(value)))
    }

    /// Lỗi của phần tử con, nhìn từ cha: `gia` + `items[2]` → `items[2].gia`.
    fn under(mut self, step: &str) -> Self {
        if self.path.is_empty() || self.path.starts_with('[') {
            self.path.insert_str(0, step);
        } else {
            self.path = format!("{step}.{}", self.path);
        }
        self
    }

    fn into_flow(self, operation: &str) -> FlowError {
        FlowError::new("E4005", format!("{operation}: {self}"))
    }
}

/// Chỉ nêu đường dẫn và loại giá trị, không chép dữ liệu nhận được.
impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.path.is_empty() {
            f.write_str(&self.message)
        } else {
            write!(f, "{}: {}", self.path, self.message)
        }
    }
}

/// `json.decode` — đọc JSON vào kiểu Flow, chặt: không tự đổi `"5"` thành `5`. Record và enum không dữ liệu
/// do codegen sinh `impl`.
pub trait FromJson: Sized {
    fn from_json(value: &JsonValue) -> Result<Self, DecodeError>;

    /// Đọc thẳng từ text, không dựng cây `JsonValue`. Hai luật bắt buộc: nhận được thì giá trị phải giống hệt
    /// `from_json`; không chắc thì trả lỗi, [`from_text`] sẽ đọc lại qua cây. Nội dung lỗi ở đây không ai thấy.
    fn read_json<'de, D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        let value: Value = serde::Deserialize::deserialize(source)?;
        Self::from_json(&value).map_err(D::Error::custom)
    }

    /// Giá trị khi khoá không có trong object; chỉ `option` có.
    fn missing() -> Option<Self> {
        None
    }
}

impl FromJson for JsonValue {
    fn from_json(value: &JsonValue) -> Result<Self, DecodeError> {
        Ok(value.clone())
    }

    fn read_json<'de, D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        serde::Deserialize::deserialize(source)
    }
}

impl FromJson for FlowString {
    fn from_json(value: &JsonValue) -> Result<Self, DecodeError> {
        match value {
            Value::String(text) => Ok(FlowString::from(text.as_str())),
            other => Err(DecodeError::wrong_type("string", other)),
        }
    }

    fn read_json<'de, D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        source.deserialize_str(TextReader)
    }
}

impl FromJson for i64 {
    fn from_json(value: &JsonValue) -> Result<Self, DecodeError> {
        match value {
            Value::Number(number) => number.as_i64().ok_or_else(|| {
                DecodeError::new("cần int, thấy số có phần lẻ hoặc ngoài 64 bit".to_string())
            }),
            other => Err(DecodeError::wrong_type("int", other)),
        }
    }

    fn read_json<'de, D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        source.deserialize_i64(IntReader)
    }
}

impl FromJson for f64 {
    fn from_json(value: &JsonValue) -> Result<Self, DecodeError> {
        value
            .as_f64()
            .ok_or_else(|| DecodeError::wrong_type("float", value))
    }

    fn read_json<'de, D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        source.deserialize_f64(FloatReader)
    }
}

impl FromJson for bool {
    fn from_json(value: &JsonValue) -> Result<Self, DecodeError> {
        value
            .as_bool()
            .ok_or_else(|| DecodeError::wrong_type("bool", value))
    }

    fn read_json<'de, D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        serde::Deserialize::deserialize(source)
    }
}

/// `null` và khoá thiếu đều là `none`.
impl<T: FromJson> FromJson for Option<T> {
    fn from_json(value: &JsonValue) -> Result<Self, DecodeError> {
        if value.is_null() {
            return Ok(None);
        }
        T::from_json(value).map(Some)
    }

    fn read_json<'de, D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        source.deserialize_option(OptionReader(PhantomData))
    }

    fn missing() -> Option<Self> {
        Some(None)
    }
}

impl<T: FromJson> FromJson for Vec<T> {
    fn from_json(value: &JsonValue) -> Result<Self, DecodeError> {
        let Value::Array(items) = value else {
            return Err(DecodeError::wrong_type("array", value));
        };
        items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                T::from_json(item).map_err(|error| error.under(&format!("[{index}]")))
            })
            .collect()
    }

    fn read_json<'de, D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        source.deserialize_seq(ListReader(PhantomData))
    }
}

impl<T: FromJson> FromJson for BTreeMap<FlowString, T> {
    fn from_json(value: &JsonValue) -> Result<Self, DecodeError> {
        let Value::Object(entries) = value else {
            return Err(DecodeError::wrong_type("object", value));
        };
        entries
            .iter()
            .map(|(key, item)| match T::from_json(item) {
                Ok(item) => Ok((FlowString::from(key.as_str()), item)),
                Err(error) => Err(error.under(key)),
            })
            .collect()
    }

    fn read_json<'de, D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        source.deserialize_map(MapReader(PhantomData))
    }
}

/// Object nguồn của một record (gọi từ `impl` do codegen sinh). Khoá thừa bị bỏ qua.
pub struct Fields<'a>(&'a serde_json::Map<String, Value>);

pub fn fields(value: &JsonValue) -> Result<Fields<'_>, DecodeError> {
    match value {
        Value::Object(entries) => Ok(Fields(entries)),
        other => Err(DecodeError::wrong_type("object", other)),
    }
}

impl Fields<'_> {
    pub fn get<T: FromJson>(&self, name: &str) -> Result<T, DecodeError> {
        match self.0.get(name) {
            Some(value) => T::from_json(value).map_err(|error| error.under(name)),
            None => T::missing()
                .ok_or_else(|| DecodeError::new("thiếu trường bắt buộc".to_string()).under(name)),
        }
    }
}

/// Vị trí của tên variant trong `names` (gọi từ `impl` do codegen sinh cho enum không dữ liệu).
pub fn variant(value: &JsonValue, names: &[&str]) -> Result<usize, DecodeError> {
    let Value::String(text) = value else {
        return Err(DecodeError::wrong_type("string", value));
    };
    names
        .iter()
        .position(|name| name == text)
        .ok_or_else(|| DecodeError::new(format!("giá trị phải là một trong {}", names.join(", "))))
}

// ---------------------------------------------------------------- đọc thẳng từ text

/// Đọc thẳng `text` vào kiểu đích. `None` khi có bất cứ gì không ổn: người gọi đọc lại qua cây `JsonValue`, chỗ
/// duy nhất quyết định nhận hay từ chối và viết thông báo lỗi.
pub(crate) fn from_text<T: FromJson>(text: &str) -> Option<T> {
    let mut source = serde_json::Deserializer::from_str(text);
    let value = T::read_json(&mut source).ok()?;
    source.end().ok()?;
    Some(value)
}

/// Bộ đọc giá trị kế tiếp của object/array vào kiểu `T`.
struct Slot<T>(PhantomData<T>);

impl<'de, T: FromJson> DeserializeSeed<'de> for Slot<T> {
    type Value = T;

    fn deserialize<D: Deserializer<'de>>(self, source: D) -> Result<T, D::Error> {
        T::read_json(source)
    }
}

struct TextReader;

impl Visitor<'_> for TextReader {
    type Value = FlowString;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("string")
    }

    fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<FlowString, E> {
        Ok(FlowString::from(text))
    }
}

struct IntReader;

impl Visitor<'_> for IntReader {
    type Value = i64;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("int")
    }

    fn visit_i64<E: serde::de::Error>(self, number: i64) -> Result<i64, E> {
        Ok(number)
    }

    fn visit_u64<E: serde::de::Error>(self, number: u64) -> Result<i64, E> {
        i64::try_from(number).map_err(E::custom)
    }
}

struct FloatReader;

impl Visitor<'_> for FloatReader {
    type Value = f64;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("float")
    }

    fn visit_f64<E: serde::de::Error>(self, number: f64) -> Result<f64, E> {
        Ok(number)
    }

    fn visit_i64<E: serde::de::Error>(self, number: i64) -> Result<f64, E> {
        Ok(number as f64)
    }

    fn visit_u64<E: serde::de::Error>(self, number: u64) -> Result<f64, E> {
        Ok(number as f64)
    }
}

struct OptionReader<T>(PhantomData<T>);

impl<'de, T: FromJson> Visitor<'de> for OptionReader<T> {
    type Value = Option<T>;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("option")
    }

    fn visit_none<E: serde::de::Error>(self) -> Result<Option<T>, E> {
        Ok(None)
    }

    fn visit_some<D: Deserializer<'de>>(self, source: D) -> Result<Option<T>, D::Error> {
        T::read_json(source).map(Some)
    }
}

struct ListReader<T>(PhantomData<T>);

impl<'de, T: FromJson> Visitor<'de> for ListReader<T> {
    type Value = Vec<T>;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("array")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Vec<T>, A::Error> {
        let mut out = Vec::new();
        while let Some(item) = items.next_element_seed(Slot(PhantomData))? {
            out.push(item);
        }
        Ok(out)
    }
}

struct MapReader<T>(PhantomData<T>);

impl<'de, T: FromJson> Visitor<'de> for MapReader<T> {
    type Value = BTreeMap<FlowString, T>;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Self::Value, A::Error> {
        let mut out = BTreeMap::new();
        // Khoá lặp: giá trị sau thắng, như cây `JsonValue`.
        while let Some(key) = entries.next_key_seed(Slot::<FlowString>(PhantomData))? {
            out.insert(key, entries.next_value_seed(Slot(PhantomData))?);
        }
        Ok(out)
    }
}

/// Tên khoá trong object; mượn thẳng từ text khi không có escape.
struct KeyReader;

impl<'de> DeserializeSeed<'de> for KeyReader {
    type Value = Cow<'de, str>;

    fn deserialize<D: Deserializer<'de>>(self, source: D) -> Result<Self::Value, D::Error> {
        source.deserialize_str(self)
    }
}

impl<'de> Visitor<'de> for KeyReader {
    type Value = Cow<'de, str>;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("khoá")
    }

    fn visit_borrowed_str<E: serde::de::Error>(self, key: &'de str) -> Result<Self::Value, E> {
        Ok(Cow::Borrowed(key))
    }

    fn visit_str<E: serde::de::Error>(self, key: &str) -> Result<Self::Value, E> {
        Ok(Cow::Owned(key.to_string()))
    }
}

/// Bỏ qua một giá trị nhưng vẫn kiểm như khi dựng cây: số ngoài tầm, escape sai và lồng quá sâu đều là lỗi
/// (`serde::de::IgnoredAny` cho qua những thứ đó).
struct Skip;

impl<'de> DeserializeSeed<'de> for Skip {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, source: D) -> Result<(), D::Error> {
        source.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Skip {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("giá trị JSON")
    }

    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }

    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }

    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }

    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }

    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }

    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<(), A::Error> {
        while items.next_element_seed(Skip)?.is_some() {}
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<(), A::Error> {
        while entries.next_key_seed(KeyReader)?.is_some() {
            entries.next_value_seed(Skip)?;
        }
        Ok(())
    }
}

/// Một object đang đọc dở: các hàm mà [`read_record`](crate::read_record) cần, để macro ngắn và code sinh ra
/// không nhắc tới `serde`.
pub struct Entries<A>(A);

impl<'de, A: MapAccess<'de>> Entries<A> {
    pub fn key(&mut self) -> Result<Option<Cow<'de, str>>, A::Error> {
        self.0.next_key_seed(KeyReader)
    }

    pub fn value<T: FromJson>(&mut self) -> Result<Option<T>, A::Error> {
        self.0.next_value_seed(Slot(PhantomData)).map(Some)
    }

    pub fn skip(&mut self) -> Result<(), A::Error> {
        self.0.next_value_seed(Skip)
    }

    /// Giá trị của một trường khi object đã hết; khoá không có thì theo [`FromJson::missing`].
    pub fn need<T: FromJson>(&self, found: Option<T>) -> Result<T, A::Error> {
        found
            .or_else(T::missing)
            .ok_or_else(|| A::Error::custom("thiếu trường bắt buộc"))
    }
}

/// Record đọc được từng trường một; `impl` do [`read_record`](crate::read_record) sinh.
pub trait ReadRecord: Sized {
    fn read_entries<'de, A: MapAccess<'de>>(entries: Entries<A>) -> Result<Self, A::Error>;
}

struct RecordReader<T>(PhantomData<T>);

impl<'de, T: ReadRecord> Visitor<'de> for RecordReader<T> {
    type Value = T;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("object")
    }

    fn visit_map<A: MapAccess<'de>>(self, entries: A) -> Result<T, A::Error> {
        T::read_entries(Entries(entries))
    }
}

/// `FromJson::read_json` của một record.
pub fn read_fields<'de, T: ReadRecord, D: Deserializer<'de>>(source: D) -> Result<T, D::Error> {
    source.deserialize_map(RecordReader(PhantomData))
}

/// `variant` cho đường đọc thẳng.
pub fn read_variant<'de, D: Deserializer<'de>>(
    source: D,
    names: &[&str],
) -> Result<usize, D::Error> {
    let text = KeyReader.deserialize(source)?;
    names
        .iter()
        .position(|name| *name == text)
        .ok_or_else(|| D::Error::custom("tên variant lạ"))
}

/// `ReadRecord` của một record (gọi từ code sinh ra): mỗi khoá ứng với đúng một trường.
#[macro_export]
macro_rules! read_record {
    // Tên tham số kiểu không được trùng tên record của người dùng (`record A`).
    ($name:ident { $($key:literal => $field:ident),* $(,)? }) => {
        impl $crate::json::ReadRecord for $name {
            fn read_entries<'de, __FlowMap: $crate::json::MapAccess<'de>>(
                mut entries: $crate::json::Entries<__FlowMap>,
            ) -> Result<Self, __FlowMap::Error> {
                $(let mut $field = None;)*
                while let Some(key) = entries.key()? {
                    match &*key {
                        $($key => $field = entries.value()?,)*
                        _ => entries.skip()?,
                    }
                }
                Ok($name { $($field: entries.need($field)?),* })
            }
        }
    };
}

/// Nguồn của `json.decode`: chuỗi JSON, hoặc cây `JsonValue` đã parse.
pub trait JsonSource {
    fn read<T: FromJson>(&self) -> FlowResult<T>;
}

impl JsonSource for JsonValue {
    fn read<T: FromJson>(&self) -> FlowResult<T> {
        T::from_json(self).map_err(|error| error.into_flow("json.decode"))
    }
}

impl JsonSource for str {
    fn read<T: FromJson>(&self) -> FlowResult<T> {
        if let Some(value) = from_text(self) {
            return Ok(value);
        }
        // Sai chỗ nào đó: đọc lại qua cây để có đúng thông báo (đường dẫn trường, loại giá trị).
        let value: JsonValue = serde_json::from_str(self)
            .map_err(|e| FlowError::new("E4005", format!("json.decode: {e}")))?;
        value.read()
    }
}

impl JsonSource for FlowString {
    fn read<T: FromJson>(&self) -> FlowResult<T> {
        self.as_str().read()
    }
}

impl<S: JsonSource + ?Sized> JsonSource for &S {
    fn read<T: FromJson>(&self) -> FlowResult<T> {
        (**self).read()
    }
}

/// `json.decode` — kiểu đích lấy từ chỗ nhận giá trị.
pub fn decode<T: FromJson, S: JsonSource + ?Sized>(source: &S) -> FlowResult<T> {
    source.read()
}

/// `str(json)`: string lấy nguyên nội dung, còn lại in JSON compact.
pub fn to_str(value: &JsonValue) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// `int(json)`: số (cắt phần lẻ như `int(float)`), hoặc string parse được.
pub fn to_int(value: &JsonValue) -> FlowResult<i64> {
    match value {
        Value::Number(number) => match number.as_i64() {
            Some(n) => Ok(n),
            None => number
                .as_f64()
                .map(|f| f as i64)
                .ok_or_else(|| mismatch("int", value)),
        },
        Value::String(text) => flow_core::to_int(text),
        _ => Err(mismatch("int", value)),
    }
}

/// `float(json)`: số, hoặc string parse được.
pub fn to_float(value: &JsonValue) -> FlowResult<f64> {
    match value {
        Value::Number(number) => number.as_f64().ok_or_else(|| mismatch("float", value)),
        Value::String(text) => flow_core::to_float(text),
        _ => Err(mismatch("float", value)),
    }
}

/// `bool(json)`: bool, hoặc string "true"/"false" (như `bool(string)`).
pub fn to_bool(value: &JsonValue) -> FlowResult<bool> {
    match value {
        Value::Bool(flag) => Ok(*flag),
        Value::String(text) => flow_core::to_bool(text),
        _ => Err(mismatch("bool", value)),
    }
}

fn mismatch(want: &str, value: &JsonValue) -> FlowError {
    FlowError::new(
        "E4005",
        format!("json: cần {want}, thấy {}", kind_of(value)),
    )
}

fn kind_of(value: &JsonValue) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// Một bước trong path của `json.set`/`json.get_at`: khoá object hoặc index array.
enum Step {
    Key(String),
    Index(usize),
}

/// Số bước tối đa của path `json.set` (chặn đệ quy `set_at` quá sâu, specs/robustness.md).
const MAX_PATH_STEPS: usize = 128;

/// Tách `a.b[0].c` thành các bước; path sai cú pháp ⇒ `E4003`.
fn parse_steps(path: &str) -> FlowResult<Vec<Step>> {
    let mut steps = Vec::new();
    for segment in path.split('.') {
        let (name, mut rest) = match segment.find('[') {
            Some(at) => (&segment[..at], &segment[at..]),
            None => (segment, ""),
        };
        if !name.is_empty() {
            steps.push(Step::Key(name.to_string()));
        }
        while !rest.is_empty() {
            let Some(after) = rest.strip_prefix('[') else {
                return Err(FlowError::new(
                    "E4003",
                    format!("json: path không hợp lệ trong {path:?}"),
                ));
            };
            let Some(close) = after.find(']') else {
                return Err(FlowError::new(
                    "E4003",
                    format!("json: path thiếu ']' trong {path:?}"),
                ));
            };
            let index: usize = after[..close].parse().map_err(|_| {
                FlowError::new("E4003", format!("json: index không hợp lệ trong {path:?}"))
            })?;
            steps.push(Step::Index(index));
            rest = &after[close + 1..];
        }
    }
    Ok(steps)
}

/// `json.set(value, path, new_value)` — trả **cây mới**, không sửa cây gốc.
///
/// Tạo object trung gian khi thiếu; array phải tồn tại và index trong biên; đi qua kiểu
/// không phải object/array ở giữa đường ⇒ `E4003`.
pub fn set(value: &JsonValue, path: &str, new_value: JsonValue) -> FlowResult<JsonValue> {
    let steps = parse_steps(path)?;
    if steps.len() > MAX_PATH_STEPS {
        return Err(FlowError::new(
            "E4003",
            format!(
                "json: path quá sâu ({} bước, tối đa {MAX_PATH_STEPS})",
                steps.len()
            ),
        ));
    }
    if steps.is_empty() {
        return Ok(new_value);
    }
    set_at(value, &steps, new_value)
}

fn set_at(current: &JsonValue, steps: &[Step], new_value: JsonValue) -> FlowResult<JsonValue> {
    let Some((first, rest)) = steps.split_first() else {
        return Ok(new_value);
    };
    match first {
        Step::Key(key) => {
            let map = match current {
                Value::Object(map) => Some(map),
                Value::Null => None,
                other => {
                    return Err(FlowError::new(
                        "E4003",
                        format!(
                            "json.set: không đi qua được object ở '{key}' (gặp {})",
                            kind_of(other)
                        ),
                    ))
                }
            };
            let child = map.and_then(|m| m.get(key)).unwrap_or(&Value::Null);
            let updated = set_at(child, rest, new_value)?;
            let mut object = serde_json::Map::new();
            if let Some(map) = map {
                for (k, v) in map {
                    if k != key {
                        object.insert(k.clone(), v.clone());
                    }
                }
            }
            object.insert(key.clone(), updated);
            Ok(Value::Object(object))
        }
        Step::Index(index) => {
            let Value::Array(items) = current else {
                return Err(FlowError::new(
                    "E4003",
                    format!(
                        "json.set: không đi qua được array ở [{index}] (gặp {})",
                        kind_of(current)
                    ),
                ));
            };
            let Some(child) = items.get(*index) else {
                return Err(FlowError::new(
                    "E4003",
                    format!(
                        "json.set: index {index} ngoài biên (array dài {})",
                        items.len()
                    ),
                ));
            };
            let updated = set_at(child, rest, new_value)?;
            let mut out = Vec::with_capacity(items.len());
            out.extend_from_slice(&items[..*index]);
            out.push(updated);
            out.extend_from_slice(&items[*index + 1..]);
            Ok(Value::Array(out))
        }
    }
}

#[cfg(test)]
mod set_tests {
    use super::*;

    #[test]
    fn sets_nested_value_and_keeps_original() {
        let original: JsonValue = parse("{\"a\":{\"b\":1}}").expect("parse");
        let updated = set(&original, "a.b", Value::from(2)).expect("set");
        assert_eq!(updated["a"]["b"], Value::from(2));
        assert_eq!(original["a"]["b"], Value::from(1), "cây gốc không đổi");
    }

    #[test]
    fn creates_missing_objects() {
        let original: JsonValue = parse("{}").expect("parse");
        let updated = set(&original, "x.y.z", Value::from("v")).expect("set");
        assert_eq!(updated["x"]["y"]["z"], Value::from("v"));
    }

    #[test]
    fn array_index_must_be_in_range() {
        let original: JsonValue = parse("{\"xs\":[1,2]}").expect("parse");
        assert_eq!(
            set(&original, "xs[1]", Value::from(9)).expect("set")["xs"][1],
            Value::from(9)
        );
        assert_eq!(
            set(&original, "xs[5]", Value::from(9)).unwrap_err().code,
            "E4003"
        );
    }

    #[test]
    fn refuses_to_walk_through_scalar() {
        let original: JsonValue = parse("{\"a\":1}").expect("parse");
        assert_eq!(
            set(&original, "a.b", Value::from(2)).unwrap_err().code,
            "E4003"
        );
    }

    #[test]
    fn path_depth_is_capped() {
        let original: JsonValue = parse("{}").expect("parse");
        let shallow = vec!["a"; 100].join(".");
        assert!(set(&original, &shallow, Value::from(1)).is_ok());
        let deep = vec!["a"; 200].join(".");
        assert_eq!(
            set(&original, &deep, Value::from(1)).unwrap_err().code,
            "E4003"
        );
    }

    #[test]
    fn set_error_reports_kind_without_leaking_value() {
        let secret: JsonValue = parse(r#"{"tok":"canary-secret"}"#).expect("parse");
        let err = set(&secret, "tok.x", Value::from(1)).unwrap_err();
        assert_eq!(err.code, "E4003");
        assert!(err.message.contains("string"), "{}", err.message);
        assert!(!err.message.contains("canary-secret"), "{}", err.message);

        let obj: JsonValue = parse(r#"{"a":{"b":1}}"#).expect("parse");
        let err = set(&obj, "a[0]", Value::from(2)).unwrap_err();
        assert_eq!(err.code, "E4003");
        assert!(err.message.contains("object"), "{}", err.message);
        assert!(!err.message.contains("\"b\""), "{}", err.message);
    }

    #[test]
    fn malformed_bracket_paths_are_rejected() {
        let doc: JsonValue = parse(r#"{"a":[[10,20],[30,40]]}"#).expect("parse");
        assert_eq!(get_at(&doc, "a[0][1]"), Some(Value::from(20)));
        assert_eq!(get_at(&doc, "a[0]x1]"), None);
        assert_eq!(get_at(&doc, "a[0]foo"), None);

        assert_eq!(
            set(&doc, "a[0]x1]", Value::from(9)).unwrap_err().code,
            "E4003"
        );
        assert_eq!(
            set(&doc, "a[0]foo", Value::from(9)).unwrap_err().code,
            "E4003"
        );
    }

    #[test]
    fn set_preserves_siblings_at_array_and_object_bounds() {
        let doc: JsonValue = parse(r#"{"keep":1,"arr":[10,20,30]}"#).expect("parse");
        let first = set(&doc, "arr[0]", Value::from(99)).expect("first");
        assert_eq!(first["keep"], Value::from(1));
        assert_eq!(first["arr"], parse("[99,20,30]").expect("parse"));

        let last = set(&doc, "arr[2]", Value::from(88)).expect("last");
        assert_eq!(last["arr"], parse("[10,20,88]").expect("parse"));
        assert_eq!(doc["arr"], parse("[10,20,30]").expect("parse"));
    }
}

#[cfg(test)]
mod decode_tests {
    use super::*;

    type Rows = Vec<BTreeMap<FlowString, i64>>;

    fn message<T: FromJson + std::fmt::Debug>(text: &str) -> String {
        decode::<T, str>(text).expect_err("phải lỗi").message
    }

    #[test]
    fn error_names_the_path() {
        assert_eq!(
            message::<Rows>("[{\"a\":1},{\"b\":\"x\"}]"),
            "json.decode: [1].b: cần int, thấy string"
        );
        assert_eq!(
            message::<BTreeMap<FlowString, Vec<bool>>>("{\"k\":[true,0]}"),
            "json.decode: k[1]: cần bool, thấy number"
        );
    }

    #[test]
    fn numbers_are_strict() {
        assert_eq!(decode::<f64, str>("2").expect("float"), 2.0);
        assert_eq!(decode::<i64, str>("-7").expect("int"), -7);
        assert!(message::<i64>("1.5").contains("phần lẻ"));
        assert!(message::<i64>("9223372036854775808").contains("64 bit"));
        assert!(message::<i64>("\"5\"").contains("thấy string"));
    }

    #[test]
    fn option_accepts_null_and_missing() {
        let source: JsonValue = parse("{\"a\":null}").expect("parse");
        let entries = fields(&source).expect("object");
        assert_eq!(entries.get::<Option<i64>>("a"), Ok(None));
        assert_eq!(entries.get::<Option<i64>>("b"), Ok(None));
        assert_eq!(
            entries.get::<i64>("b").unwrap_err().to_string(),
            "b: thiếu trường bắt buộc"
        );
    }

    #[test]
    fn text_escapes_like_serde() {
        for text in ["", "abc", "Nguyễn", "a\"b", "a\\b", "a\nb\u{1}", "\u{7f}"] {
            assert_eq!(
                stringify(text),
                serde_json::to_string(text).expect("serde"),
                "{text:?}"
            );
        }
    }
}

#[cfg(test)]
mod direct_tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq)]
    struct Line {
        id: i64,
        price: f64,
        note: Option<FlowString>,
        kind: usize,
        parts: Vec<Line>,
        tags: BTreeMap<FlowString, bool>,
        raw: Option<JsonValue>,
    }

    struct Kind(usize);

    const KINDS: [&str; 2] = ["moi", "cu"];

    impl FromJson for Kind {
        fn from_json(value: &JsonValue) -> Result<Self, DecodeError> {
            variant(value, &KINDS).map(Kind)
        }

        fn read_json<'de, D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
            read_variant(source, &KINDS).map(Kind)
        }
    }

    /// Như code sinh ra, chỉ khác là enum nằm trong `Kind` để test khỏi khai thêm kiểu.
    struct Wire {
        id: i64,
        price: f64,
        note: Option<FlowString>,
        kind: Kind,
        parts: Vec<Line>,
        tags: BTreeMap<FlowString, bool>,
        raw: Option<JsonValue>,
    }

    impl FromJson for Wire {
        fn from_json(value: &JsonValue) -> Result<Self, DecodeError> {
            let fields = fields(value)?;
            Ok(Wire {
                id: fields.get("id")?,
                price: fields.get("price")?,
                note: fields.get("note")?,
                kind: fields.get("kind")?,
                parts: fields.get("parts")?,
                tags: fields.get("tags")?,
                raw: fields.get("raw")?,
            })
        }

        fn read_json<'de, D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
            read_fields(source)
        }
    }

    crate::read_record!(Wire { "id" => id, "price" => price, "note" => note, "kind" => kind,
            "parts" => parts, "tags" => tags, "raw" => raw });

    impl From<Wire> for Line {
        fn from(wire: Wire) -> Line {
            Line {
                id: wire.id,
                price: wire.price,
                note: wire.note,
                kind: wire.kind.0,
                parts: wire.parts,
                tags: wire.tags,
                raw: wire.raw,
            }
        }
    }

    impl FromJson for Line {
        fn from_json(value: &JsonValue) -> Result<Self, DecodeError> {
            Wire::from_json(value).map(Line::from)
        }

        fn read_json<'de, D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
            Wire::read_json(source).map(Line::from)
        }
    }

    fn by_tree<T: FromJson>(text: &str) -> Option<T> {
        T::from_json(&parse(text).ok()?).ok()
    }

    /// Đường thẳng nhận thì phải đúng bằng đường qua cây.
    fn agrees<T: FromJson + PartialEq + std::fmt::Debug>(text: &str) -> bool {
        let direct = from_text::<T>(text);
        if direct.is_some() {
            assert_eq!(direct, by_tree::<T>(text), "{text}");
        }
        direct.is_some()
    }

    const FULL: &str = r#"{"id": 1, "price": 2, "note": "a\n\u00e9", "kind": "cu", "parts": [
        {"id": -7, "price": 1.5e3, "note": null, "kind": "moi", "parts": [], "tags": {}, "raw": [1, {"b": null}]}],
        "tags": {"x": true, "a\u0062": false}, "raw": null}"#;

    #[test]
    fn valid_text_takes_the_direct_path() {
        let small = r#"{"id":1,"price":0,"kind":"moi","parts":[],"tags":{}"#;
        for tail in [
            "}",
            r#","la":[1,2.5,"x",{"y":[null,true]}],"nua":{}}"#,
            r#","id":2,"tags":{"k":true},"tags":{"k":false,"k":true}}"#,
            r#","\u0069d":9}"#,
        ] {
            assert!(agrees::<Line>(&format!("{small}{tail}")), "{tail}");
        }
        assert!(agrees::<Line>(FULL));
        assert!(agrees::<Vec<Option<i64>>>("[1,null,9223372036854775807]"));
        assert!(agrees::<Vec<f64>>(
            "[1,-1,18446744073709551615,1e300,0.1,-0]"
        ));
        assert!(agrees::<JsonValue>(FULL));
    }

    #[test]
    fn whatever_the_tree_refuses_is_refused() {
        let line = |more: &str| {
            format!(r#"{{"id":1,"price":0,"kind":"moi","parts":[],"tags":{{}},"la":{more}}}"#)
        };
        assert!(from_text::<Line>(&line("0")).is_some());
        for bad in ["1e999", r#""\ud800""#, r#""\x""#, "01", "[1,]", "tru"] {
            assert!(parse(&line(bad)).is_err(), "{bad}");
            assert!(from_text::<Line>(&line(bad)).is_none(), "{bad}");
        }
        let nested = |levels: usize| line(&format!("{}{}", "[".repeat(levels), "]".repeat(levels)));
        for levels in [100, 126, 127, 128, 200] {
            let text = nested(levels);
            assert_eq!(
                from_text::<Line>(&text).is_some(),
                parse(&text).is_ok(),
                "lồng {levels}"
            );
        }
        for bad in ["-0", "1.0", "9223372036854775808", "\"1\"", "1 2", ""] {
            assert!(from_text::<i64>(bad).is_none(), "{bad}");
        }
    }

    /// Khoá lặp mà lần đầu sai kiểu: đường thẳng bỏ cuộc, `json.decode` vẫn phải nhận như trước.
    #[test]
    fn duplicate_key_with_a_wrong_first_value_still_decodes() {
        let text = r#"{"id":"x","id":5,"price":0,"kind":"moi","parts":[],"tags":{}}"#;
        assert!(from_text::<Line>(text).is_none());
        assert_eq!(decode::<Line, str>(text).expect("decode").id, 5);
    }

    #[test]
    fn messages_are_unchanged() {
        let error = decode::<Line, str>(&FULL.replace("1.5e3", "\"1\"")).expect_err("phải lỗi");
        assert_eq!(
            error.message,
            "json.decode: parts[0].price: cần float, thấy string"
        );
        let error = decode::<Line, str>("{\"id\":1").expect_err("phải lỗi");
        let tree = serde_json::from_str::<Value>("{\"id\":1").expect_err("phải lỗi");
        assert_eq!(error.message, format!("json.decode: {tree}"));
    }

    /// Đổi ngẫu nhiên (seed cố định) từng mẩu của một văn bản đúng rồi so hai đường.
    #[test]
    fn random_edits_agree_with_the_tree() {
        const PIECES: [&str; 22] = [
            "null",
            "true",
            "0",
            "-0",
            "1.5",
            "1e999",
            "\"id\"",
            "\"x\"",
            "\"cu\"",
            "[",
            "]",
            "{",
            "}",
            ",",
            ":",
            " ",
            "\"",
            "\\",
            "\\u00e9",
            "[]",
            "{}",
            "9223372036854775808",
        ];
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = |bound: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % bound as u64) as usize
        };
        let (mut taken, mut refused) = (0, 0);
        for _ in 0..40_000 {
            let mut text = FULL.to_string();
            for _ in 0..=next(2) {
                let cut = |mut at: usize, text: &str| {
                    while !text.is_char_boundary(at) {
                        at -= 1;
                    }
                    at
                };
                let from = cut(next(text.len()), &text);
                let to = cut((from + next(6)).min(text.len()), &text);
                text.replace_range(from.min(to)..to.max(from), PIECES[next(PIECES.len())]);
            }
            if agrees::<Line>(&text) {
                taken += 1;
            } else {
                refused += 1;
            }
            agrees::<JsonValue>(&text);
            agrees::<BTreeMap<FlowString, JsonValue>>(&text);
        }
        assert!(taken > 1_000 && refused > 1_000, "{taken}/{refused}");
    }

    /// Kiểu tự lồng ở độ sâu lớn nhất JSON cho phép phải vừa stack 2 MiB của thread xử lý request.
    #[test]
    fn deepest_nesting_fits_a_request_thread() {
        let mut text = r#"{"id":1,"price":0,"kind":"moi","parts":[],"tags":{}}"#.to_string();
        for _ in 0..62 {
            text = format!(r#"{{"id":1,"price":0,"kind":"moi","parts":[{text}],"tags":{{}}}}"#);
        }
        let deep = std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(move || from_text::<Line>(&text).is_some())
            .expect("spawn")
            .join()
            .expect("join");
        assert!(deep);
    }
}
