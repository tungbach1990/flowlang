//! Benchmark: build + chạy 50 task, đo build/run/size, ngân sách `ai context`,
//! ghi JSON và (tuỳ chọn) `docs/kpi.md`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value as Json};

use crate::common::{self, EXE};

/// Ngân sách context của `flow ai context` (PLAN §10): 3 module ≤4k token,
/// 1 module ≤1.5k. Token là proxy ceil(ký tự / 4) — không phải tokenizer.
const CONTEXT_BUDGETS: &[(&[&str], usize)] = &[(&["fs", "http", "log"], 4000), (&["json"], 1500)];

const MANIFEST: &str = r#"[project]
name = "{name}"
version = "0.1.0"
src = "src"

[runtime]
max_concurrency = 4

[permissions]
"fs.read" = ["{scope}"]
"fs.write" = ["{scope}"]
"fs.delete" = ["{scope}"]
"process.spawn" = true
"env.read" = true
"#;

struct Task {
    name: String,
    /// Đề bài cho model (dùng cho `--emit-prompts`); **không** kèm lời giải.
    prompt: String,
    main: Option<String>,
    src: Vec<(String, String)>,
    out: String,
    args: Vec<String>,
    env: Vec<(String, String)>,
    exit: i64,
    stderr_has: Option<String>,
}

struct Outcome {
    name: String,
    ok: bool,
    build_ms: Option<f64>,
    run_ms: Option<f64>,
    bytes: Option<u64>,
    error: Option<String>,
}

fn safe_name(name: &str) -> String {
    name.chars()
        .map(|ch| if ch.is_alphanumeric() { ch } else { '_' })
        .collect()
}

fn validate_relative(relative: &str) -> Result<(), String> {
    let path = Path::new(relative);
    if relative.is_empty() || path.is_absolute() || path.components().count() == 0 {
        return Err(format!("đường dẫn source không hợp lệ: {relative:?}"));
    }
    for component in path.components() {
        if component.as_os_str() == ".." {
            return Err(format!("đường dẫn source thoát thư mục: {relative:?}"));
        }
    }
    Ok(())
}

