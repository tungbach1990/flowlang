//! Bản `*_unsupported.rs`/`desktop_linux.rs` phải cùng chữ ký với bản Windows.
//!
//! Code sinh ra giống nhau trên mọi nền, nên chữ ký lệch là `check` sạch mà build hỏng (`E5003`) chỉ
//! trên nền kia (đã gặp ở `vision.find` trên Linux). So bằng văn bản để bắt được ngay trên Windows.

use std::collections::BTreeMap;

/// Hàm chỉ có nghĩa ở một nền, code sinh ra không gọi qua tên chung.
const PLATFORM_ONLY: &[&str] = &["hwnd", "xid", "fatal"];

fn signatures(file: &str) -> BTreeMap<String, String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join(file);
    let source = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{file}: {e}"));
    let mut found = BTreeMap::new();
    for part in source.split("pub fn ").skip(1) {
        let head = part.split(['{', ';']).next().unwrap_or_default();
        let name = head.split(['(', '<']).next().unwrap_or_default().trim();
        // Bỏ khoảng trắng, dấu phẩy cuối và `_` đầu tên tham số: chỉ còn kiểu là đáng so.
        let compact: String = head.chars().filter(|c| !c.is_whitespace()).collect();
        let compact = compact
            .replace(",)", ")")
            .replace("(_", "(")
            .replace(",_", ",");
        found.insert(name.to_string(), compact);
    }
    found.retain(|name, _| !PLATFORM_ONLY.contains(&name.as_str()));
    assert!(!found.is_empty(), "{file}: không đọc được hàm nào");
    found
}

/// Tên tham số được phép khác; so danh sách kiểu.
fn types_only(signature: &str) -> String {
    let mut out = String::new();
    let mut word = String::new();
    let chars: Vec<char> = signature.chars().collect();
    for (index, c) in chars.iter().enumerate() {
        let double = chars.get(index + 1) == Some(&':') || (index > 0 && chars[index - 1] == ':');
        if *c == ':' && !double {
            word.clear();
        } else if c.is_alphanumeric() || *c == '_' {
            word.push(*c);
        } else {
            out.push_str(&word);
            word.clear();
            out.push(*c);
        }
    }
    out + &word
}

#[test]
fn stubs_match_the_windows_signatures() {
    for (real, stub) in [
        ("vision.rs", "vision_unsupported.rs"),
        ("gui.rs", "gui_unsupported.rs"),
        ("desktop.rs", "desktop_unsupported.rs"),
        ("desktop.rs", "desktop_linux.rs"),
    ] {
        let real_fns = signatures(real);
        let stub_fns = signatures(stub);
        for (name, signature) in &real_fns {
            let other = stub_fns
                .get(name)
                .unwrap_or_else(|| panic!("{stub} thiếu hàm `{name}` có ở {real}"));
            assert_eq!(
                types_only(signature),
                types_only(other),
                "`{name}`: {stub} lệch chữ ký với {real}"
            );
        }
    }
}
