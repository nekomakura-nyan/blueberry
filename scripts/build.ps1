# Build the ESP32-S3 firmware. Requires the Rust ESP toolchain (see setup.ps1).
$ErrorActionPreference = "Stop"

# Xtensa Rust + esp-clang (installed by `espup install`).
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
} else {
    Write-Warning "esp-clang not found at $espClang. Run scripts/setup.ps1 first."
}

# Python 3.14 + pip-installed cmake/ninja (adjust if your Python differs).
$pyExe = Join-Path $env:LOCALAPPDATA "Python\bin"
$pyScripts = Join-Path $env:APPDATA "Python\Python314\Scripts"
$pyBaseScripts = Join-Path $env:LOCALAPPDATA "Python\pythoncore-3.14-64\Scripts"
foreach ($candidate in @($pyExe, $pyScripts, $pyBaseScripts)) {
    if (Test-Path $candidate) {
        $env:PATH = "$candidate;$env:PATH"
    }
}

$firmwareDir = Join-Path $PSScriptRoot "..\firmware"

# esp-idf-sys refuses output directories longer than 88 characters on Windows.
# A short CARGO_TARGET_DIR is the reliable fix (subst does not work).
$targetDir = if ($env:BLUEBERRY_TARGET_DIR) { $env:BLUEBERRY_TARGET_DIR } else { "C:\t" }
if (-not (Test-Path $targetDir)) {
    New-Item -ItemType Directory -Path $targetDir | Out-Null
}
$env:CARGO_TARGET_DIR = $targetDir

# Reuse the ESP-IDF checkout that esp-idf-sys cloned, if present.
$idfPath = Join-Path $env:USERPROFILE ".espressif\esp-idf\v5.5"
if (Test-Path $idfPath) {
    $env:IDF_PATH = $idfPath
}

Push-Location $firmwareDir
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}
