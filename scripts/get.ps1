# Download a kitx9-sweep release build for Windows, check it against SHA256SUMS.txt and install the binary.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File get.ps1 [-Version <x.y.z>] [-Dir <dir>]
#   or:  irm https://raw.githubusercontent.com/kitx9/kitx9-sweep/main/scripts/get.ps1 | iex
param(
    [string]$Version = "",
    [string]$Dir = (Join-Path $env:LOCALAPPDATA "Programs\kitx9-sweep")
)
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$Repo = "kitx9/kitx9-sweep"

if (-not [Environment]::Is64BitOperatingSystem) { throw "kitx9-sweep needs 64-bit Windows" }

if ($Version -eq "") {
    # /releases/latest skips prereleases, so take the first entry of the full list.
    $releases = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases?per_page=1"
    if (-not $releases) { throw "could not find a release" }
    $Version = @($releases)[0].tag_name
}
$Version = $Version.TrimStart("v")

$name = "kitx9-sweep-$Version-x86_64-pc-windows-gnu"
$base = "https://github.com/$Repo/releases/download/v$Version"
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("kitx9-sweep-" + [Guid]::NewGuid())
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    Write-Host "Downloading $name.zip"
    Invoke-WebRequest -Uri "$base/$name.zip" -OutFile (Join-Path $tmp "$name.zip")
    Invoke-WebRequest -Uri "$base/SHA256SUMS.txt" -OutFile (Join-Path $tmp "SHA256SUMS.txt")

    $line = Get-Content (Join-Path $tmp "SHA256SUMS.txt") | Where-Object { ($_ -split "\s+")[1] -eq "$name.zip" }
    if (-not $line) { throw "$name.zip is not listed in SHA256SUMS.txt" }
    $expected = ($line -split "\s+")[0].ToLowerInvariant()
    $actual = (Get-FileHash -Algorithm SHA256 (Join-Path $tmp "$name.zip")).Hash.ToLowerInvariant()
    if ($expected -ne $actual) { throw "checksum mismatch for $name.zip" }

    Expand-Archive -Path (Join-Path $tmp "$name.zip") -DestinationPath $tmp
    New-Item -ItemType Directory -Force -Path $Dir | Out-Null
    Copy-Item (Join-Path $tmp "$name\kitx9-sweep.exe") (Join-Path $Dir "kitx9-sweep.exe") -Force
} finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}

Write-Host "Installed kitx9-sweep $Version to $Dir\kitx9-sweep.exe"
$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
if (-not (($userPath -split ";") -contains $Dir)) {
    Write-Host "Add $Dir to your PATH to run it by name, for example:"
    Write-Host "  [Environment]::SetEnvironmentVariable('Path', [Environment]::GetEnvironmentVariable('Path', 'User') + ';$Dir', 'User')"
}
Write-Host "Next: kitx9-sweep doctor"
