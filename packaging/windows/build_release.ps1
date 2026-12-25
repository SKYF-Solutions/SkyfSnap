# skyfSnap (ss) — Automated Windows Release Packager
# Runs full quality gates (fmt, clippy, tests), builds optimized release EXE,
# packages Portable ZIP (with 1-click Install/Uninstall scripts + Quick Guide),
# compiles the NSIS installer if makensis.exe is available, and generates SHA256SUMS.txt.

param(
    [switch]$SkipChecks,
    [switch]$RequireInstaller,
    [switch]$NoInstaller
)

$ErrorActionPreference = "Stop"
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
Push-Location $repoRoot

try {
    $version = "0.1.4"
    $exePath = Join-Path $repoRoot "target\x86_64-pc-windows-msvc\release\skyfSnap.exe"
    # packaging/windows/size.toml relies on unstable flags whose spelling follows this version.
    $toolchain = "1.95.0"

    if (-not $SkipChecks) {
        Write-Host "[1/4] Running fmt, strict clippy, and full test suite..." -ForegroundColor Cyan
        cargo fmt --all -- --check
        if ($LASTEXITCODE -ne 0) { throw "cargo fmt failed" }
        cargo clippy --workspace --all-targets -- -D warnings
        if ($LASTEXITCODE -ne 0) { throw "cargo clippy failed" }
        cargo test --workspace
        if ($LASTEXITCODE -ne 0) { throw "cargo test failed" }
    }

    Write-Host "[2/4] Building optimized release binary..." -ForegroundColor Cyan
    # Only a copy started from the build folder locks the file; leave an installed one running.
    if (Get-Process skyfSnap -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exePath }) {
        & $exePath --quit 2>$null
        Start-Sleep -Milliseconds 300
    }
    rustup toolchain install $toolchain --profile minimal --component rust-src --no-self-update
    if ($LASTEXITCODE -ne 0) { throw "Installing Rust $toolchain failed" }
    $env:RUSTC_BOOTSTRAP = "1"
    cargo "+$toolchain" --config packaging/windows/size.toml build --release --locked --bin skyfSnap
    $buildExit = $LASTEXITCODE
    Remove-Item Env:RUSTC_BOOTSTRAP
    if ($buildExit -ne 0) { throw "cargo build --release failed" }

    $exeItem = Get-Item $exePath
    if ($exeItem.Length -gt 1200KB) {
        throw "Release binary exceeded 1200 KB budget: $($exeItem.Length) bytes"
    }

    Write-Host "[3/4] Assembling Portable ZIP distribution in dist\..." -ForegroundColor Cyan
    $distDir = Join-Path $repoRoot "dist"
    $stageDir = Join-Path $distDir "staging_portable"
    if (Test-Path $stageDir) { Remove-Item -Recurse -Force $stageDir }
    New-Item -ItemType Directory -Force -Path $stageDir | Out-Null

    Copy-Item $exePath (Join-Path $stageDir "skyfSnap.exe")
    Copy-Item (Join-Path $PSScriptRoot "Install-skyfSnap.ps1") (Join-Path $stageDir "Install-skyfSnap.ps1")
    Copy-Item (Join-Path $PSScriptRoot "Uninstall-skyfSnap.ps1") (Join-Path $stageDir "Uninstall-skyfSnap.ps1")

    $quickGuide = @"
SkyfSnap v$version (ss) — Ultra-Fast Screenshot & Screen Recorder
Copyright (c) 2027 @skyf.vn — https://skyf.vn
=================================================================

1. CAI DAT NHANH (Khong can quyen Admin):
   - Chuot phai Install-skyfSnap.ps1 -> Run with PowerShell
   - Hoac chay truc tiep skyfSnap.exe (chay Portable ngay khong can cai).

