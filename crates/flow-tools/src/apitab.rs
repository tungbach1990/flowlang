//! Sinh `compiler-v3/compiler/api_table.flow` từ `registry/*.toml`.
//!
//! V3 viết bằng Flow nên không đọc registry lúc chạy (phụ thuộc cwd + quyền fs). Thay vào đó
//! bảng API được **sinh ra** thành source Flow, commit vào repo, và gate `check-m0` kiểm nó
//! khớp registry (chạy lại generator là ra cùng một file — deterministic).

use std::path::Path;

use crate::common;

fn quote(text: &str) -> String {
    format!("{text:?}")
}

/// Suy ra `traced` từ `observability` của API (ghi đè) hoặc đầu file module (kế thừa).
fn resolve_traced(
    id: &str,
    module_obs: Option<&toml::Value>,
    api_obs: Option<&toml::Value>,
) -> Result<bool, String> {
    let chosen = api_obs.or(module_obs);
    match chosen.and_then(toml::Value::as_str) {
        Some("traced") => Ok(true),
        Some("pure") => Ok(false),
        Some(other) => Err(format!(
            "{id}: observability phải là \"traced\" hoặc \"pure\", thấy {other:?}"
        )),
        None if chosen.is_some() => Err(format!(
            "{id}: observability phải là chuỗi \"traced\" hoặc \"pure\""
        )),
        None => Err(format!(
            "{id}: thiếu observability (đặt ở đầu file module hoặc ở API)"
        )),
    }
}

