# Rà soát CLI và chuỗi cung ứng (`compiler-v3/cli/*.flow`, `crates/flow-cli/src/`)

Phạm vi đọc: `compiler-v3/cli/main.flow`, `compiler-v3/cli/toolchain.flow`, `compiler-v3/cli/packages.flow`, `compiler-v3/cli/pkgcmd.flow`, `crates/flow-cli/src/main.rs`, `crates/flow-cli/src/registry.rs`, `crates/flow-cli/build.rs`, cùng nơi gọi ở `crates/flow-cli/tests/cli.rs`, `crates/flow-tools/src/{package,packages_check,wasm_check,determinism}.rs`, `crates/flow-core/`, `crates/flow-std/src/fs.rs`, `specs/{toolchain,packages,wasm,errors}.md`, `docs/perf.md`.

---

## 1. Làm mới `Cargo.lock` khi `Cargo.toml` hoặc `runtime.lock` thay đổi

- **Mức:** cao
- **Bằng chứng:** `compiler-v3/cli/main.flow:876-888` (gọi từ `build_compiled` dòng `919-921` và `build_web` dòng `1880-1884`)

```flow
fn pin_runtime_lock(project: string) -> result<unit, error> {
    let lock = join2(crate_dir()?, "runtime.lock")
    if !fs.exists(clone(lock))? {
        return ok(())
    }
    let dest = join2(clone(project), "Cargo.lock")
    if fs.exists(clone(dest))? {
        return ok(())
    }
    fs.copy(clone(lock), clone(dest), overwrite: true)?
    return ok(())
}
```

- **Vì sao là vấn đề:**
  - `flowc` cố ý không truyền `--locked` cho `cargo build` để Cargo tự tỉa crate thừa khỏi `<project>/Cargo.lock` khi tập feature nhỏ.
  - Khi dự án được build lần đầu không có `http`/`pg`/`redis`/`async` (hoặc build `--release` với tập feature tối thiểu), Cargo tỉa toàn bộ các crate mạng/DB khỏi `<project>/Cargo.lock`.
  - Lần sau người dùng thêm `http.*`/`pg.*`/`redis.*` vào cùng file (hoặc đổi profile `dev` ↔ `--release`), `<project>/Cargo.lock` đã tồn tại nên `pin_runtime_lock` bỏ qua. Kết quả: build `--offline` thất bại dù `flow vendor` / cache Cargo đã đủ đúng phiên bản của `runtime.lock`; còn build có mạng gọi lên crates.io lấy bản mới nhất, làm mất tính tất định và lệch fingerprint với các dự án khác trong `shared_target` (phải biên dịch lại toàn bộ nhánh phụ thuộc).
  - Trong repo dev (`target/flow-build/<dir>_<stem>` không gắn phiên bản Flow), mỗi lần cập nhật `crates/runtime.lock`, mọi `Cargo.lock` cũ nằm sẵn trong `target/flow-build/` vẫn không bao giờ được làm mới. Tần suất và thời gian biên dịch lại do lệch lock: **chưa đo**.
- **Đề xuất:**
  - Đổi `write_if_changed(path, text)` (`compiler-v3/cli/main.flow:892-905`) trả `result<bool, error>` (`true` khi thực sự ghi mới/đổi nội dung, `false` khi giữ nguyên).
  - Đổi `pin_runtime_lock(project: string, manifest_changed: bool)` thành:
    1. Tính `sha = bytes.to_hex(bytes.sha256(fs.read_bytes(clone(lock))?))` và đọc dấu `<project>/.runtime.lock.sha` (nếu có).
    2. Chỉ chép lại `runtime.lock` → `<project>/Cargo.lock` khi `!fs.exists(dest)` **hoặc** `manifest_changed` **hoặc** `prev_sha != sha`; sau đó cập nhật `<project>/.runtime.lock.sha`.
  - **Rủi ro & ngữ nghĩa phải giữ:** Khi cả `Cargo.toml` lẫn `runtime.lock` không đổi (vòng rebuild ấm bình thường), tuyệt đối không ghi lại `Cargo.lock` để giữ nguyên mtime và tốc độ warm build (`docs/perf.md` 2026-12-20). Vẫn không truyền `--locked` cho Cargo để Cargo tiếp tục tỉa crate thừa.
