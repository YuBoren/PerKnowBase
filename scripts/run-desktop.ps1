#requires -Version 5.1
<#
    启动 PerKnowBase 桌面应用（从普通/中等完整性级别运行）。

    为什么不能直接 `cargo run`：
    - 某些开发/受限环境会给仓库目录写入 Low Mandatory Level（低完整性标签）；
    - target\debug\perknow-desktop.exe 继承该标签，进程以低完整性运行；
    - 低完整性进程调用 ShellExecuteW 打开文件/资源管理器会被 Windows 以 ERROR_ACCESS_DENIED 拒绝，
      AppData 也不可写（只能退回 .tmp/appdata）；管理员终端能工作只是因为提升后不受低完整性限制。

    本脚本构建后把 exe 复制到 %LOCALAPPDATA%\PerKnowBase\PerKnowBase.exe（普通目录、中等完整性），
    再启动该副本。默认使用仓库 .tmp\appdata 数据目录（与之前普通模式的回退数据一致）；
    已在环境里显式设置 PERKNOW_APP_DATA 时尊重现有值。
#>
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    pnpm --dir apps/ui build
    if ($LASTEXITCODE -ne 0) { throw "ui build failed" }

    cargo build -p perknow-desktop
    if ($LASTEXITCODE -ne 0) { throw "desktop build failed" }

    $source = Join-Path $root "target\debug\perknow-desktop.exe"
    $destDir = Join-Path $env:LOCALAPPDATA "PerKnowBase"
    New-Item -ItemType Directory -Force $destDir | Out-Null
    $dest = Join-Path $destDir "PerKnowBase.exe"
    Copy-Item $source $dest -Force

    if (-not $env:PERKNOW_APP_DATA) {
        $env:PERKNOW_APP_DATA = Join-Path $root ".tmp\appdata"
    }
    Write-Host "启动 $dest (PERKNOW_APP_DATA=$env:PERKNOW_APP_DATA)"
    & $dest
} finally {
    Pop-Location
}
