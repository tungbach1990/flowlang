//! Đọc `registry/*.toml` — source of truth của API (AGENTS.md luật 2).
//!
//! `flow ai context` và `flow api list|show` cùng dùng module này; registry là
//! TOML thật nên không phải quét dòng.

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub ty: String,
    /// Registry không ghi `required` = bắt buộc.
    pub required: bool,
    pub default: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Api {
    pub id: String,
    pub description: String,
    pub rust: String,
    pub capabilities: Vec<String>,
    pub params: Vec<Param>,
    pub returns: String,
    pub errors: Vec<String>,
    pub destructive: bool,
}

pub fn dir() -> PathBuf {
    // Thứ tự tìm — quan trọng cho gói phát hành (không có repo, cwd nào cũng phải chạy được):
    // 1) FLOW_HOME/registry  2) cạnh binary (<flow.exe>/registry)  3) repo (dev)  4) cwd.
    if let Some(home) = std::env::var_os("FLOW_HOME") {
        let candidate = PathBuf::from(home).join("registry");
        if candidate.is_dir() {
            return candidate;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let candidate = parent.join("registry");
            if candidate.is_dir() {
                return candidate;
            }
        }
    }
    let repo = dev_manifest_dir().join("../../registry");
    if repo.is_dir() {
        return repo;
    }
    PathBuf::from("registry")
}

pub fn modules() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
        .filter_map(|name| name.strip_suffix(".toml").map(str::to_string))
        .filter(|name| name != "capabilities")
        .collect();
    names.sort();
    names
}

pub fn load_module(module: &str) -> Vec<Api> {
    let path = dir().join(format!("{module}.toml"));
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    parse_module(&text, module)
}

/// Toàn bộ API, theo thứ tự module rồi thứ tự khai báo trong file.
pub fn load_all() -> Vec<Api> {
    modules()
        .iter()
        .flat_map(|module| load_module(module))
        .collect()
}

pub fn find(id: &str) -> Option<Api> {
    load_all().into_iter().find(|api| api.id == id)
}

pub fn parse_module(text: &str, _module: &str) -> Vec<Api> {
    let Ok(value) = text.parse::<toml::Value>() else {
        return Vec::new();
    };
    let Some(list) = value.get("api").and_then(toml::Value::as_array) else {
        return Vec::new();
    };
    list.iter().filter_map(parse_api).collect()
}

fn parse_api(entry: &toml::Value) -> Option<Api> {
    Some(Api {
        id: entry.get("id")?.as_str()?.to_string(),
        description: text_of(entry, "description"),
        rust: text_of(entry, "rust"),
        capabilities: strings_of(entry, "capabilities"),
        params: entry
            .get("params")
            .and_then(toml::Value::as_array)
            .map(|list| list.iter().filter_map(parse_param).collect())
            .unwrap_or_default(),
        returns: text_of(entry, "returns"),
        errors: strings_of(entry, "errors"),
        destructive: entry
            .get("destructive")
            .and_then(toml::Value::as_bool)
            .unwrap_or(false),
    })
}

fn parse_param(entry: &toml::Value) -> Option<Param> {
    Some(Param {
        name: entry.get("name")?.as_str()?.to_string(),
        ty: entry.get("type")?.as_str()?.to_string(),
        required: entry
            .get("required")
            .and_then(toml::Value::as_bool)
            .unwrap_or(true),
        default: entry.get("default").map(|value| match value {
            toml::Value::String(text) => text.clone(),
            other => other.to_string(),
        }),
    })
}

fn text_of(entry: &toml::Value, key: &str) -> String {
    entry
        .get(key)
        .and_then(toml::Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn strings_of(entry: &toml::Value, key: &str) -> Vec<String> {
    entry
        .get(key)
        .and_then(toml::Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// `get(url: string, timeout?: duration) -> result<HttpResponse, error>`
pub fn signature(api: &Api) -> String {
    let short = api.id.rsplit('.').next().unwrap_or(&api.id);
    let args: Vec<String> = api
        .params
        .iter()
        .map(|param| {
            if param.required {
                format!("{}: {}", param.name, param.ty)
            } else {
                format!("{}?: {}", param.name, param.ty)
            }
        })
        .collect();
    format!("{short}({}) -> {}", args.join(", "), api.returns)
}

/// Thư mục crate `flow-cli` khi chạy trong repo (dev/test). Ưu tiên biến môi trường lúc chạy do
/// cargo đặt: các worktree dùng chung target-dir dùng chung binary, và `env!` khi đó trỏ về worktree
/// build đầu tiên. Gói phát hành không đi tới đây (tìm theo `FLOW_HOME`/cạnh binary trước).
pub(crate) fn dev_manifest_dir() -> PathBuf {
    std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
module = "http"
crate = "flow_std"
version = "1.0.0"

[[api]]
id = "http.get"
rust = "flow_std::http::get"
description = "GET, đọc hết body vào string"
capabilities = ["network.http"]
params = [
  { name = "url", type = "string" },
  { name = "timeout", type = "duration", default = "5s" },
  { name = "headers", type = "map<string, string>", required = false },
]
returns = "result<HttpResponse, error>"
errors = ["E4001", "E4003"]
destructive = true
"#;

    #[test]
    fn parses_params_returns_and_flags() {
        let apis = parse_module(SAMPLE, "http");
        assert_eq!(apis.len(), 1);
        let api = &apis[0];
        assert_eq!(api.id, "http.get");
        assert_eq!(api.capabilities, ["network.http"]);
        assert_eq!(api.errors, ["E4001", "E4003"]);
        assert!(api.destructive);
        assert_eq!(api.params.len(), 3);
        assert!(api.params[0].required);
        assert_eq!(api.params[1].default.as_deref(), Some("5s"));
        assert!(!api.params[2].required);
    }

    #[test]
    fn signature_matches_language_style() {
        let apis = parse_module(SAMPLE, "http");
        assert_eq!(
            signature(&apis[0]),
            "get(url: string, timeout: duration, headers?: map<string, string>) -> result<HttpResponse, error>"
        );
    }

    #[test]
    fn real_registry_loads_every_module() {
        let apis = load_all();
        assert!(apis.len() >= 68, "chỉ thấy {} API", apis.len());
        assert!(find("json.get_at").is_some());
        assert!(find("không.tồn-tại").is_none());
    }
}
