//! Gate M0: registry, capability, grammar, manifest, hình dạng source và
//! đối chiếu registry ↔ code. Không cần cargo.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use toml::Value;

// Bảng đếm API **không** còn ở Rust: `m0` đối chiếu `docs/api-reference.md` (sinh từ registry
// bằng `flow-tools api-doc`) với registry, nên thêm/bớt API chỉ cần chạy lại generator.

// Bản sao bảng capability của `specs/capabilities.md` §1. Lệch là phải sửa cả hai.
const EXPECTED_CAPABILITIES: usize = 19;

const PRIMITIVES: &[&str] = &[
    "unit",
    "int",
    "float",
    "bool",
    "string",
    "bytes",
    "duration",
    "datetime",
    "error",
    "same",
    "any_printable",
    "T",
    // Kiểu tổng quát của tham số state (`web.loop`): checker coi là chưa biết.
    "any",
    "U",
];

/// Kiểu opaque: đọc `registry/types.toml` (không còn bảng cứng) — thêm kiểu mới chỉ cần TOML.
fn opaque_types() -> &'static HashMap<String, String> {
    static TYPES: std::sync::OnceLock<HashMap<String, String>> = std::sync::OnceLock::new();
    TYPES.get_or_init(|| {
        let mut out = HashMap::new();
        // Gốc repo tìm lúc chạy (`common::repo_root`): test và gate chạy ở CWD khác nhau.
        let path = crate::common::repo_root()
            .join("registry")
            .join("types.toml");
        let Ok(text) = fs::read_to_string(&path) else {
            return out;
        };
        let mut name = String::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line == "[[type]]" {
                name.clear();
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim().trim_matches('"');
            match key.trim() {
                "name" => name = value.to_string(),
                "rust" => {
                    out.insert(name.clone(), value.to_string());
                }
                _ => {}
            }
        }
        out
    })
}

fn is_opaque(name: &str) -> bool {
    opaque_types().contains_key(name)
}

const KNOWN_SECTIONS: &[&str] = &["project", "runtime", "permissions", "limits"];

/// Crate hợp lệ cho một module — kiểm **theo chính file registry** (`crate = "…"`), không
/// còn bảng cứng trong Rust: thêm module mới chỉ cần khai đúng `crate` trong TOML.
fn allowed_crates() -> &'static [&'static str] {
    &["flow_core", "flow_std"]
}

/// Bảng module -> crate, nạp một lần từ `registry/*.toml`.
static REGISTRY_CRATES: std::sync::OnceLock<HashMap<String, String>> = std::sync::OnceLock::new();

fn load_registry_crates(root: &Path) -> Result<HashMap<String, String>, String> {
    let mut out = HashMap::new();
    for path in crate::common::registry_paths(root)? {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let text = crate::common::registry_file(root, name)?;
        let value: Value = text
            .parse()
            .map_err(|e| format!("parse registry/{name}: {e}"))?;
        let Some(module) = value.get("module").and_then(Value::as_str) else {
            continue;
        };
        if let Some(krate) = value.get("crate").and_then(Value::as_str) {
            out.insert(module.to_string(), krate.to_string());
        }
    }
    Ok(out)
}

fn registry_crate(module: &str) -> Option<String> {
    REGISTRY_CRATES.get()?.get(module).cloned()
}

/// Tổng số API theo registry (thay bảng đếm cứng trước đây).
fn total_apis(root: &Path) -> Result<usize, String> {
    Ok(crate::common::registry_apis(root)?
        .into_iter()
        .filter(|(module, _)| {
            !matches!(
                module.as_str(),
                "capabilities" | "types" | "features" | "rules"
            )
        })
        .count())
}

// ------------------------------------------------------------- type parsing

/// Tách theo `sep` ở mức ngoài cùng (bỏ qua trong `<>` và `()`).
fn split_top(text: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for ch in text.chars() {
        if ch == '<' || ch == '(' {
            depth += 1;
        } else if ch == '>' || ch == ')' {
            depth -= 1;
        }
        if ch == sep && depth == 0 {
            out.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    out.push(cur.trim().to_string());
    out
}

/// Tách `fn(<g1>) -> <g2>` theo kiểu greedy như regex `fn\((.+)\)\s*->\s*(.+)`.
fn split_fn(t: &str) -> Option<(&str, &str)> {
    if !t.starts_with("fn(") {
        return None;
    }
    for (i, ch) in t.char_indices().rev() {
        if ch != ')' {
            continue;
        }
        let after = &t[i + 1..];
        let trimmed = after.trim_start();
        let Some(rest) = trimmed.strip_prefix("->") else {
            continue;
        };
        let tail = rest.trim_start();
        if tail.is_empty() {
            continue;
        }
        let g1 = &t[3..i];
        if g1.is_empty() {
            continue;
        }
        let tail_pos = t.len() - tail.len();
        return Some((g1, &t[tail_pos..]));
    }
    None
}

fn parse_type(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return false;
    }
    let alts = split_top(t, '|');
    if alts.len() > 1 {
        return alts.iter().all(|alt| parse_type(alt));
    }
    if let Some((g1, g2)) = split_fn(t) {
        return parse_type(g1) && parse_type(g2);
    }
    if let Some(inner) = generic_inner(t, &["list", "option"]) {
        return parse_type(inner);
    }
    if let Some(inner) = generic_inner(t, &["map"]) {
        let parts = split_top(inner, ',');
        return parts.len() == 2 && parts[0] == "string" && parse_type(&parts[1]);
    }
    if let Some(inner) = generic_inner(t, &["result"]) {
        let parts = split_top(inner, ',');
        return parts.len() == 2 && parse_type(&parts[0]) && parts[1].trim() == "error";
    }
    PRIMITIVES.contains(&t) || is_opaque(t)
}

/// Nội dung giữa `<` và `>` cuối cùng của `prefix<...>`.
fn generic_inner<'a>(t: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    for prefix in prefixes {
        if let Some(rest) = t.strip_prefix(prefix) {
            if let Some(inner) = rest.strip_prefix('<') {
                if let Some(inner) = inner.strip_suffix('>') {
                    if !inner.is_empty() {
                        return Some(inner);
                    }
                }
            }
        }
    }
    None
}

fn type_is_result(text: &str) -> bool {
    text.trim().starts_with("result<")
}

fn is_duration_literal(value: &str) -> bool {
    let digits: String = value.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() == value.len() {
        return false;
    }
    let unit = &value[digits.len()..];
    matches!(unit, "ms" | "s" | "m" | "h" | "d")
}

fn default_matches(ptype: &str, value: &Value) -> bool {
    let t = ptype.split('|').next().unwrap_or("").trim();
    match t {
        "int" => value.as_integer().is_some(),
        "float" => value.as_integer().is_some() || value.as_float().is_some(),
        "bool" => value.as_bool().is_some(),
        "duration" => value.as_str().is_some_and(is_duration_literal),
        "string" => value.as_str().is_some(),
        _ => true,
    }
}

/// API bắt buộc `observability = "traced"` (specs/observability.md §3).
fn must_be_traced(id: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "fs.", "process.", "json.", "desktop.", "vision.", "gui.", "pg.", "redis.", "ws.", "sql.",
        "log.",
    ];
    const EXACT: &[&str] = &[
        "http.get",
        "http.post",
        "http.post_bytes",
        "http.download",
        "http.serve",
        "os.env.get",
        "core.print",
        "core.sleep",
    ];
    PREFIXES.iter().any(|prefix| id.starts_with(prefix)) || EXACT.contains(&id)
}

/// Kiểm `observability` ở đầu file module (tuỳ chọn, nhưng nếu có phải là `"traced"` hoặc `"pure"`).
fn check_module_observability(name: &str, value: Option<&Value>) -> Result<Option<String>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    match value.as_str() {
        Some("traced") => Ok(Some("traced".to_string())),
        Some("pure") => Ok(Some("pure".to_string())),
        Some(other) => Err(format!(
            "{name}: observability={other:?} không hợp lệ (chỉ nhận \"traced\" hoặc \"pure\")"
        )),
        None => Err(format!(
            "{name}: observability phải là chuỗi \"traced\" hoặc \"pure\""
        )),
    }
}

