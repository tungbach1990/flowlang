# Chạy `dist/` trong Chrome headless và in những gì chương trình `print` ra.
#
#   powershell -File tools/wasm/run-probe.ps1 -Dist <thư-mục-dist> [-Module <tên>]
#
# Cần: node, Chrome. Dùng cho gate wasm (P2 trở đi): `print` trên wasm đi qua console.log,
# script này bắt lại và in ra stdout để CI/người đọc thấy bằng chứng.
param(
    [Parameter(Mandatory = $true)][string]$Dist,
    [string]$Module = "",
    [int]$BudgetMs = 8000,
    # `-Live`: chạy Chrome theo thời gian thật và bắt console qua log của trình duyệt.
    # Cần cho chương trình có vòng lặp frame: `--virtual-time-budget` chỉ cho rAF chạy
    # vài lần nên không đủ để thấy nhiều frame.
    [switch]$Live
)

$ErrorActionPreference = "Continue"
$here = $PSScriptRoot
$dist = (Resolve-Path $Dist).Path

if ($Module -eq "") {
    $pkg = Get-ChildItem (Join-Path $dist "pkg") -Filter *.js -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -notlike "*.d.ts" } | Select-Object -First 1
    if (-not $pkg) { throw "không thấy pkg/*.js trong $dist" }
    $Module = $pkg.Name
}

$probe = Join-Path $dist "probe.html"
$pool = if (Test-Path (Join-Path $dist "thread-glue.js")) {
    "import { installThreadPool } from './thread-glue.js';"
} else { "" }
$poolCall = if ($pool -ne "") {
    "installThreadPool(wasm);"
} else { "" }
$importLine = if ($pool -ne "") {
    "import init, * as wasm from './pkg/$Module';"
} else {
    "import init from './pkg/$Module';"
}
$html = @"
<!doctype html><meta charset="utf-8">
<canvas id="app" width="640" height="360"></canvas>
<pre id="out"></pre>
<script>
window.onerror = (message, source, line) => { const out = document.getElementById('out'); out.textContent += '[js error] ' + message + ' @' + line + '\n'; };
window.onunhandledrejection = (event) => { const out = document.getElementById('out'); out.textContent += '[js reject] ' + (event.reason && event.reason.message ? event.reason.message : event.reason) + '\n'; };
</script>
<script type="module">
const out = document.getElementById('out');
const log = console.log.bind(console);
console.log = (...args) => { out.textContent += args.join(' ') + '\n'; log(...args); };
const error = console.error.bind(console);
console.error = (...args) => { out.textContent += '[error] ' + args.join(' ') + '\n'; error(...args); };
$importLine
$pool
await init();
$poolCall
</script>
"@
[IO.File]::WriteAllText($probe, $html, (New-Object Text.UTF8Encoding($false)))

$portFile = Join-Path $env:TEMP "wasm-probe-port-$([guid]::NewGuid().ToString('N')).txt"
$server = Start-Process node -ArgumentList "`"$(Join-Path $here 'server.mjs')`"", "`"$dist`"" -RedirectStandardOutput $portFile -NoNewWindow -PassThru
$chrome = @(
    "C:\Program Files\Google\Chrome\Application\chrome.exe",
    "C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    "C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $chrome) { Stop-Process -Id $server.Id -Force -EA SilentlyContinue; throw "không thấy Chrome/Edge" }

try {
    for ($i = 0; $i -lt 40; $i++) {
        if ((Test-Path $portFile) -and (Get-Content $portFile -EA SilentlyContinue)) { break }
        Start-Sleep -Milliseconds 100
    }
    $portLine = Get-Content $portFile -EA SilentlyContinue | Select-Object -First 1
    $port = if ($portLine) { $portLine.Trim() } else { "" }
    if (-not $port) { throw "server không in port" }

    $dom = Join-Path $env:TEMP "wasm-probe-dom-$([guid]::NewGuid().ToString('N')).html"
    $profile = Join-Path $env:TEMP "wasm-probe-profile-$([guid]::NewGuid().ToString('N'))"
    if ($Live) {
        # `print` trên wasm đi qua console.log; với `-Live` ta đọc log của Chrome và để
        # thời gian chạy thật (không `--virtual-time-budget`), nếu không rAF chỉ chạy vài lần.
        $err = Join-Path $env:TEMP "wasm-probe-chrome-$([guid]::NewGuid().ToString('N')).err"
        $chromeArgs = @(
            "--headless=new", "--disable-gpu", "--no-sandbox", "--enable-logging=stderr",
            "--log-level=0", "--user-data-dir=$profile",
            "http://127.0.0.1:$port/probe.html"
        )
        $run = Start-Process $chrome -ArgumentList $chromeArgs -PassThru -NoNewWindow -RedirectStandardOutput (Join-Path $env:TEMP "wasm-probe-out-$([guid]::NewGuid().ToString('N')).txt") -RedirectStandardError $err
        Start-Sleep -Milliseconds $BudgetMs
        if (-not $run.HasExited) { Stop-Process -Id $run.Id -Force -EA SilentlyContinue }
        Start-Sleep -Milliseconds 300
        $lines = Select-String -Path $err -Pattern 'INFO:CONSOLE|ERROR:CONSOLE' -EA SilentlyContinue |
            ForEach-Object { ($_.Line -replace '^.*CONSOLE[^]]*\] ', '') -replace ', source: .*$', '' }
        Remove-Item $profile, $err, $portFile -Recurse -Force -EA SilentlyContinue
        $lines | ForEach-Object { $_.Trim('"') }
        return
    }
    $args = @(
        "--headless=new", "--disable-gpu", "--no-sandbox",
        "--user-data-dir=$profile", "--virtual-time-budget=$BudgetMs", "--dump-dom",
        "http://127.0.0.1:$port/probe.html"
    )
    $run = Start-Process $chrome -ArgumentList $args -Wait -PassThru -NoNewWindow -RedirectStandardOutput $dom -RedirectStandardError (Join-Path $env:TEMP "wasm-probe-chrome.err")
    $text = Get-Content $dom -Raw -EA SilentlyContinue
    Remove-Item $dom, $profile, $portFile -Recurse -Force -EA SilentlyContinue
    if (-not $text) { throw "Chrome không trả DOM (exit $($run.ExitCode))" }
    $body = $text -replace '(?s)<script.*?</script>', '' -replace '</?pre[^>]*>', '' -replace '(?s)^.*<body>', '' -replace '</body>.*$', ''
    $body.Trim()
} finally {
    Stop-Process -Id $server.Id -Force -EA SilentlyContinue
}