//! Công cụ kiểm tra / bootstrap của repo Flow, không cần Python.
//!
//! ```text
//! flow-tools check-m0
//! flow-tools check-docs [--flow <binary>]
//! flow-tools e2e
//! flow-tools benchmark [--filter <text>] [--limit <N>] [--write-kpi] [--json <path>]
//! ```

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
// Lý do: panic trong thư viện là lỗi của thư viện, không phải của người dùng.
// Chỗ nào buộc phải panic thì ghi `#[allow(clippy::expect_used)]` + giải thích ngay đó.
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod apidoc;
mod apitab;
mod benchmark;
mod bootstrap_check;
mod build_parity;
mod checker_parity;
mod ci;
mod common;
mod coverage;
mod db_check;
mod determinism;
mod docs;
mod e2e;
mod game_check;
mod gfx_check;
mod golden;
mod m0;
mod mutate;
mod notices;
mod package;
mod packages_check;
mod perf;
mod perf_check;
mod proto_check;
mod registry_data;
mod runtime_lock;
mod selfhost_cli;
mod suite;
mod suite_perf;
mod wasm_check;
mod ws_check;

#[derive(Parser)]
#[command(
    name = "flow-tools",
    version,
    about = "Kiểm tra spec/registry, docs, e2e, self-host và benchmark của Flow"
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Bộ gate chạy tay (thay CI khi chưa có remote); `--quick` bỏ build/e2e/selfbuild
    Ci {
        #[arg(long)]
        quick: bool,
    },
    /// Registry, capability, grammar, manifest và hình dạng source (gate M0)
    CheckM0,
    /// Mọi khối ```flow trong docs/ai-guide.md phải `flow check` được
    CheckDocs {
        /// Binary `flow` dùng để check (mặc định: cùng thư mục với flow-tools)
        #[arg(long)]
        flow: Option<PathBuf>,
    },
    /// Mỗi API trong registry phải có ví dụ ```flow chạy được ở docs/api-examples.md
    CheckExamples {
        #[arg(long)]
        flow: Option<PathBuf>,
        /// Biên dịch thật từng ví dụ (chậm; bắt lỗi chỉ hiện lúc build)
        #[arg(long)]
        build: bool,
        /// Số tiến trình chạy song song (mặc định: số nhân, tối đa 64)
        #[arg(long)]
        jobs: Option<usize>,
    },
    /// Cùng một file ở hai tiến trình riêng phải phát Rust giống từng byte (codegen tất định)
    Determinism,
    /// `flow check` sạch thì phải `emit --rust` và build được (bất biến check ⇒ build)
    CheckBuildParity {
        /// Bỏ bước build thật (chỉ check + emit; nhanh hơn nhiều)
        #[arg(long = "no-build")]
        no_build: bool,
    },
    /// Đột biến file `.flow` có sẵn: tìm ca `flow check` sạch nhưng build hỏng (gate opt-in)
    Mutate {
        /// Số file đột biến mỗi lượt
        #[arg(long, default_value_t = 12)]
        limit: usize,
        /// Hạt giống để tái lập cùng chuỗi đột biến
        #[arg(long, default_value_t = 0)]
        seed: u64,
    },
    /// Mỗi demos/<tên>/ hợp lệ, check sạch, và cả bộ phủ hết API
    CheckDemos {
        #[arg(long)]
        flow: Option<PathBuf>,
        /// Số tiến trình chạy song song (mặc định: số nhân, tối đa 64)
        #[arg(long)]
        jobs: Option<usize>,
    },
    /// Đóng gói một thư mục phát hành: binary + crates + docs + specs + demos + examples
    Package {
        /// Thư mục đích (mặc định dist/)
        #[arg(long)]
        out: Option<PathBuf>,
        /// Dùng lại `target/selfhost-cli/flowc3.exe` thay vì dựng chuỗi selfhost
        #[arg(long)]
        skip_build: bool,
    },
    /// Gate: build demo web (min-size) + kiểm module wasm (hợp lệ, đủ export, nhỏ)
    WasmCheck,
    /// Gate: chơi thử game-web trong Chrome headless (CDP): menu → play → over → restart
    GameCheck,
    /// Gate: server WebSocket Flow (--release) + client Flow wasm trong Chrome headless
    WsCheck,
    /// Gate: flowc phải báo đúng mã lỗi kỳ vọng trên mọi chương trình trong `checks/negative/`
    CheckerParity,
    /// Gate: compiler tuyen tinh theo so ham + tran thoi gian check
    PerfCheck,
    /// Gate: seed build duoc flowc tu compiler-v3 (phan duy nhat seed phai hieu)
    BootstrapCheck,
    /// Gate: parser proto3 của compiler self-host, AST so golden (bước 4.5 của gRPC)
    ProtoCheck,
    /// Gate: gfx vẽ thật trong Chrome headless (3d-cube, hai khung khác nhau)
    GfxCheck,
    /// Golden Rust do flowc sinh: so (mặc định) hoặc ghi lại (--write)
    Golden {
        /// Ghi lại golden từ flowc thay vì so sánh
        #[arg(long)]
        write: bool,
    },
    /// Gate opt-in: kiểm tích hợp với DB thật (FLOW_TEST_PG_URL); SKIP không tính là pass
    DbCheck {
        /// postgres | redis | all
        #[arg(long, default_value = "all")]
        backend: String,
    },
    /// Gate: package Flow thuần trong packages/ (flow test + tất định)
    CheckPackages,
    /// Gate: bộ test một cửa, chạy trước mỗi lần phát hành
    Suite {
        /// Chỉ chạy một tầng: selfbuild|unit|function|syntax|borrow|logic|security|migration|rust|perf
        tier: Option<String>,
    },
    /// Gate: seed -> flowc1 -> flowc2 -> flowc3 (Flow CLI tự build chính nó)
    SelfhostCli {
        /// Chỉ 3 stage + check 20 demo (bỏ bước build toàn bộ examples/demos)
        #[arg(long)]
        quick: bool,
    },
    /// Sinh compiler-v3/compiler/registry_data.flow từ registry (cho CLI viết bằng Flow)
    EmitRegistry {
        /// File đích (mặc định compiler-v3/compiler/registry_data.flow)
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Sinh docs/api-reference.md từ registry
    ApiDoc {
        /// File đích (mặc định docs/api-reference.md)
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Sinh compiler-v3/compiler/api_table.flow từ registry
    EmitApiTable {
        /// File đích (mặc định compiler-v3/compiler/api_table.flow)
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Sinh crates/runtime.lock (pin dependency cho project sinh ra); `--check` chỉ so
    RuntimeLock {
        #[arg(long)]
        check: bool,
    },
    /// Sinh THIRD-PARTY-NOTICES từ crates/runtime.lock; `--check` kiểm phủ crate
    Notices {
        #[arg(long)]
        check: bool,
    },
    /// Build CLI, build ví dụ, chạy và so output
    E2e,
    /// 50 task benchmark: build, chạy, đo và (tuỳ chọn) ghi docs/kpi.md
    Benchmark {
        /// Chỉ chạy task có tên chứa chuỗi này
        #[arg(long, default_value = "")]
        filter: String,
        /// Chạy tối đa N task (0 = không giới hạn)
        #[arg(long, default_value_t = 0)]
        limit: usize,
        /// Ghi lại docs/kpi.md từ kết quả lần chạy này
        #[arg(long = "write-kpi")]
        write_kpi: bool,
        /// Ghi kết quả JSON ra file (mặc định target/benchmark/results.json)
        #[arg(long)]
        json: Option<PathBuf>,
        /// Ghi đề bài (không kèm lời giải) ra thư mục này để đo model
        #[arg(long = "emit-prompts")]
        emit_prompts: Option<PathBuf>,
        /// Chấm bài làm của model: `<dir>/<tên>.flow` hoặc `<dir>/<tên>/**/*.flow`
        #[arg(long)]
        solutions: Option<PathBuf>,
    },
    /// So sánh hiệu năng Flow vs Rust thuần (10 task, đo build/chạy/size)
    Perf {
        /// Số lần chạy mỗi binary (lấy median)
        #[arg(long, default_value_t = 5)]
        runs: usize,
        /// Ghi báo cáo markdown (ví dụ docs/perf.md)
        #[arg(long)]
        write: Option<PathBuf>,
        /// Chỉ chạy một task (debug)
        #[arg(long)]
        only: Option<String>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let root = common::repo_root();

    let passed = match cli.command {
        Cmd::Ci { quick } => ci::run(&root, quick),
        Cmd::CheckM0 => m0::run(&root),
        Cmd::CheckDocs { flow } => docs::run(&root, flow.as_deref(), false),
        Cmd::CheckExamples { flow, build, jobs } => {
            coverage::check_examples(&root, flow.as_deref(), build, jobs)
        }
        Cmd::CheckBuildParity { no_build } => build_parity::run(&root, !no_build),
        Cmd::Mutate { limit, seed } => mutate::run(&root, limit, seed),
        Cmd::Determinism => determinism::run(&root),
        Cmd::CheckDemos { flow, jobs } => coverage::check_demos(&root, flow.as_deref(), jobs),
        Cmd::Package { out, skip_build } => package::run(&root, out.as_deref(), skip_build),
        Cmd::SelfhostCli { quick } => selfhost_cli::run(&root, quick),
        Cmd::WasmCheck => wasm_check::run(&root),
        Cmd::GameCheck => game_check::run(&root),
        Cmd::WsCheck => ws_check::run(&root),
        Cmd::CheckerParity => checker_parity::run(&root),
        Cmd::PerfCheck => perf_check::run(&root),
        Cmd::ProtoCheck => proto_check::run(&root),
        Cmd::GfxCheck => gfx_check::run(&root),
        Cmd::Golden { write } => golden::run(&root, write),
        Cmd::BootstrapCheck => bootstrap_check::run(&root),
        Cmd::DbCheck { backend } => db_check::run(&root, &backend),
        Cmd::CheckPackages => packages_check::run(&root),
        Cmd::Suite { tier } => suite::run(&root, tier.as_deref(), None),
        Cmd::EmitRegistry { out } => registry_data::run(&root, out.as_deref()),
        Cmd::ApiDoc { out } => apidoc::run(&root, out.as_deref()),
        Cmd::EmitApiTable { out } => apitab::run(&root, out.as_deref()),
        Cmd::RuntimeLock { check } => runtime_lock::run(&root, check),
        Cmd::Notices { check } => notices::run(&root, check),
        Cmd::E2e => e2e::run(&root),
        Cmd::Benchmark {
            filter,
            limit,
            write_kpi,
            json,
            emit_prompts,
            solutions,
        } => benchmark::run(
            &root,
            &filter,
            limit,
            write_kpi,
            json.as_deref(),
            emit_prompts.as_deref(),
            solutions.as_deref(),
        ),
        Cmd::Perf { runs, write, only } => {
            perf::run(&root, runs, write.as_deref(), only.as_deref())
        }
    };

    if passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
