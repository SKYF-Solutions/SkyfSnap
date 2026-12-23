# skyfSnap (ss) — Clean Windows Uninstaller

$ErrorActionPreference = "SilentlyContinue"
$installDir = Join-Path $env:LOCALAPPDATA "skyfSnap"
$targetExe = Join-Path $installDir "skyfSnap.exe"

if (Test-Path $targetExe) {
    & $targetExe --quit 2>$null
    Start-Sleep -Milliseconds 350
    & $targetExe --unregister-alias 2>$null
}

Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "skyfSnap" -ErrorAction SilentlyContinue
Remove-Item -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\ss.exe" -Recurse -Force -ErrorAction SilentlyContinue

if (Test-Path $installDir) {
    Remove-Item -Path $installDir -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host "skyfSnap (ss) has been cleanly uninstalled." -ForegroundColor Cyan
