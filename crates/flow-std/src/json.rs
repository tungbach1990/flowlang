//! `json` — cây JSON bất biến. Chữ ký khớp `registry/json.toml`.
//!
//! `JsonValue` là `serde_json::Value`; map mặc định của serde_json là `BTreeMap`
//! nên key luôn theo thứ tự tăng dần — đúng yêu cầu của `json.stringify`.

use flow_core::{FlowError, FlowResult};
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

/// `json.stringify` — giá trị Flow gì cũng in được thành JSON compact.
pub trait ToJson {
    fn to_json(&self) -> String;
}

pub fn stringify<T: ToJson + ?Sized>(value: &T) -> String {
    value.to_json()
}

/// Tham số `borrow` trong Flow là tham chiếu ở Rust sinh ra.
impl<T: ToJson + ?Sized> ToJson for &T {
    fn to_json(&self) -> String {
        (**self).to_json()
    }
}

impl ToJson for JsonValue {
    fn to_json(&self) -> String {
        self.to_string()
    }
}

impl ToJson for str {
    fn to_json(&self) -> String {
        // Serialize thẳng: trước đây dựng `Value::String` (một alloc) rồi mới
        // `to_string()` (alloc thứ hai) cho mỗi chuỗi.
        serde_json::to_string(self).unwrap_or_else(|_| "\"\"".to_string())
    }
}

impl ToJson for String {
    fn to_json(&self) -> String {
        self.as_str().to_json()
    }
}

impl ToJson for flow_core::FlowString {
    fn to_json(&self) -> String {
        self.as_str().to_json()
    }
}

impl ToJson for i64 {
    fn to_json(&self) -> String {
        self.to_string()
    }
}

impl ToJson for bool {
    fn to_json(&self) -> String {
        self.to_string()
    }
}

impl ToJson for f64 {
    fn to_json(&self) -> String {
        // JSON không có NaN/Infinity: in thành null thay vì bịa số.
        serde_json::Number::from_f64(*self)
            .map(Value::Number)
            .unwrap_or(Value::Null)
            .to_string()
    }
}

impl<T: ToJson> ToJson for Vec<T> {
    fn to_json(&self) -> String {
        let items: Vec<String> = self.iter().map(|item| item.to_json()).collect();
        format!("[{}]", items.join(","))
    }
}

impl<T: ToJson> ToJson for std::collections::BTreeMap<String, T> {
    fn to_json(&self) -> String {
        let items: Vec<String> = self
            .iter()
            .map(|(key, value)| format!("{}:{}", key.as_str().to_json(), value.to_json()))
            .collect();
        format!("{{{}}}", items.join(","))
    }
}

impl<T: ToJson> ToJson for std::collections::BTreeMap<flow_core::FlowString, T> {
    fn to_json(&self) -> String {
        let items: Vec<String> = self
            .iter()
            .map(|(key, value)| format!("{}:{}", key.as_str().to_json(), value.to_json()))
            .collect();
        format!("{{{}}}", items.join(","))
    }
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