/// Kiểm `observability` hiệu lực của một API sau khi kế thừa từ cấp module.
fn check_api_observability(
    tag: &str,
    aid: &str,
    module_obs: Option<&str>,
    api: &Value,
    api_caps: &[String],
) -> Result<(), String> {
    let effective = match api.get("observability") {
        Some(value) => match value.as_str() {
            Some("traced") => "traced",
            Some("pure") => "pure",
            Some(other) => {
                return Err(format!(
                    "{tag}: observability={other:?} không hợp lệ (chỉ nhận \"traced\" hoặc \"pure\")"
                ));
            }
            None => {
                return Err(format!(
                    "{tag}: observability phải là chuỗi \"traced\" hoặc \"pure\""
                ));
            }
        },
        None => match module_obs {
            Some(obs) => obs,
            None => {
                return Err(format!(
                    "{tag}: thiếu observability (đặt ở đầu file module hoặc ở API)"
                ));
            }
        },
    };

    if effective == "pure" {
        let destructive = api
            .get("destructive")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !api_caps.is_empty() || destructive || must_be_traced(aid) {
            return Err(format!(
                "{tag}: API có capability, destructive hoặc thuộc nhóm bắt buộc không được `observability = \"pure\"`"
            ));
        }
    }
    Ok(())
}

