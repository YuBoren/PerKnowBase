#requires -Version 5.1
<#
  W5-D2 兼容冒烟（owner：D）。

  在“普通/中等完整性”下复用 A 的 `--self-check`（apps/desktop/src-tauri/src/lib.rs）验证：
  - 文本/图片语义模型、Qdrant 的“有/缺失”边界；
  - 启动路径自检耗时（冷启动代理指标）。

  说明与边界：
  - dev 布局（`%LOCALAPPDATA%\PerKnowBase\PerKnowBase.exe` 旁无 `resources/`）下，`--self-check`
    的聚合 `ok` 恒为 false（`bundled_resources_dir()` 返回 None）；因此本脚本只断言报告里的逐资源
    字段（`text_model_present` / `image_model_present` / `qdrant_present` / `embedder.probe_dim` /
    `embedder.supports_images` / `errors`），不断言 `ok`。
  - ORT 的“缺失”边界在 dev 构建下不可靠模拟：`ort` 的 `load-dynamic` 在 `ORT_DYLIB_PATH` 为空时
    回退到按 Windows DLL 搜索路径加载 `onnxruntime.dll`（本机有 `.tmp/ort-win` 缓存）。因此本脚本
    只验证“有”（`probe_dim=768` 即 ORT 真实可用），ORT 缺失/损坏归 A 的
    `scripts/package-windows.ps1 -Smoke`（打包态）覆盖。
  - 完整打包态的 `ok=true` 同样由 A 的 `-Smoke` 覆盖。
  - 管理员完整性 / WebView2 UI / 断网等需肉眼或 UAC 提权的项，见 `compat-checklist.md`。

  用法：
    powershell -ExecutionPolicy Bypass -File tests/e2e/compat-smoke.ps1 [-SkipBuild] [-OutDir <dir>]
  -SkipBuild：跳过 `cargo build` + 复制 exe，直接使用现有 `%LOCALAPPDATA%\PerKnowBase\PerKnowBase.exe`。
  退出码：0 = 全部通过；1 = 有断言失败。
#>
param(
  [switch]$SkipBuild,
  [string]$OutDir = (Join-Path $PSScriptRoot "artifacts")
)

$ErrorActionPreference = "Stop"
# $PSScriptRoot = <repo>/tests/e2e；根目录 = 上两级。
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$destDir = Join-Path $env:LOCALAPPDATA "PerKnowBase"
$exe = Join-Path $destDir "PerKnowBase.exe"
$appData = Join-Path $root ".tmp\appdata"
New-Item -ItemType Directory -Force $OutDir | Out-Null

$failures = New-Object System.Collections.Generic.List[string]

function Write-Step([string]$text) {
  Write-Host ""
  Write-Host "== $text ==" -ForegroundColor Cyan
}

function Assert([bool]$cond, [string]$msg) {
  if ($cond) { Write-Host "  [PASS] $msg" -ForegroundColor Green }
  else { Write-Host "  [FAIL] $msg" -ForegroundColor Red; $failures.Add($msg) }
}

# 运行一次自检，返回 exit code、耗时与解析后的报告。
function Invoke-SelfCheck([string]$name) {
  $outFile = Join-Path $OutDir "self-check-$name.json"
  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  $env:PERKNOW_APP_DATA = $appData
  & $exe --self-check --self-check-out $outFile *> $null
  $code = $LASTEXITCODE
  $sw.Stop()
  $report = Get-Content -LiteralPath $outFile -Raw | ConvertFrom-Json
  return [pscustomobject]@{ Name = $name; ExitCode = $code; ElapsedMs = $sw.ElapsedMilliseconds; Report = $report }
}

# 临时改名 -> 执行 -> 恢复（无论成功与否都恢复）。
function With-Renamed([string]$path, [scriptblock]$action) {
  $backup = "$path.e2e-bak"
  $restore = $false
  if (Test-Path -LiteralPath $path) {
    Rename-Item -LiteralPath $path -NewName (Split-Path -Leaf $backup)
    $restore = $true
  }
  try {
    & $action
  } finally {
    if ($restore -and (Test-Path -LiteralPath $backup)) {
      Rename-Item -LiteralPath $backup -NewName (Split-Path -Leaf $path)
    }
  }
}

