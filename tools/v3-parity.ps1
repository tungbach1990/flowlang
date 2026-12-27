# Đo độ lệch giữa Rust do seed sinh và do V3 sinh cho cùng một nguồn.
#
#   powershell -File tools/v3-parity.ps1 [-Source compiler-v3/main.flow]
#
# In: số byte hai bên, chênh lệch, dòng khác đầu tiên + hai dòng đó.
# Dùng làm thước đo khi port delta codegen từ seed sang V3 (xem specs/bootstrap-gaps.md).
param([string]$Source = "compiler-v3/main.flow")

$ErrorActionPreference = "Continue"
$root = Split-Path $PSScriptRoot -Parent
$flow = "E:/tmp/artistcode-target/debug/flow.exe"
$flowc = "E:/tmp/flowc-v3.exe"
$tmp = Join-Path $env:TEMP "v3-parity"

New-Item -ItemType Directory $tmp -Force | Out-Null
$env:FLOW_TARGET_DIR = "E:/tmp/artistcode-target/flow-shared"

# 1) Seed sinh Rust (redirect bằng cmd để không qua pipeline PowerShell -> mất byte).
& $flow build (Join-Path $root $Source) --release --out $flowc | Out-Null
if ($LASTEXITCODE -ne 0) { throw "build V3 thất bại" }
cmd /c "`"$flow`" build `"$root\$Source`" --emit-rust > `"$tmp\seed.rs`" 2>nul"

# 2) V3 sinh Rust.
Push-Location $root
try {
    Remove-Item "build/main.rs" -Force -ErrorAction SilentlyContinue
    & $flowc $Source x --emit 2>$null | Out-Null
} finally { Pop-Location }

$seed = Get-Item "$tmp\seed.rs"
$v3 = Get-Item "$root\build\main.rs"
$a = [IO.File]::ReadAllText($seed.FullName)
$b = [IO.File]::ReadAllText($v3.FullName)
$la = $a -split "`n"; $lb = $b -split "`n"

$i = 0
while ($i -lt [Math]::Min($la.Count, $lb.Count) -and $la[$i] -eq $lb[$i]) { $i++ }
$same = [Linq.Enumerable]::SequenceEqual([IO.File]::ReadAllBytes($seed.FullName), [IO.File]::ReadAllBytes($v3.FullName))

"nguon        : $Source"
"seed         : $($seed.Length) byte, $($la.Count) dong"
"v3           : $($v3.Length) byte, $($lb.Count) dong"
"chenh        : $($seed.Length - $v3.Length) byte"
"giong het    : $same"
if (-not $same) {
    "dong khac    : $($i + 1)"
    "  seed: $($la[$i].Trim())"
    "  v3  : $($lb[$i].Trim())"
}
if (-not $same) { exit 1 }