#requires -Version 5.1
<#
    W5-A1：Windows 便携包打包（PerKnowBase-<version>-win-x64.zip）。

    布局（便携、免安装）：
      PerKnowBase-<version>-win-x64/
        PerKnowBase.exe              # release 构建（前端 dist 已内嵌）
        onnxruntime.dll              # ORT 1.17.3（与 exe 同目录，运行时自动发现；亦写 ORT_DYLIB_PATH）
        resources/
          qdrant/bin/qdrant.exe      # 首次启动由应用复制到 <app_data>/qdrant/bin（90MB）
          models/distiluse-base-multilingual-cased-v2/{model_quantized.onnx,vocab.txt}
          models/multilingual-clip-vit-b32/{vision_model_quantized.onnx,text_model.onnx,vocab.txt}
          manifest.json              # 版本 + 每个文件的 sha256/size
        self-check.cmd               # 运行 --self-check 并显示报告
        README.txt

    资源来源（按优先级自动探测，也可用环境变量指定）：
      ORT   : PERKNOW_ORT_DYLIB / ORT_DYLIB_PATH / .tmp\ort-win\**\onnxruntime.dll / %LOCALAPPDATA%\PerKnowBase\onnxruntime.dll
      Qdrant: PKE_QDRANT_BIN / .tmp\qdrant-dist\qdrant.exe / .tmp\appdata\qdrant\bin\qdrant.exe
      模型  : PKE_EMBED_MODEL_DIR / PKE_IMAGE_MODEL_DIR / .tmp\appdata\models\<name>
    资源都不入库；模型缺失时可用 -NoModels 打瘦包（受控下载：首次运行前把模型放到 <app_data>\models）。

    用法：
      powershell -ExecutionPolicy Bypass -File scripts/package-windows.ps1
      ... -SkipBuild            # 复用 target\release\perknow-desktop.exe
      ... -NoModels             # 不含模型（瘦包）
      ... -Smoke                # 解压到临时目录，用全新 app_data 跑 --self-check（要求含模型）
#>
param(
    [string]$OutDir = "",
    [string]$Version = "",
    [switch]$SkipBuild,
    [switch]$NoModels,
    [switch]$Smoke
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not $OutDir) { $OutDir = Join-Path $root "dist" }
if (-not [System.IO.Path]::IsPathRooted($OutDir)) { $OutDir = Join-Path $root $OutDir }

function Find-FirstExisting([string[]]$candidates) {
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate -PathType Leaf)) { return $candidate }
    }
    return $null
}

