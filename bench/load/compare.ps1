# Chạy 1 lượt so sánh API server: Flow sync / Flow async / Rust std / FastAPI.
# Kết quả in ra CSV (stdout) để dán vào docs/api-server-comparison.md.
#   pwsh -File bench/load/compare.ps1            # chạy đủ
#   pwsh -File bench/load/compare.ps1 -Only fast # chỉ fast path
param([string]$Only = "all")

$ErrorActionPreference = "Stop"
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent

# Hỏi cargo thay vì đoán `target/`: `.cargo/config.toml` có thể trỏ artifact ra ngoài repo.
function Get-CargoTargetDir([string]$manifest) {
    $json = cargo metadata --no-deps --format-version 1 --manifest-path $manifest | ConvertFrom-Json
    return $json.target_directory
}
$loadgen = Join-Path (Get-CargoTargetDir (Join-Path $root "bench\perf\rust\Cargo.toml")) "release\loadgen.exe"
$flow = Join-Path (Get-CargoTargetDir (Join-Path $root "Cargo.toml")) "release\flow.exe"

$servers = @(
    @{ Name = "flow-sync";  Port = 8080; Exe = "bench\load\plain\api-sync-new.exe"; Cwd = "bench\load\plain"; Args = @() }
    @{ Name = "flow-async"; Port = 8082; Exe = "bench\load\async\api-async-new.exe"; Cwd = "bench\load\async"; Args = @() }
    @{ Name = "rust-std";   Port = 8084; Exe = "bench\load\rust-std\rust-std-new.exe"; Cwd = "bench\load\rust-std"; Args = @() }
    @{ Name = "fastapi";    Port = 8000; Exe = "python"; Cwd = "bench\load\fastapi"; Args = @("-m", "uvicorn", "app:app", "--host", "127.0.0.1", "--port", "8000", "--log-level", "warning") }
)
$scenarios = @(
    @{ Name = "fast"; Path = "/hello"; Tps = 300; Seconds = 8 }
    @{ Name = "slow"; Path = "/slow"; Tps = 200; Seconds = 6 }
)

function Build-IfMissing([string]$rel, [string]$cwd, [scriptblock]$build) {
    if (Test-Path (Join-Path $root $rel)) { return }
    Push-Location (Join-Path $root $cwd)
    try { & $build } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { throw "build thất bại: $rel" }
}

if (-not (Test-Path $loadgen)) { throw "thiếu loadgen: cargo build --release --manifest-path bench/perf/rust/Cargo.toml" }
if (-not (Test-Path $flow)) { throw "thiếu flow CLI: cargo build -p flow-cli --release" }
Build-IfMissing "bench\load\plain\api-sync-new.exe" "bench\load\plain" { & $flow build api.flow --release --out api-sync-new.exe }
Build-IfMissing "bench\load\async\api-async-new.exe" "bench\load\async" { & $flow build api.flow --release --out api-async-new.exe }
Build-IfMissing "bench\load\rust-std\rust-std-new.exe" "bench\load\rust-std" { rustc -O -o rust-std-new.exe main.rs }

function Wait-Port([int]$port, [int]$timeoutMs = 8000) {    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $timeoutMs) {
        $client = [Net.Sockets.TcpClient]::new()
        try { $client.Connect("127.0.0.1", $port); return $true } catch { Start-Sleep -Milliseconds 100 } finally { $client.Dispose() }
    }
    return $false
}

"name,scenario,tps,requests,errors,p50_us,p95_us,p99_us,max_us,rss_kb,size_kb"
foreach ($scenario in $scenarios) {
    if ($Only -ne "all" -and $Only -ne $scenario.Name) { continue }
    foreach ($server in $servers) {
        if ($scenario.Name -eq "slow" -and $server.Name -eq "flow-sync") { continue } # sync không có /slow
        $cwd = Join-Path $root $server.Cwd
        $exe = Join-Path $root $server.Exe
        if (-not (Test-Path $exe)) { $exe = $server.Exe }
        $launch = @{ FilePath = $exe; WorkingDirectory = $cwd; PassThru = $true; WindowStyle = "Hidden" }
        if (@($server.Args).Count -gt 0) { $launch.ArgumentList = $server.Args }
        $proc = Start-Process @launch
        try {
            if (-not (Wait-Port $server.Port)) { throw "$($server.Name) không mở cổng $($server.Port)" }
            $tag = "$($server.Name)-$($scenario.Name)"
            $out = Join-Path $env:TEMP "$tag.json"
            $p = Start-Process -FilePath $loadgen -ArgumentList @("--port", $server.Port, "--threads", 16, "--seconds", $scenario.Seconds, "--tps", $scenario.Tps, "--path", $scenario.Path) -NoNewWindow -PassThru -RedirectStandardOutput $out
            $rss = 0
            while (-not $p.HasExited) {
                try { $rss = [Math]::Max($rss, $proc.WorkingSet64) } catch { }
                Start-Sleep -Milliseconds 200
            }
            $json = Get-Content $out -Raw | ConvertFrom-Json
            $exe = Join-Path $root $server.Exe
            $size = if (Test-Path $exe) { (Get-Item $exe).Length } else { 0 }
            "{0},{1},{2},{3},{4},{5},{6},{7},{8},{9},{10}" -f `
                $server.Name, $scenario.Name, $json.tps, $json.requests, $json.errors, `
                $json.p50_us, $json.p95_us, $json.p99_us, $json.max_us, [int]($rss / 1KB), [int]($size / 1KB)
        } finally {
            if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
            $proc.WaitForExit(3000) | Out-Null
            Start-Sleep -Milliseconds 300
        }
    }
}
