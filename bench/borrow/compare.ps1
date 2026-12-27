# So sánh move checker của Flow với borrow checker của Rust trên cùng bộ ca.
#
#   powershell -File bench/borrow/compare.ps1
#
# Mỗi ca có một file .flow và một .rs tương đương. Script compile cả hai và in bảng:
#   case | Flow | Rust | ghi chú
# "OK" = chấp nhận, "REJECT" = từ chối (kèm mã lỗi đầu tiên).
param([string]$Only = "")

# Native command ghi stderr (chẩn đoán compiler) không phải lỗi của script: dùng Continue
# rồi tự kiểm $LASTEXITCODE.
$ErrorActionPreference = "Continue"
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$flow = $null
foreach ($candidate in @(
        (Join-Path $root "target\release\flow.exe"),
        (Join-Path $root "target\debug\flow.exe"),
        "E:/tmp/artistcode-target/debug/flow.exe",
        "E:/tmp/artistcode-target/release/flow.exe")) {
    if (Test-Path $candidate) { $flow = $candidate; break }
}
if (-not $flow) { throw "thiếu binary flow: chạy 'cargo build -p flow-cli' trước" }
$env:FLOW_TARGET_DIR = "E:/tmp/artistcode-target/flow-shared"

function Check-Flow([string]$path) {
    $out = & $flow check $path 2>&1 | Out-String
    if ($LASTEXITCODE -eq 0) { return "OK" }
    $code = ([regex]::Match($out, "E\d{4}")).Value
    if ($code) { return "REJECT $code" }
    return "REJECT"
}

function Check-Rust([string]$path) {
    # Windows không cho `-o NUL`: ghi metadata ra TEMP rồi xoá.
    $meta = Join-Path $env:TEMP ("borrow-" + [guid]::NewGuid().ToString("N") + ".rmeta")
    $out = & rustc --edition 2021 --emit=metadata -o $meta $path 2>&1 | Out-String
    Remove-Item $meta -Force -ErrorAction SilentlyContinue
    if ($LASTEXITCODE -eq 0) { return "OK" }
    $code = ([regex]::Match($out, "error\[(E\d{4})\]")).Groups[1].Value
    if ($code) { return "REJECT $code" }
    return "REJECT"
}

# Hai ca **được phép** khác Rust vì Flow chọn ngữ nghĩa khác (xem docs/borrow-check.md §4):
#   - `for x in v` mượn list (Flow không có `&v`)
#   - enum có ngữ nghĩa value nên `match` không move
$expectedDiff = @("09-for-borrows-list", "13-match-moves-enum-payload")

$mismatch = 0
"case,flow,rust"
Get-ChildItem $PSScriptRoot -Filter *.flow | Sort-Object Name | ForEach-Object {
    $name = $_.BaseName
    if ($Only -ne "" -and $name -notlike "*$Only*") { return }
    $rs = Join-Path $PSScriptRoot "$name.rs"
    $f = Check-Flow $_.FullName
    $r = if (Test-Path $rs) { Check-Rust $rs } else { "?" }
    $same = (($f -eq "OK") -eq ($r -eq "OK"))
    if (-not $same -and $expectedDiff -notcontains $name) {
        $script:mismatch += 1
        "{0},{1},{2},MISMATCH" -f $name, $f, $r
    } else {
        "{0},{1},{2}" -f $name, $f, $r
    }
}
if ($mismatch -gt 0) {
    "FAIL: $mismatch ca lệch Rust ngoài danh sách cho phép"
    exit 1
}