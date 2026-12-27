//! Test hành vi tối thiểu của `json`: parse/get_at/stringify + coerce.

use flow_std::json;

#[test]
fn parse_and_get_at_walk_object_and_array() {
    let doc = json::parse(r#"{"name":"flow","tags":["a","b"],"deep":{"n":2}}"#).unwrap();

    assert_eq!(json::to_str(&json::get_at(&doc, "name").unwrap()), "flow");
    assert_eq!(json::to_str(&json::get_at(&doc, "tags[1]").unwrap()), "b");
    assert_eq!(
        json::to_int(&json::get_at(&doc, "deep.n").unwrap()).unwrap(),
        2
    );
    assert!(json::get_at(&doc, "missing").is_none());
    assert!(json::get_at(&doc, "tags[9]").is_none());
}

#[test]
fn bad_json_is_e4005() {
    let err = json::parse("{oops").unwrap_err();
    assert_eq!(err.code, "E4005");
}

#[test]
fn stringify_sorts_keys_and_roundtrips() {
    let doc = json::parse(r#"{"b":2,"a":[true,null]}"#).unwrap();
    assert_eq!(json::stringify(&doc), r#"{"a":[true,null],"b":2}"#);

    // Giá trị Flow thường cũng serialize được.
    assert_eq!(json::stringify(r#"a"b"#), r#""a\"b""#);
    assert_eq!(json::stringify(&vec![1i64, 2]), "[1,2]");
    let mut map = std::collections::BTreeMap::new();
    map.insert("k".to_string(), true);
    assert_eq!(json::stringify(&map), r#"{"k":true}"#);
}

#[test]
fn coercions_reject_wrong_type() {
    let doc = json::parse(r#"{"s":"7","f":1.5,"b":true,"o":{}}"#).unwrap();

    assert_eq!(json::to_int(&json::get_at(&doc, "s").unwrap()).unwrap(), 7);
    assert_eq!(
        json::to_float(&json::get_at(&doc, "f").unwrap()).unwrap(),
        1.5
    );
    assert!(json::to_bool(&json::get_at(&doc, "b").unwrap()).unwrap());

    assert_eq!(
        json::to_int(&json::get_at(&doc, "o").unwrap())
            .unwrap_err()
            .code,
        "E4005"
    );
    assert_eq!(
        json::to_bool(&json::get_at(&doc, "s").unwrap())
            .unwrap_err()
            .code,
        "E4005"
    );
}