/// Đọc mảng chuỗi ở khoá `key` của một API (bỏ phần tử không phải chuỗi).
fn string_list(api: &Value, key: &str) -> Vec<String> {
    api.get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

// ------------------------------------------------------------ name shapes

fn is_capability_id(id: &str) -> bool {
    match id.split_once('.') {
        Some((head, tail)) => {
            !head.is_empty()
                && !tail.is_empty()
                && head.chars().all(|c| c.is_ascii_lowercase())
                && tail.chars().all(|c| c.is_ascii_lowercase() || c == '_')
        }
        None => false,
    }
}

fn is_version(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

fn is_param_name(text: &str) -> bool {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Mã lỗi `E\d{4}` có ranh giới từ, giống `\bE\d{4}\b`.
fn error_codes(text: &str) -> BTreeSet<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut codes = BTreeSet::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != 'E' {
            i += 1;
            continue;
        }
        let prev_ok = i == 0 || !is_ident_char(chars[i - 1]);
        let enough = i + 4 < chars.len() || i + 4 == chars.len();
        if prev_ok && enough {
            let digits: String = chars[i + 1..i + 5].iter().collect();
            let next_ok = i + 5 >= chars.len() || !is_ident_char(chars[i + 5]);
            if digits.chars().all(|c| c.is_ascii_digit()) && next_ok {
                codes.insert(format!("E{digits}"));
                i += 5;
                continue;
            }
        }
        i += 1;
    }
    codes
}

fn is_runtime_error_code(code: &str) -> bool {
    let chars: Vec<char> = code.chars().collect();
    if chars.first() != Some(&'E') {
        return false;
    }
    let digits: String = chars[1..].iter().collect();
    if digits.len() != 4 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    // E6020: server từ chối bắt tay `ws.connect`; E6021: message WebSocket quá trần. Cả hai phát lúc chạy.
    code.starts_with("E4") || matches!(code, "E3002" | "E3003" | "E6020" | "E6021")
}

// ---------------------------------------------------------------- checker

struct Checker {
    root: PathBuf,
    errors: Vec<String>,
    /// Tên trong `mutates_arg0` của compiler.
    mutating: Vec<String>,
}

/// Các tên mà `mutates_arg0` (compiler-v3/compiler/contract.flow) trả `true`; rỗng nếu không tìm thấy hàm.
fn mutating_names(root: &Path) -> Vec<String> {
    let path = root.join("compiler-v3/compiler/contract.flow");
    let source = fs::read_to_string(path).unwrap_or_default();
    let body = source
        .split_once("fn mutates_arg0(")
        .map_or("", |(_, rest)| rest);
    body.lines()
        .map(str::trim)
        .take_while(|line| *line != "_ => false,")
        .filter_map(|line| line.strip_prefix('"')?.strip_suffix("\" => true,"))
        .map(str::to_string)
        .collect()
}

impl Checker {
    fn fail(&mut self, msg: impl Into<String>) {
        self.errors.push(msg.into());
    }

    fn relative(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .display()
            .to_string()
    }

    fn load_capabilities(&mut self) -> HashMap<String, String> {
        let path = self.root.join("registry").join("capabilities.toml");
        let mut caps = HashMap::new();
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                self.fail(format!("{}: đọc lỗi: {e}", self.relative(&path)));
                return caps;
            }
        };
        let data: Value = match toml::from_str(&text) {
            Ok(value) => value,
            Err(e) => {
                self.fail(format!("{}: TOML hỏng: {e}", self.relative(&path)));
                return caps;
            }
        };
        let entries = data
            .get("capability")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for entry in entries {
            let id = entry.get("id").and_then(Value::as_str).unwrap_or("");
            let kind = entry.get("kind").and_then(Value::as_str).unwrap_or("");
            if !is_capability_id(id) {
                self.fail(format!("capabilities.toml: id không hợp lệ: {id:?}"));
            }
            if kind != "scoped" && kind != "boolean" {
                self.fail(format!(
                    "capabilities.toml: {id} kind phải là scoped|boolean"
                ));
            }
            if caps.insert(id.to_string(), kind.to_string()).is_some() {
                self.fail(format!("capabilities.toml: trùng capability {id}"));
            }
        }
        if caps.len() != EXPECTED_CAPABILITIES {
            self.fail(format!(
                "capabilities.toml: cần đúng {EXPECTED_CAPABILITIES} capability, thấy {}",
                caps.len()
            ));
        }
        caps
    }

    fn load_error_codes(&mut self) -> BTreeSet<String> {
        let path = self.root.join("specs").join("errors.md");
        let text = fs::read_to_string(&path).unwrap_or_else(|_| String::new());
        let codes = error_codes(&text);
        if codes.is_empty() {
            self.fail("specs/errors.md không có mã lỗi nào");
        }
        codes
    }

    /// `registry/rules.toml` (SDF): mã lỗi có trong spec, check thuộc tập đóng, API và tham số tồn tại,
    /// ca đỏ `bad` có `.flow` + `.err`. Mọi tham số `secret = true` phải có test canary mang id API.
    fn check_rules(&mut self, known: &BTreeSet<String>) {
        const CHECKS: &[&str] = &["param-literal", "no-credential-literal"];
        let apis = match crate::registry_data::api_params(&self.root) {
            Ok(apis) => apis,
            Err(e) => {
                self.fail(format!("registry: {e}"));
                Default::default()
            }
        };
        let text = match crate::common::registry_file(&self.root, "rules.toml") {
            Ok(text) => text,
            Err(e) => {
                self.fail(format!("rules.toml: {e}"));
                return;
            }
        };
        let data: Value = match toml::from_str(&text) {
            Ok(value) => value,
            Err(e) => {
                self.fail(format!("rules.toml: TOML hỏng: {e}"));
                return;
            }
        };
        let rules = data
            .get("rule")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let guide =
            fs::read_to_string(self.root.join("docs").join("ai-guide.md")).unwrap_or_default();
        let mut seen = HashSet::new();
        for rule in &rules {
            let get = |key: &str| rule.get(key).and_then(Value::as_str).unwrap_or("");
            let id = get("id");
            if !seen.insert(id.to_string()) {
                self.fail(format!("rules.toml: trùng luật {id}"));
            }
            if !known.contains(get("code")) {
                self.fail(format!(
                    "rules.toml: {id}: mã {} không có trong specs/errors.md",
                    get("code")
                ));
            }
            // S3: người/AI viết code đọc `docs/ai-guide.md`, nên mọi luật phải được nhắc ở đó
            // (cả mã lỗi lẫn id) — nguồn sự thật vẫn là rules.toml, `flow ai <module>` in lại từ đó.
            if !guide.contains(get("code")) || !guide.contains(id) {
                self.fail(format!(
                    "rules.toml: {id}: docs/ai-guide.md phải nhắc mã {} và id luật",
                    get("code")
                ));
            }
            if !CHECKS.contains(&get("check")) {
                self.fail(format!(
                    "rules.toml: {id}: check {:?} ngoài tập đóng {CHECKS:?}",
                    get("check")
                ));
            }
            let listed = rule
                .get("apis")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if listed.is_empty() {
                self.fail(format!("rules.toml: {id}: apis rỗng"));
            }
            for api in listed.iter().filter_map(Value::as_str) {
                match apis.get(api) {
                    None => self.fail(format!(
                        "rules.toml: {id}: API {api} không có trong registry"
                    )),
                    Some(params) if !params.iter().any(|p| p == get("param")) => {
                        self.fail(format!(
                            "rules.toml: {id}: API {api} không có tham số {}",
                            get("param")
                        ))
                    }
                    _ => {}
                }
            }
            let bad = self.root.join(get("bad"));
            if !bad.is_file() || !bad.with_extension("err").is_file() {
                self.fail(format!(
                    "rules.toml: {id}: thiếu ca đỏ {} (+ .err)",
                    get("bad")
                ));
            }
        }
        // Tham số `secret = true` phải có test canary mang id API trong crates/flow-std/tests/secrets.rs.
        let secrets_test = fs::read_to_string(self.root.join("crates/flow-std/tests/secrets.rs"))
            .unwrap_or_default();
        let secrets = match crate::registry_data::secret_apis(&self.root) {
            Ok(secrets) => secrets,
            Err(e) => {
                self.fail(format!("registry: {e}"));
                Vec::new()
            }
        };
        for api in secrets {
            let marker = api.replace('.', "_");
            if !secrets_test.contains(&marker) {
                self.fail(format!(
                    "API {api} có tham số secret nhưng crates/flow-std/tests/secrets.rs không có test `{marker}`"
                ));
            }
        }
    }

    fn check_registry(
        &mut self,
        caps: &HashMap<String, String>,
        known: &BTreeSet<String>,
    ) -> BTreeSet<String> {
        let registry = self.root.join("registry");
        let files = toml_files(&registry, self);
        let module_names: BTreeSet<String> = files
            .iter()
            .filter_map(|path| path.file_stem().and_then(|s| s.to_str()))
            .filter(|stem| !matches!(*stem, "capabilities" | "types" | "features" | "rules"))
            .map(str::to_string)
            .collect();

        let mut modules = BTreeSet::new();
        let mut ids: HashSet<String> = HashSet::new();

        for path in &files {
            self.check_module_file(path, caps, known, &mut modules, &mut ids);
        }
        self.check_api_table();
        // docs/api-reference.md cũng phải khớp registry (sinh lại bằng `api-doc`).
        let reference = self.root.join("docs").join("api-reference.md");
        if let Ok(committed) = std::fs::read_to_string(&reference) {
            match crate::apidoc::render(&self.root) {
                Ok(expected) => {
                    if committed.replace("\r\n", "\n") != expected {
                        self.fail(
                            "docs/api-reference.md lệch registry — chạy \
                             `cargo run -q -p flow-tools -- api-doc`"
                                .to_string(),
                        );
                    }
                }
                Err(e) => self.fail(format!("docs/api-reference.md: {e}")),
            }
        }

        for unused in module_names.difference(&modules) {
            self.fail(format!("file registry không có module hợp lệ: {unused}"));
        }
        modules
    }

    /// Kiểm một file module trong `registry/`: TOML, module/crate/version và toàn bộ API.
    fn check_module_file(
        &mut self,
        path: &Path,
        caps: &HashMap<String, String>,
        known: &BTreeSet<String>,
        modules: &mut BTreeSet<String>,
        ids: &mut HashSet<String>,
    ) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if matches!(
            path.file_stem().and_then(|s| s.to_str()),
            Some("capabilities") | Some("types") | Some("features") | Some("rules")
        ) {
            return;
        }
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) => {
                self.fail(format!("{name}: đọc lỗi: {e}"));
                return;
            }
        };
        let data: Value = match toml::from_str(&text) {
            Ok(value) => value,
            Err(e) => {
                self.fail(format!("{name}: TOML hỏng: {e}"));
                return;
            }
        };

        let module = data.get("module").and_then(Value::as_str).unwrap_or("");
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if module != stem {
            self.fail(format!("{name}: module={module:?} phải trùng tên file"));
        }
        let krate = data.get("crate").and_then(Value::as_str).unwrap_or("");
        if !allowed_crates().contains(&krate) {
            self.fail(format!(
                "{name}: crate={krate:?} phải là một trong {:?}",
                allowed_crates()
            ));
        }
        let version = data.get("version").and_then(Value::as_str).unwrap_or("");
        if !is_version(version) {
            self.fail(format!("{name}: version phải dạng x.y.z"));
        }
        modules.insert(module.to_string());
        if data.get("pure").is_some_and(|value| !value.is_bool()) {
            self.fail(format!("{name}: pure phải là bool"));
        }
        let module_obs = match check_module_observability(&name, data.get("observability")) {
            Ok(obs) => obs,
            Err(msg) => {
                self.fail(msg);
                None
            }
        };

        let apis = data
            .get("api")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if apis.is_empty() {
            self.fail(format!("{name}: module không có API nào"));
        }

        for api in &apis {
            self.check_api(&name, module, module_obs.as_deref(), api, caps, known, ids);
        }
    }

    /// Kiểm một API: id, rust, mô tả, capability, observability, tham số, returns và mutates.
    #[allow(clippy::too_many_arguments)]
    fn check_api(
        &mut self,
        name: &str,
        module: &str,
        module_obs: Option<&str>,
        api: &Value,
        caps: &HashMap<String, String>,
        known: &BTreeSet<String>,
        ids: &mut HashSet<String>,
    ) {
        let aid = api.get("id").and_then(Value::as_str).unwrap_or("");
        let shown = if aid.is_empty() { "<thiếu id>" } else { aid };
        let tag = format!("{name}: {shown}");

        if !aid.starts_with(&format!("{module}.")) {
            self.fail(format!("{tag}: id phải bắt đầu bằng {module:?}."));
        }
        if !ids.insert(aid.to_string()) {
            self.fail(format!("{tag}: trùng id"));
        }

        let rust = api.get("rust").and_then(Value::as_str).unwrap_or("");
        let want_prefix = format!("{}{module}::", module_prefix(module));
        if !rust.starts_with(&want_prefix) {
            self.fail(format!(
                "{tag}: rust phải bắt đầu bằng {want_prefix:?}, thấy {rust:?}"
            ));
        }
        // `r#loop`: API trùng từ khoá Rust thì registry ghi raw identifier.
        let rust_fn = rust
            .rsplit("::")
            .next()
            .unwrap_or("")
            .trim_start_matches("r#");
        let id_fn = aid
            .strip_prefix(&format!("{module}."))
            .unwrap_or("")
            .replace('.', "_");
        if rust_fn != id_fn {
            self.fail(format!("{tag}: tên hàm Rust {rust_fn:?} phải là {id_fn:?}"));
        }

        let desc = api.get("description").and_then(Value::as_str).unwrap_or("");
        let desc_len = desc.chars().count();
        if !(10..=140).contains(&desc_len) {
            self.fail(format!("{tag}: description phải là 1 câu 10..140 ký tự"));
        }

        let api_caps = string_list(api, "capabilities");
        for cap in &api_caps {
            if !caps.contains_key(cap) {
                self.fail(format!("{tag}: capability lạ {cap:?}"));
            }
        }

        // API cần quyền hoặc phá huỷ thì chạm ra ngoài: không thể thuần (docs/formal.md §2).
        if api.get("pure").and_then(Value::as_bool) == Some(true)
            && (!api_caps.is_empty()
                || api.get("destructive").and_then(Value::as_bool) == Some(true))
        {
            self.fail(format!(
                "{tag}: API có capability hoặc destructive không được `pure = true`"
            ));
        }

        if let Err(msg) = check_api_observability(&tag, aid, module_obs, api, &api_caps) {
            self.fail(msg);
        }

        let params = self.check_api_params(&tag, api);
        self.check_api_returns(&tag, api, known);

        if let Some(mutates) = api.get("mutates") {
            let text = mutates.as_str().unwrap_or("");
            let index = text
                .strip_prefix("arg")
                .filter(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
                .and_then(|rest| rest.parse::<usize>().ok());
            match index {
                Some(index) if index < params.len() => {
                    let ty = params[index]
                        .get("type")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    // `bytes` là kiểu move như list/map nên cũng sửa tại chỗ được
                    // (`bytes.push`), cùng luật "mutates chỉ trỏ vào kiểu container".
                    if ty != "list<T>" && ty != "map<string, T>" && ty != "bytes" {
                        self.fail(format!(
                            "{tag}: mutates trỏ vào tham số không phải list/map/bytes"
                        ));
                    }
                }
                _ => self.fail(format!("{tag}: mutates phải là argN trong phạm vi tham số")),
            }
        }

        if api.get("higher_order").and_then(Value::as_bool) == Some(true)
            && !params.iter().any(|param| {
                param
                    .get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|ty| ty.starts_with("fn("))
            })
        {
            self.fail(format!(
                "{tag}: higher_order nhưng không có tham số fn(...)"
            ));
        }

        for key in ["destructive", "higher_order", "pure"] {
            if api.get(key).is_some_and(|value| value.as_bool().is_none()) {
                self.fail(format!("{tag}: {key} phải là bool"));
            }
        }
    }

    /// Kiểm danh sách tham số của API, trả về `params` đã dựng để dùng tiếp.
    fn check_api_params(&mut self, tag: &str, api: &Value) -> Vec<Value> {
        let params: Vec<Value> = match api.get("params") {
            Some(Value::Array(items)) => items.clone(),
            Some(_) => {
                self.fail(format!("{tag}: thiếu params"));
                Vec::new()
            }
            None => {
                self.fail(format!("{tag}: thiếu params"));
                Vec::new()
            }
        };

        for param in &params {
            let pname = param.get("name").and_then(Value::as_str).unwrap_or("");
            let ptype = param.get("type").and_then(Value::as_str).unwrap_or("");
            if !is_param_name(pname) {
                self.fail(format!("{tag}: tên tham số không hợp lệ: {pname:?}"));
            }
            if ptype.is_empty() || !parse_type(ptype) {
                self.fail(format!(
                    "{tag}: kiểu tham số {pname:?} không hợp lệ: {ptype:?}"
                ));
            }
            let has_default = param.get("default").is_some();
            if has_default && param.get("required").and_then(Value::as_bool) == Some(true) {
                self.fail(format!("{tag}: tham số {pname} vừa default vừa required"));
            }
            if let Some(default) = param.get("default") {
                if !ptype.is_empty() && !default_matches(ptype, default) {
                    self.fail(format!(
                        "{tag}: default của {pname} không khớp kiểu {ptype}"
                    ));
                }
            }
            let has_min = param.get("min").is_some();
            let has_max = param.get("max").is_some();
            if (has_min || has_max) && ptype != "int" && ptype != "float" {
                self.fail(format!("{tag}: min/max chỉ dùng cho int/float ({pname})"));
            }
            if let (Some(min), Some(max)) = (as_f64(param.get("min")), as_f64(param.get("max"))) {
                if min > max {
                    self.fail(format!("{tag}: min > max ở {pname}"));
                }
            }
        }
        params
    }

    /// Kiểm `returns`/`errors` của API và luật `mutates_arg0` mà checker hỗ trợ.
    fn check_api_returns(&mut self, tag: &str, api: &Value, known: &BTreeSet<String>) {
        let returns = api.get("returns").and_then(Value::as_str);
        match returns {
            None => self.fail(format!("{tag}: returns không hợp lệ: {returns:?}")),
            Some(returns) if !parse_type(returns) => {
                self.fail(format!("{tag}: returns không hợp lệ: {returns:?}"))
            }
            Some(returns) if type_is_result(returns) => {
                if api.get("errors").is_none() {
                    self.fail(format!(
                        "{tag}: returns là result nhưng thiếu errors \
                         (dùng [] nếu không bao giờ fail)"
                    ));
                }
                let codes = string_list(api, "errors");
                for code in codes {
                    if !is_runtime_error_code(&code) {
                        self.fail(format!(
                            "{tag}: errors chỉ nhận E4xxx/E3002/E3003/E6020/E6021, thấy {code:?}"
                        ));
                    }
                    if !known.contains(&code) {
                        self.fail(format!(
                            "{tag}: mã lỗi {code} không có trong specs/errors.md"
                        ));
                    }
                }
            }
            Some(_) => {}
        }

        // Checker giữ danh sách API sửa-tại-chỗ (`mutates_arg0`) để bắt E2016; registry là
        // nguồn sự thật nên hai bên phải khớp — lệch là hỏng âm thầm (2026-12-14).
        if api.get("mutates").is_some() {
            let api_id = api
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let short = api_id.strip_prefix("core.").unwrap_or(&api_id).to_string();
            if !self.mutating.contains(&short) {
                self.fail(format!(
                    "{tag}: API có mutates nhưng compiler-v3/compiler/contract.flow chưa có trong `mutates_arg0` ({short})"
                ));
            }
        }
    }

    /// Bảng API của V3 phải khớp registry (sinh lại bằng `emit-api-table`).
    fn check_api_table(&mut self) {
        let table = self
            .root
            .join("compiler-v3")
            .join("compiler")
            .join("api_table.flow");
        if let Ok(committed) = std::fs::read_to_string(&table) {
            match crate::apitab::render(&self.root) {
                Ok(expected) => {
                    if committed.replace("\r\n", "\n") != expected {
                        self.fail(
                            "compiler-v3/compiler/api_table.flow lệch registry — chạy \
                             `cargo run -q -p flow-tools -- emit-api-table`"
                                .to_string(),
                        );
                    }
                }
                Err(e) => self.fail(format!("compiler-v3/compiler/api_table.flow: {e}")),
            }
        }
    }

    fn check_grammar(&mut self) {
        let path = self.root.join("specs").join("grammar.pest");
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                self.fail(format!("specs/grammar.pest: đọc lỗi: {e}"));
                return;
            }
        };
        let required = [
            "program",
            "use_decl",
            "module_path",
            "fn_decl",
            "enum_decl",
            "record_decl",
            "job_decl",
            "every_sched",
            "cron_sched",
            "block",
            "let_stmt",
            "assign_stmt",
            "if_stmt",
            "if_let",
            "for_stmt",
            "while_stmt",
            "every_stmt",
            "parallel_stmt",
            "try_stmt",
            "return_stmt",
            "match_expr",
            "pattern",
            "binary",
            "call",
            "list_lit",
            "map_lit",
            "record_lit",
            "lambda",
            "duration",
            "string",
            "ident",
            "ty",
            "kw_let",
            "kw_var",
            "kw_fn",
            "kw_if",
            "kw_parallel",
        ];
        for rule in required {
            if !has_rule_assignment(&text, rule) {
                self.fail(format!("grammar.pest: thiếu rule {rule:?}"));
            }
        }

        let keywords = keyword_rules(&text);
        if keywords.len() < 20 {
            self.fail(format!(
                "grammar.pest: chỉ có {} rule kw_*, cần >= 20",
                keywords.len()
            ));
        }

        match ident_rule_body(&text) {
            None => self.fail("grammar.pest: không đọc được rule ident"),
            Some(body) if body.contains("keyword") => {
                self.fail("grammar.pest: ident đang loại trừ keyword — từ khóa phải là mềm")
            }
            Some(_) => {}
        }

        for keyword in &keywords {
            if !keyword_rule_matches(&text, keyword) {
                self.fail(format!(
                    "grammar.pest: rule kw_{keyword} không khớp chữ '{keyword}'"
                ));
            }
        }
    }

    /// Mọi module trong registry phải được nêu tên trong `docs/ai-guide.md` và
    /// `specs/language.md`, dạng `` `tên` ``.
    ///
    /// Đây là mảnh còn thiếu của luật "docs đi kèm mọi thay đổi" (AGENTS.md): thêm module
    /// mới mà quên docs là **lỗi build**, không phải việc để sau. Tài liệu API đầy đủ vẫn
    /// tự sinh (`docs/api-reference.md`), còn đây là chỗ AI/người đọc đầu tiên.
    fn check_modules_doc(&mut self, modules: &BTreeSet<String>) {
        for doc in ["docs/ai-guide.md", "specs/language.md"] {
            let text = fs::read_to_string(self.root.join(doc)).unwrap_or_default();
            for module in modules_missing_from(&text, modules) {
                self.fail(format!(
                    "{doc}: thiếu module `{module}` — thêm module thì phải cập nhật tài liệu"
                ));
            }
        }
    }

    /// `docs/ai-guide.md` là thứ đầu tiên (thường là duy nhất) AI đọc: phải nhắc mọi mã lỗi, mọi capability, mọi
    /// lệnh CLI, và dòng "Trạng thái tài liệu" phải đúng phiên bản cùng số đếm thật.
    fn check_ai_guide(
        &mut self,
        modules: usize,
        caps: &HashMap<String, String>,
        known: &BTreeSet<String>,
    ) {
        const DOC: &str = "docs/ai-guide.md";
        let read = |path: &str| fs::read_to_string(self.root.join(path)).unwrap_or_default();
        let guide = read(DOC);
        let mut problems = Vec::new();
        for code in known.difference(&error_codes(&guide)) {
            problems.push(format!("{DOC}: thiếu mã lỗi {code} (bảng §6 hoặc §6.2)"));
        }
        for cap in caps.keys().filter(|cap| !guide.contains(cap.as_str())) {
            problems.push(format!("{DOC}: thiếu capability {cap} (§10.4)"));
        }
        let commands = cli_commands(&read("compiler-v3/cli/main.flow"));
        if commands.is_empty() {
            problems.push("compiler-v3/cli/main.flow: không đọc được lệnh nào từ `usage()`".into());
        }
        for command in commands {
            if !guide.contains(&format!("flow {command}")) {
                problems.push(format!("{DOC}: thiếu lệnh `flow {command}` (§10.2)"));
            }
        }
        let want = format!(
            "(v{}): **{modules} module, {} API, {} capability, {} mã lỗi**",
            env!("CARGO_PKG_VERSION"),
            total_apis(&self.root).unwrap_or(0),
            caps.len(),
            known.len()
        );
        if !guide.contains(&want) {
            problems.push(format!("{DOC}: §10 phải ghi \"{want}\""));
        }
        problems.sort();
        for problem in problems {
            self.fail(problem);
        }
    }

    fn check_capabilities_doc(&mut self, caps: &HashMap<String, String>) {
        let path = self.root.join("specs").join("capabilities.md");
        let text = fs::read_to_string(&path).unwrap_or_default();
        let mentioned = backticked_capabilities(&text);
        for cap in caps.keys() {
            if !mentioned.contains(cap) {
                self.fail(format!("specs/capabilities.md: thiếu capability {cap}"));
            }
        }
    }

    fn check_manifest(&mut self, path: &Path, caps: &HashMap<String, String>) -> Option<PathBuf> {
        let shown = path.display().to_string();
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) => {
                self.fail(format!("{shown}: đọc lỗi: {e}"));
                return None;
            }
        };
        let data: Value = match toml::from_str(&text) {
            Ok(value) => value,
            Err(e) => {
                self.fail(format!("{shown}: TOML hỏng: {e}"));
                return None;
            }
        };

        let src = data
            .get("project")
            .and_then(|project| project.get("src"))
            .and_then(Value::as_str);
        let Some(src) = src else {
            self.fail(format!("{shown}: thiếu [project] src"));
            return None;
        };
        let parent = path.parent().unwrap_or(Path::new("."));
        let root = parent.join(src);
        if !root.is_dir() {
            self.fail(format!(
                "{shown}: src={src:?} không phải thư mục (tính từ {})",
                parent.display()
            ));
            return None;
        }

        if let Some(table) = data.as_table() {
            for key in table.keys() {
                if !KNOWN_SECTIONS.contains(&key.as_str()) {
                    self.fail(format!("{shown}: bảng lạ [{key}]"));
                }
            }
        }

        if let Some(perms) = data.get("permissions").and_then(Value::as_table) {
            for (name, value) in perms {
                let Some(kind) = caps.get(name) else {
                    self.fail(format!("{shown}: capability lạ {name:?}"));
                    continue;
                };
                if kind == "boolean" {
                    if !value.is_bool() {
                        self.fail(format!("{shown}: {name} là boolean, phải là true/false"));
                    }
                } else {
                    let ok = value
                        .as_array()
                        .is_some_and(|items| items.iter().all(Value::is_str));
                    if !ok {
                        self.fail(format!("{shown}: {name} là scoped, phải là list<string>"));
                    }
                }
            }
        }

        Some(root)
    }

    fn check_projects(&mut self, modules: &BTreeSet<String>, caps: &HashMap<String, String>) {
        let mut manifests = Vec::new();
        if let Ok(entries) = fs::read_dir(&self.root) {
            for entry in entries.flatten() {
                let manifest = entry.path().join("Flow.toml");
                if manifest.is_file() {
                    manifests.push(manifest);
                }
            }
        }
        manifests.sort();

        for manifest in manifests {
            let Some(root) = self.check_manifest(&manifest, caps) else {
                continue;
            };
            let mut sources = Vec::new();
            collect_flow_files(&root, &mut sources);
            sources.sort();
            for path in sources {
                let text = match fs::read_to_string(&path) {
                    Ok(text) => text,
                    Err(e) => {
                        self.fail(format!("{}: đọc lỗi: {e}", self.relative(&path)));
                        continue;
                    }
                };
                self.check_shape(&path, &text);
                for raw in use_paths(&text) {
                    let parts: Vec<&str> = raw.split('.').collect();
                    if parts.len() == 1 {
                        if !modules.contains(&raw) {
                            self.fail(format!(
                                "{}: use module dựng sẵn lạ {raw:?}",
                                self.relative(&path)
                            ));
                        }
                        continue;
                    }
                    let mut target = root.clone();
                    for part in &parts {
                        target.push(part);
                    }
                    target.set_extension("flow");
                    if !target.is_file() {
                        self.fail(format!(
                            "{}: use {} nhưng không có {}",
                            self.relative(&path),
                            raw,
                            self.relative(&target)
                        ));
                    }
                }
            }
        }
    }

    /// Smoke test cú pháp: delimiter cân, không có `;`.
    fn check_shape(&mut self, path: &Path, text: &str) {
        let code = strip_code(text);
        let mut stack: Vec<(char, usize)> = Vec::new();
        let mut line = 1usize;
        for ch in code.chars() {
            match ch {
                '\n' => line += 1,
                '(' | '[' | '{' => stack.push((ch, line)),
                ')' | ']' | '}' => {
                    let expected = match ch {
                        ')' => '(',
                        ']' => '[',
                        _ => '{',
                    };
                    match stack.pop() {
                        Some((open, _)) if open == expected => {}
                        _ => {
                            self.fail(format!(
                                "{}:{line}: đóng '{ch}' không khớp",
                                self.relative(path)
                            ));
                            return;
                        }
                    }
                }
                ';' => {
                    self.fail(format!(
                        "{}:{line}: ngôn ngữ không có dấu ';'",
                        self.relative(path)
                    ));
                    return;
                }
                _ => {}
            }
        }
        if let Some((open, opened)) = stack.last() {
            self.fail(format!(
                "{}:{opened}: '{open}' chưa được đóng",
                self.relative(path)
            ));
        }
    }

    fn check_rust_functions(&mut self) {
        let registry = self.root.join("registry");
        for path in toml_files(&registry, self) {
            if matches!(
                path.file_stem().and_then(|s| s.to_str()),
                Some("capabilities") | Some("types") | Some("features") | Some("rules")
            ) {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(data) = toml::from_str::<Value>(&text) else {
                continue; // check_registry đã báo lỗi TOML
            };
            if data.get("crate").and_then(Value::as_str) != Some("flow_std") {
                // API của flow-core (core.*, log.*) là builtin của compiler.
                continue;
            }
            let module = data.get("module").and_then(Value::as_str).unwrap_or("");
            let source = self
                .root
                .join("crates")
                .join("flow-std")
                .join("src")
                .join(format!("{module}.rs"));
            let shown = path.file_name().map(|n| n.to_string_lossy().into_owned());
            let shown = shown.unwrap_or_default();
            let source_text = match fs::read_to_string(&source) {
                Ok(text) => text,
                Err(_) => {
                    self.fail(format!("{shown}: thiếu source {}", self.relative(&source)));
                    continue;
                }
            };
            for api in data
                .get("api")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
            {
                let rust = api.get("rust").and_then(Value::as_str).unwrap_or("");
                let function = rust.rsplit("::").next().unwrap_or("");
                let plain = format!("pub fn {function}(");
                let generic = format!("pub fn {function}<");
                let raw_plain = format!("pub fn r#{function}(");
                let future = format!("pub async fn {function}(");
                if !source_text.contains(&plain)
                    && !source_text.contains(&generic)
                    && !source_text.contains(&raw_plain)
                    && !source_text.contains(&future)
                {
                    self.fail(format!(
                        "{shown}: {} ghi rust={rust:?} nhưng {} không có {plain:?}",
                        api.get("id").and_then(Value::as_str).unwrap_or(""),
                        self.relative(&source)
                    ));
                }
            }
        }
    }

    /// Mọi API chạy native có capability trong registry phải có lời kiểm quyền lúc chạy
    /// trong `crates/flow-std/src/<module>.rs` (và bản `_linux.rs` nếu có).
    fn check_runtime_capabilities(&mut self) {
        let registry = self.root.join("registry");
        for path in toml_files(&registry, self) {
            if matches!(
                path.file_stem().and_then(|s| s.to_str()),
                Some("capabilities") | Some("types") | Some("features") | Some("rules")
            ) {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(data) = toml::from_str::<Value>(&text) else {
                continue;
            };
            if data.get("crate").and_then(Value::as_str) != Some("flow_std") {
                continue;
            }
            let module = data.get("module").and_then(Value::as_str).unwrap_or("");
            let shown = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let std_src = self.root.join("crates").join("flow-std").join("src");
            let mut sources = vec![std_src.join(format!("{module}.rs"))];
            let linux_source = std_src.join(format!("{module}_linux.rs"));
            if linux_source.is_file() {
                sources.push(linux_source);
            }
            let loaded: Vec<(PathBuf, String)> = sources
                .into_iter()
                .filter_map(|p| fs::read_to_string(&p).ok().map(|s| (p, s)))
                .collect();
            for api in data
                .get("api")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
            {
                let aid = api
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("<thiếu id>");
                for cap in string_list(&api, "capabilities") {
                    if is_runtime_cap_exempt(&cap) {
                        continue;
                    }
                    for (source_path, source_text) in &loaded {
                        if !source_checks_capability(source_text, &cap) {
                            self.fail(format!(
                                "{shown}: API {aid} khai capability {cap:?} nhưng {} không có lời kiểm quyền lúc chạy",
                                self.relative(source_path)
                            ));
                        }
                    }
                }
            }
        }
    }
}

/// Capability miễn trừ kiểm lúc chạy ở `flow-std` (chỉ kiểm lúc check hoặc do nền tảng cô lập).
const RUNTIME_CAP_EXEMPT: &[(&str, &str)] = &[
    ("web.canvas", "chỉ wasm, trình duyệt cô lập"),
    ("web.gpu", "chỉ wasm, trình duyệt cô lập"),
    ("thread.spawn", "chỉ kiểm lúc check"),
];

fn is_runtime_cap_exempt(cap: &str) -> bool {
    RUNTIME_CAP_EXEMPT.iter().any(|(name, _)| *name == cap)
}

/// Kiểm file nguồn Rust có gọi kiểm quyền lúc chạy cho `cap` không.
///
/// Chấp nhận: gọi trực tiếp `grants::allows("<cap>"`, gọi helper chung `require_grant("<cap>"`,
/// hoặc helper cục bộ `require("<cap>"` trong cùng file có gọi `grants::allows(`.
/// Chỉ xét phần ngoài comment dòng (`//`) để tránh khớp nhầm ghi chú.
fn source_checks_capability(source: &str, cap: &str) -> bool {
    let code: String = source
        .lines()
        .map(|line| line.split("//").next().unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n");
    let direct = format!("grants::allows(\"{cap}\"");
    let shared = format!("require_grant(\"{cap}\"");
    if code.contains(&direct) || code.contains(&shared) {
        return true;
    }
    let local = format!("require(\"{cap}\"");
    code.contains(&local) && code.contains("grants::allows(")
}

fn module_prefix(module: &str) -> &'static str {
    // Crate lấy từ chính file registry (`crate = "…"`), không cần bảng cứng: thêm module mới
    // chỉ cần khai đúng `crate` trong TOML.
    match registry_crate(module).as_deref() {
        Some("flow_core") => "flow_core::",
        _ => "flow_std::",
    }
}

fn as_f64(value: Option<&Value>) -> Option<f64> {
    value.and_then(|value| {
        value
            .as_float()
            .or_else(|| value.as_integer().map(|i| i as f64))
    })
}

/// Mỗi kiểu opaque phải có thật trong Rust: kiểm `pub struct|enum|type <Tên>` trong crate
/// mà đường dẫn `rust` trỏ tới (`flow_std::…` → `crates/flow-std`, `flow_core::…` →
/// `crates/flow-core`). Lệch nghĩa là codegen sinh kiểu không tồn tại.
fn check_opaque_types(checker: &mut Checker) {
    for (name, rust) in opaque_types() {
        let crate_dir = if rust.starts_with("flow_core::") {
            "crates/flow-core/src"
        } else if rust.starts_with("flow_std::") {
            "crates/flow-std/src"
        } else {
            checker.fail(format!("types.toml: {name}: rust phải bắt đầu bằng flow_core:: hoặc flow_std::, thấy {rust}"));
            continue;
        };
        let mut found = false;
        let dir = checker.root.join(crate_dir);
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                    continue;
                }
                let Ok(text) = fs::read_to_string(&path) else {
                    continue;
                };
                for kind in ["struct", "enum", "type"] {
                    if text.contains(&format!("pub {kind} {name}")) {
                        found = true;
                    }
                }
            }
        }
        if !found {
            checker.fail(format!(
                "types.toml: {name}: không thấy `pub struct|enum|type {name}` trong {crate_dir}"
            ));
        }
    }
}
fn toml_files(dir: &Path, checker: &mut Checker) -> Vec<PathBuf> {
    let mut files = Vec::new();
    match fs::read_dir(dir) {
        Ok(entries) => {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("toml") {
                    files.push(path);
                }
            }
        }
        Err(e) => {
            checker.fail(format!("{}: đọc lỗi: {e}", dir.display()));
        }
    }
    files.sort();
    files
}

