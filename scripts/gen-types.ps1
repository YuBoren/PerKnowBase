<#
.SYNOPSIS
  Regenerate apps/ui/src/lib/tauri-api from the contract (D, PD-03).

.DESCRIPTION
  Two steps:
    1. ts-rs export: cargo test -p perknow-contracts --features ts with TS_RS_EXPORT_DIR
       pointing at apps/ui/src/lib/tauri-api/types (the only type source is crates/contracts).
    2. scripts/gen-types.mjs: generates commands.ts / events.ts / version.ts and the index files
       from contracts/interface-contracts.md (the only command/event source).

  Generated files are never edited by hand (BAN-08). CI's gen-diff job re-runs this script
  and requires 'git diff --exit-code apps/ui/src/lib/tauri-api'.

.EXAMPLE
  pwsh -NoProfile -File scripts/gen-types.ps1
#>
[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$RepoRoot = Split-Path -Parent $PSScriptRoot
$ApiDir = Join-Path $RepoRoot 'apps/ui/src/lib/tauri-api'
$TypesDir = Join-Path $ApiDir 'types'

Write-Host '== gen-types =='

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'cargo not found: install the Rust toolchain (rust-toolchain.toml pins the stable channel).'
}

# 1. Clean only the generated types directory; the other generated files are rewritten below.
if (Test-Path -LiteralPath $TypesDir) {
    Remove-Item -LiteralPath $TypesDir -Recurse -Force
}
New-Item -ItemType Directory -Path $TypesDir -Force | Out-Null

# 2. ts-rs export (crates/contracts is the single source of DTO types).
$env:TS_RS_EXPORT_DIR = $TypesDir
Push-Location $RepoRoot
try {
    & cargo test -p perknow-contracts --features ts
    if ($LASTEXITCODE -ne 0) {
        throw 'cargo test -p perknow-contracts --features ts failed: the ts feature must compile (see docs/contract-review-0.1.0.md D-9).'
    }
}
finally {
    Pop-Location
}

# 3. Generate the command client / event map / version constants / indexes.
& node (Join-Path $PSScriptRoot 'gen-types.mjs')
if ($LASTEXITCODE -ne 0) {
    throw 'scripts/gen-types.mjs failed.'
}

Write-Host '[ok] generated apps/ui/src/lib/tauri-api (run gen-diff before merging)'
exit 0
