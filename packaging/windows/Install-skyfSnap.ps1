# skyfSnap (ss) — Zero-Dependency Per-User Windows Installer
# Installs to %LOCALAPPDATA%\skyfSnap, registers alias 'ss', enables Windows auto-start,
# and launches skyfSnap silently in the system tray (PrintScreen ready).

param(
    [switch]$NoAutoStart
)

$ErrorActionPreference = "Stop"
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$sourceExe = Join-Path $scriptDir "skyfSnap.exe"
if (-not (Test-Path $sourceExe)) {
    $sourceExe = Join-Path $scriptDir "..\..\target\release\skyfSnap.exe"
}
if (-not (Test-Path $sourceExe)) {
    throw "Could not find skyfSnap.exe next to Install-skyfSnap.ps1."
}

$installDir = Join-Path $env:LOCALAPPDATA "skyfSnap"
$targetExe = Join-Path $installDir "skyfSnap.exe"
$runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"

# An update keeps the current start-with-Windows choice.
if ((Test-Path $targetExe) -and -not (Get-ItemProperty -Path $runKey -Name "skyfSnap" -ErrorAction SilentlyContinue)) {
    $NoAutoStart = $true
}

# Stop any running skyfSnap instance cleanly before replacing the binary
if (Test-Path $targetExe) {
    & $targetExe --quit 2>$null
    Start-Sleep -Milliseconds 350
}

New-Item -ItemType Directory -Force -Path $installDir | Out-Null
Copy-Item -Path $sourceExe -Destination $targetExe -Force

# Register 'ss' quick-launch alias (App Paths + Start Menu shortcut)
& $targetExe --register-alias

# Configure Windows login auto-start unless opted out
if (-not $NoAutoStart) {
    New-ItemProperty -Path $runKey -Name "skyfSnap" -Value "`"$targetExe`" --background" -PropertyType String -Force | Out-Null
}

# Launch immediately in background tray mode
Start-Process -FilePath $targetExe -ArgumentList "--background"

Write-Host ""
Write-Host "skyfSnap (ss) installed successfully!" -ForegroundColor Green
Write-Host "  Location : $targetExe"
Write-Host "  Quick run: Press PrintScreen (or Win+R -> ss)"
Write-Host ""
