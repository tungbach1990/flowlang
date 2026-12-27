//! `runtime-lock` — pin dependency của project Flow sinh ra.
//!
//! `crates/runtime.lock` là lockfile chỉ gồm `flow-core` + `flow-std` (và dependency của
//! chúng), không kéo theo `flow-cli`/`flow-tools`/dev-dependency của repo. `flowc` chép
//! file này thành `Cargo.lock` của project sinh ra (xem `pin_runtime_lock`), nên mọi chương
//! trình Flow build ra cùng phiên bản dependency thay vì trôi theo crates.io.

use std::fs;
use std::path::{Path, PathBuf};

use crate::common;

const LOCK_PATH: &str = "crates/runtime.lock";

/// `flow-tools runtime-lock` (ghi) hoặc `--check` (so với file đã commit).
pub fn run(root: &Path, check: bool) -> bool {
    let generated = match generate(root) {
        Ok(text) => text,
        Err(e) => {
            println!("FAIL: sinh runtime.lock: {e}");
            return false;
        }
    };
    let dest = root.join(LOCK_PATH);
    if check {
        let current = fs::read_to_string(&dest)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        if current != generated {
            println!(
                "FAIL: {LOCK_PATH} lệch bản sinh lại — chạy `cargo run -p flow-tools -- runtime-lock`"
            );
            return false;
        }
        println!("PASS: runtime-lock khớp ({LOCK_PATH})");
        return true;
    }
    if let Err(e) = common::write_text(&dest, &generated) {
        println!("FAIL: ghi {}: {e}", dest.display());
        return false;
    }
    println!("OK: đã ghi {LOCK_PATH} ({} byte)", generated.len());
    true
}

/// Sinh nội dung lockfile từ một manifest tạm chỉ phụ thuộc `flow-core` + `flow-std`
/// (bật **mọi** feature để lock có đủ dependency của mọi nhánh API).
fn generate(root: &Path) -> Result<String, String> {
    let work = root.join("target").join("runtime-lock");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|e| format!("tạo {}: {e}", work.display()))?;

    let manifest_path = work.join("Cargo.toml");
    let manifest = runtime_manifest(root)?;
    common::write_text(&manifest_path, &manifest)
        .map_err(|e| format!("ghi {}: {e}", manifest_path.display()))?;
    // Cargo cần ít nhất một target; đây chỉ là manifest để giải lock, không build.
    common::write_text(&work.join("src").join("main.rs"), "fn main() {}\n")
        .map_err(|e| format!("ghi src/main.rs: {e}"))?;

    // Chép lock của repo vào trước: cargo giữ version đang pin khi giải lại, chỉ bỏ
    // những gói không còn thuộc graph của hai crate runtime.
    let repo_lock = root.join("Cargo.lock");
    if repo_lock.is_file() {
        fs::copy(&repo_lock, work.join("Cargo.lock"))
            .map_err(|e| format!("chép Cargo.lock: {e}"))?;
    }

    let manifest_arg = manifest_path.to_string_lossy().to_string();
    let result = common::exec(
        "cargo",
        &[
            "metadata",
            "--format-version",
            "1",
            "--manifest-path",
            manifest_arg.as_str(),
        ],
        root,
    )
    .map_err(|e| format!("không chạy được cargo: {e}"))?;
    if !result.ok() {
        return Err(format!("cargo metadata lỗi:\n{}", result.stderr.trim()));
    }

    let lock = work.join("Cargo.lock");
    let text = fs::read_to_string(&lock).map_err(|e| format!("đọc {}: {e}", lock.display()))?;
    let _ = fs::remove_dir_all(&work);
    Ok(text.replace("\r\n", "\n"))
}

/// Manifest cho `flow vendor` trong gói phát hành: đúng manifest đã sinh ra `runtime.lock` (nên
/// `cargo vendor --locked` khớp), chỉ thay thư mục crate bằng `__CRATES__` để CLI điền lúc chạy.
pub fn vendor_manifest(root: &Path) -> Result<String, String> {
    let crates = toml_path(&root.join("crates"));
    let text = runtime_manifest(root)?.replace(&crates, "__CRATES__");
    if text.matches("__CRATES__").count() != 2 {
        return Err("vendor-manifest: không thay được đường dẫn hai crate runtime".to_string());
    }
    Ok(text)
}

/// Manifest tạm: hai crate runtime, mọi feature, cùng tên gói giả để dễ nhận ra khi đọc.
fn runtime_manifest(root: &Path) -> Result<String, String> {
    let core_dir = root.join("crates").join("flow-core");
    let std_dir = root.join("crates").join("flow-std");
    let core_features = all_features(&core_dir)?;
    let std_features = all_features(&std_dir)?;
    Ok(format!(
        "# Sinh bởi `flow-tools runtime-lock` — không sửa tay.\n\
         [package]\nname = \"flow-runtime-lock\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n\
         [workspace]\n\n\
         [dependencies]\n\
         flow-core = {{ path = \"{}\", default-features = false, features = [{}] }}\n\
         flow-std = {{ path = \"{}\", default-features = false, features = [{}] }}\n",
        toml_path(&core_dir),
        quote_features(&core_features),
        toml_path(&std_dir),
        quote_features(&std_features),
    ))
}

/// Mọi feature trong `[features]` của crate (sắp xếp để manifest tất định).
fn all_features(dir: &Path) -> Result<Vec<String>, String> {
    let manifest = dir.join("Cargo.toml");
    let text =
        common::read_text(&manifest).map_err(|e| format!("đọc {}: {e}", manifest.display()))?;
    let value: toml::Value =
        toml::from_str(&text).map_err(|e| format!("parse {}: {e}", manifest.display()))?;
    let mut names: Vec<String> = value
        .get("features")
        .and_then(|v| v.as_table())
        .map(|table| table.keys().cloned().collect())
        .unwrap_or_default();
    names.sort();
    Ok(names)
}

fn quote_features(names: &[String]) -> String {
    names
        .iter()
        .map(|name| format!("{name:?}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Đường dẫn trong TOML: forward slash (Windows vẫn hợp lệ), escape dấu `"`/`\`.
fn toml_path(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    text.replace('"', "\\\"")
}

/// Đường dẫn runtime.lock (cho test/test khác dùng).
pub fn lock_path(root: &Path) -> PathBuf {
    root.join(LOCK_PATH)
}