/// Đọc mọi API có `dispatch = "registry"` trong registry kèm cờ `traced`, sắp theo id.
fn registry_apis(root: &Path) -> Result<Vec<(toml::Value, bool)>, String> {
    let mut apis = Vec::new();
    for path in common::registry_paths(root)? {
        let Some(module) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if matches!(module, "capabilities" | "types" | "features" | "rules") {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let text = common::registry_file(root, name)?;
        let data = text
            .parse::<toml::Value>()
            .map_err(|e| format!("parse registry/{name}: {e}"))?;
        let module_obs = data.get("observability");
        let Some(list) = data.get("api").and_then(|v| v.as_array()) else {
            continue;
        };
        for api in list {
            let dispatched = api
                .get("dispatch")
                .and_then(|v| v.as_str())
                .is_some_and(|value| value == "registry");
            if dispatched {
                let id = api
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("<thiếu id>");
                let traced = resolve_traced(id, module_obs, api.get("observability"))?;
                apis.push((api.clone(), traced));
            }
        }
    }
    apis.sort_by_key(|(api, _)| {
        api.get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    });
    Ok(apis)
}

/// Toàn bộ nội dung `api_table.flow` sinh từ registry (deterministic).
/// Giá trị mặc định của tham số, dạng **biểu thức Rust** để nhúng vào `api_table.flow`
/// (seed có bảng default riêng trong `codegen.rs`; ở đây registry là nguồn duy nhất).
fn default_expr(param: &toml::Value, ty: &str) -> String {
    let Some(value) = param.get("default") else {
        // Tham số `required = false` không ghi default: dùng giá trị rỗng theo kiểu, nếu không
        // lời gọi sẽ thiếu đối số (Rust báo "takes N arguments but N-1 supplied").
        let optional = param
            .get("required")
            .and_then(|v| v.as_bool())
            .map(|required| !required)
            .unwrap_or(false);
        if !optional {
            return String::new();
        }
        return match ty {
            "string" => "String::new()".to_string(),
            "int" => "0i64".to_string(),
            "float" => "0.0f64".to_string(),
            "bool" => "false".to_string(),
            "duration" => "std::time::Duration::ZERO".to_string(),
            _ if ty.starts_with("map<") => "std::collections::BTreeMap::new()".to_string(),
            _ if ty.starts_with("list<") => "Vec::new()".to_string(),
            _ => String::new(),
        };
    };
    match value {
        toml::Value::String(text) => {
            if ty == "duration" {
                return format!(
                    "std::time::Duration::from_millis({})",
                    duration_millis(text)
                );
            }
            format!("String::from({text:?})")
        }
        toml::Value::Integer(number) => match ty {
            "duration" => format!("std::time::Duration::from_millis({number})"),
            _ => format!("{number}i64"),
        },
        toml::Value::Float(number) => format!("{number:?}f64"),
        toml::Value::Boolean(flag) => format!("{flag}"),
        _ => String::new(),
    }
}

/// `"5s"`/`"10m"`/`"0d"` → mili giây (cùng bộ suffix với duration literal của ngôn ngữ).
fn duration_millis(text: &str) -> u64 {
    let trimmed = text.trim();
    let digits: String = trimmed.chars().take_while(char::is_ascii_digit).collect();
    let value: u64 = digits.parse().unwrap_or(0);
    let suffix: String = trimmed.chars().skip_while(char::is_ascii_digit).collect();
    match suffix.as_str() {
        "ms" => value,
        "s" => value * 1_000,
        "m" => value * 60_000,
        "h" => value * 3_600_000,
        "d" => value * 86_400_000,
        _ => value,
    }
}
pub fn render(root: &Path) -> Result<String, String> {
    let apis = registry_apis(root)?;
    let mut source = String::new();
    source.push_str("// @generated by flow-tools emit-api-table — KHÔNG sửa tay.\n");
    source.push_str("//\n");
    source.push_str(
        "// Bảng API cho compiler V3 (viết bằng Flow nên không đọc registry lúc chạy).\n",
    );
    source.push_str("// Sinh lại: cargo run -q -p flow-tools -- emit-api-table\n\n");
    source.push_str(
        "record ApiParam {\n    name: string,\n    ty: string,\n    pass: string,\n    default: string,\n}\n\n",
    );
    source.push_str("record ApiSpec {\n    id: string,\n    rust: string,\n    returns: string,\n    traced: bool,\n    params: list<ApiParam>,\n}\n\n");
    source.push_str("fn api_specs() -> list<ApiSpec> {\n    return [\n");
    for (api, traced) in &apis {
        let id = api.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let rust = api.get("rust").and_then(|v| v.as_str()).unwrap_or("");
        let returns = api
            .get("returns")
            .and_then(|v| v.as_str())
            .unwrap_or("unit");
        let mut params = String::new();
        if let Some(list) = api.get("params").and_then(|v| v.as_array()) {
            let mut first = true;
            for param in list {
                let name = param.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let ty = param.get("type").and_then(|v| v.as_str()).unwrap_or("");
                let pass = param
                    .get("pass")
                    .and_then(|v| v.as_str())
                    .unwrap_or("value");
                if !first {
                    params.push_str(", ");
                }
                first = false;
                let default = default_expr(param, ty);
                params.push_str(&format!(
                    "ApiParam {{ name: {}, ty: {}, pass: {}, default: {} }}",
                    quote(name),
                    quote(ty),
                    quote(pass),
                    quote(&default)
                ));
            }
        }
        source.push_str(&format!(
            "        ApiSpec {{ id: {}, rust: {}, returns: {}, traced: {}, params: [{}] }},\n",
            quote(id),
            quote(rust),
            quote(returns),
            traced,
            params
        ));
    }
    source.push_str("    ]\n}\n");
    Ok(source)
}

pub fn run(root: &Path, out: Option<&Path>) -> bool {
    let target = out.map(|path| path.to_path_buf()).unwrap_or_else(|| {
        root.join("compiler-v3")
            .join("compiler")
            .join("api_table.flow")
    });
    let apis = match registry_apis(root) {
        Ok(apis) => apis,
        Err(error) => {
            eprintln!("FAIL: {error}");
            return false;
        }
    };
    if apis.is_empty() {
        eprintln!("không thấy API nào có dispatch = \"registry\"");
        return false;
    }

    let source = match render(root) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("FAIL: {error}");
            return false;
        }
    };

    if let Some(parent) = target.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            eprintln!("không tạo được {}", parent.display());
            return false;
        }
    }
    if let Err(error) = std::fs::write(&target, &source) {
        eprintln!("không ghi được {}: {error}", target.display());
        return false;
    }
    let shown = common::shown_path(root, &target);
    println!("OK — {} API vào {}", apis.len(), shown);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_traced_inherits_overrides_and_rejects_invalid() {
        let pure = toml::Value::String("pure".to_string());
        let traced = toml::Value::String("traced".to_string());
        let off = toml::Value::String("off".to_string());
        let wrong_ty = toml::Value::Boolean(true);

        assert_eq!(
            resolve_traced("core.str.join", Some(&pure), None),
            Ok(false)
        );
        assert_eq!(
            resolve_traced("core.print", Some(&pure), Some(&traced)),
            Ok(true)
        );
        assert_eq!(resolve_traced("x.y", Some(&traced), Some(&pure)), Ok(false));
        assert!(resolve_traced("x.y", None, None).is_err());
        assert!(resolve_traced("x.y", Some(&pure), Some(&off)).is_err());
        assert!(resolve_traced("x.y", None, Some(&wrong_ty)).is_err());
    }

    #[test]
    fn render_is_deterministic_and_sets_traced_flag() {
        let root = common::repo_root();
        let first = render(&root).expect("render lần 1");
        let second = render(&root).expect("render lần 2");
        assert_eq!(first, second, "apitab::render phải tất định");
        assert!(first.contains("traced: bool,"));
        assert!(first.contains(
            "id: \"core.bytes.push_u32\", rust: \"flow_core::core::bytes_push_u32\", returns: \"result<unit, error>\", traced: false,"
        ));
        assert!(first.contains(
            "id: \"math.sin\", rust: \"flow_core::math::sin\", returns: \"float\", traced: false,"
        ));
        assert!(first.contains(
            "id: \"core.now_ms\", rust: \"flow_core::core::now_ms\", returns: \"int\", traced: false,"
        ));
        assert!(first.contains(
            "id: \"fs.read_bytes\", rust: \"flow_std::fs::read_bytes\", returns: \"result<bytes, error>\", traced: true,"
        ));
        assert!(first.contains(
            "id: \"json.set\", rust: \"flow_std::json::set\", returns: \"result<JsonValue, error>\", traced: true,"
        ));
        assert!(first.contains(
            "id: \"sql.int\", rust: \"flow_std::sql::int\", returns: \"SqlValue\", traced: true,"
        ));
    }
}
