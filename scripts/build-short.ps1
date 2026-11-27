# Build from a short path.
#
# `esp-idf-sys` fails on Windows when the project path is too long:
#   Error: Too long output directory: ... Shorten your project path ...
# This script mirrors `firmware/blueberry-os` to C:\xo (short) and builds there.
# The source tree remains the source of truth; generated files stay in C:\xo.
param(
    [string]$ShortRoot = "C:\xo"
)

$ErrorActionPreference = "Stop"

$source = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
if (-not (Test-Path $ShortRoot)) {
    New-Item -ItemType Directory -Path $ShortRoot | Out-Null
}

Write-Host "Mirroring $source -> $ShortRoot"
cmd /c robocopy "$source" "$ShortRoot" /E /XD target .embuild /NFL /NDL /NJH /NJS /NP
if ($LASTEXITCODE -ge 8) {
    Write-Error "robocopy failed with exit code $LASTEXITCODE"
}

$espHome = Join-Path $env:USERPROFILE ".rustup\toolchains\esp"
$espClang = Join-Path $espHome "xtensa-esp32-elf-clang\esp-clang\bin"
$env:RUSTUP_TOOLCHAIN = "esp"
if (Test-Path $espClang) {
    $env:LIBCLANG_PATH = Join-Path $espClang "libclang.dll"
    $env:PATH = "$espClang;$env:PATH"
}

$pyExe = Join-Path $env:LOCALAPPDATA "Python\bin"
$pyScripts = Join-Path $env:APPDATA "Python\Python314\Scripts"
$pyBaseScripts = Join-Path $env:LOCALAPPDATA "Python\pythoncore-3.14-64\Scripts"
foreach ($candidate in @($pyExe, $pyScripts, $pyBaseScripts)) {
    if (Test-Path $candidate) {
        $env:PATH = "$candidate;$env:PATH"
    }
}

Push-Location (Join-Path $ShortRoot "firmware")
try {
    $targetDir = if ($env:BLUEBERRY_TARGET_DIR) { $env:BLUEBERRY_TARGET_DIR } else { "C:\t" }
    if (-not (Test-Path $targetDir)) {
        New-Item -ItemType Directory -Path $targetDir | Out-Null
    }
    $env:CARGO_TARGET_DIR = $targetDir
    cargo build --release
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}
