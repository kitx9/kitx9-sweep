# Build kitx9-sweep in release mode and install the binary (Windows PowerShell).
# Usage: powershell -NoProfile -File scripts\install.ps1 [-Root <dir>] [-NoTui]
param(
    [string]$Root = "",
    [switch]$NoTui
)
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Error "cargo not found: install Rust from https://rustup.rs"
}
$cargoArgs = @("install", "--locked", "--path", "crates/kitx9-sweep-cli")
if ($Root -ne "") { $cargoArgs += @("--root", $Root) }
if ($NoTui) { $cargoArgs += "--no-default-features" }
& cargo @cargoArgs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Host "Installed. Run: kitx9-sweep doctor"
