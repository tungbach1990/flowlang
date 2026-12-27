# Chạy ma trận môi trường có sẵn trên máy này và in bảng kết quả.
#
#   powershell -File tools/matrix/run-all.ps1 [-WithDocker]
param([switch]$WithDocker)

$ErrorActionPreference = "Continue"
$here = $PSScriptRoot
$results = @()

function Record($env, $ok) {
    $script:results += [pscustomobject]@{ Env = $env; Ok = $ok }
}

# 1) PowerShell (host)
& powershell -NoProfile -File (Join-Path $here "run.ps1") | Out-Host
Record "pwsh" ($LASTEXITCODE -eq 0)

# 2) Git Bash (nếu có)
$bash = "C:\Program Files\Git\bin\bash.exe"
if (Test-Path $bash) {
    $root = Split-Path (Split-Path $here -Parent) -Parent
    $unixRoot = "/" + ($root -replace ':', '' -replace '\\', '/')
    & $bash -lc "cd '$unixRoot' && ENV_NAME=gitbash sh tools/matrix/run.sh" | Out-Host
    Record "gitbash" ($LASTEXITCODE -eq 0)
} else {
    "SKIP gitbash (không thấy $bash)"
    Record "gitbash" $null
}

# 3) Docker (Ubuntu, Alpine) — chỉ khi engine chạy
if ($WithDocker) {
    & powershell -NoProfile -File (Join-Path $here "docker\run.ps1") | Out-Host
    Record "docker" ($LASTEXITCODE -eq 0)
} else {
    "SKIP docker (dùng -WithDocker để bật)"
    Record "docker" $null
}

""
"=== ma trận ==="
$results | ForEach-Object {
    $state = if ($null -eq $_.Ok) { "skip" } elseif ($_.Ok) { "pass" } else { "FAIL" }
    "{0,-10} {1}" -f $_.Env, $state
}
if ($results | Where-Object { $_.Ok -eq $false }) { exit 1 }