//! Gate `bootstrap-check` — snapshot có tự dựng lại được `flowc` không.
//!
//! Từ checkout sạch, chỉ có Rust toolchain, build `bootstrap/flowc` (Rust đã check-in) →
//! `flowc0`; `flowc0` biên dịch `compiler-v3/cli/main.flow` → `S1`; build `S1` → `flowc1`;
//! `flowc1` biên dịch lại cùng nguồn → `S2`. Điều kiện: `S1 == S2` **từng byte**. Đây là
//! định nghĩa bootstrap một chiều (OCaml `boot/`): seed Rust chỉ cần cho lần đầu, sau đó
//! compiler Flow tự nuôi chính nó.
//!
//! Snapshot được sinh lại từ `flowc` mỗi khi codegen đổi (`docs/bootstrap.md` §4).

use std::path::{Path, PathBuf};

use crate::common::{self, EXE};

/// Gate hoàn chỉnh.
pub fn run(root: &Path) -> bool {
    // Từ 2026-12-11 bước B (seed hiểu source compiler) **đã bỏ**: snapshot được sinh lại từ
    // `flowc`, nên seed không còn là mắt xích của chuỗi (specs/toolchain.md §5, docs/bootstrap.md).
    fixed_point_from_snapshot(root)
}

fn snapshot_manifest(root: &Path) -> PathBuf {
    root.join("bootstrap").join("flowc").join("Cargo.toml")
}

/// `cargo build` một manifest vào `target`, trả binary `flowc-bootstrap`; lỗi thì in `FAIL: …`.
fn cargo_build_bootstrap(
    root: &Path,
    manifest: &Path,
    target: &Path,
    build_label: &str,
    cargo_label: &str,
) -> Option<PathBuf> {
    let result = common::exec(
        "cargo",
        &[
            "build",
            "--manifest-path",
            &manifest.to_string_lossy(),
            "--target-dir",
            &target.to_string_lossy(),
        ],
        root,
    );
    match result {
        Ok(run) if run.ok() => {}
        Ok(run) => {
            println!("FAIL: {build_label}\n{}", run.detail().trim());
            return None;
        }
        Err(e) => {
            println!("FAIL: {cargo_label}: {e}");
            return None;
        }
    }
    let bin = target.join("debug").join(format!("flowc-bootstrap{EXE}"));
    if !bin.is_file() {
        println!("FAIL: không thấy {} sau khi build", bin.display());
        return None;
    }
    Some(bin)
}

/// Build `bootstrap/flowc` bằng cargo, trả đường dẫn binary.
pub(crate) fn build_snapshot(root: &Path) -> Option<PathBuf> {
    let manifest = snapshot_manifest(root);
    if !manifest.is_file() {
        println!(
            "FAIL: thiếu {} — snapshot bootstrap chưa được sinh (xem docs/bootstrap.md)",
            manifest.display()
        );
        return None;
    }
    let target = common::cargo_target_dir(root).join("bootstrap");
    cargo_build_bootstrap(
        root,
        &manifest,
        &target,
        "build snapshot bootstrap",
        "không chạy được cargo cho snapshot",
    )
}

/// Chạy `<compiler> emit <source>` và trả Rust sinh ra (stdout).
fn emit(compiler: &Path, source: &str, root: &Path) -> Option<String> {
    match common::exec(compiler, &["emit", source], root) {
        Ok(run) if run.ok() => Some(run.stdout),
        Ok(run) => {
            println!(
                "FAIL: {} emit {source}\n{}",
                compiler
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                run.detail().trim()
            );
            None
        }
        Err(e) => {
            println!("FAIL: không chạy được {}: {e}", compiler.display());
            None
        }
    }
}

/// Dựng một crate từ Rust đã sinh, dùng **chính** `bootstrap/flowc/Cargo.toml` (một nguồn
/// sự thật cho tập feature) với đường dẫn `../../crates/` đổi thành tuyệt đối.
fn build_generated(root: &Path, dir: &Path, rust: &str) -> Option<PathBuf> {
    let template = common::read_text(&snapshot_manifest(root)).ok()?;
    // TOML coi `\` là escape: đường dẫn tuyệt đối trên Windows phải dùng `/`.
    let crates_dir = root.join("crates").to_string_lossy().replace('\\', "/");
    let manifest = template.replace("\"../../crates/", &format!("\"{crates_dir}/"));
    if manifest.contains("../../crates/") {
        println!("FAIL: không đổi được đường dẫn crate trong Cargo.toml snapshot");
        return None;
    }
    if let Err(e) = common::write_text(&dir.join("Cargo.toml"), &manifest) {
        println!("FAIL: ghi Cargo.toml cho {}: {e}", dir.display());
        return None;
    }
    if let Err(e) = common::write_text(&dir.join("main.rs"), rust) {
        println!("FAIL: ghi main.rs cho {}: {e}", dir.display());
        return None;
    }
    let target = common::cargo_target_dir(root).join("bootstrap-check");
    cargo_build_bootstrap(
        root,
        &dir.join("Cargo.toml"),
        &target,
        "build Rust do compiler Flow sinh ra",
        "không chạy được cargo",
    )
}

/// Bước 0: snapshot → flowc0 → S1 → flowc1 → S2, đòi `S1 == S2`.
fn fixed_point_from_snapshot(root: &Path) -> bool {
    const SOURCE: &str = "compiler-v3/cli/main.flow";
    let Some(flowc0) = build_snapshot(root) else {
        return false;
    };
    println!("OK: build snapshot `bootstrap/flowc` (không cần seed)");

    let Some(first) = emit(&flowc0, SOURCE, root) else {
        return false;
    };
    println!("OK: flowc0 biên dịch {SOURCE} ({} byte Rust)", first.len());

    let dir = common::cargo_target_dir(root)
        .join("bootstrap-check")
        .join("gen1");
    let Some(flowc1) = build_generated(root, &dir, &first) else {
        return false;
    };
    println!("OK: build flowc1 từ Rust do flowc0 sinh");

    let Some(second) = emit(&flowc1, SOURCE, root) else {
        return false;
    };
    if second != first {
        let a: Vec<&str> = first.lines().collect();
        let b: Vec<&str> = second.lines().collect();
        println!(
            "FAIL: flowc1 không tái tạo đúng Rust của flowc0 ({} dòng vs {} dòng)",
            a.len(),
            b.len()
        );
        for index in 0..a.len().max(b.len()) {
            let left = a.get(index).copied().unwrap_or("<thiếu>");
            let right = b.get(index).copied().unwrap_or("<thiếu>");
            if left != right {
                let trim = |s: &str| s.chars().take(160).collect::<String>();
                println!("  dòng {}: flowc0={:?}", index + 1, trim(left));
                println!("           flowc1={:?}", trim(right));
                break;
            }
        }
        return false;
    }
    println!(
        "OK: fixed point từ snapshot — flowc1 tái tạo {} byte Rust giống từng byte",
        second.len()
    );
    true
}