- **Cách kiểm chứng:**
  - Thêm test trong `crates/flow-cli/tests/cli.rs`: build online một `main.flow` chỉ có `print("a")` (Cargo tỉa `Cargo.lock`), sau đó sửa file thêm `sleep(1ms)` (bật feature `async`), rồi chạy `flow build --offline` (sau khi cache đã có crate `async` từ `runtime.lock`) — phải thành công và phiên bản `tokio` trong `Cargo.lock` khớp `crates/runtime.lock`.
  - Kiểm tra rebuild lặp lại không sửa `Cargo.toml`: mtime của `Cargo.lock` không đổi.
  - Chạy `cargo test -p flow-cli --test cli generated_project_copies_runtime_lock offline_build_works_after_cache_is_warm`.

---

## 2. Đồng bộ `build_web` với bản native: truyền `core_features` hợp lệ cho wasm, cập nhật profile, tách `[package] name` khỏi `cwd` và sửa cắt đường dẫn `assets`

- **Mức:** cao
- **Bằng chứng:** `compiler-v3/cli/main.flow:1866-1884` và `1921-1929` (đối chiếu `cargo_manifest` dòng `480-494` và `crates/flow-core/src/lib.rs:42`)

```flow
// compiler-v3/cli/main.flow:1879-1881
write_if_changed(join3(clone(project), "src", "main.rs"), clone(rust))?
let manifest = "[package]\nname = \"" + lib + "\"\nversion = \"0.1.0\"\nedition = \"2021\"\nautobins = false\n\n[workspace]\n\n[lib]\nname = \"" + lib + "\"\npath = \"src/main.rs\"\ncrate-type = [\"cdylib\"]\n\n[dependencies]\nflow-core = { path = " + json_quote(join2(clone(crates), "flow-core")) + ", default-features = false }\nflow-std = { path = " + json_quote(join2(clone(crates), "flow-std")) + ", default-features = false }\nwasm-bindgen = \"0.2.130\"\n\n[profile.dev]\ndebug = \"line-tables-only\"\nincremental = false\n...\n[profile.release]\noverflow-checks = true\n..."
write_if_changed(join2(clone(project), "Cargo.toml"), clone(manifest))?
```

```flow
// compiler-v3/cli/main.flow:1924-1926
let normalized = str.replace(clone(item), "\\", "/")
let relative = str.replace(clone(normalized), clone(base) + "/", "")
```

