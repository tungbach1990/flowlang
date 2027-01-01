//! Sinh `docs/api-reference.md` từ `registry/*.toml` — tham chiếu API cho người và cho AI.
//!
//! Tài liệu viết tay sẽ lệch registry; ở đây nó được sinh ra và `check-m0` kiểm lệch.

use std::collections::BTreeMap;
use std::path::Path;

use crate::common;

fn read_modules(root: &Path) -> Result<BTreeMap<String, Vec<toml::Value>>, String> {
    let mut modules: BTreeMap<String, Vec<toml::Value>> = BTreeMap::new();
    for (module, api) in crate::common::registry_apis(root)? {
        modules.entry(module).or_default().push(api);
    }
    Ok(modules)
}

/// Chữ ký đầy đủ một dòng: `tên(tham số) -> kiểu trả về` (dùng cho cả `api-reference` và
/// module `registry_data.flow` mà CLI Flow đọc).
pub(crate) fn signature(api: &toml::Value) -> String {
    let id = api.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let returns = api
        .get("returns")
        .and_then(|v| v.as_str())
        .unwrap_or("unit");
    let params: Vec<String> = api
        .get("params")
        .and_then(|v| v.as_array())
        .map(|list| list.iter().map(param_signature).collect())
        .unwrap_or_default();
    format!("{}({}) -> {}", id, params.join(", "), returns)
}

fn param_signature(param: &toml::Value) -> String {
    let name = param.get("name").and_then(|v| v.as_str()).unwrap_or("?");
    let ty = param.get("type").and_then(|v| v.as_str()).unwrap_or("?");
    match param.get("default") {
        Some(toml::Value::String(text)) => format!("{name}: {ty} = {text:?}"),
        Some(toml::Value::Boolean(flag)) => format!("{name}: {ty} = {flag}"),
        Some(toml::Value::Integer(number)) => format!("{name}: {ty} = {number}"),
        // `1.0` phải in là `1.0` (không phải `1`): dùng `{:?}` cho f64.
        Some(toml::Value::Float(number)) => format!("{name}: {ty} = {number:?}"),
        // `required = false` là "bỏ trống được": list rỗng.
        None if ty.starts_with("list<") && param.get("required") == Some(&false.into()) => {
            format!("{name}: {ty} = []")
        }
        _ => format!("{name}: {ty}"),
    }
}

