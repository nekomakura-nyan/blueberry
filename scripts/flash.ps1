# Flash the firmware and open the monitor.
# Usage: .\scripts\flash.ps1 [COM_PORT]
param(
    [string]$Port = ""
)

$ErrorActionPreference = "Stop"

$espHome = Join-Path $env:USERPROFILE ".rustup\toolchains\esp"
$espClang = Join-Path $espHome "xtensa-esp32-elf-clang\esp-clang\bin"
$env:RUSTUP_TOOLCHAIN = "esp"
if (Test-Path $espClang) {
    $env:LIBCLANG_PATH = Join-Path $espClang "libclang.dll"
    $env:PATH = "$espClang;$env:PATH"
}
$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if (Test-Path $cargoBin) {
    $env:PATH = "$cargoBin;$env:PATH"
}

$pyExe = Join-Path $env:LOCALAPPDATA "Python\bin"
$pyScripts = Join-Path $env:APPDATA "Python\Python314\Scripts"
$pyBaseScripts = Join-Path $env:LOCALAPPDATA "Python\pythoncore-3.14-64\Scripts"
foreach ($candidate in @($pyExe, $pyScripts, $pyBaseScripts)) {
    if (Test-Path $candidate) {
        $env:PATH = "$candidate;$env:PATH"
    }
}

$firmwareDir = Join-Path $PSScriptRoot "..\firmware"

$targetDir = if ($env:BLUEBERRY_TARGET_DIR) { $env:BLUEBERRY_TARGET_DIR } else { "C:\t" }
if (-not (Test-Path $targetDir)) {
    New-Item -ItemType Directory -Path $targetDir | Out-Null
}
$env:CARGO_TARGET_DIR = $targetDir

$idfPath = Join-Path $env:USERPROFILE ".espressif\esp-idf\v5.5"
if (Test-Path $idfPath) {
    $env:IDF_PATH = $idfPath
}

Push-Location $firmwareDir
try {
    if ($Port) {
        cargo espflash flash --release --monitor --partition-table partitions.csv --port $Port
    } else {
        cargo espflash flash --release --monitor --partition-table partitions.csv
    }
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}