/// Chuỗi đặc trưng của text bị double-encode UTF-8 (mojibake).
///
/// Viết bằng escape để chính file này không bị gate bắt. Chỉ dùng chuỗi nhiều ký tự: `Ã` trần
/// không dùng được vì "ĐÃ" là chữ Việt hợp lệ.
const MOJIBAKE_MARKERS: [&str; 9] = [
    "\u{e1}\u{ba}",
    "\u{e1}\u{bb}",
    "\u{c4}\u{2018}",
    "\u{c6}\u{b0}",
    "\u{e2}\u{20ac}",
    "\u{c3}\u{a2}",
    "\u{c3}\u{a1}",
    "\u{c3}\u{a9}",
    "\u{c3}\u{b3}",
];

/// Dòng (1-based) có dấu hiệu mojibake. Hàm thuần để test được.
fn mojibake_lines(text: &str) -> Vec<usize> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| MOJIBAKE_MARKERS.iter().any(|marker| line.contains(marker)))
        .map(|(index, _)| index + 1)
        .collect()
}

/// Gate: link markdown tương đối trong docs/specs/README phải trỏ tới file có thật.
///
/// Sinh ra từ lỗi thật: README trỏ `crates/flow-compiler/src/fmt.rs` (crate đã xoá) và
/// `docs/bootstrap-gaps.md` (đúng là `specs/…`) — người đọc bấm vào là 404.
fn check_doc_links(checker: &mut Checker) {
    let mut files = Vec::new();
    for dir in ["docs", "specs"] {
        collect_markdown(&checker.root.join(dir), &mut files);
    }
    for name in ["README.md", "AGENTS.md", "PLAN.md"] {
        let path = checker.root.join(name);
        if path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    files.dedup();

    for path in files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let rel = path.strip_prefix(&checker.root).unwrap_or(&path);
        for target in markdown_links(&text) {
            if target.starts_with("http://")
                || target.starts_with("https://")
                || target.starts_with("mailto:")
                || target.starts_with('#')
            {
                continue;
            }
            let resolved = path.parent().unwrap_or(&checker.root).join(&target);
            if !resolved.exists() {
                checker.fail(format!(
                    "{}: link gãy tới '{}' (không có file)",
                    rel.display(),
                    target
                ));
            }
        }
    }
}

