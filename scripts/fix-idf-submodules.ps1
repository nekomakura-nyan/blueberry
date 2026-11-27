# Repair ESP-IDF submodules with WSL git.
#
# Windows Git for Windows/MSYS can fail while cloning ESP-IDF's many submodules:
#   dofork: child -1 - forked process ... died unexpectedly
#   git-submodule: fork: Resource temporarily unavailable
# WSL's Linux git does not use MSYS, so it can populate the same checkout.
#
# Usage: .\scripts\fix-idf-submodules.ps1 [-Distro Ubuntu-26.04] [-IdfVersion v5.5]
param(
    [string]$Distro = "Ubuntu-26.04",
    [string]$IdfVersion = "v5.5"
)

$ErrorActionPreference = "Stop"

$idf = Join-Path $env:USERPROFILE ".espressif\esp-idf\$IdfVersion"
if (-not (Test-Path $idf)) {
    Write-Error "ESP-IDF checkout not found: $idf. Run scripts/build.cmd once so esp-idf-sys clones it."
}

# C:\Users\name\... -> /mnt/c/Users/name/...
$drive = $idf.Substring(0, 1).ToLower()
$rest = $idf.Substring(3) -replace '\\', '/'
$wslPath = "/mnt/$drive/$rest"

Write-Host "Repairing submodules in $wslPath via $Distro"
wsl -d $Distro -- bash -lc "git config --global --add safe.directory '$wslPath'; cd '$wslPath' && git submodule update --init --recursive --depth 1 --jobs 1"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Host "Done."
