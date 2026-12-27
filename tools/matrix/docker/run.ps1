# Build + chạy bộ kiểm trong container Ubuntu và Alpine.
#
#   powershell -File tools/matrix/docker/run.ps1
# Yêu cầu: Docker engine đang chạy.
$ErrorActionPreference = "Continue"
$root = Split-Path (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent) -Parent
$logDir = Join-Path $root "target\matrix"
New-Item -ItemType Directory -Force -Path $logDir | Out-Null

$fail = 0
foreach ($image in @("flow-matrix-ubuntu", "flow-matrix-alpine")) {
    $dockerfile = if ($image -like "*ubuntu") { "ubuntu.Dockerfile" } else { "alpine.Dockerfile" }
    $path = Join-Path $PSScriptRoot $dockerfile
    "=== build $image"
    docker build -q -f $path -t $image $root 2>&1 | Select-Object -Last 2
    if ($LASTEXITCODE -ne 0) { "FAIL build $image"; $fail++; continue }
    "=== run $image"
    docker run --rm -v "${root}:/work" -v "${logDir}:/tmp/matrix" $image 2>&1 | Select-Object -Last 6
    if ($LASTEXITCODE -ne 0) { "FAIL run $image"; $fail++ }
}
if ($fail -ne 0) { exit 1 }