/// Tên lệnh trong `usage()` của CLI: mỗi dòng trợ giúp dạng `print("  flow <lệnh> …")`.
fn cli_commands(source: &str) -> BTreeSet<String> {
    source
        .lines()
        .filter_map(|line| line.trim().strip_prefix("print(\"  flow "))
        .filter_map(|rest| rest.split([' ', '"']).next())
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

/// Đích của các link markdown dạng `[chữ](đích)`, bỏ phần `#anchor`.
pub(crate) fn markdown_links(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("](") {
        let after = &rest[open + 2..];
        let Some(close) = after.find(')') else {
            break;
        };
        let target = after[..close].trim();
        let target = target.split('#').next().unwrap_or("").trim();
        if !target.is_empty() {
            out.push(target.to_string());
        }
        rest = &after[close + 1..];
    }
    out
}

fn collect_markdown(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_markdown(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("md") {
            out.push(path);
        }
    }
}

/// Gate: mọi file text trong repo phải là UTF-8 sạch, không còn mojibake.
///
/// Sinh ra từ lỗi thật: `compiler-v3/compiler/parser.flow` bị lưu sai mã hoá nên lỗi cú pháp in ra
/// ký tự rác thay vì "cần (".
fn check_encoding(checker: &mut Checker) {
    let mut files = Vec::new();
    for dir in [
        "compiler-v3",
        "crates",
        "docs",
        "specs",
        "registry",
        "examples",
        "demos",
        "packages",
        "tests",
        "bootstrap",
    ] {
        collect_source_files(&checker.root.join(dir), &mut files);
    }
    for name in ["README.md", "AGENTS.md", "PLAN.md"] {
        files.push(checker.root.join(name));
    }
    files.sort();
    files.dedup();

    let mut reported = 0;
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let rel = path.strip_prefix(&checker.root).unwrap_or(&path);
        for line in mojibake_lines(&text) {
            checker.fail(format!(
                "{}:{line}: text bị lỗi mã hoá (mojibake) — lưu lại bằng UTF-8",
                rel.display()
            ));
            reported += 1;
            if reported >= 20 {
                checker.fail("… còn nữa; sửa hết rồi chạy lại".to_string());
                return;
            }
        }
    }
}

