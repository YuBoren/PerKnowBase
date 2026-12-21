#requires -Version 5.1
<#
    下载 W3 语义嵌入模型（distiluse-base-multilingual-cased-v2, int8 量化 ONNX）。

    为什么不在仓库里：仓库规范禁止提交 >1MB 的大文件（docs/project-structure.md）；
    模型文件由本脚本按需下载到本地模型目录（不入库、不提交）。

    目录布局（与 `OnnxEmbedder::semantic_model` 一致）：
      <model_dir>\model_quantized.onnx   （约 129 MiB）
      <model_dir>\vocab.txt              （约 1 MiB）

    model_dir 解析顺序：
      1. -Dest 参数；
      2. 环境变量 PKE_EMBED_MODEL_DIR；
      3. <PERKNOW_APP_DATA>\models\distiluse-base-multilingual-cased-v2（未设 PERKNOW_APP_DATA 时用 <repo>\.tmp\appdata）。

    运行期还需要 ONNX Runtime 动态库（ORT_DYLIB_PATH / PERKNOW_ORT_DYLIB），本脚本不下载。
#>
param(
    [string]$Dest = "",
    [string]$BaseUrl = "https://hf-mirror.com/Xenova/distiluse-base-multilingual-cased-v2/resolve/main"
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

$modelName = "distiluse-base-multilingual-cased-v2"
if ($Dest) {
    $modelDir = $Dest
} elseif ($env:PKE_EMBED_MODEL_DIR) {
    $modelDir = $env:PKE_EMBED_MODEL_DIR
} else {
    $appData = $env:PERKNOW_APP_DATA
    if (-not $appData) { $appData = Join-Path $root ".tmp\appdata" }
    $modelDir = Join-Path $appData "models\$modelName"
}

$expected = @{
    "model_quantized.onnx" = @{ Sha256 = "1724c10ba3b33b58afb6ce73bbf3e0528921bd4d4e1bf5a569b6d73f234e72bf"; Urls = @("$BaseUrl/onnx/model_quantized.onnx", "https://hf-mirror.com/sentence-transformers/distiluse-base-multilingual-cased-v2/resolve/main/onnx/model_quantized.onnx") }
    "vocab.txt" = @{ Sha256 = "fe0fda7c425b48c516fc8f160d594c8022a0808447475c1a7c6d6479763f310c"; Urls = @("$BaseUrl/vocab.txt", "https://hf-mirror.com/sentence-transformers/distiluse-base-multilingual-cased-v2/resolve/main/vocab.txt") }
}

New-Item -ItemType Directory -Force $modelDir | Out-Null
Write-Host "模型目录: $modelDir"

foreach ($name in $expected.Keys) {
    $target = Join-Path $modelDir $name
    $spec = $expected[$name]
    if (Test-Path -LiteralPath $target) {
        $actual = (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -eq $spec.Sha256) {
            Write-Host "[ok] $name 已存在且校验通过"
            continue
        }
        Write-Host "[warn] $name 校验不符，重新下载"
        Remove-Item -LiteralPath $target -Force
    }
    $tmp = "$target.download"
    $downloaded = $false
    $lastError = ""
    foreach ($url in $spec.Urls) {
        Write-Host "下载 $name <- $url"
        try {
            Invoke-WebRequest -Uri $url -OutFile $tmp -UseBasicParsing
            $downloaded = $true
            break
        } catch {
            $lastError = $_.Exception.Message
            Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
            Write-Host "[warn] 下载失败，尝试备用源：$lastError"
        }
    }
    if (-not $downloaded) {
        throw "$name 下载失败（已尝试所有镜像）：$lastError"
    }
    $actual = (Get-FileHash -LiteralPath $tmp -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $spec.Sha256) {
        Remove-Item -LiteralPath $tmp -Force
        throw "$name SHA-256 校验失败：期望 $($spec.Sha256)，实际 $actual"
    }
    Move-Item -LiteralPath $tmp -Destination $target -Force
    Write-Host "[ok] $name 下载完成"
}

Write-Host ""
Write-Host "完成。请确保运行期设置了 ORT_DYLIB_PATH（ONNX Runtime 1.17.3 动态库）和 PKE_EMBED_MODEL_DIR（若模型不在默认目录）。"