function Get-Sha256([string]$path) {
    return (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
}

if (-not $Version) {
    $cargo = Get-Content -Raw (Join-Path $root "Cargo.toml")
    if ($cargo -match '(?m)^version\s*=\s*"([^"]+)"') { $Version = $Matches[1] } else { $Version = "0.1.0" }
}

Push-Location $root
try {
    if (-not $SkipBuild) {
        Write-Host "== build UI =="
        pnpm --dir apps/ui build
        if ($LASTEXITCODE -ne 0) { throw "ui build failed" }
        Write-Host "== build desktop (release) =="
        cargo build --release -p perknow-desktop
        if ($LASTEXITCODE -ne 0) { throw "desktop release build failed" }
    }

    $exe = Join-Path $root "target\release\perknow-desktop.exe"
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "release exe not found: $exe (run without -SkipBuild)" }

    # --- locate resources ---
    $ortCandidates = @()
    if ($env:PERKNOW_ORT_DYLIB) { $ortCandidates += $env:PERKNOW_ORT_DYLIB }
    if ($env:ORT_DYLIB_PATH) { $ortCandidates += $env:ORT_DYLIB_PATH }
    $ortCandidates += @(Get-ChildItem -LiteralPath (Join-Path $root ".tmp\ort-win") -Recurse -Filter "onnxruntime.dll" -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName } | Sort-Object -Descending)
    if ($env:LOCALAPPDATA) { $ortCandidates += (Join-Path $env:LOCALAPPDATA "PerKnowBase\onnxruntime.dll") }
    $ort = Find-FirstExisting $ortCandidates
    if (-not $ort) { throw "onnxruntime.dll 未找到：设置 PERKNOW_ORT_DYLIB/ORT_DYLIB_PATH，或放到 .tmp\ort-win\...\lib\onnxruntime.dll" }

    $qdrantCandidates = @()
    if ($env:PKE_QDRANT_BIN) { $qdrantCandidates += $env:PKE_QDRANT_BIN }
    $qdrantCandidates += @((Join-Path $root ".tmp\qdrant-dist\qdrant.exe"), (Join-Path $root ".tmp\appdata\qdrant\bin\qdrant.exe"))
    $qdrant = Find-FirstExisting $qdrantCandidates
    if (-not $qdrant) { throw "qdrant.exe 未找到：设置 PKE_QDRANT_BIN 或放到 .tmp\qdrant-dist\qdrant.exe" }

    $textDir = if ($env:PKE_EMBED_MODEL_DIR) { $env:PKE_EMBED_MODEL_DIR } else { Join-Path $root ".tmp\appdata\models\distiluse-base-multilingual-cased-v2" }
    $imageDir = if ($env:PKE_IMAGE_MODEL_DIR) { $env:PKE_IMAGE_MODEL_DIR } else { Join-Path $root ".tmp\appdata\models\multilingual-clip-vit-b32" }
    $textFiles = @("model_quantized.onnx", "vocab.txt")
    $imageFiles = @("vision_model_quantized.onnx", "text_model.onnx", "vocab.txt")
    if (-not $NoModels) {
        foreach ($modelFile in $textFiles) {
            if (-not (Test-Path -LiteralPath (Join-Path $textDir $modelFile) -PathType Leaf)) { throw "文本模型缺少 $modelFile（$textDir）：先运行 scripts\fetch-embedding-model.ps1，或用 -NoModels 打不含模型的瘦包" }
        }
        foreach ($modelFile in $imageFiles) {
            if (-not (Test-Path -LiteralPath (Join-Path $imageDir $modelFile) -PathType Leaf)) { throw "图片模型缺少 $modelFile（$imageDir）：先运行 scripts\fetch-embedding-model.ps1，或用 -NoModels" }
        }
    }

    # --- stage ---
    $name = "PerKnowBase-$Version-win-x64"
    $stage = Join-Path $OutDir $name
    if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
    New-Item -ItemType Directory -Force $stage | Out-Null
    Copy-Item -LiteralPath $exe -Destination (Join-Path $stage "PerKnowBase.exe") -Force
    Copy-Item -LiteralPath $ort -Destination (Join-Path $stage "onnxruntime.dll") -Force

    $resources = Join-Path $stage "resources"
    $qdrantTarget = Join-Path $resources "qdrant\bin"
    New-Item -ItemType Directory -Force $qdrantTarget | Out-Null
    Copy-Item -LiteralPath $qdrant -Destination (Join-Path $qdrantTarget "qdrant.exe") -Force

    $manifestFiles = @()
    $manifestFiles += @{ path = "PerKnowBase.exe"; size = (Get-Item -LiteralPath (Join-Path $stage "PerKnowBase.exe")).Length; sha256 = (Get-Sha256 (Join-Path $stage "PerKnowBase.exe")) }
    $manifestFiles += @{ path = "onnxruntime.dll"; size = (Get-Item -LiteralPath (Join-Path $stage "onnxruntime.dll")).Length; sha256 = (Get-Sha256 (Join-Path $stage "onnxruntime.dll")) }
    $manifestFiles += @{ path = "resources/qdrant/bin/qdrant.exe"; size = (Get-Item -LiteralPath (Join-Path $qdrantTarget "qdrant.exe")).Length; sha256 = (Get-Sha256 (Join-Path $qdrantTarget "qdrant.exe")) }

    if (-not $NoModels) {
        $textTarget = Join-Path $resources "models\distiluse-base-multilingual-cased-v2"
        $imageTarget = Join-Path $resources "models\multilingual-clip-vit-b32"
        New-Item -ItemType Directory -Force $textTarget, $imageTarget | Out-Null
        foreach ($modelFile in $textFiles) {
            $target = Join-Path $textTarget $modelFile
            Copy-Item -LiteralPath (Join-Path $textDir $modelFile) -Destination $target -Force
            $manifestFiles += @{ path = "resources/models/distiluse-base-multilingual-cased-v2/$modelFile"; size = (Get-Item -LiteralPath $target).Length; sha256 = (Get-Sha256 $target) }
        }
        foreach ($modelFile in $imageFiles) {
            $target = Join-Path $imageTarget $modelFile
            Copy-Item -LiteralPath (Join-Path $imageDir $modelFile) -Destination $target -Force
            $manifestFiles += @{ path = "resources/models/multilingual-clip-vit-b32/$modelFile"; size = (Get-Item -LiteralPath $target).Length; sha256 = (Get-Sha256 $target) }
        }
    }

    # 随包 Python 运行时（文档解析 sidecar）：不存在时调用 prepare-python-runtime.ps1 生成
    $pythonRuntime = Join-Path $root ".tmp\python-embed\runtime"
    if (-not (Test-Path -LiteralPath (Join-Path $pythonRuntime "python.exe"))) {
        Write-Host "== prepare python runtime =="
        & (Join-Path $PSScriptRoot "prepare-python-runtime.ps1")
        if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath (Join-Path $pythonRuntime "python.exe"))) { throw "随包 Python 运行时准备失败（scripts\prepare-python-runtime.ps1）" }
    }
    Copy-Item -LiteralPath $pythonRuntime -Destination (Join-Path $resources "python") -Recurse -Force

    $manifest = @{
        schema = 1
        product = "PerKnowBase"
        version = $Version
        platform = "windows-x64"
        built_at = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
        models_included = (-not $NoModels)
        python_runtime = $true
        files = $manifestFiles
    }
    $manifest | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $resources "manifest.json") -Encoding UTF8

    $readmeTemplate = Join-Path $root "docs\portable-readme.txt"
    if (-not (Test-Path -LiteralPath $readmeTemplate)) { throw "README template not found: $readmeTemplate" }
    $readme = (Get-Content -Raw -LiteralPath $readmeTemplate -Encoding UTF8).Replace("{{VERSION}}", $Version)
    Set-Content -LiteralPath (Join-Path $stage "README.txt") -Value $readme -Encoding UTF8

    # W6：低完整性（Low Mandatory Level）目录里的 exe 无法创建 WebView2 窗口 → 双击无反应/仅有管理员能启动。
    # 这个启动器把 exe 复制到 %LOCALAPPDATA%\PerKnowBase（普通完整性）启动，资源仍指向本包目录。
    $launcherLines = @(
        '@echo off',
        'setlocal',
        'set "PKG=%~dp0"',
        'set "DEST=%LOCALAPPDATA%\PerKnowBase"',
        'if not exist "%DEST%" mkdir "%DEST%"',
        'copy /Y "%PKG%PerKnowBase.exe" "%DEST%\PerKnowBase.exe" >nul',
        'if errorlevel 1 goto copyfail',
        'copy /Y "%PKG%onnxruntime.dll" "%DEST%\onnxruntime.dll" >nul',
        'set "PERKNOW_RESOURCES_DIR=%PKG%resources"',
        'if not defined WEBVIEW2_USER_DATA_FOLDER set "WEBVIEW2_USER_DATA_FOLDER=%DEST%\webview2"',
        'start "" "%DEST%\PerKnowBase.exe"',
        'endlocal',
        'exit /b 0',
        ':copyfail',
        'echo Failed to copy PerKnowBase.exe to %DEST%. Close any running PerKnowBase and retry, or extract this package to a normal folder.',
        'pause',
        'exit /b 1'
    )
    Set-Content -LiteralPath (Join-Path $stage "启动 PerKnowBase.cmd") -Value ($launcherLines -join [Environment]::NewLine) -Encoding ASCII

    $cmdLines = @(
        "@echo off",
        "cd /d %~dp0",
        "set PERKNOW_APP_DATA=%~dp0data",
        "PerKnowBase.exe --self-check --self-check-out self-check.json",
        "set RC=%ERRORLEVEL%",
        "if exist self-check.json type self-check.json",
        "echo.",
        "echo self-check exit code: %RC%",
        "pause",
        "exit /b %RC%"
    )
    Set-Content -LiteralPath (Join-Path $stage "self-check.cmd") -Value ($cmdLines -join [Environment]::NewLine) -Encoding ASCII

    # --- zip ---
    New-Item -ItemType Directory -Force $OutDir | Out-Null
    $zip = Join-Path $OutDir ($name + ".zip")
    if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [System.IO.Compression.ZipFile]::CreateFromDirectory($stage, $zip, [System.IO.Compression.CompressionLevel]::Fastest, $false)
    $zipSize = (Get-Item -LiteralPath $zip).Length
    Write-Host "[ok] stage: $stage"
    Write-Host "[ok] zip: $zip ($([Math]::Round($zipSize / 1MB, 1)) MB)"

    # --- smoke ---
    if ($Smoke) {
        if ($NoModels) { throw "-Smoke 需要一个包含模型的包（不要加 -NoModels）" }
        $smokeRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("perknow-pkg-smoke-" + [guid]::NewGuid().ToString("N"))
        $extract = Join-Path $smokeRoot "app"
        $appData = Join-Path $smokeRoot "appdata"
        New-Item -ItemType Directory -Force $extract, $appData | Out-Null
        [System.IO.Compression.ZipFile]::ExtractToDirectory($zip, $extract)
        $reportPath = Join-Path $smokeRoot "self-check.json"
        $env:PERKNOW_APP_DATA = $appData
        Remove-Item Env:ORT_DYLIB_PATH -ErrorAction SilentlyContinue
        Remove-Item Env:PERKNOW_ORT_DYLIB -ErrorAction SilentlyContinue
        Remove-Item Env:PKE_EMBED_MODEL_DIR -ErrorAction SilentlyContinue
        Remove-Item Env:PKE_IMAGE_MODEL_DIR -ErrorAction SilentlyContinue
        Remove-Item Env:PERKNOW_RESOURCES_DIR -ErrorAction SilentlyContinue
        $proc = Start-Process -FilePath (Join-Path $extract "PerKnowBase.exe") -ArgumentList @("--self-check", "--self-check-out", $reportPath) -PassThru -Wait
        $exit = $proc.ExitCode
        if (-not (Test-Path -LiteralPath $reportPath)) { throw "smoke: self-check report not written (exit $exit)" }
        $report = Get-Content -Raw -LiteralPath $reportPath | ConvertFrom-Json
        Write-Host "[smoke] exit=$exit ok=$($report.ok) model=$($report.embedder.model_id) dim=$($report.embedder.dim)"
        if ($exit -ne 0 -or -not $report.ok) { throw "smoke failed: $($report | ConvertTo-Json -Depth 6 -Compress)" }
        Remove-Item -LiteralPath $smokeRoot -Recurse -Force -ErrorAction SilentlyContinue
        Write-Host "[ok] smoke passed"
    }

    Write-Host "[ok] package: $zip"
    return [pscustomobject]@{ Zip = $zip; Stage = $stage; Version = $Version; ModelsIncluded = (-not $NoModels); ZipBytes = $zipSize }
}
finally {
    Pop-Location
}
