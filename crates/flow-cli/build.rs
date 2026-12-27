//! Nhúng danh tính bản build vào `flow --version`.
//!
//! Người dùng nhận `flow.exe` rời (gói toolchain, zip, máy khác) không có cách nào biết
//! bản đó cũ hay mới — chuyện đã xảy ra: một gói cũ phát ra `unknown lint` mà không ai
//! truy được nguồn. Vì vậy in kèm **commit, tác giả commit, ngày commit**, và gắn `-dirty`
//! khi cây làm việc có thay đổi chưa commit (build từ source chưa sạch).
//!
//! Không dùng crate nào: chỉ gọi `git` nếu có. Thiếu git (build từ zip) thì ghi `unknown`,
//! build vẫn chạy.

use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?.trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn main() {
    // Đổi commit thì phải build lại để chuỗi version đúng.
    println!("cargo:rerun-if-changed=build.rs");
    for path in ["../../.git/HEAD", "../../.git/index"] {
        println!("cargo:rerun-if-changed={path}");
    }
    println!("cargo:rerun-if-env-changed=FLOW_BUILD_STAMP");

    let commit = git(&["rev-parse", "--short=7", "HEAD"]).unwrap_or_else(|| "unknown".to_string());
    // Cây làm việc bẩn: số commit không nói hết nội dung binary.
    let dirty = match git(&["status", "--porcelain"]) {
        Some(changes) => !changes.is_empty(),
        None => false,
    };
    let commit = if dirty {
        format!("{commit}-dirty")
    } else {
        commit
    };
    let author = git(&["log", "-1", "--format=%an"]).unwrap_or_else(|| "unknown".to_string());
    let date = git(&["log", "-1", "--format=%ad", "--date=short"])
        .unwrap_or_else(|| "unknown".to_string());

    println!("cargo:rustc-env=FLOW_GIT_COMMIT={commit}");
    println!("cargo:rustc-env=FLOW_GIT_AUTHOR={author}");
    println!("cargo:rustc-env=FLOW_GIT_DATE={date}");
}