/// File text của repo: `.flow`, `.md`, `.toml`, `.rs`. Bỏ thư mục build/artifact.
fn collect_source_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if matches!(name, "target" | "build" | "dist" | "node_modules" | ".git") {
                continue;
            }
            collect_source_files(&path, out);
        } else if matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("flow" | "md" | "toml" | "rs")
        ) {
            out.push(path);
        }
    }
}

fn collect_flow_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_flow_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("flow") {
            out.push(path);
        }
    }
}

/// Rule `name =` ở đầu dòng/cách khoảng trắng, không khớp phần đuôi của tên khác.
fn has_rule_assignment(text: &str, rule: &str) -> bool {
    let mut from = 0;
    while let Some(rel) = text[from..].find(rule) {
        let start = from + rel;
        let before_ok = start == 0
            || text[..start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_whitespace() || c == ')');
        let after = &text[start + rule.len()..];
        let boundary_ok = after.chars().next().is_none_or(|c| !is_ident_char(c));
        if before_ok && boundary_ok && after.trim_start().starts_with('=') {
            return true;
        }
        from = start + rule.len();
    }
    false
}

fn keyword_rules(text: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut from = 0;
    while let Some(rel) = text[from..].find("kw_") {
        let start = from + rel;
        let before_ok = start == 0
            || text[..start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_whitespace() || c == '(' || c == ')');
        let rest = &text[start + 3..];
        let name: String = rest.chars().take_while(|c| is_ident_char(*c)).collect();
        if before_ok && !name.is_empty() && assign_body(&rest[name.len()..]).is_some() {
            names.insert(name.clone());
        }
        from = start + 3 + name.len().max(1);
    }
    names
}

