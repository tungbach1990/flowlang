//! `notices` — sinh `THIRD-PARTY-NOTICES` từ `crates/runtime.lock` + license trong
//! `~/.cargo/registry` (P3 trong docs/20261217.md).
//!
//! File kết quả được commit vào repo và `flow-tools package` chép vào gói. `--check` chỉ so
//! danh sách crate/version trong file với `crates/runtime.lock` (không cần registry), nên
//! chạy được cả trên CI không có nguồn crate.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::common;

const NOTICES_PATH: &str = "THIRD-PARTY-NOTICES";
const OUR_CRATES: &[&str] = &["flow-core", "flow-std", "flow-runtime-lock"];

/// `flow-tools notices` (ghi) hoặc `--check`.
pub fn run(root: &Path, check: bool) -> bool {
    let dest = root.join(NOTICES_PATH);
    if check {
        let current = fs::read_to_string(&dest).unwrap_or_default();
        match check_coverage(root, &current) {
            Ok(()) => {
                println!("PASS: {NOTICES_PATH} phủ đủ crate trong crates/runtime.lock");
                true
            }
            Err(e) => {
                println!("FAIL: {e} — chạy `cargo run -p flow-tools -- notices`");
                false
            }
        }
    } else {
        match generate(root) {
            Ok(text) => {
                if let Err(e) = common::write_text(&dest, &text) {
                    println!("FAIL: ghi {}: {e}", dest.display());
                    return false;
                }
                println!("OK: đã ghi {NOTICES_PATH} ({} byte)", text.len());
                true
            }
            Err(e) => {
                println!("FAIL: sinh {NOTICES_PATH}: {e}");
                false
            }
        }
    }
}

/// Sinh nội dung notice từ lock + nguồn crate trong cargo registry.
pub fn generate(root: &Path) -> Result<String, String> {
    let packages = lock_packages(root)?;
    let home = cargo_home().ok_or_else(|| {
        "không xác định được cargo home (đặt CARGO_HOME hoặc USERPROFILE/HOME)".to_string()
    })?;
    let roots = registry_roots(&home);
    if roots.is_empty() {
        return Err(format!(
            "không thấy nguồn crate trong {} — chạy `cargo fetch` trước",
            home.join("registry").join("src").display()
        ));
    }

    let mut entries: Vec<NoticeEntry> = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    let mut text_ids: BTreeMap<String, usize> = BTreeMap::new();
    for (name, version) in packages {
        if OUR_CRATES.contains(&name.as_str()) {
            continue;
        }
        let dir = find_crate_source(&roots, &name, &version).ok_or_else(|| {
            format!(
                "không thấy nguồn crate {name} {version} trong cargo registry — chạy `cargo fetch`"
            )
        })?;
        let manifest = read_crate_manifest(&dir)?;
        let license = manifest.license.clone();
        if license.is_empty() && manifest.license_files.is_empty() {
            return Err(format!(
                "crate {name} {version} không có `license`/`license-file` trong Cargo.toml"
            ));
        }
        let mut files: Vec<(String, usize)> = Vec::new();
        for (label, text) in manifest.license_files {
            let normalized = text.replace("\r\n", "\n");
            let id = match text_ids.get(&normalized) {
                Some(id) => *id,
                None => {
                    let id = texts.len() + 1;
                    texts.push(normalized.clone());
                    text_ids.insert(normalized, id);
                    id
                }
            };
            files.push((label, id));
        }
        entries.push(NoticeEntry {
            name,
            version,
            license,
            files,
        });
    }

    let mut out = String::from(
        "# Third-party notices\n\n\
         Flow bundles the following third-party Rust crates. Danh sách lấy từ\n\
         `crates/runtime.lock`; văn bản license lấy từ crate trong cargo registry.\n\
         Sinh bởi `flow-tools notices` — không sửa tay.\n\n",
    );
    for entry in &entries {
        out.push_str(&format!("## {} {}\n", entry.name, entry.version));
        if entry.license.is_empty() {
            out.push_str("License: (xem file bên dưới)\n");
        } else {
            out.push_str(&format!("License: {}\n", entry.license));
        }
        if entry.files.is_empty() {
            out.push_str("- (crate không kèm file LICENSE; dùng SPDX ở trên)\n");
        } else {
            for (label, id) in &entry.files {
                out.push_str(&format!("- {label} → [văn bản {id}]\n"));
            }
        }
        out.push('\n');
    }
    out.push_str("## Văn bản license\n\n");
    for (index, text) in texts.iter().enumerate() {
        out.push_str(&format!("### Văn bản {}\n\n", index + 1));
        out.push_str(text.trim_end());
        out.push_str("\n\n");
    }
    Ok(out)
}