- **Vì sao là vấn đề:**
  1. **Mất `time.*` trên wasm (`E5003`):** `specs/wasm.md` §2 cam kết `time.*` đầy đủ trên wasm, và `crates/flow-core/src/lib.rs:42` bật `pub mod time` bằng `#[cfg(feature = "time")]`. `compile_file` đã tính `compiled.core_features`, nhưng `build_web` bỏ qua hoàn toàn và ghi cứng `default-features = false` → chương trình gọi `time.format`/`time.parse` qua `flow check` nhưng `rustc` từ chối vì thiếu `flow_core::core::time_format`.
  2. **Rò `cwd` vào `[package] name`:** `lib` lấy từ `build_bin_name` (gồm `os.cwd()` + `file` + `path_hash`). Khác bản native giữ `[package] name = stem`, `build_web` đưa `lib` vào cả `[package] name` lẫn `[lib] name`. Do đó `CARGO_PKG_NAME` và tên crate nhúng trong `.wasm` đổi theo thư mục checkout, phá vỡ tính tất định giữa hai đường dẫn (`AGENTS.md` #7, `specs/wasm.md` §4).
  3. **Profile dev/release tụt hậu và ghi lại template thừa:** Native đã đổi `[profile.dev]` sang `debug = false` + `incremental = true` khi `len(rust) > 200000` (giảm thời gian cargo build ~2× ở `docs/perf.md` 2026-12-25) và `[profile.release]` có `strip = "symbols"` (giảm ~30 % dung lượng, `docs/perf.md` 2026-12-29). `build_web` vẫn dùng `debug = "line-tables-only"`, `incremental = false` cố định và không `strip = "symbols"` trên `--release`; thời gian/dung lượng chênh trên wasm: **chưa đo**.
  4. **Cắt sai đường dẫn `assets/`:** `str.replace(normalized, base + "/", "")` thay mọi chỗ trùng thay vì chỉ bỏ tiền tố đầu; nếu tên thư mục con bên trong `assets/` trùng `base` (ví dụ `assets/assets/a.png` khi `base = "assets"`), đường dẫn đích bị cắt mất đoạn giữa.
- **Đề xuất:**
  - Lọc feature an toàn cho wasm từ `compiled.core_features`: giữ `"time"`, loại các feature chỉ dành cho host (`"async"` kéo `tokio` `rt-multi-thread`, `"cron"`, `"alloc-stats"`), rồi nhúng vào dòng `flow-core` của manifest wasm.
  - Đồng bộ profile với `cargo_manifest`: `[profile.dev]` đặt `debug = false` và `incremental = true` khi `is_large_program(clone(rust))`; `[profile.release]` thêm `strip = "symbols"`. Giữ `overflow-checks = true` ở cả `release` và `min-size` (bảo toàn `E4005`).
  - Đặt `[package] name = bin` (hoặc `stem`, không phụ thuộc `cwd`) để `CARGO_PKG_NAME` tất định; giữ `[lib] name = lib` nếu vẫn cần tránh trùng tên `.wasm` trong `shared_target` giữa các demo cùng tên `main.flow` (hoặc xuất bằng `--out-dir`/tên lib tách biệt mà không rò `cwd` vào `CARGO_PKG_NAME`).
  - Dùng `write_if_changed` cho 3 file template (`index.html`, `thread-glue.js`, `worker.js`), và thay `str.replace` ở nhánh `assets/` bằng cắt tiền tố `manifest.starts_with` + `manifest.cut(normalized, len(prefix), len(normalized))` (như `pkgcmd.modules_of`).
  - **Rủi ro & ngữ nghĩa phải giữ:** Kiểm tra `(dòng N)` và `__flow_last_panic()` trên wasm vẫn đủ thông điệp khi `debug = false` và `strip = "symbols"` (dòng lỗi Flow đi qua biến dòng do codegen phát, không lấy từ DWARF/symbol table). Không được bật `flow-core/async` trên `wasm32`.
- **Cách kiểm chứng:**
  - Build `--target web` một file gọi `time.format(now(), "%Y-%m-%d")` và chạy trong Node/Chrome; kiểm tra không còn `E5003`.
  - Build cùng một demo web từ hai thư mục khác độ sâu với `--min-size` và so sánh SHA-256 của `pkg/*_bg.wasm`.
  - Thêm ca có `assets/assets/a.txt` để kiểm tra đường dẫn sao chép không bị cắt sai.
  - Chạy `cargo run -p flow-tools -- wasm-check` và `cargo run -p flow-tools -- game-check`.

---

## 3. Sửa cuộc đua TOCTOU trong `toolchain.acquire`, tách khoá tải package theo mục, và gỡ read-only khi xoá `.git` trên Windows

- **Mức:** cao
- **Bằng chứng:** `compiler-v3/cli/toolchain.flow:203-229` (`acquire`), `compiler-v3/cli/packages.flow:298-302` (`clone_into_cache`) và `379-381` (`fetch`), đối chiếu `crates/flow-std/src/fs.rs:212` và `crates/flow-tools/src/packages_check.rs:138`

```flow
// compiler-v3/cli/toolchain.flow:203-226
if is_windows() {
    let script = "$ErrorActionPreference='Stop'; $p=([wmi]\"Win32_Process.Handle='$PID'\").ParentProcessId; $b=[Text.Encoding]::ASCII.GetBytes(\"$p\"); try{$f=[IO.File]::Open($env:FLOW_LOCK,'CreateNew','Write','Read')}catch{exit 3}; $f.Write($b,0,$b.Length); $f.Close()"
    let ran = powershell(script, clone(env), false)?
    code = ran.exit_code
}
...
if (owner > 0 && !process.exists(owner)) || empty > 5 {
    fs.delete([clone(lock)], limit: 1, dry_run: false)?
    empty = 0
}
```

```flow
// compiler-v3/cli/packages.flow:298-302, 379-381
if fs.exists(clone(dir))? {
    // Thư mục dở dang từ lần tải trước bị ngắt: xoá sạch rồi tải lại.
    fs.delete([clone(dir)], limit: 1, dry_run: false)?
}
...
let lock_path = clone(pkg_base) + "/lock"
toolchain.acquire(clone(lock_path))?
```

- **Vì sao là vấn đề:**
  1. **Cuộc đua xoá nhầm khoá đang sống (TOCTOU):** Khi một khoá cũ thuộc PID đã chết nằm lại và hai tiến trình `flow` (A, B) cùng chờ, cả hai cùng thấy `!process.exists(owner)`. A xoá `lock`, lập tức tạo khoá mới mang PID của A và bắt đầu xoá/giải nén `root` (`toolchain.flow:316`) hoặc clone vào `<cache>/pkg/...`. Ngay sau đó B chạy `fs.delete([clone(lock)])` — xoá mất **khoá đang sống của A**, rồi B tự giữ khoá và ghi đè song song cùng thư mục với A. Ngoài ra, nếu `fs.delete` gặp `E4004` trên Windows khi tiến trình kia đang mở handle tạo file, `acquire` dừng lỗi thay vì thử lại.
  2. **Không có giới hạn chờ & lệ thuộc PowerShell + WMI:** `while true` không có timeout tổng (nếu PID cũ bị HĐH tái sử dụng hoặc tiến trình giữ khoá treo, mọi lần build sau chờ vô hạn). Trên Windows, mỗi lần thử tạo khoá chạy một `powershell.exe` + truy vấn `[wmi]` (tốn hàng trăm ms, **chưa đo** chính xác; và hỏng trên máy/container tắt dịch vụ WMI). Nhánh `catch { exit 3 }` gộp chung lỗi đã tồn tại với lỗi quyền ghi khi tệp đã có sẵn.
  3. **Khoá toàn cục cho mọi git package:** `packages.fetch` dùng chung một `<cache>/pkg/lock`, khiến hai project tải hai repo độc lập phải chờ nhau.
  4. **Kẹt vĩnh viễn cache package trên Windows khi clone bị ngắt:** `git` đặt thuộc tính read-only cho tệp trong `.git/objects` (chính `crates/flow-tools/src/packages_check.rs:138` đã phải viết `clear_readonly` để dọn trên Windows). Khi `clone_into_cache` bị ngắt trước khi ghi `.git/flow-commit`, lần sau `fs.delete([clone(dir)])` gọi thẳng `std::fs::remove_dir_all` (`crates/flow-std/src/fs.rs:212`) → lỗi `E4004` (`PermissionDenied`) và không tự hồi phục được.
- **Đề xuất:**
  - Trong `acquire`:
    - Trước khi xoá khoá chết, đổi tên nguyên tử sang tên tạm `<lock>.stale.<ngẫu-nhiên>` rồi mới xoá tên tạm (chỉ một tiến trình thắng phép rename; bên thua quay lại vòng lặp, không bao giờ xoá nhầm khoá mới của bên thắng). Bọc thao tác dọn trong `try/catch` để tự thử lại khi gặp tranh chấp tạm thời.
    - Thêm trần thời gian chờ tổng (ví dụ 15–30 phút) trả `E5001` nêu rõ đường dẫn khoá và PID đang giữ.
    - Hướng gốc (nếu được phép thêm API vào `registry/os.toml` + `registry/fs.toml` theo `AGENTS.md` #2, #5): thêm `os.pid()` và tạo file độc quyền `OpenOptions::create_new(true)` trong `flow-std` để bỏ hẳn PowerShell + WMI khỏi `acquire`.
  - Trong `packages.fetch`: đặt khoá theo từng thư mục đích (`<dir>.lock` dưới `<cache>/pkg/<repo>/`, tạo thư mục cha trước) thay vì một `<cache>/pkg/lock` duy nhất.
  - Trong `clone_into_cache` (hoặc ngay trong `fs.delete` của `crates/flow-std/src/fs.rs` trên Windows khi xoá thư mục, nếu không trái `specs/capabilities.md`): gỡ thuộc tính read-only trước khi `remove_dir_all`, hoặc khi `fs.delete` gặp `E4004` trên Windows thì gỡ read-only cho cây `dir` trong cache trước khi xoá lại.
  - **Rủi ro & ngữ nghĩa phải giữ:** Giữ nguyên kiểm tra quyền `fs.write`/`fs.delete` (capability check, `AGENTS.md` #5) và thông báo `E5001` kèm đường dẫn khoá khi thực sự không có quyền ghi; không bỏ qua kiểm tra `check_commit_match` (`E5008`) sau khi tải xong.
- **Cách kiểm chứng:**
  - Test song song: tạo trước file khoá với PID đã chết (hoặc giả lập 2 tiến trình `flow` cùng chạy vào cache trống), kiểm tra không có tiến trình nào nhận `E4004` và thư mục cài/cache nguyên vẹn.
  - Test Windows: tạo thư mục giả `<cache>/pkg/.../@v1.0.0/.git/objects/x` đặt thuộc tính read-only (không có `flow-commit`), chạy `flow check` — phải dọn sạch và clone lại thành công thay vì `E4004`.
  - Chạy `cargo run -p flow-tools -- check-packages` và `cargo test -p flow-cli --test cli offline_build_without_toolchain_is_e5001`.

---

## 4. Khử 2 tiến trình thừa + nạp/parse lặp đôi trong `flow-cli check`, và ngừng làm bẩn stdout của `flow-cli run`

- **Mức:** cao
- **Bằng chứng:** `crates/flow-cli/src/main.rs:254-265`, `804-824`, `387-391`, `444-508`, `compiler-v3/cli/main.flow:2080-2084`

```rust
// crates/flow-cli/src/main.rs:254-265, 804-815
fn check(file: &Path, json: bool) -> Result<ExitCode, String> {
    let flowc = require_flowc()?;
    let code = run_flowc_check(&flowc, file, json)
        .ok_or_else(|| "flowc check lỗi (xem stderr)".to_string())?;
    if code != ExitCode::SUCCESS {
        return Ok(code);
    }
    if !json {
        warn_unused_capabilities(file, &flowc);
    }
    Ok(ExitCode::SUCCESS)
}
...
fn warn_unused_capabilities(file: &Path, flowc: &std::path::Path) {
    let Some(grants) = flowc_grants(flowc, file) else { return; };
    let Some(caps) = flowc_caps(flowc, file) else { return; };
```

```rust
// crates/flow-cli/src/main.rs:387-391, 463-467, 486
if build_to(file, release, min_size, offline, gui, &target)? {
    println!("{}", target.display());
    Ok(ExitCode::SUCCESS)
}
// build_to dùng command.status() (kế thừa stdout mà flowc build đã in `print(binary)`),
// và run_program() gọi lại build(...) ở dòng 486 trước khi chạy binary!
```

- **Vì sao là vấn đề:**
  1. **Gọi `flowc` 3 lần và parse toàn dự án 2 lần cho mỗi `flow check`:** Khi `flow check <file>` (không `--json`) qua, `flow-cli` chạy thêm `flowc grants` (tiến trình 2) rồi `flowc caps` (tiến trình 3 — gọi lại `package_dirs` + `load.load_project` + `project_apis` trên toàn dự án, `compiler-v3/cli/main.flow:2299-2310`). Kể cả khi `grants` rỗng (mọi script không khai `[permissions]`), `warn_unused_capabilities` vẫn chạy `flowc caps` rồi lọc trên danh sách rỗng. Với `compiler-v3/cli/main.flow`, riêng pha `load+parse` tốn ~460 ms (`docs/perf.md` 2026-12-16); chi phí gộp của `warn_unused_capabilities`: **chưa đo**, nhưng thêm toàn bộ một lượt load+parse + 2 lần spawn tiến trình. Trong khi đó, bản phát hành `flow.exe` (chính là `flowc`) lại không có cảnh báo này.
  2. **In trùng đường dẫn binary và làm bẩn stdout `flow run`:** `flowc build` in đường dẫn binary ra stdout (`compiler-v3/cli/main.flow:2084`). `build_to` chạy `flowc` bằng `.status()` nên để lọt dòng đó ra stdout, sau đó `build()` lại `println!("{}", target.display())` lần hai. `run_program()` gọi `build()` nên `flow run` in 2 dòng đường dẫn ra stdout trước output của chương trình — trái `specs/toolchain.md` §4 ("stdout của `flow run` chỉ có output của chương trình") và buộc test `core_clone_now_duration_run` (`crates/flow-cli/tests/cli.rs:1185`) phải lấy dòng cuối `.lines().last()`.
- **Đề xuất:**
  - Sửa ngay trong `crates/flow-cli/src/main.rs`:
    - Thêm `if grants.is_empty() { return; }` ngay sau `flowc_grants` (cắt hẳn tiến trình `flowc caps` cho mọi file không cấp quyền).
    - Trong `build_to`, nhận cờ `quiet: bool` (hoặc thu `stdout` thay vì kế thừa): khi gọi từ `build()`, chỉ in đúng một dòng đường dẫn (hoặc để `flowc` in và bỏ `println!` trùng); khi gọi từ `run_program()`, bỏ gọi `build()` hoặc truyền `quiet = true` để `flow run` không in gì ngoài output của chương trình (giống `flowc run`).
  - Sửa triệt để cho cả `flow-cli` lẫn bản phát hành `flow.exe`: chuyển kiểm tra capability thừa vào `check_file` trong `compiler-v3/cli/main.flow` dùng ngay `Project` đã nạp (lấy `raw.grant_caps` **trước** `project_to_check` để không cảnh báo giả với `[package]`), rồi bỏ `warn_unused_capabilities`/`flowc_grants`/`flowc_caps` khỏi `flow-cli`. Lưu ý: không dùng `toolchain.say` để in cảnh báo vì nó spawn `powershell.exe`/`sh`; cần một đường ghi stderr trực tiếp (hoặc giữ ở `flow-cli` cho tới khi bổ sung API ghi stderr không spawn tiến trình).
  - **Rủi ro & ngữ nghĩa phải giữ:** Giữ nguyên mã thoát của `flow check` (0 khi chỉ có cảnh báo, 1 lỗi nguồn, 2 lỗi manifest `Flow.toml`/`E5004`) và không in cảnh báo vào stdout khi `--json`. Kiểm tra lại các test/script trong `flow-tools` xem có nơi nào đọc dòng đầu/cuối stdout của `flow build` hay `flow run` không.
- **Cách kiểm chứng:**
  - Chạy `flow run examples/hello.flow` qua `crates/flow-cli` và khẳng định stdout bằng đúng `"Hello, Flow\n"`, không có dòng `target/flow-out/...`.
  - Chạy `flow build examples/hello.flow` và khẳng định stdout chỉ in đúng 1 dòng đường dẫn.
  - Đo thời gian `flow check compiler-v3/cli/main.flow` trước/sau khi bỏ `flowc grants` + `flowc caps` (trước đó chưa đo).
  - Chạy `cargo test -p flow-cli --test cli` và `cargo run -p flow-tools -- check-examples --jobs 1`.

---

## 5. Khử bậc hai `O(E²)` ở `flow inspect --json`, bỏ biên dịch lặp đôi ở `emit --ir` và giảm đọc/parse lặp `Flow.toml`

- **Mức:** vừa
- **Bằng chứng:** `compiler-v3/cli/main.flow:2524-2548` (`program_calls`, `call_entry`), `2021-2029` (`emit --ir`), `588-606` (`load_project_for_check`), `641-658` (`project_to_check`), `3138-3150` (`check_package`)

```flow
// compiler-v3/cli/main.flow:2524-2538
fn program_calls(program: Program, package: string, module: string, file: string, items: list<string>) -> list<string> {
    var out = items
    for expr in program.exprs {
        out = match expr.kind {
            ExprKind.Call(callee, args) => call_entry(clone(program), clone(expr), clone(callee), clone(package), clone(module), clone(file), out),
            _ => out,
        }
    }
    return out
}
```

```flow
// compiler-v3/cli/main.flow:2021-2029
let compiled = compile_file(clone(file), false, "", false)?
if want_ir {
    let project = prepare_project(clone(file), "", [])?
    print(trim_end(clone(ir.project_text(clone(project)))))
} else {
    print(compiled.rust)
}
```

- **Vì sao là vấn đề:**
  1. **`flow inspect --json` có độ phức tạp bậc hai `O(E²)`:** Với **mỗi** `ExprKind.Call` trong mỗi module, `program_calls` gọi `clone(program)` — chép sâu toàn bộ AST `Program` (toàn bộ `exprs`, `stmt_nodes`, `fns`, `records`, `enums`), lặp lại đúng lỗi từng làm `project_apis` tốn 54,5 s ở `docs/perf.md` (B3). Chưa hết, `call_entry` còn gọi `api_id_of` (dựng `registry_data.all()` tối đa 2 lần) rồi `caps_of_api` (dựng `registry_data.all()` lần 3) cho từng lời gọi hàm! Thời gian thực tế trên `compiler-v3/cli/main.flow`: **chưa đo**.
  2. **`emit --ir` biên dịch gấp đôi và ghi file thừa:** `emit --ir` chạy `compile_file` (load + parse + check + `project_apis` + codegen toàn bộ Rust + ghi `build/main.rs` trong repo dev), vứt bỏ kết quả, rồi chạy lại `prepare_project` (load + parse + check lần hai) để dựng IR. Thời gian lãng phí: **chưa đo**, nhưng lớn hơn 100 % công sức load+check cộng toàn bộ pha codegen, đồng thời tạo tác dụng phụ ghi đè `build/main.rs`.
  3. **Đọc/parse lặp `Flow.toml` và chạy lại `resolve_for` nhiều lần:** Một lần `check`/`build` bình thường tìm và parse cùng `Flow.toml` 4 lần (`packages.resolve_for` → `load.load_project` → `load_project_for_check` → `project_to_check`), đồng thời gọi `flow_cache_dir()` và `resolve_for` ngay cả khi `[dependencies]` rỗng. Trong `check_package` (`main.flow:3140`), cả vòng lặp `for file in files` gọi `collect_check_errors` → `package_dirs` → `resolve_for` lặp lại N lần (duyệt lại cả đồ thị dependency và đọc lại `Flow.lock` cho từng file trong `src/` và `tests/`). Chi phí trên package nhiều file: **chưa đo**.
- **Đề xuất:**
  - Trong `calls_json`/`program_calls`/`call_entry`:
    - Dựng trước một lần `api_caps: map<string, list<string>>` từ `registry_data.all()` (tương tự `ids` trong `project_apis`).
    - Đổi `program_calls(borrow program: Program, ...)` và `call_entry(borrow fns: list<FnDecl>, expr_line: int, expr_col: int, callee: list<string>, ..., borrow api_caps: map<string, list<string>>)` — bỏ hoàn toàn `clone(program)` và bỏ gọi `registry_data.all()` trong vòng lặp.
  - Trong nhánh `command == "emit"` (`main.flow:2021-2029`): rẽ nhánh `if want_ir` trước khi gọi `compile_file` để chỉ gọi `prepare_project` đúng một lần và không sinh Rust / không ghi `build/main.rs`.
  - Trong `load_project_for_check` / `project_to_check` / `check_package`:
    - Tách `load_project_with_dirs(file, obs_address, dep_dirs, manifest_opt)` để `check_package` chỉ gọi `package_dirs` một lần cho toàn package.
    - Parse `Flow.toml` một lần trong `load_project_for_check`, giữ sẵn cờ `is_package` (bỏ đọc lại trong `project_to_check`), và bỏ qua `flow_cache_dir()` + `packages.resolve_for()` khi `len(parsed.dep_names) == 0` và `!fs.exists(lock_path)`.
  - **Rủi ro & ngữ nghĩa phải giữ:**
    - `flow inspect --json` phải giữ nguyên thứ tự và định dạng JSON của trường `calls` (được kiểm chặt bởi `tests/packages-inspect/` trong `check-packages`).
    - `emit --ir` phải giữ nguyên output từng byte (`emit_ir_is_deterministic`).
    - Vẫn phải dọn `Flow.lock` khi `dep_names` rỗng nhưng `Flow.lock` còn tồn tại.
    - `project_to_check` vẫn chỉ cấp quyền ảo cho bước kiểm tĩnh của `[package]`, không làm rò quyền vào mã sinh ra.
- **Cách kiểm chứng:**
  - So sánh output byte của `flowc inspect --json compiler-v3/cli/main.flow` và `flowc emit --ir examples/hello.flow` trước/sau; đo thời gian `flowc inspect --json compiler-v3/cli/main.flow` (trước/sau).
  - Kiểm tra `flowc emit --ir examples/hello.flow` không còn tạo/cập nhật `build/main.rs`.
  - Chạy `cargo test -p flow-cli --test cli emit_ir_is_deterministic inspect_json_mentions_capabilities` và `cargo run -p flow-tools -- check-packages`.

---

## 6. Thay `path_hash` dò tuyến tính ~10 000 lời gọi `bytes.*` bằng `bytes.sha256` + `bytes.to_hex`

- **Mức:** thấp
- **Bằng chứng:** `compiler-v3/cli/main.flow:498-538` (`path_hash`, gọi trong `build_bin_name` ở mỗi lần `build_compiled` và `build_web`)

```flow
// compiler-v3/cli/main.flow:500-520
fn path_hash(text: string) -> result<int, error> {
    var table: list<bytes> = []
    var value = 0
    while value < 256 {
        var one = bytes.new()
        bytes.push(one, value)?
        list.push(table, one)
        value += 1
    }
    let raw = bytes.from_string(text)
    let size = bytes.len(raw)
    var hash = 7
    var at = 0
    while at < size {
        let one = bytes.slice(raw, at, at + 1)?
        var code = 0
        while code < 255 && !bytes.equal(one, table[code]) {
            code += 1
        }
        hash = (hash * 257 + code) % 1000000007
        at += 1
    }
    return ok(hash)
}
```

- **Vì sao là vấn đề:**
  - Chú thích cũ viết khi Flow chưa có API băm (`bytes.sha256` và `bytes.to_hex` hiện đã có sẵn trong `registry/core.toml:780-815` và `crates/flow-core/src/core.rs:81-84`).
  - Với mỗi đường dẫn dài ~100 byte, `path_hash` thực hiện 256 `bytes.new` + 256 `bytes.push` + 100 `bytes.slice` + ~8 000–10 000 lần `bytes.equal` — tức ~10 000 lời gọi API có span quan sát trên mỗi lần `flowc build` (host, web, và từng ca `flow test`), đúng mẫu chi phí `bytes` 188× đã đo hôm nay. Thời gian riêng của `path_hash` trong `flowc build`: **chưa đo** (ước lượng vài mili-giây mỗi lần build, nhân lên trên hàng chục ca `flow test`).
  - Hàm băm đa thức modulo `1000000007` chỉ có ~30 bit không gian băm (dễ va chạm hơn nhiều so với tiền tố SHA-256 khi nhiều dự án dùng chung `shared_target`).
- **Đề xuất:**
  - Thay `path_hash` bằng băm SHA-256 có sẵn:
    ```flow
    fn path_hash_hex(text: string) -> string {
        let digest = bytes.to_hex(bytes.sha256(bytes.from_string(text)))
        return manifest.cut(digest, 0, 12)
    }
    ```
  - Trong `build_bin_name` (`compiler-v3/cli/main.flow:527-538`), thay `str(path_hash(full)?)` bằng `path_hash_hex(full)` — giảm từ ~10 000 lời gọi `bytes.*` xuống đúng **3 lời gọi** và tăng độ rộng băm lên 48 bit (12 ký tự hex `[0-9a-f]`, hoàn toàn hợp lệ trong tên target Cargo).
  - **Rủi ro & ngữ nghĩa phải giữ:**
    - Giữ nguyên đầu vào `full = clone(cwd) + "|" + clone(file)` ở `build_bin_name` để test `absolute_and_relative_builds_do_not_share_a_binary` (`crates/flow-cli/tests/cli.rs:2010-2040`) và `same_stem_sources_do_not_share_a_binary` tiếp tục xanh.
    - `bytes.sha256` và `bytes.to_hex` thuần và tất định (không ảnh hưởng codegen tất định `AGENTS.md` #7); cần bảo đảm snapshot `bootstrap/flowc/` đã hiểu hai API này trước khi đổi (nếu snapshot cũ hơn `core.bytes.sha256` thì giữ bản tương thích hoặc cập nhật snapshot theo `docs/bootstrap.md`).
- **Cách kiểm chứng:**
  - Chạy `cargo test -p flow-cli --test cli absolute_and_relative_builds_do_not_share_a_binary same_stem_sources_do_not_share_a_binary`.
  - Chạy `cargo run -p flow-tools -- bootstrap-check` và `cargo run -p flow-tools -- selfhost-cli --quick` để kiểm chứng đường bootstrap và self-build.