fn ident_rule_body(text: &str) -> Option<&str> {
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("ident") else {
            continue;
        };
        let Some(rest) = assign_body(rest) else {
            continue;
        };
        if let Some(end) = rest.find('}') {
            return Some(&rest[..end]);
        }
    }
    None
}

/// Phần sau `=@{` (cho phép khoảng trắng quanh `=` như trong grammar.pest).
fn assign_body(after_name: &str) -> Option<&str> {
    after_name
        .trim_start()
        .strip_prefix('=')?
        .trim_start()
        .strip_prefix("@{")
}

fn keyword_rule_matches(text: &str, keyword: &str) -> bool {
    let needle = format!("kw_{keyword}");
    let mut from = 0;
    while let Some(rel) = text[from..].find(&needle) {
        let start = from + rel;
        let after = &text[start + needle.len()..];
        let Some(rest) = assign_body(after) else {
            from = start + needle.len();
            continue;
        };
        if rest.trim_start().starts_with(&format!("\"{keyword}\"")) {
            return true;
        }
        from = start + needle.len();
    }
    false
}

/// Capability được nhắc trong backtick, dạng `mod.ten`.
/// Module (dạng `` `tên` ``) chưa được nêu trong một tài liệu hướng dẫn.
fn modules_missing_from(text: &str, modules: &BTreeSet<String>) -> Vec<String> {
    modules
        .iter()
        .filter(|module| !text.contains(&format!("`{module}`")))
        .cloned()
        .collect()
}
fn backticked_capabilities(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for part in text.split('`').skip(1).step_by(2) {
        if is_capability_id(part.trim()) {
            found.insert(part.trim().to_string());
        }
    }
    found
}

/// Bỏ comment và nội dung string để chỉ còn token thật.
fn strip_code(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if ch == '"' {
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                i += if chars[i] == '\\' { 2 } else { 1 };
            }
            i += 1;
            out.push(' ');
        } else {
            out.push(ch);
            i += 1;
        }
    }
    out
}

/// Dòng `use <path>` → đường dẫn module.
fn use_paths(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim_start().strip_prefix("use") else {
            continue;
        };
        if !rest.starts_with(|c: char| c.is_whitespace()) {
            continue;
        }
        let rest = rest.trim_start();
        let mut path = String::new();
        for ch in rest.chars() {
            if path.is_empty() {
                if !is_ident_start(ch) {
                    break;
                }
                path.push(ch);
            } else if is_ident_char(ch) || ch == '.' {
                path.push(ch);
            } else {
                break;
            }
        }
        if !path.is_empty() {
            out.push(path);
        }
    }
    out
}

