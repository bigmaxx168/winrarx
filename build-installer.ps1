# Builds the release exe and the NSIS installers.
#
#   .\build-installer.ps1                  # version 1.0.0, both installers
#   .\build-installer.ps1 -Version 1.0.1   # bump the version
#   .\build-installer.ps1 -Nsis C:\path\to\makensis.exe
#
# Output:
#   dist\WinrarX-Setup-<version>.exe          per-user, no elevation
#   dist\WinrarX-Setup-<version>-machine.exe  all users, needs elevation
#
# NSIS is required: "winget install NSIS.NSIS".

param(
    [string]$Version = "1.0.0",
    [string]$Nsis = "",
    [switch]$UserOnly
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $root

# --- locate makensis -------------------------------------------------------
if (-not $Nsis) {
    $winget = Join-Path $env:LOCALAPPDATA "Microsoft\WinGet\Links\makensis.exe"
    $candidates = @(
        (Get-Command makensis.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source),
        "C:\Program Files (x86)\NSIS\makensis.exe",
        "C:\Program Files\NSIS\makensis.exe",
        $winget,
        (Join-Path $env:TEMP "opencode\nsis313\makensis.exe")
    ) | Where-Object { $_ -and (Test-Path $_) }
    if ($candidates.Count -eq 0) {
        throw "makensis.exe not found. Install NSIS (winget install NSIS.NSIS) or pass -Nsis <path>."
    }
    $Nsis = @($candidates)[0]
}
if (-not (Test-Path $Nsis)) { throw "makensis not found at $Nsis" }

# --- build the release binary ---------------------------------------------
Write-Host "building WinrarX $Version ..."
# cargo writes warnings to stderr; keep that from aborting the script.
$ErrorActionPreference = "Continue"
cargo build --release
$code = $LASTEXITCODE
$ErrorActionPreference = "Stop"
if ($code -ne 0) { throw "cargo build failed ($code)" }

$exe = Join-Path $root "target\x86_64-pc-windows-gnu\release\WinrarX.exe"
if (-not (Test-Path $exe)) { throw "missing $exe" }

# --- compile the installers ------------------------------------------------
$dist = Join-Path $root "dist"
New-Item -ItemType Directory -Path $dist -Force | Out-Null

function Build-Setup {
    param([string]$Out, [string[]]$Extra)

    Remove-Item $Out -ErrorAction SilentlyContinue
    $nsisArgs = @(
        "/V2",
        "/DVERSION=$Version",
        "/DSRCDIR=$(Split-Path $exe)",
        "/DICON=$root\assets\winrarx.ico",
        "/DOUTFILE=$Out"
    ) + $Extra + @("$root\installer\winrarx.nsi")

    & $script:Nsis @nsisArgs
    if ($LASTEXITCODE -ne 0) { throw "makensis failed for $Out" }
    $item = Get-Item $Out
    Write-Host ("installer: {0} ({1:N1} MB)" -f $item.Name, ($item.Length / 1MB))
}

Build-Setup -Out (Join-Path $dist "WinrarX-Setup-$Version.exe") -Extra @()
if (-not $UserOnly) {
    Build-Setup -Out (Join-Path $dist "WinrarX-Setup-$Version-machine.exe") -Extra @("/DMACHINE")
}