fn str_list(value: Option<&toml::Value>) -> Vec<String> {
    value
        .and_then(toml::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(toml::Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn str_map(value: Option<&toml::Value>) -> Vec<(String, String)> {
    value
        .and_then(toml::Value::as_table)
        .map(|table| {
            table
                .iter()
                .map(|(key, value)| (key.clone(), value.as_str().unwrap_or("").to_string()))
                .collect()
        })
        .unwrap_or_default()
}

fn parse_tasks(root: &Path) -> Result<Vec<Task>, String> {
    let path = root.join("tests").join("benchmark").join("tasks.toml");
    let text = fs::read_to_string(&path).map_err(|e| format!("đọc {}: {e}", path.display()))?;
    let data: toml::Value =
        toml::from_str(&text).map_err(|e| format!("{}: TOML hỏng: {e}", path.display()))?;
    let entries = data
        .get("task")
        .and_then(toml::Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut tasks = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in entries {
        let name = entry
            .get("name")
            .and_then(toml::Value::as_str)
            .unwrap_or("")
            .to_string();
        if name.is_empty() {
            return Err("tasks.toml: task thiếu name".to_string());
        }
        let key = safe_name(&name);
        if key.is_empty() || key.starts_with('.') || key == ".." {
            return Err(format!(
                "tasks.toml: tên task không dùng làm thư mục được: {name:?}"
            ));
        }
        if !seen.insert(key) {
            return Err(format!("tasks.toml: trùng tên sau chuẩn hoá: {name:?}"));
        }
        let src = str_map(entry.get("src"));
        for (relative, _) in &src {
            validate_relative(relative)?;
        }
        tasks.push(Task {
            name,
            prompt: entry
                .get("prompt")
                .and_then(toml::Value::as_str)
                .unwrap_or("")
                .to_string(),
            main: entry
                .get("main")
                .and_then(toml::Value::as_str)
                .map(str::to_string),
            src,
            out: entry
                .get("out")
                .and_then(toml::Value::as_str)
                .unwrap_or("")
                .to_string(),
            args: str_list(entry.get("args")),
            env: str_map(entry.get("env")),
            exit: entry
                .get("exit")
                .and_then(toml::Value::as_integer)
                .unwrap_or(0),
            stderr_has: entry
                .get("stderr_has")
                .and_then(toml::Value::as_str)
                .map(str::to_string),
        });
    }
    Ok(tasks)
}

fn posix(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Đọc bài làm của model: `<dir>/<tên>.flow` hoặc `<dir>/<tên>/**/*.flow`.
fn read_solution(dir: &Path, name: &str) -> Result<Vec<(String, String)>, String> {
    let key = safe_name(name);
    let single = dir.join(format!("{key}.flow"));
    if single.is_file() {
        let text =
            fs::read_to_string(&single).map_err(|e| format!("đọc {}: {e}", single.display()))?;
        return Ok(vec![("main.flow".to_string(), text)]);
    }
    let folder = dir.join(&key);
    if folder.is_dir() {
        let mut files = Vec::new();
        collect_flow_files(&folder, &folder, &mut files)?;
        if files.is_empty() {
            return Err(format!("{} không có file .flow", folder.display()));
        }
        return Ok(files);
    }
    Err("chưa có bài làm".to_string())
}

fn collect_flow_files(
    dir: &Path,
    base: &Path,
    out: &mut Vec<(String, String)>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("đọc {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("đọc {}: {e}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            collect_flow_files(&path, base, out)?;
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some("flow") {
            continue;
        }
        let relative = path
            .strip_prefix(base)
            .map_err(|_| format!("đường dẫn ngoài {}: {}", base.display(), path.display()))?
            .to_string_lossy()
            .replace('\\', "/");
        validate_relative(&relative)?;
        let text = fs::read_to_string(&path).map_err(|e| format!("đọc {}: {e}", path.display()))?;
        out.push((relative, text));
    }
    Ok(())
}

/// Ghi đề bài cho model, **không kèm lời giải** (`--emit-prompts`).
fn emit_prompts(tasks: &[Task], dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("tạo {}: {e}", dir.display()))?;
    for task in tasks {
        let mut text = format!("# {}\n\n{}\n\n## Ràng buộc\n", task.name, task.prompt);
        text.push_str("- Viết chương trình bằng Flow vào `src/main.flow`.\n");
        text.push_str("- Quyền `fs`, `process`, `env` đã được cấp; không cần sửa `Flow.toml`.\n");
        if !task.args.is_empty() {
            text.push_str(&format!(
                "- Chương trình nhận tham số: `{}` (`<dir>` là thư mục dữ liệu).\n",
                task.args.join(" ")
            ));
        }
        for (key, value) in &task.env {
            text.push_str(&format!("- Biến môi trường `{key}={value}`.\n"));
        }
        if task.exit != 0 {
            text.push_str(&format!(
                "- Chương trình phải thoát với mã {}.\n",
                task.exit
            ));
        }
        if let Some(stderr) = &task.stderr_has {
            text.push_str(&format!("- stderr phải chứa: `{stderr}`.\n"));
        }
        text.push_str(&format!("\n## stdout mong đợi\n\n```\n{}\n```\n", task.out));
        let path = dir.join(format!("{}.md", safe_name(&task.name)));
        fs::write(&path, text).map_err(|e| format!("ghi {}: {e}", path.display()))?;
    }
    println!("đã ghi {} đề vào {}", tasks.len(), dir.display());
    Ok(())
}

fn write_task(task: &Task, work: &Path, solutions: Option<&Path>) -> Result<PathBuf, String> {
    let _ = fs::remove_dir_all(work);
    for dir in [work.join("src"), work.join("data")] {
        fs::create_dir_all(&dir).map_err(|e| format!("tạo {}: {e}", dir.display()))?;
    }

    let scope = format!("{}/**", posix(work));
    let manifest = MANIFEST
        .replace("{name}", &safe_name(&task.name))
        .replace("{scope}", &scope);
    fs::write(work.join("Flow.toml"), manifest).map_err(|e| format!("ghi Flow.toml: {e}"))?;

    let sources: Vec<(String, String)> = if let Some(dir) = solutions {
        read_solution(dir, &task.name)?
    } else if task.src.is_empty() {
        vec![(
            "main.flow".to_string(),
            task.main.clone().unwrap_or_default(),
        )]
    } else {
        task.src.clone()
    };
    for (relative, text) in sources {
        let target = work.join("src").join(&relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("tạo {}: {e}", parent.display()))?;
        }
        fs::write(&target, text).map_err(|e| format!("ghi {}: {e}", target.display()))?;
    }

    let binary = work
        .parent()
        .and_then(Path::parent)
        .unwrap_or(work)
        .join("bin")
        .join(format!("{}{EXE}", safe_name(&task.name)));
    if let Some(parent) = binary.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("tạo {}: {e}", parent.display()))?;
    }
    Ok(binary)
}

fn run_task(task: &Task, work_root: &Path, bin: &Path, solutions: Option<&Path>) -> Outcome {
    let work = work_root.join("tasks").join(safe_name(&task.name));
    let binary = match write_task(task, &work, solutions) {
        Ok(binary) => binary,
        Err(e) => {
            return Outcome {
                name: task.name.clone(),
                ok: false,
                build_ms: None,
                run_ms: None,
                bytes: None,
                error: Some(e),
            }
        }
    };

    let mut outcome = Outcome {
        name: task.name.clone(),
        ok: false,
        build_ms: None,
        run_ms: None,
        bytes: None,
        error: None,
    };

    let started = Instant::now();
    let build = match common::exec(
        bin,
        &["build", "src/main.flow", "--out", &binary.to_string_lossy()],
        &work,
    ) {
        Ok(run) => run,
        Err(e) => {
            outcome.error = Some(format!("build: {e}"));
            return outcome;
        }
    };
    outcome.build_ms = Some(round_ms(started.elapsed()));
    if !build.ok() || !binary.is_file() {
        let detail = if build.stderr.is_empty() {
            build.stdout
        } else {
            build.stderr
        };
        outcome.error = Some(format!("build: {}", common::tail(&detail, 400)));
        return outcome;
    }
    outcome.bytes = fs::metadata(&binary).ok().map(|meta| meta.len());

    let dir_arg = posix(&work.join("data"));
    let args: Vec<String> = task
        .args
        .iter()
        .map(|arg| arg.replace("<dir>", &dir_arg))
        .collect();

    let started = Instant::now();
    let mut command = Command::new(&binary);
    command.args(&args).current_dir(&work);
    for (key, value) in &task.env {
        command.env(key, value);
    }
    let output = match command.output() {
        Ok(output) => output,
        Err(e) => {
            outcome.run_ms = Some(round_ms(started.elapsed()));
            outcome.error = Some(format!("chạy: {e}"));
            return outcome;
        }
    };
    outcome.run_ms = Some(round_ms(started.elapsed()));

    let stdout = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let actual = stdout.trim_end_matches('\n');
    let expected = task.out.trim_end_matches('\n');
    let code = output.status.code().unwrap_or(-1);

    let mut problems = Vec::new();
    if code as i64 != task.exit {
        problems.push(format!("exit {code} != {}", task.exit));
    }
    if actual != expected {
        problems.push(format!("stdout {actual:?} != {expected:?}"));
    }
    if let Some(needle) = &task.stderr_has {
        if !stderr.contains(needle) {
            problems.push(format!("stderr thiếu {needle:?}"));
        }
    }

    if !problems.is_empty() {
        outcome.error = Some(common::tail(&problems.join("; "), 400));
        return outcome;
    }
    outcome.ok = true;
    outcome
}

fn round_ms(duration: std::time::Duration) -> f64 {
    (duration.as_secs_f64() * 1000.0 * 10.0).round() / 10.0
}

fn context_budget(root: &Path, bin: &Path) -> Vec<(Vec<String>, usize, usize, usize, bool)> {
    let mut out = Vec::new();
    for (modules, budget) in CONTEXT_BUDGETS {
        let mut args: Vec<String> = vec!["ai".into(), "context".into()];
        args.extend(modules.iter().map(|m| m.to_string()));
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let got = common::exec(bin, &refs, root).ok();
        let stdout = got.as_ref().map(|run| run.stdout.as_str()).unwrap_or("");
        if !got.as_ref().map(|run| run.ok()).unwrap_or(false) {
            out.push((
                modules.iter().map(|m| m.to_string()).collect(),
                0,
                0,
                *budget,
                false,
            ));
            continue;
        }
        let chars = stdout.chars().count();
        let tokens = chars.div_ceil(4);
        out.push((
            modules.iter().map(|m| m.to_string()).collect(),
            chars,
            tokens,
            *budget,
            tokens <= *budget,
        ));
    }
    out
}

fn median(values: &[f64]) -> String {
    if values.is_empty() {
        return "—".to_string();
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let middle = if sorted.len() % 2 == 1 {
        sorted[sorted.len() / 2]
    } else {
        (sorted[sorted.len() / 2 - 1] + sorted[sorted.len() / 2]) / 2.0
    };
    format!("{middle:.1}")
}

fn write_kpi(
    root: &Path,
    outcomes: &[Outcome],
    context: &[(Vec<String>, usize, usize, usize, bool)],
) {
    let total = outcomes.len();
    let passed = outcomes.iter().filter(|o| o.ok).count();
    let builds: Vec<f64> = outcomes.iter().filter_map(|o| o.build_ms).collect();
    let runs: Vec<f64> = outcomes.iter().filter_map(|o| o.run_ms).collect();
    let sizes: Vec<f64> = outcomes
        .iter()
        .filter_map(|o| o.bytes)
        .map(|bytes| bytes as f64)
        .collect();

    let dated = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let machine = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    let bin = common::flow_bin(root);
    let version = common::exec(&bin, &["--version"], root)
        .ok()
        .map(|run| run.stdout.trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "flow (unknown)".to_string());

    let mut lines = vec![
        "# KPI — Flow v0.1".to_string(),
        String::new(),
        format!("- Sinh lúc: {dated} (Unix giây, UTC)"),
        format!("- Máy đo: {machine}"),
        format!("- Binary: `{version}`"),
        String::new(),
        "> Số nào chưa đo được ghi **chưa đo**, không ước lượng thành kết quả".to_string(),
        "> (PLAN §13). Harness: `cargo run -p flow-tools -- benchmark --write-kpi`.".to_string(),
        String::new(),
        "## 1. Bảng KPI (PLAN §13)".to_string(),
        String::new(),
        "| KPI | Mục tiêu | Kết quả | Ghi chú |".to_string(),
        "|---|---|---|---|".to_string(),
        "| Token (context + retry) | −30% vs Rust SDK | **chưa đo** | cần model + 50 task × 3 lần; quy trình ở §3 |".to_string(),
        "| Thời gian review | −40% | **chưa đo** | cần 2 người review bấm giờ; quy trình ở §3 |".to_string(),
        format!(
            "| First-compile success (AI) | ≥90% | **chưa đo** | cần model viết code từ `prompt`; reference solution compile: {passed}/{total} |"
        ),
        "| Overhead hiệu năng | ≤5% | **chưa đo** | cần workload Rust SDK đối chứng; thời gian chạy tuyệt đối ở §2 |".to_string(),
        String::new(),
        "## 2. Số đo được của harness".to_string(),
        String::new(),
        format!(
            "- Reference solution build+chạy đúng: **{passed}/{total}** (đo compiler/runtime, không phải KPI first-compile của AI)."
        ),
        format!(
            "- Thời gian build trung vị (debug, task nhỏ): **{} ms** (lần đầu chậm hơn vì compile dependency của project sinh ra).",
            median(&builds)
        ),
        format!("- Thời gian chạy trung vị: **{} ms**.", median(&runs)),
        format!(
            "- Dung lượng binary trung vị (debug): **{} byte**.",
            median(&sizes)
        ),
        String::new(),
        "### Ngân sách context `flow ai context` (PLAN §10)".to_string(),
        String::new(),
        "| Module | Ký tự | Token proxy (ký tự/4) | Ngân sách | Đạt |".to_string(),
        "|---|---|---|---|---|".to_string(),
    ];
    for (modules, chars, tokens, budget, ok) in context {
        lines.push(format!(
            "| `{}` | {chars} | {tokens} | {budget} | {} |",
            modules.join(" "),
            if *ok { "có" } else { "**không**" }
        ));
    }
    lines.extend([
        String::new(),
        "> Token proxy chỉ để canh ngân sách; **không** phải số token của model.".to_string(),
        String::new(),
        "## 3. Quy trình đo 3 KPI cần model/người".to_string(),
        String::new(),
        "**Token (context + retry)**".to_string(),
        "1. Chọn model, temperature, system prompt cố định; ghi lại.".to_string(),
        "2. Với từng task trong `tests/benchmark/tasks.toml` (`prompt`), cho model".to_string(),
        "   viết chương trình Flow; tối đa 3 vòng sửa từ `flow check --json`.".to_string(),
        "3. Đếm token của context + mọi vòng retry (cùng tokenizer của model).".to_string(),
        "4. Làm lại với Rust SDK (`flow-core`/`flow-std`) cùng task; so median 3 lần.".to_string(),
        String::new(),
        "**Thời gian review**".to_string(),
        "1. 10 task ngẫu nhiên, mỗi task 2 người review độc lập, bấm giờ.".to_string(),
        "2. Cùng bộ task với bản Rust SDK; so median.".to_string(),
        String::new(),
        "**Overhead hiệu năng**".to_string(),
        "1. Chọn workload: scan 100k file, 1k HTTP request, 10k process (PLAN §13).".to_string(),
        "2. Viết bản Flow và bản Rust SDK dùng cùng `flow-core`/`flow-std`.".to_string(),
        "3. Đo wall-clock 5 lần, lấy median, tính % chênh.".to_string(),
        String::new(),
    ]);

    let path = root.join("docs").join("kpi.md");
    if let Err(e) = common::write_text(&path, &lines.join("\n")) {
        println!("FAIL: ghi {}: {e}", path.display());
    } else {
        println!("đã ghi docs/kpi.md");
    }
}

fn outcome_json(outcome: &Outcome) -> Json {
    let mut map = Map::new();
    map.insert("name".into(), json!(outcome.name));
    map.insert("ok".into(), json!(outcome.ok));
    if let Some(build) = outcome.build_ms {
        map.insert("build_ms".into(), json!(build));
    }
    if let Some(run) = outcome.run_ms {
        map.insert("run_ms".into(), json!(run));
    }
    if let Some(bytes) = outcome.bytes {
        map.insert("bytes".into(), json!(bytes));
    }
    if let Some(error) = &outcome.error {
        map.insert("error".into(), json!(error));
    }
    Json::Object(map)
}

pub fn run(
    root: &Path,
    filter: &str,
    limit: usize,
    write_kpi_md: bool,
    json_path: Option<&Path>,
    emit_prompts_dir: Option<&Path>,
    solutions: Option<&Path>,
) -> bool {
    let bin = common::flow_bin(root);
    if !bin.is_file() {
        println!("thiếu {} — chạy `cargo build` trước", bin.display());
        return false;
    }

    let mut tasks = match parse_tasks(root) {
        Ok(tasks) => tasks,
        Err(e) => {
            println!("FAIL: {e}");
            return false;
        }
    };
    if !filter.is_empty() {
        tasks.retain(|task| task.name.contains(filter));
    }
    if limit > 0 && tasks.len() > limit {
        tasks.truncate(limit);
    }
    if tasks.is_empty() {
        println!("không có task nào khớp filter");
        return false;
    }

    if let Some(dir) = emit_prompts_dir {
        return match emit_prompts(&tasks, dir) {
            Ok(()) => true,
            Err(e) => {
                println!("FAIL: {e}");
                false
            }
        };
    }

    let work_root = root.join("target").join("benchmark");
    if let Err(e) = fs::create_dir_all(&work_root) {
        println!("FAIL: tạo {}: {e}", work_root.display());
        return false;
    }

    let mut outcomes = Vec::new();
    for task in &tasks {
        let outcome = run_task(task, &work_root, &bin, solutions);
        let mark = if outcome.ok { "ok  " } else { "FAIL" };
        let extra = outcome
            .error
            .as_ref()
            .map(|e| format!(" — {e}"))
            .unwrap_or_default();
        println!("{mark} {}{extra}", task.name);
        outcomes.push(outcome);
    }

    let passed = outcomes.iter().filter(|o| o.ok).count();
    let context = context_budget(root, &bin);

    let mut task_values = Vec::new();
    for outcome in &outcomes {
        task_values.push(outcome_json(outcome));
    }
    let context_values: Vec<Json> = context
        .iter()
        .map(|(modules, chars, tokens, budget, ok)| {
            json!({
                "modules": modules,
                "chars": chars,
                "tokens": tokens,
                "budget": budget,
                "ok": ok,
            })
        })
        .collect();

    let summary = json!({
        "tasks": task_values,
        "context": context_values,
        "totals": { "tasks": outcomes.len(), "passed": passed },
    });

    let out_path = json_path
        .map(Path::to_path_buf)
        .unwrap_or_else(|| work_root.join("results.json"));
    let pretty = serde_json::to_string_pretty(&summary).unwrap_or_default();
    if let Err(e) = common::write_text(&out_path, &pretty) {
        println!("FAIL: ghi {}: {e}", out_path.display());
        return false;
    }
    println!(
        "\n{passed}/{} task đúng — chi tiết: {}",
        outcomes.len(),
        out_path.display()
    );

    if write_kpi_md {
        write_kpi(root, &outcomes, &context);
    }

    passed == outcomes.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_name_maps_punctuation() {
        assert_eq!(safe_name("01-hello"), "01_hello");
        assert_eq!(safe_name("a b/c"), "a_b_c");
    }

    #[test]
    fn relative_paths_reject_escapes_and_absolutes() {
        assert!(validate_relative("main.flow").is_ok());
        assert!(validate_relative("sub/main.flow").is_ok());
        assert!(validate_relative("../x.flow").is_err());
        assert!(validate_relative("").is_err());
        let absolute = if cfg!(windows) {
            "C:/x.flow"
        } else {
            "/x.flow"
        };
        assert!(validate_relative(absolute).is_err());
    }

    #[test]
    fn median_matches_definition() {
        assert_eq!(median(&[]), "—");
        assert_eq!(median(&[3.0]), "3.0");
        assert_eq!(median(&[1.0, 3.0]), "2.0");
        assert_eq!(median(&[1.0, 2.0, 6.0]), "2.0");
    }
}