pub fn run(root: &Path) -> bool {
    let mut checker = Checker {
        root: root.to_path_buf(),
        errors: Vec::new(),
        mutating: mutating_names(root),
    };
    match load_registry_crates(root) {
        Ok(crates) => {
            let _ = REGISTRY_CRATES.set(crates);
        }
        Err(e) => checker.fail(format!("registry: {e}")),
    }
    let caps = checker.load_capabilities();
    let known = checker.load_error_codes();
    let modules = checker.check_registry(&caps, &known);
    checker.check_grammar();
    checker.check_capabilities_doc(&caps);
    checker.check_modules_doc(&modules);
    checker.check_ai_guide(modules.len(), &caps, &known);
    checker.check_projects(&modules, &caps);
    checker.check_rust_functions();
    checker.check_runtime_capabilities();
    check_opaque_types(&mut checker);
    checker.check_rules(&known);
    check_encoding(&mut checker);
    check_doc_links(&mut checker);

    let total = match total_apis(root) {
        Ok(total) => total,
        Err(e) => {
            checker.fail(format!("registry: {e}"));
            0
        }
    };
    if !checker.errors.is_empty() {
        println!("FAIL — {} lỗi", checker.errors.len());
        for error in &checker.errors {
            println!("  - {error}");
        }
        return false;
    }

    println!(
        "OK — {} module, {total} API, {} capability, {} mã lỗi trong spec",
        modules.len(),
        caps.len(),
        known.len()
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Thêm module mà quên docs là lỗi build: đây là cái bắt lỗi đó.
    #[test]
    fn module_docs_gate_lists_missing_modules() {
        let mut modules = BTreeSet::new();
        for name in ["fs", "web", "thread"] {
            modules.insert(name.to_string());
        }
        let doc = "module dựng sẵn: `fs`, `thread`";
        assert_eq!(modules_missing_from(doc, &modules), vec!["web".to_string()]);
        assert!(modules_missing_from("`fs` `web` `thread`", &modules).is_empty());
        // Tên trần không tính: phải đúng dạng `tên` để khỏi khớp nhầm trong câu.
        assert_eq!(modules_missing_from("fs web thread", &modules).len(), 3);
    }

    #[test]
    fn cli_commands_come_from_usage() {
        let source = "fn usage() {\n    print(\"  flow --version\")\n    print(\"  flow test [--cases <n>]\")\n    print(\"  Bỏ tên file\")\n}";
        let names: Vec<String> = cli_commands(source).into_iter().collect();
        assert_eq!(names, vec!["--version", "test"]);
    }

    #[test]
    fn split_top_respects_nesting() {
        assert_eq!(
            split_top("map<string, list<int>>", ','),
            vec!["map<string, list<int>>"]
        );
        assert_eq!(
            split_top("map<string,int>, error", ','),
            vec!["map<string,int>", "error"]
        );
        assert_eq!(split_top("int, error", ','), vec!["int", "error"]);
    }

    #[test]
    fn type_parser_accepts_registry_shapes() {
        assert!(parse_type("int"));
        assert!(parse_type("list<string>"));
        assert!(parse_type("map<string, T>"));
        assert!(parse_type("result<unit, error>"));
        assert!(parse_type("option<bytes>"));
        assert!(parse_type("fn(T) -> U"));
        assert!(parse_type("fn(list<int>) -> int"));
        assert!(parse_type(
            "JsonValue | string | int | float | bool | list<T> | map<string, T>"
        ));
        assert!(!parse_type("list<>"));
        assert!(!parse_type("result<int>"));
        assert!(!parse_type("map<int, T>"));
        assert!(!parse_type("Nope"));
        // Giữ đúng hành vi cũ: type fn nhiều tham số chưa biểu đạt được.
        assert!(!parse_type("fn(list<int>, T) -> list<T>"));
    }

    #[test]
    fn error_codes_need_word_boundaries() {
        let codes = error_codes("E2001 E5004x AE2002 E3002.");
        assert!(codes.contains("E2001"));
        assert!(codes.contains("E3002"));
        assert!(!codes.contains("E2002"));
        assert!(!codes.contains("E5004"));
    }

    #[test]
    fn strip_code_ignores_comments_and_strings() {
        let code = strip_code("let a = \"x;y\" // b; c\nlet b = 1");
        assert!(!code.contains(';'));
        assert!(code.contains("let b = 1"));
    }

    #[test]
    fn duration_default_shape() {
        assert!(is_duration_literal("500ms"));
        assert!(is_duration_literal("2m"));
        assert!(!is_duration_literal("2"));
        assert!(!is_duration_literal("s2"));
    }

    /// Gate mã hoá: bắt dòng mojibake, không bắt chữ Việt hợp lệ có "ĐÃ".
    ///
    /// Chuỗi mojibake viết bằng escape để chính file này không bị gate bắt.
    #[test]
    fn mojibake_lines_finds_double_encoded_text() {
        let bad =
            "// Parser V2 \u{e2}\u{20ac}\u{2014} h\u{e1}\u{ba}\u{a1} token\nlet ok = \"ĐÃ BẬT\"\n";
        assert_eq!(mojibake_lines(bad), vec![1]);
        assert!(mojibake_lines("// Parser V2 — hạ token\nlet ok = \"ĐÃ BẬT\"\n").is_empty());
    }

    /// Gate link docs: tách đúng đích link, bỏ anchor và giữ link ngoài.
    #[test]
    fn markdown_links_finds_targets() {
        let text = "xem [spec](specs/language.md) và [muc](#muc) và [web](https://a.b/c)";
        assert_eq!(
            markdown_links(text),
            vec!["specs/language.md".to_string(), "https://a.b/c".to_string()]
        );
    }

    #[test]
    fn use_paths_skip_keyword_prefixes() {
        assert_eq!(
            use_paths("use helpers.text\nuser = 1"),
            vec!["helpers.text"]
        );
    }

    #[test]
    fn runtime_capability_check_matches_direct_and_helpers() {
        assert!(source_checks_capability(
            "if !flow_core::grants::allows(\"process.spawn\", cmd) {}",
            "process.spawn"
        ));
        assert!(source_checks_capability(
            "crate::require_grant(\"ui.show\", \"gui.window\")?;",
            "ui.show"
        ));
        assert!(source_checks_capability(
            "fn require(c: &str) { flow_core::grants::allows(c, \"\"); }\nrequire(\"fs.read\", p)?;",
            "fs.read"
        ));
        assert!(!source_checks_capability(
            "// flow_core::grants::allows(\"ui.show\", \"gui.window\")",
            "ui.show"
        ));
        assert!(!source_checks_capability(
            "require(\"fs.read\", p)?;",
            "fs.read"
        ));
        assert!(is_runtime_cap_exempt("web.canvas"));
        assert!(is_runtime_cap_exempt("web.gpu"));
        assert!(is_runtime_cap_exempt("thread.spawn"));
        assert!(!is_runtime_cap_exempt("process.spawn"));
        assert!(!is_runtime_cap_exempt("ui.show"));
    }

    #[test]
    fn observability_checks_inheritance_and_forbidden_pure() {
        assert_eq!(check_module_observability("m.toml", None), Ok(None));
        assert_eq!(
            check_module_observability("m.toml", Some(&Value::String("pure".into()))),
            Ok(Some("pure".to_string()))
        );
        assert_eq!(
            check_module_observability("m.toml", Some(&Value::String("traced".into()))),
            Ok(Some("traced".to_string()))
        );
        assert!(check_module_observability("m.toml", Some(&Value::String("off".into()))).is_err());
        assert!(check_module_observability("m.toml", Some(&Value::Boolean(true))).is_err());

        let plain: Value = toml::from_str("id = \"core.bytes.push_u32\"").expect("toml");
        assert!(check_api_observability("t", "core.bytes.push_u32", None, &plain, &[]).is_err());
        assert!(
            check_api_observability("t", "core.bytes.push_u32", Some("pure"), &plain, &[]).is_ok()
        );

        let bad_off: Value = toml::from_str("observability = \"off\"").expect("toml");
        assert!(
            check_api_observability("t", "core.str.join", Some("pure"), &bad_off, &[]).is_err()
        );

        let pure_api: Value = toml::from_str("observability = \"pure\"").expect("toml");
        let fs_caps = vec!["fs.read".to_string()];
        assert!(check_api_observability("t", "fs.read_text", None, &pure_api, &fs_caps).is_err());
        assert!(check_api_observability("t", "json.parse", None, &pure_api, &[]).is_err());
        assert!(check_api_observability("t", "sql.int", None, &pure_api, &[]).is_err());
        assert!(check_api_observability("t", "core.print", Some("pure"), &plain, &[]).is_err());
        assert!(check_api_observability("t", "core.sleep", Some("pure"), &plain, &[]).is_err());

        let traced_override: Value = toml::from_str("observability = \"traced\"").expect("toml");
        assert!(
            check_api_observability("t", "core.print", Some("pure"), &traced_override, &[]).is_ok()
        );

        let destructive_pure: Value =
            toml::from_str("destructive = true\nobservability = \"pure\"").expect("toml");
        assert!(check_api_observability("t", "custom.op", None, &destructive_pure, &[]).is_err());

        let cap_pure: Value = toml::from_str("observability = \"pure\"").expect("toml");
        let env_caps = vec!["env.read".to_string()];
        assert!(check_api_observability("t", "custom.op", None, &cap_pure, &env_caps).is_err());
    }
}
