#requires -Version 5.1
<#
    W6：准备便携包内嵌的 Python 解析运行时（.tmp\python-embed\runtime）。

      1) 下载官方 Windows embeddable zip（python.org，固定 3.12.1）
      2) 启用 site-packages，并把解析依赖装进 runtime\Lib\site-packages
         （pypdf==7.4.2 / python-docx==1.2.0 / openpyxl==3.1.5 / lxml==5.3.0 / typing_extensions==4.16.0 / et-xmlfile==2.0.0）
      3) 把 python/parsers/src/perknow_parsers 复制进 site-packages
         （embeddable Python 的 ._pth 是 isolated 模式，忽略 PYTHONPATH，所以包必须放进 site-packages）
      4) 验证 runtime\python.exe 能 import perknow_parsers/pypdf/docx/openpyxl/lxml

    打包脚本 scripts\package-windows.ps1 会在 runtime 不存在时自动调用本脚本。
#>
param([switch]$Force)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$base = Join-Path $root ".tmp\python-embed"
$runtime = Join-Path $base "runtime"
$zip = Join-Path $base "python-3.12.1-embed-amd64.zip"
$pythonExe = Join-Path $runtime "python.exe"
if ((Test-Path -LiteralPath $pythonExe) -and -not $Force) {
    Write-Host "[ok] python runtime already prepared: $runtime"
    exit 0
}
New-Item -ItemType Directory -Force $base | Out-Null
if (-not (Test-Path -LiteralPath $zip)) {
    Write-Host "download python-3.12.1-embed-amd64.zip"
    Invoke-WebRequest -Uri "https://www.python.org/ftp/python/3.12.1/python-3.12.1-embed-amd64.zip" -OutFile $zip -UseBasicParsing
}
if (Test-Path -LiteralPath $runtime) { Remove-Item -LiteralPath $runtime -Recurse -Force }
Expand-Archive -LiteralPath $zip -DestinationPath $runtime -Force
$site = Join-Path $runtime "Lib\site-packages"
New-Item -ItemType Directory -Force $site | Out-Null
$pthLines = @("python312.zip", ".", "Lib\site-packages", "", "# Uncomment to run site.main() automatically", "import site")
Set-Content -LiteralPath (Join-Path $runtime "python312._pth") -Value $pthLines -Encoding ASCII
$hostPython = $null
if (Get-Command python -ErrorAction SilentlyContinue) { $hostPython = "python" }
elseif (Get-Command py -ErrorAction SilentlyContinue) { $hostPython = "py" }
if (-not $hostPython) { throw "host python not found (needed for pip --target)" }
& $hostPython -m pip install --target $site --no-compile --disable-pip-version-check --quiet "pypdf==7.4.2" "python-docx==1.2.0" "openpyxl==3.1.5" "lxml==5.3.0" "typing_extensions==4.16.0" "et-xmlfile==2.0.0"
if ($LASTEXITCODE -ne 0) { throw "pip install --target failed" }
$parsers = Join-Path $root "python\parsers\src\perknow_parsers"
if (-not (Test-Path -LiteralPath $parsers)) { throw "perknow_parsers source not found: $parsers" }
Copy-Item -LiteralPath $parsers -Destination (Join-Path $site "perknow_parsers") -Recurse -Force
& $pythonExe -c "import perknow_parsers, pypdf, docx, openpyxl, lxml; print('python runtime ok')"
if ($LASTEXITCODE -ne 0) { throw "embedded python verification failed" }
Write-Host "[ok] python runtime: $runtime"