fn api_block(api: &toml::Value) -> String {
    let returns = api
        .get("returns")
        .and_then(|v| v.as_str())
        .unwrap_or("unit");
    let description = api
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let capabilities: Vec<&str> = api
        .get("capabilities")
        .and_then(|v| v.as_array())
        .map(|list| list.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    let errors: Vec<&str> = api
        .get("errors")
        .and_then(|v| v.as_array())
        .map(|list| list.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    let destructive = api
        .get("destructive")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let mut out = String::new();
    out.push_str(&format!("### `{}`\n\n", signature(api)));
    if !description.is_empty() {
        out.push_str(&format!("{description}\n\n"));
    }
    let mut notes: Vec<String> = Vec::new();
    if capabilities.is_empty() {
        notes.push("capability: không cần".to_string());
    } else {
        notes.push(format!("capability: `{}`", capabilities.join("`, `")));
    }
    if !errors.is_empty() {
        notes.push(format!("lỗi: `{}`", errors.join("`, `")));
    }
    if destructive {
        notes.push("**phá huỷ** (kiểm tra kỹ trước khi chạy)".to_string());
    }
    if returns.starts_with("result<") {
        notes.push("trả `result` ⇒ phải dùng `?` hoặc `try/catch`".to_string());
    }
    out.push_str(&format!("- {}\n\n", notes.join(" · ")));
    out
}

pub fn render(root: &Path) -> Result<String, String> {
    let modules = read_modules(root)?;
    let total: usize = modules.values().map(|apis| apis.len()).sum();
    let mut out = String::new();
    out.push_str("# Tham chiếu API\n\n");
    out.push_str("> **Tự sinh** từ `registry/*.toml` — không sửa tay.\n");
    out.push_str("> Sinh lại: `cargo run -q -p flow-tools -- api-doc`\n");
    out.push_str("> Kiểm lệch: `check-m0`.\n\n");
    out.push_str(&format!(
        "Tổng: **{total} API** trong **{} module**.\n\n",
        modules.len()
    ));

    out.push_str("## Lưu ý khi viết code (đọc trước)\n\n");
    out.push_str("- `?` chỉ dùng cho `result`; `option` phải mở bằng `if let x = ... { }`.\n");
    out.push_str("- `string` và `enum` là **value semantics** (tự clone khi đọc); `list`/`map`/`record` là **move** — dùng lại sau khi move là `E2004`.\n");
    out.push_str("- Mọi thao tác ra ngoài (file, mạng, tiến trình, cửa sổ) phải khai capability trong `[permissions]` của `Flow.toml`, nếu không là `E3001` lúc build / `E3002` lúc chạy.\n");
    out.push_str(
        "- Glob trong `[permissions]` luôn viết bằng `/` (`out/**`), kể cả trên Windows.\n",
    );
    out.push_str("- Không có `&`/`&mut`/lifetime và không có generic do người dùng định nghĩa; lambda là đối số của `list.map`/`list.filter`/`list.sort_by` hoặc giá trị kiểu `fn(T) -> U`.\n");
    out.push_str("- `datetime` là mili giây Unix **UTC**; `time.*` cũng UTC.\n");
    out.push_str("- `job <tên> every <dur>` chạy định kỳ trong tiến trình; `flow run --job <tên>` chạy đúng một lần rồi thoát (dùng cho cron/systemd timer).\n");
    out.push_str("- Trên Linux, `desktop.*`/`vision.*` cần X server + `wmctrl`/`xdotool`; thiếu công cụ là `E2015` nêu tên gói (xem `specs/platform.md`).\n\n");

    for (module, apis) in modules {
        out.push_str(&format!("## `{module}` ({} API)\n\n", apis.len()));
        for api in &apis {
            out.push_str(&api_block(api));
        }
    }
    Ok(out)
}

pub fn run(root: &Path, out: Option<&Path>) -> bool {
    let target = out
        .map(|path| path.to_path_buf())
        .unwrap_or_else(|| root.join("docs").join("api-reference.md"));
    let text = match render(root) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("FAIL: {error}");
            return false;
        }
    };
    if let Some(parent) = target.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(error) = std::fs::write(&target, &text) {
        eprintln!("không ghi được {}: {error}", target.display());
        return false;
    }
    let shown = common::shown_path(root, &target);
    println!("OK — {}", shown);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// B7: default `float` phải in ra (`= 1.0`, `= 16.0`), không bị bỏ như trước.
    #[test]
    fn float_default_is_rendered() {
        let table: toml::Value =
            toml::from_str("name = \"scale\"\ntype = \"float\"\ndefault = 1.0\n").expect("toml");
        assert_eq!(param_signature(&table), "scale: float = 1.0");

        let size: toml::Value =
            toml::from_str("name = \"size\"\ntype = \"float\"\ndefault = 16.0\n").expect("toml");
        assert_eq!(param_signature(&size), "size: float = 16.0");

        let no_default: toml::Value =
            toml::from_str("name = \"x\"\ntype = \"float\"\n").expect("toml");
        assert_eq!(param_signature(&no_default), "x: float");
    }

    /// Sinh xong phải thấy default float trong `api-reference` thật của repo.
    #[test]
    fn generated_reference_keeps_float_defaults() {
        let root = crate::common::repo_root();
        let text =
            crate::common::read_text(&root.join("docs").join("api-reference.md")).expect("đọc");
        assert!(
            text.contains("scale: float = 1.0"),
            "thiếu default của web.sprite.scale"
        );
        assert!(
            text.contains("size: float = 16.0"),
            "thiếu default của web.text.size"
        );
        assert!(
            text.contains("confidence: float = 0.95"),
            "thiếu default của vision.find.confidence"
        );
    }
}