2. CACH DUNG SIEU DON GIAN (Chi can nho dung 1 phim PrintScreen):
   - Bam PrintScreen (hoac Alt+A, hoac Win+R -> ss):
     Thanh cong cu phia tren man hinh cho chon nhanh:
       [ Chup anh ] | [ Quay Video ] | [ Cuon trang ] | [ OCR / QR ] | [ Ghim anh ] | [ Cai dat ]
   - Trong man hinh Preview & Edit:
       * But ve, To sang, Mui ten, Khung, go chu tieng Viet, Danh so, Lam mo, Tieu diem
       * Keo thanh truot (hoac lan chuot) de chinh do day net 1px..24px
       * Bam 6 o mau Khung nen de doi nen loang mau / Trong suot tuc thi
       * Bam 'Che tu dong' de tu dong che Email / SDT / IP / API Key / JWT
       * Bam 'Ghim anh' de ghim noi (phim G bat Ghost xuyen chuot, giu Alt de tom lai)
       * Bam 'Quay' de quay H.264 MP4 + am thanh he thong (hoac GIF gon) -> tu Copy file de Ctrl+V dan thang vao Zalo/Discord/Slack!

3. GO CAI DAT:
   - Chuot phai Uninstall-skyfSnap.ps1 -> Run with PowerShell.
"@
    Set-Content -Path (Join-Path $stageDir "README.txt") -Value $quickGuide -Encoding UTF8

    $zipPath = Join-Path $distDir "skyfSnap-v$version-windows-x64-portable.zip"
    if (Test-Path $zipPath) { Remove-Item -Force $zipPath }
    Compress-Archive -Path (Join-Path $stageDir "*") -DestinationPath $zipPath -CompressionLevel Optimal
    Remove-Item -Recurse -Force $stageDir

    # Also copy standalone portable EXE for 1-file direct download on GitHub Releases
    $standaloneExe = Join-Path $distDir "SkyfSnap-v$version-windows-x64.exe"
    Copy-Item $exePath $standaloneExe -Force

    # Compile the installer with NSIS, whose own code adds well under 100 KB.
    $makensis = (Get-Command "makensis.exe" -ErrorAction SilentlyContinue).Source
    if (-not $makensis) {
        $candidate = Join-Path ${env:ProgramFiles(x86)} "NSIS\makensis.exe"
        if (Test-Path $candidate) { $makensis = $candidate }
    }
    if ($NoInstaller) {
        Write-Host "      Skipping the installer as asked." -ForegroundColor Yellow
    } elseif ($makensis) {
        $setupPath = Join-Path $distDir "skyfSnap-v$version-windows-x64-setup.exe"
        & $makensis /V2 /INPUTCHARSET UTF8 "/DVERSION=$version" "/DEXE=$exePath" "/DOUTFILE=$setupPath" (Join-Path $PSScriptRoot "skyfSnap.nsi")
        if ($LASTEXITCODE -ne 0) { throw "makensis failed with exit code $LASTEXITCODE" }
    } elseif ($RequireInstaller) {
        throw "NSIS (makensis.exe) not found"
    } else {
        Write-Host "      NSIS not installed, skipping the installer." -ForegroundColor Yellow
    }

    Write-Host "[4/4] Generating SHA256SUMS.txt..." -ForegroundColor Cyan
    $artifacts = Get-ChildItem -Path $distDir -File | Where-Object { $_.Name -like "*-v$version-*" }
    $sums = foreach ($art in $artifacts) {
        $hash = (Get-FileHash -Path $art.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $($art.Name)"
    }
    Set-Content -Path (Join-Path $distDir "SHA256SUMS.txt") -Value $sums -Encoding Ascii

    Write-Host ""
    Write-Host "Release artifacts ready in: $distDir" -ForegroundColor Green
    Get-ChildItem -Path $distDir -File | ForEach-Object {
        Write-Host ("  - {0} ({1:N2} KB)" -f $_.Name, ($_.Length / 1KB))
    }
} finally {
    Pop-Location
}
