//! `sql` — giá trị tham số và hàng kết quả dùng chung cho mọi backend SQL.
//! Chữ ký khớp `registry/sql.toml`. Không phụ thuộc driver nên không nằm sau feature nào.
//!
//! Lỗi đọc hàng: cột không có → E4007; sai kiểu hoặc NULL ở `get_*` không-opt → E4005 (specs/db.md §3).
//! Thông điệp lỗi chỉ nêu **tên cột và kiểu**, không bao giờ nêu giá trị.

use flow_core::{FlowError, FlowResult};

/// Giá trị tham số `$n` của một câu SQL.
#[derive(Clone, Debug, PartialEq)]
pub enum SqlValue {
    Null,
    Int(i64),
    Float(f64),
    Text(String),
    Bool(bool),
    Bytes(Vec<u8>),
    IntList(Vec<i64>),
    TextList(Vec<String>),
}

/// Một ô của hàng kết quả.
#[derive(Clone, Debug, PartialEq)]
pub enum SqlCell {
    Null,
    Int(i64),
    Float(f64),
    Text(String),
    Bool(bool),
    Bytes(Vec<u8>),
    /// Kiểu cột driver chưa đọc được (numeric, json, uuid, …): giữ **tên kiểu**, không giữ giá trị.
    /// Muốn đọc thì ép `::text` trong SQL (specs/db.md §3).
    Unsupported(String),
}

/// Một hàng kết quả: danh sách (tên cột, ô) giữ đúng thứ tự `SELECT`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SqlRow {
    pub columns: Vec<(String, SqlCell)>,
}

pub fn int(value: i64) -> SqlValue {
    SqlValue::Int(value)
}

pub fn float(value: f64) -> SqlValue {
    SqlValue::Float(value)
}

pub fn text(value: &str) -> SqlValue {
    SqlValue::Text(value.to_string())
}

pub fn bool(value: bool) -> SqlValue {
    SqlValue::Bool(value)
}

pub fn bytes(value: &[u8]) -> SqlValue {
    SqlValue::Bytes(value.to_vec())
}

pub fn null() -> SqlValue {
    SqlValue::Null
}

pub fn int_list(value: &[i64]) -> SqlValue {
    SqlValue::IntList(value.to_vec())
}

pub fn text_list(value: &[String]) -> SqlValue {
    SqlValue::TextList(value.to_vec())
}

fn missing(api: &str, column: &str) -> FlowError {
    let mut err = FlowError::new(
        "E4007",
        format!("{api}: không có cột '{column}' trong hàng"),
    );
    err.operation = api.to_string();
    err
}

fn wrong(api: &str, column: &str, want: &str, got: &SqlCell) -> FlowError {
    let named;
    let kind = match got {
        SqlCell::Null => "NULL",
        SqlCell::Int(_) => "int",
        SqlCell::Float(_) => "float",
        SqlCell::Text(_) => "text",
        SqlCell::Bool(_) => "bool",
        SqlCell::Bytes(_) => "bytes",
        SqlCell::Unsupported(name) => {
            named = format!("kiểu {name} (chưa hỗ trợ — ép ::text trong SQL)");
            named.as_str()
        }
    };
    let mut err = FlowError::new(
        "E4005",
        format!("{api}: cột '{column}' cần {want}, hàng có {kind}"),
    );
    err.operation = api.to_string();
    err
}

fn cell<'a>(api: &str, row: &'a SqlRow, column: &str) -> FlowResult<&'a SqlCell> {
    row.columns
        .iter()
        .find(|(name, _)| name == column)
        .map(|(_, cell)| cell)
        .ok_or_else(|| missing(api, column))
}

pub fn get_int(row: &SqlRow, column: &str) -> FlowResult<i64> {
    match cell("sql.get_int", row, column)? {
        SqlCell::Int(v) => Ok(*v),
        other => Err(wrong("sql.get_int", column, "int", other)),
    }
}

pub fn get_float(row: &SqlRow, column: &str) -> FlowResult<f64> {
    match cell("sql.get_float", row, column)? {
        SqlCell::Float(v) => Ok(*v),
        SqlCell::Int(v) => Ok(*v as f64),
        other => Err(wrong("sql.get_float", column, "float", other)),
    }
}

pub fn get_text(row: &SqlRow, column: &str) -> FlowResult<String> {
    match cell("sql.get_text", row, column)? {
        SqlCell::Text(v) => Ok(v.clone()),
        other => Err(wrong("sql.get_text", column, "text", other)),
    }
}

pub fn get_bool(row: &SqlRow, column: &str) -> FlowResult<bool> {
    match cell("sql.get_bool", row, column)? {
        SqlCell::Bool(v) => Ok(*v),
        other => Err(wrong("sql.get_bool", column, "bool", other)),
    }
}

pub fn get_bytes(row: &SqlRow, column: &str) -> FlowResult<Vec<u8>> {
    match cell("sql.get_bytes", row, column)? {
        SqlCell::Bytes(v) => Ok(v.clone()),
        other => Err(wrong("sql.get_bytes", column, "bytes", other)),
    }
}

pub fn get_opt_int(row: &SqlRow, column: &str) -> FlowResult<Option<i64>> {
    match cell("sql.get_opt_int", row, column)? {
        SqlCell::Null => Ok(None),
        SqlCell::Int(v) => Ok(Some(*v)),
        other => Err(wrong("sql.get_opt_int", column, "int hoặc NULL", other)),
    }
}

pub fn get_opt_text(row: &SqlRow, column: &str) -> FlowResult<Option<String>> {
    match cell("sql.get_opt_text", row, column)? {
        SqlCell::Null => Ok(None),
        SqlCell::Text(v) => Ok(Some(v.clone())),
        other => Err(wrong("sql.get_opt_text", column, "text hoặc NULL", other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> SqlRow {
        SqlRow {
            columns: vec![
                ("id".into(), SqlCell::Int(7)),
                ("title".into(), SqlCell::Text("secret-canary".into())),
                ("note".into(), SqlCell::Null),
                ("done".into(), SqlCell::Bool(true)),
            ],
        }
    }

    #[test]
    fn reads_typed_cells() {
        let r = row();
        assert_eq!(get_int(&r, "id").unwrap(), 7);
        assert_eq!(get_text(&r, "title").unwrap(), "secret-canary");
        assert!(get_bool(&r, "done").unwrap());
        assert_eq!(get_opt_text(&r, "note").unwrap(), None);
        assert_eq!(get_opt_int(&r, "id").unwrap(), Some(7));
    }

    #[test]
    fn missing_column_is_e4007() {
        let err = get_int(&row(), "nope").unwrap_err();
        assert_eq!(err.code, "E4007");
    }

    #[test]
    fn wrong_type_or_null_is_e4005_without_value() {
        let err = get_int(&row(), "title").unwrap_err();
        assert_eq!(err.code, "E4005");
        assert!(!err.message.contains("secret-canary"));
        let err = get_text(&row(), "note").unwrap_err();
        assert_eq!(err.code, "E4005");
    }

    #[test]
    fn constructors_copy_input() {
        assert_eq!(int_list(&[1, 2]), SqlValue::IntList(vec![1, 2]));
        assert_eq!(text("a"), SqlValue::Text("a".into()));
        assert_eq!(null(), SqlValue::Null);
    }
}
