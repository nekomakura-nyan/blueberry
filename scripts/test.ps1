# Host test suite for the platform-agnostic crates.
$ErrorActionPreference = "Stop"

$hostDir = Join-Path $PSScriptRoot "..\host"
Push-Location $hostDir
try {
    cargo test
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}
