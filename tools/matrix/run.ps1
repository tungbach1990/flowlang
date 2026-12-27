# Bộ kiểm Flow trên PowerShell (Windows host).
#
#   powershell -File tools/matrix/run.ps1
param([string]$LogDir = "")

$ErrorActionPreference = "Continue"
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
if ($LogDir -eq "") { $LogDir = Join-Path $root "target\matrix" }
New-Item -ItemType Directory -Force -Path $LogDir | Out-Null

if (-not $env:FLOW_TARGET_DIR) { $env:FLOW_TARGET_DIR = Join-Path $root "target\flow-shared" }
$env:CARGO_TERM_COLOR = "never"
$env:ENV_NAME = "pwsh"

$pass = 0; $fail = 0
function Step($name, [scriptblock]$body) {
    $log = Join-Path $LogDir "pwsh-$name.log"
    Push-Location $root
    try {
        $ok = $true
        try { & $body *> $log } catch { $ok = $false }
        if ($LASTEXITCODE -ne 0 -and $null -ne $LASTEXITCODE) { $ok = $false }
    } finally { Pop-Location }
    if ($ok) { "PASS pwsh/$name"; $script:pass++ } else { "FAIL pwsh/$name (xem $log)"; $script:fail++ }
}

Step "cargo-test" { cargo test -q --workspace }
Step "build-cli" { cargo build -q -p flow-cli }
Step "flow-test" { cargo run -q -p flow-cli -- test }
Step "build-hello" { cargo run -q -p flow-cli -- build examples/hello.flow --out (Join-Path $LogDir "hello-pwsh.exe") }

"pwsh: $pass pass, $fail fail"
if ($fail -ne 0) { exit 1 }