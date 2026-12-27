# Đo FPS một chương trình wasm bằng Chrome headless.
#
#   powershell -File tools/wasm/measure.ps1 -Dist <thư-mục-dist> [-BudgetMs 16000]
#
# Cách đo: chương trình game in heartbeat mỗi 600 frame (`log.info("vẫn chạy", …)`); probe chạy
# `BudgetMs` mili giây rồi ta đếm heartbeat ⇒ **chặn dưới** của FPS. Đây là chặn dưới vì:
#   - Chrome headless chạy `--disable-gpu`, nên chỉ phản ánh CPU-frame (xem specs/wasm.md §10.4);
#   - log console không có mốc thời gian, nên không biết heartbeat xảy ra lúc nào trong cửa sổ đo.
# Muốn số chính xác: chạy trên máy có GPU và đọc `EXT_disjoint_timer_query` (ngoài phạm vi gate).
param(
    [Parameter(Mandatory = $true)][string]$Dist,
    [int]$BudgetMs = 16000
)

$ErrorActionPreference = "Continue"
$probe = Join-Path $PSScriptRoot "run-probe.ps1"
if (-not (Test-Path $probe)) { throw "không thấy $probe" }

$out = & powershell -ExecutionPolicy Bypass -File $probe -Dist $Dist -Live -BudgetMs $BudgetMs 2>&1
$out | ForEach-Object { "$_" }

$beats = @($out | Select-String -Pattern 'vẫn chạy').Count
$frames = $beats * 600
$fps = 0.0
if ($BudgetMs -gt 0) { $fps = [math]::Round($frames / ($BudgetMs / 1000.0), 1) }
"--- heartbeat=$beats · frame≥$frames trong ${BudgetMs}ms ⇒ fps ≥ $fps (headless, không GPU)"
if ($beats -eq 0) {
    "GỢI Ý: chưa thấy heartbeat — chương trình có thể chưa chạy tới 600 frame; tăng -BudgetMs."
}