Write-Step "0) 构建并部署桌面 exe"
if ($SkipBuild) {
  Write-Host "  跳过构建（-SkipBuild）。"
} else {
  Push-Location $root
  try {
    Write-Host "  cargo build -p perknow-desktop ..."
    cargo build -p perknow-desktop
    if ($LASTEXITCODE -ne 0) { throw "desktop build failed" }
    Copy-Item -LiteralPath (Join-Path $root "target\debug\perknow-desktop.exe") -Destination $exe -Force
    $ortCache = Join-Path $root ".tmp\ort-win"
    $localOrt = Join-Path $destDir "onnxruntime.dll"
    if (-not (Test-Path -LiteralPath $localOrt)) {
      $ortDll = Get-ChildItem -LiteralPath $ortCache -Recurse -Filter "onnxruntime.dll" -ErrorAction SilentlyContinue | Select-Object -First 1
      if ($ortDll) { Copy-Item -LiteralPath $ortDll.FullName -Destination $localOrt -Force }
    }
  } finally {
    Pop-Location
  }
}
if (-not (Test-Path -LiteralPath $exe)) { throw "找不到 $exe，请先构建。" }
Write-Host "  exe: $exe"

Write-Step "1) 资源齐全：自检通过（逐字段）"
$present = Invoke-SelfCheck "present"
$r = $present.Report
Write-Host "  退出码=$($present.ExitCode) 耗时=$($present.ElapsedMs)ms"
Assert ($r.text_model_present) "文本模型存在 ($($r.text_model_dir))"
Assert ($r.image_model_present) "图片模型存在 ($($r.image_model_dir))"
Assert ($r.qdrant_present) "Qdrant 存在 ($($r.qdrant_binary))"
Assert ($null -ne $r.embedder -and $r.embedder.probe_dim -eq 768) "嵌入 probe 维度 = 768（即 ORT 真实可用）(实际 $($r.embedder.probe_dim))"
Assert ($null -ne $r.embedder -and $r.embedder.supports_images) "支持图片向量化"
$dimMismatch = @($r.errors) | Where-Object { $_ -like "*dimension mismatch*" }
Assert ($dimMismatch.Count -eq 0) "无维度不一致错误"

Write-Step "2) 文本模型缺失边界"
$textDir = Join-Path $appData "models\distiluse-base-multilingual-cased-v2"
With-Renamed $textDir {
  $res = Invoke-SelfCheck "no-text-model"
  Assert (-not $res.Report.text_model_present) "text_model_present = false"
  Assert ($res.Report.embedder -eq $null -or $res.Report.errors.Count -gt 0) "嵌入器构建失败/报错"
}

Write-Step "3) 图片模型缺失边界"
$imageDir = Join-Path $appData "models\multilingual-clip-vit-b32"
With-Renamed $imageDir {
  $res = Invoke-SelfCheck "no-image-model"
  Assert (-not $res.Report.image_model_present) "image_model_present = false"
}

Write-Step "4) Qdrant 缺失边界"
$qdrantBin = Join-Path $appData "qdrant\bin\qdrant.exe"
With-Renamed $qdrantBin {
  $res = Invoke-SelfCheck "no-qdrant"
  Assert (-not $res.Report.qdrant_present) "qdrant_present = false"
}

Write-Step "5) ORT 缺失边界（dev 下不自动断言）"
Write-Host "  [SKIP] ort 的 load-dynamic 有 DLL 搜索回退，dev 下无法可靠模拟 ORT 缺失；"
Write-Host "         归 A 的 package-windows.ps1 -Smoke（打包态）覆盖，见 compat-checklist.md §A4。"

Write-Step "6) 冷启动代理耗时"
Write-Host "  自检耗时（模型加载+真实 probe+Qdrant seed）：$($present.ElapsedMs)ms"

Write-Step "结果"
$summary = [pscustomobject]@{
  generated_at = (Get-Date).ToString("o")
  cold_start_selfcheck_ms = $present.ElapsedMs
  failures = @($failures)
}
$summaryPath = Join-Path $OutDir "compat-report.json"
$summary | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $summaryPath -Encoding UTF8
Write-Host "  报告：$summaryPath"

if ($failures.Count -gt 0) {
  Write-Host "`n失败 $($failures.Count) 项：`n  $($failures -join "`n  ")" -ForegroundColor Red
  exit 1
}
Write-Host "`n全部通过。" -ForegroundColor Green
exit 0
