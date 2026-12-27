#requires -Version 5.1
<#
    W6-A3 / NFR-01 P-05（空闲内存）与 P-06（真实窗口冷启动）测量。
    - 用便携包内的 release exe（默认 dist\PerKnowBase-0.1.0-win-x64\PerKnowBase.exe）
    - 全新 app_data（随包 resources/ort/模型由 exe 自动发现；不继承 ORT/模型环境变量）
    - 冷启动 = 从 Start-Process 到进程 MainWindowHandle 非 0 的毫秒数
    - 空闲内存 = 窗口出现后等待 -SettleSeconds 秒（让 prewarm/后台索引收敛）再采样 WorkingSet64
    输出 JSON 到 -OutFile，并打印摘要。
#>
param(
    [string]$ExePath = "",
    [string]$OutFile = "",
    [int]$SettleSeconds = 15,
    [int]$TimeoutSeconds = 40,
    [switch]$KeepProcess,
    [switch]$KeepData
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not $ExePath) { $ExePath = Join-Path $root "dist\PerKnowBase-0.1.0-win-x64\PerKnowBase.exe" }
if (-not (Test-Path -LiteralPath $ExePath -PathType Leaf)) { throw "exe not found: $ExePath" }
if (-not $OutFile) { $OutFile = Join-Path $root "bench\artifacts\window-perf.json" }
$outDir = Split-Path -Parent $OutFile
if ($outDir -and -not (Test-Path -LiteralPath $outDir)) { New-Item -ItemType Directory -Force $outDir | Out-Null }
$stamp = [guid]::NewGuid().ToString("N")
$appData = Join-Path $root ".tmp\w6-window-$stamp"
New-Item -ItemType Directory -Force $appData | Out-Null
$env:PERKNOW_APP_DATA = $appData
# WebView2 需要可写且未被其它实例占用的用户数据目录；测量用全新目录。
$webviewDir = Join-Path $appData "webview2"
New-Item -ItemType Directory -Force $webviewDir | Out-Null
if (-not $env:WEBVIEW2_USER_DATA_FOLDER) { $env:WEBVIEW2_USER_DATA_FOLDER = $webviewDir }
foreach ($name in @("ORT_DYLIB_PATH","PERKNOW_ORT_DYLIB","PKE_EMBED_MODEL_DIR","PKE_IMAGE_MODEL_DIR","PERKNOW_RESOURCES_DIR")) {
    Remove-Item "Env:$name" -ErrorAction SilentlyContinue
}
$result = [ordered]@{ ok = $false; exe = $ExePath; app_data = $appData; settle_seconds = $SettleSeconds; started_at = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ") }
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$proc = Start-Process -FilePath $ExePath -PassThru
try {
    $windowMs = $null
    $p = $null
    while ($sw.Elapsed.TotalSeconds -lt $TimeoutSeconds) {
        $p = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
        if (-not $p) { break }
        if ($p.MainWindowHandle -ne [IntPtr]::Zero) { $windowMs = $sw.Elapsed.TotalMilliseconds; break }
        Start-Sleep -Milliseconds 50
    }
    if ($null -eq $windowMs) {
        $result.error = "main window not detected within $TimeoutSeconds s (process alive=$([bool]$p))"
        $result.running = [bool]$p
    } else {
        $result.window_ms = [Math]::Round($windowMs, 1)
        $result.working_set_mb_at_window = [Math]::Round($p.WorkingSet64 / 1MB, 1)
        Start-Sleep -Seconds $SettleSeconds
        $p = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
        if ($p) {
            $result.working_set_mb = [Math]::Round($p.WorkingSet64 / 1MB, 1)
            $result.private_memory_mb = [Math]::Round($p.PrivateMemorySize64 / 1MB, 1)
            $result.peak_working_set_mb = [Math]::Round($p.PeakWorkingSet64 / 1MB, 1)
            $result.handles = $p.HandleCount
            $result.threads = $p.Threads.Count
            $ws1 = $p.WorkingSet64
            $result.working_set_mb_after_3s = [Math]::Round($ws1 / 1MB, 1)
            $result.ok = $true
            $result.window_visible = ($p.MainWindowHandle -ne [IntPtr]::Zero)
        } else {
            $result.error = "process exited before settle"
        }
    }
} finally {
    $p = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
    if ($p) {
        if ($KeepProcess) { $result.note = "process kept (id=$($proc.Id))" } else {
            try { $null = $p.CloseMainWindow(); Start-Sleep -Seconds 2 } catch {}
            $p = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
            if ($p) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
        }
    }
    if (-not $KeepData) { Remove-Item -LiteralPath $appData -Recurse -Force -ErrorAction SilentlyContinue }
}
$result | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $OutFile -Encoding UTF8
Write-Host ($result | ConvertTo-Json -Depth 4 -Compress)