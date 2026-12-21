#requires -Version 5.1
<#
    下载 W3/W4 嵌入模型（不入库，按需下载到本地模型目录）：
      1) 文本语义模型：distiluse-base-multilingual-cased-v2（int8 ONNX，768 维）
         <model_dir>\model_quantized.onnx   （约 129 MiB）
         <model_dir>\vocab.txt              （约 1 MiB）
      2) 图片/跨语种检索模型：多语种 CLIP（文本塔 distilbert + CLIP ViT-B/32 视觉塔，512 维）
         <image_dir>\vision_model_quantized.onnx （约 85 MiB）
         <image_dir>\text_model.onnx             （约 516 MiB）
         <image_dir>\vocab.txt                   （约 1 MiB）

    目录解析顺序：
      - 文本：-Dest → PKE_EMBED_MODEL_DIR → <PERKNOW_APP_DATA>\models\distiluse-base-multilingual-cased-v2
      - 图片：-ImageDest → PKE_IMAGE_MODEL_DIR → <PERKNOW_APP_DATA>\models\multilingual-clip-vit-b32
      （未设 PERKNOW_APP_DATA 时用 <repo>\.tmp\appdata）

    运行期还需要 ONNX Runtime 动态库（ORT_DYLIB_PATH / PERKNOW_ORT_DYLIB），本脚本不下载。
#>
param(
    [string]$Dest = "",
    [string]$ImageDest = "",
    [string]$BaseUrl = "https://hf-mirror.com/Xenova/distiluse-base-multilingual-cased-v2/resolve/main"
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$appData = $env:PERKNOW_APP_DATA
if (-not $appData) { $appData = Join-Path $root ".tmp\appdata" }

$modelDir = if ($Dest) { $Dest } elseif ($env:PKE_EMBED_MODEL_DIR) { $env:PKE_EMBED_MODEL_DIR } else { Join-Path $appData "models\distiluse-base-multilingual-cased-v2" }
$imageDir = if ($ImageDest) { $ImageDest } elseif ($env:PKE_IMAGE_MODEL_DIR) { $env:PKE_IMAGE_MODEL_DIR } else { Join-Path $appData "models\multilingual-clip-vit-b32" }

function Ensure-ModelFiles([string]$Directory, [hashtable]$Expected) {
    New-Item -ItemType Directory -Force $Directory | Out-Null
    foreach ($name in $Expected.Keys) {
        $target = Join-Path $Directory $name
        $spec = $Expected[$name]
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
}

$textExpected = @{
    "model_quantized.onnx" = @{ Sha256 = "1724c10ba3b33b58afb6ce73bbf3e0528921bd4d4e1bf5a569b6d73f234e72bf"; Urls = @("$BaseUrl/onnx/model_quantized.onnx", "https://hf-mirror.com/sentence-transformers/distiluse-base-multilingual-cased-v2/resolve/main/onnx/model_quantized.onnx") }
    "vocab.txt" = @{ Sha256 = "fe0fda7c425b48c516fc8f160d594c8022a0808447475c1a7c6d6479763f310c"; Urls = @("$BaseUrl/vocab.txt", "https://hf-mirror.com/sentence-transformers/distiluse-base-multilingual-cased-v2/resolve/main/vocab.txt") }
}
$imageExpected = @{
    "vision_model_quantized.onnx" = @{ Sha256 = "583fd1110a514667812fee7d684952aaf82a99b959760c8d7dca7e0ab9839299"; Urls = @("https://hf-mirror.com/Xenova/clip-vit-base-patch32/resolve/main/onnx/vision_model_quantized.onnx") }
    "text_model.onnx" = @{ Sha256 = "7f3129e76a60a33aa42941a369d54266151f9ca2e7e4d52295300edb85c5bbeb"; Urls = @("https://hf-mirror.com/canavar/clip-ViT-B-32-multilingual-v1-ONNX/resolve/main/model.onnx") }
    "vocab.txt" = @{ Sha256 = "fe0fda7c425b48c516fc8f160d594c8022a0808447475c1a7c6d6479763f310c"; Urls = @("https://hf-mirror.com/canavar/clip-ViT-B-32-multilingual-v1-ONNX/resolve/main/vocab.txt") }
}

Write-Host "文本模型目录: $modelDir"
Ensure-ModelFiles $modelDir $textExpected
Write-Host "图片模型目录: $imageDir"
Ensure-ModelFiles $imageDir $imageExpected

Write-Host ""
Write-Host "完成。请确保运行期设置了 ORT_DYLIB_PATH（ONNX Runtime 1.17.3 动态库）以及 PKE_EMBED_MODEL_DIR / PKE_IMAGE_MODEL_DIR（若模型不在默认目录）。"
