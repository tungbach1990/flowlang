//! `json` — cây JSON bất biến. Chữ ký khớp `registry/json.toml`.
//!
//! `JsonValue` là `serde_json::Value`; map mặc định của serde_json là `BTreeMap`
//! nên key luôn theo thứ tự tăng dần — đúng yêu cầu của `json.stringify`.

use std::collections::BTreeMap;

use flow_core::{FlowError, FlowResult, FlowString};
use serde_json::Value;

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
            let close = rest.find(']')?;
            let index: usize = rest.get(1..close)?.parse().ok()?;
            current = current.get(index)?;
            rest = &rest[close + 1..];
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

    /// Giá trị khi khoá không có trong object; chỉ `option` có.
    fn missing() -> Option<Self> {
        None
    }
}

impl FromJson for JsonValue {
    fn from_json(value: &JsonValue) -> Result<Self, DecodeError> {
        Ok(value.clone())
    }
}

impl FromJson for FlowString {
    fn from_json(value: &JsonValue) -> Result<Self, DecodeError> {
        match value {
            Value::String(text) => Ok(FlowString::from(text.as_str())),
            other => Err(DecodeError::wrong_type("string", other)),
        }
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
}

impl FromJson for f64 {
    fn from_json(value: &JsonValue) -> Result<Self, DecodeError> {
        value
            .as_f64()
            .ok_or_else(|| DecodeError::wrong_type("float", value))
    }
}

impl FromJson for bool {
    fn from_json(value: &JsonValue) -> Result<Self, DecodeError> {
        value
            .as_bool()
            .ok_or_else(|| DecodeError::wrong_type("bool", value))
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
            let Some(close) = rest.find(']') else {
                return Err(FlowError::new(
                    "E4003",
                    format!("json: path thiếu ']' trong {path:?}"),
                ));
            };
            let index: usize = rest
                .get(1..close)
                .and_then(|text| text.parse().ok())
                .ok_or_else(|| {
                    FlowError::new("E4003", format!("json: index không hợp lệ trong {path:?}"))
                })?;
            steps.push(Step::Index(index));
            rest = &rest[close + 1..];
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
            let mut object = match current {
                Value::Object(map) => map.clone(),
                Value::Null => serde_json::Map::new(),
                other => {
                    return Err(FlowError::new(
                        "E4003",
                        format!("json.set: không đi qua được object ở '{key}' (gặp {other})"),
                    ))
                }
            };
            let child = object.get(key).cloned().unwrap_or(Value::Null);
            object.insert(key.clone(), set_at(&child, rest, new_value)?);
            Ok(Value::Object(object))
        }
        Step::Index(index) => {
            let mut items = match current {
                Value::Array(items) => items.clone(),
                other => {
                    return Err(FlowError::new(
                        "E4003",
                        format!("json.set: không đi qua được array ở [{index}] (gặp {other})"),
                    ))
                }
            };
            if *index >= items.len() {
                return Err(FlowError::new(
                    "E4003",
                    format!(
                        "json.set: index {index} ngoài biên (array dài {})",
                        items.len()
                    ),
                ));
            }
            items[*index] = set_at(&items[*index], rest, new_value)?;
            Ok(Value::Array(items))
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
