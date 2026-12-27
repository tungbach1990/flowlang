//! Bộ gate chạy tay (`flow-tools ci`): thay CI khi repo chưa có remote.
//!
//! `--quick` bỏ các bước build/cargo nặng (`check-build-parity --no-build`, bỏ e2e/selfbuild).

use std::path::Path;

pub fn run(root: &Path, quick: bool) -> bool {
    let mut failed: Vec<&'static str> = Vec::new();
    macro_rules! gate {
        ($name:expr, $call:expr) => {{
            println!("== ci: {}", $name);
            if !$call {
                failed.push($name);
            }
        }};
    }

    gate!("selfhost-cli", crate::selfhost_cli::run(root, quick));
    gate!("check-m0", crate::m0::run(root));
    gate!("runtime-lock", crate::runtime_lock::run(root, true));
    gate!("notices", crate::notices::run(root, true));
    gate!("check-docs", crate::docs::run(root, None, false));
    gate!("determinism", crate::determinism::run(root));
    gate!("checker-parity", crate::checker_parity::run(root));
    gate!("golden", crate::golden::run(root, false));
    gate!("check-build-parity", crate::build_parity::run(root, !quick));
    gate!("suite-unit", crate::suite::run(root, Some("unit")));
    gate!("suite-function", crate::suite::run(root, Some("function")));
    gate!(
        "suite-migration",
        crate::suite::run(root, Some("migration"))
    );
    gate!("bootstrap-check", crate::bootstrap_check::run(root));
    if !quick {
        gate!("e2e", crate::e2e::run(root));
        gate!(
            "suite-selfbuild",
            crate::suite::run(root, Some("selfbuild"))
        );
    }

    if failed.is_empty() {
        println!("PASS: ci");
        true
    } else {
        println!("FAIL: ci ({})", failed.join(", "));
        false
    }
}