struct NoticeEntry {
    name: String,
    version: String,
    license: String,
    files: Vec<(String, usize)>,
}

struct CrateManifest {
    license: String,
    license_files: Vec<(String, String)>,
}

/// Mọi `(name, version)` trong `crates/runtime.lock`, sắp xếp tất định.
fn lock_packages(root: &Path) -> Result<Vec<(String, String)>, String> {
    let path = root.join("crates").join("runtime.lock");
    let text = common::read_text(&path).map_err(|e| format!("đọc {}: {e}", path.display()))?;
    let value: toml::Value =
        toml::from_str(&text).map_err(|e| format!("parse {}: {e}", path.display()))?;
    let mut packages: Vec<(String, String)> = value
        .get("package")
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|pkg| {
                    let name = pkg.get("name").and_then(|v| v.as_str())?.to_string();
                    let version = pkg.get("version").and_then(|v| v.as_str())?.to_string();
                    Some((name, version))
                })
                .collect()
        })
        .unwrap_or_default();
    packages.sort();
    Ok(packages)
}

fn check_coverage(root: &Path, notices: &str) -> Result<(), String> {
    let packages = lock_packages(root)?;
    let mut missing: Vec<String> = Vec::new();
    for (name, version) in packages {
        if OUR_CRATES.contains(&name.as_str()) {
            continue;
        }
        let heading = format!("## {name} {version}\n");
        if !notices.contains(&heading) {
            missing.push(format!("{name} {version}"));
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{NOTICES_PATH} thiếu {} crate (ví dụ: {})",
        missing.len(),
        missing
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

fn cargo_home() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("CARGO_HOME") {
        if !dir.is_empty() {
            return Some(PathBuf::from(dir));
        }
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".cargo"))
}

fn registry_roots(home: &Path) -> Vec<PathBuf> {
    let src = home.join("registry").join("src");
    let Ok(entries) = fs::read_dir(&src) else {
        return Vec::new();
    };
    let mut roots: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    roots.sort();
    roots
}

fn find_crate_source(roots: &[PathBuf], name: &str, version: &str) -> Option<PathBuf> {
    for root in roots {
        let dir = root.join(format!("{name}-{version}"));
        if dir.is_dir() {
            return Some(dir);
        }
    }
    None
}

fn read_crate_manifest(dir: &Path) -> Result<CrateManifest, String> {
    let manifest_path = dir.join("Cargo.toml");
    let text = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("đọc {}: {e}", manifest_path.display()))?;
    let value: toml::Value =
        toml::from_str(&text).map_err(|e| format!("parse {}: {e}", manifest_path.display()))?;
    let package = value
        .get("package")
        .ok_or_else(|| format!("{} thiếu [package]", manifest_path.display()))?;
    let license = package
        .get("license")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let license_file = package
        .get("license-file")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let mut files: Vec<(String, String)> = Vec::new();
    let mut names: Vec<String> = fs::read_dir(dir)
        .map_err(|e| format!("đọc thư mục {}: {e}", dir.display()))?
        .flatten()
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| {
            let lower = name.to_lowercase();
            lower.starts_with("license")
                || lower.starts_with("licence")
                || lower.starts_with("copying")
                || lower.starts_with("notice")
        })
        .collect();
    if !license_file.is_empty() && !names.iter().any(|n| n == &license_file) {
        names.push(license_file);
    }
    names.sort();
    for label in names {
        let path = dir.join(&label);
        if !path.is_file() {
            continue;
        }
        let bytes = fs::read(&path).map_err(|e| format!("đọc {}: {e}", path.display()))?;
        files.push((label, String::from_utf8_lossy(&bytes).into_owned()));
    }
    Ok(CrateManifest {
        license,
        license_files: files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_coverage_requires_every_locked_crate() {
        let root = std::env::temp_dir().join(format!("flow-notices-{}", std::process::id()));
        let dir = root.join("crates");
        std::fs::create_dir_all(&dir).expect("tạo thư mục");
        std::fs::write(
            dir.join("runtime.lock"),
            "version = 3\n\n[[package]]\nname = \"flow-core\"\nversion = \"0.4.0\"\n\n\
             [[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n",
        )
        .expect("ghi lock");
        assert!(check_coverage(&root, "## serde 1.0.0\n").is_ok());
        assert!(check_coverage(&root, "## serde 0.9.0\n").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
