#requires -Version 5.1
<#
    W5-B performance benchmark entry (same as:
      cargo test --release -p perknow-desktop --test perf_it -- --nocapture).

    Required env (missing => the test fails loudly, no fallback):
      ORT_DYLIB_PATH                ONNX Runtime 1.17.3 dynamic library
      PKE_EMBED_MODEL_DIR           distiluse-base-multilingual-cased-v2 model directory
      PKE_IMAGE_MODEL_DIR           multilingual-clip-vit-b32 image tower directory
      PKE_QDRANT_BIN                qdrant executable (copied into a temp app_data)
      PERKNOW_PARSERS_PYTHONPATH    python/parsers/src (optional; defaults to repo path)

    Release build is the default: SQLite/Tantivy/zip/sha256 Rust-side work is much slower in debug.
#>
param(
    [int]$Docs = 60,
    [int]$Queries = 40,
    [int]$Concurrency = 5,
    [int]$Rounds = 3,
    [switch]$SkipExport,
    [switch]$Debug
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

foreach ($name in @("ORT_DYLIB_PATH", "PKE_EMBED_MODEL_DIR", "PKE_IMAGE_MODEL_DIR", "PKE_QDRANT_BIN")) {
    $value = [Environment]::GetEnvironmentVariable($name)
    if (-not $value -or -not (Test-Path -LiteralPath $value)) {
        throw "missing or invalid env $name (see bench/README.md)"
    }
}

$env:PKE_PERF = "1"
$env:PKE_PERF_DOCS = "$Docs"
$env:PKE_PERF_QUERIES = "$Queries"
$env:PKE_PERF_CONCURRENCY = "$Concurrency"
$env:PKE_PERF_ROUNDS = "$Rounds"
# W5 audit: use repo .tmp for benchmark temp data (system %TEMP% may be unwritable in restricted environments).
$perfTemp = Join-Path $root ".tmp\perf-temp"
New-Item -ItemType Directory -Force $perfTemp | Out-Null
$env:TEMP = $perfTemp
$env:TMP = $perfTemp
if ($SkipExport) { $env:PKE_PERF_SKIP_EXPORT = "1" } else { Remove-Item Env:PKE_PERF_SKIP_EXPORT -ErrorAction SilentlyContinue }
if (-not $env:PERKNOW_PARSERS_PYTHONPATH) {
    $env:PERKNOW_PARSERS_PYTHONPATH = Join-Path $root "python\parsers\src"
}

$cargoProfileArgs = @()
if (-not $Debug) { $cargoProfileArgs += "--release" }
Push-Location $root
try {
    & cargo test @cargoProfileArgs -p perknow-desktop --test perf_it -- --nocapture
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}
