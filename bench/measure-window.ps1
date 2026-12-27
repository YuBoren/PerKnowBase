#requires -Version 5.1
<#
    W6-A3：P-05 空闲内存与 P-06 日常启动（冷启动到主窗口出现）测量。
    - 使用便携包内 release exe（默认 dist\PerKnowBase-0.1.0-win-x64\PerKnowBase.exe）。
    - 全新 app_data + 全新 WebView2 用户数据目录；不继承 ORT/模型环境变量（验证随包自动发现）。
    - 第 1 次启动：首次运行（创建 WebView2 用户数据目录，profile 初始化）→ first_launch_window_ms（仅参考）。
    - 第 2 次启动：同一 app_data/WebView2 目录，即日常启动 → window_ms（P-06 口径，预算 ≤5s）。
    - 窗口出现后等待 -SettleSeconds 秒再采样 WorkingSet64 → working_set_mb（P-05，预算 ≤500MB）。
    - 每次关闭后清理本 app_data 下启动的 qdrant 子进程；结束时删除临时 app_data（-KeepData 保留）。
    输出 JSON 到 -OutFile 并打印摘要。
#>
param(
    [string]$ExePath = "",
    [string]$OutFile = "",
    [int]$SettleSeconds = 20,
    [int]$TimeoutSeconds = 40,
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
$webviewDir = Join-Path $appData "webview2"
New-Item -ItemType Directory -Force $webviewDir | Out-Null
$env:PERKNOW_APP_DATA = $appData
$env:WEBVIEW2_USER_DATA_FOLDER = $webviewDir
foreach ($name in @("ORT_DYLIB_PATH","PERKNOW_ORT_DYLIB","PKE_EMBED_MODEL_DIR","PKE_IMAGE_MODEL_DIR","PERKNOW_RESOURCES_DIR")) {
    Remove-Item "Env:$name" -ErrorAction SilentlyContinue
}

function Stop-QdrantUnder([string]$dir) {
    Get-CimInstance Win32_Process -Filter "Name='qdrant.exe'" -ErrorAction SilentlyContinue | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($dir, [System.StringComparison]::OrdinalIgnoreCase) } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
}

function Start-AndMeasureWindow([int]$Timeout) {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $proc = Start-Process -FilePath $ExePath -PassThru
    $windowMs = $null
    $p = $null
    while ($sw.Elapsed.TotalSeconds -lt $Timeout) {
        $p = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
        if (-not $p) { break }
        if ($p.MainWindowHandle -ne [IntPtr]::Zero) { $windowMs = $sw.Elapsed.TotalMilliseconds; break }
        Start-Sleep -Milliseconds 50
    }
    return [pscustomobject]@{ Proc = $proc; WindowMs = $windowMs; Process = $p }
}

function Close-App($proc) {
    $p = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
    if ($p) {
        try { $null = $p.CloseMainWindow() } catch {}
        Start-Sleep -Milliseconds 1500
        $p = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
        if ($p) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 500 }
    }
}

$result = [ordered]@{
    ok = $false; exe = $ExePath; app_data = $appData; settle_seconds = $SettleSeconds;
    started_at = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ");
    metric = "window_ms = warm/daily launch (same WebView2 profile) to MainWindowHandle; first_launch_window_ms = first run on a fresh profile (reference only)"
}

# --- launch 1: first run on a fresh profile ---
$first = Start-AndMeasureWindow $TimeoutSeconds
if ($null -eq $first.WindowMs) {
    $result.error = "first launch: main window not detected within $TimeoutSeconds s (process alive=$([bool]$first.Process))"
    Close-App $first.Proc
} else {
    $result.first_launch_window_ms = [Math]::Round($first.WindowMs, 1)
    Start-Sleep -Seconds 4
    Close-App $first.Proc
    Stop-QdrantUnder $appData
    Start-Sleep -Milliseconds 800
    # --- launch 2: daily/warm launch on the same app_data + WebView2 profile ---
    $second = Start-AndMeasureWindow $TimeoutSeconds
    if ($null -eq $second.WindowMs) {
        $result.error = "warm launch: main window not detected within $TimeoutSeconds s (process alive=$([bool]$second.Process))"
        Close-App $second.Proc
    } else {
        $result.window_ms = [Math]::Round($second.WindowMs, 1)
        $result.working_set_mb_at_window = [Math]::Round($second.Process.WorkingSet64 / 1MB, 1)
        Start-Sleep -Seconds $SettleSeconds
        $p = Get-Process -Id $second.Proc.Id -ErrorAction SilentlyContinue
        if ($p) {
            $result.working_set_mb = [Math]::Round($p.WorkingSet64 / 1MB, 1)
            $result.private_memory_mb = [Math]::Round($p.PrivateMemorySize64 / 1MB, 1)
            $result.peak_working_set_mb = [Math]::Round($p.PeakWorkingSet64 / 1MB, 1)
            $result.handles = $p.HandleCount
            $result.threads = $p.Threads.Count
            $result.window_visible = ($p.MainWindowHandle -ne [IntPtr]::Zero)
            $result.ok = $true
            # 记录窗口标题（不含敏感数据）
            try { $result.window_title = $p.MainWindowTitle } catch {}
            # 记录进程私有工作集外，另记录是否有 CLIP 相关内存的旁证：读日志中的 prewarm 行
            try {
                $log = Join-Path $appData "logs"
                if (Test-Path -LiteralPath $log) {
                    $files = Get-ChildItem -LiteralPath $log -File -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 3
                    $perfLines = @()
                    foreach ($f in $files) { $perfLines += (Select-String -LiteralPath $f.FullName -Pattern "\[perf\] prewarm" -ErrorAction SilentlyContinue | ForEach-Object { $_.Line }) }
                    if ($perfLines.Count -gt 0) { $result.prewarm_log = $perfLines[-1] }
                }
            } catch {}
        } else {
            $result.error = "warm launch: process exited before settle"
        }
        Close-App $second.Proc
        Stop-QdrantUnder $appData
    }
}

if (-not $KeepData) { Remove-Item -LiteralPath $appData -Recurse -Force -ErrorAction SilentlyContinue }
$result | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $OutFile -Encoding UTF8
Write-Host ($result | ConvertTo-Json -Depth 4 -Compress)