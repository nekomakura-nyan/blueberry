# Install the Windows toolchain for std Rust on ESP32-S3.
#
# This downloads the Xtensa Rust toolchain, cargo-espflash and (on first build)
# ESP-IDF. It is a large download and can take a while.
#
# Python: ESP-IDF 5.x officially supports Python 3.8-3.13. This project tries
# 3.14 first. If the ESP-IDF build fails, install 3.12 and put it first on PATH:
#   winget install --id Python.Python.3.12 -e
#
# CMake and Ninja are installed as Python packages:
#   py -3.14 -m pip install --user cmake ninja

$ErrorActionPreference = "Stop"

Write-Host "== Python =="
$python = Get-Command python -ErrorAction SilentlyContinue
if ($python) {
    python --version
} else {
    Write-Warning "python not found; ESP-IDF needs Python 3.11/3.12/3.14."
}

Write-Host "== CMake / Ninja =="
foreach ($tool in @("cmake", "ninja")) {
    if (Get-Command $tool -ErrorAction SilentlyContinue) {
        Write-Host "$tool found"
    } else {
        Write-Warning "$tool not found. Install with: py -3.14 -m pip install --user cmake ninja"
    }
}

Write-Host "== cargo-espflash =="
if (Get-Command cargo-espflash -ErrorAction SilentlyContinue) {
    Write-Host "cargo-espflash already installed"
} else {
    cargo install cargo-espflash --locked
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host "== ldproxy =="
if (Get-Command ldproxy -ErrorAction SilentlyContinue) {
    Write-Host "ldproxy already installed"
} else {
    cargo install ldproxy --locked
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host "== espup =="
if (Get-Command espup -ErrorAction SilentlyContinue) {
    Write-Host "espup already installed"
} else {
    cargo install espup --locked
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host "== Xtensa Rust toolchain =="
# `espup install` queries the GitHub API for the latest release. If that is
# rate-limited, use the pinned fallback below.
espup install -s -t esp32s3
if ($LASTEXITCODE -ne 0) {
    Write-Warning "espup install failed (possibly a GitHub API rate limit). Retrying with a pinned version."
    espup install -s -t esp32s3 -k -v 1.98.1.0
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host ""
Write-Host "Done. scripts/build.ps1 sets RUSTUP_TOOLCHAIN=esp and LIBCLANG_PATH automatically."
Write-Host "If you want to use cargo manually, run:"
Write-Host '  . C:\Users\<you>\export-esp.ps1'
Write-Host "Then: .\scripts\build.ps1"
