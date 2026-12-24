<#
.SYNOPSIS
    Vérifie (et installe optionnellement via winget) les prérequis de compilation Windows pour AERO.
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\win\setup-tools.ps1
    powershell -ExecutionPolicy Bypass -File scripts\win\setup-tools.ps1 -Install
#>
param(
    [switch]$Install
)

. (Join-Path $PSScriptRoot "common.ps1")

Write-Host "=== Diagnostic environnement Windows AERO ===" -ForegroundColor Cyan
Write-Host "Racine projet    : $script:AeroRoot"
Write-Host "Architecture hôte: $env:PROCESSOR_ARCHITECTURE"
Write-Host "CARGO_TARGET_DIR : $env:CARGO_TARGET_DIR"
Write-Host "CEF_PATH         : $env:CEF_PATH"
Write-Host ""

$hasRust = [bool](Get-Command rustc -ErrorAction SilentlyContinue)
$hasCargo = [bool](Get-Command cargo -ErrorAction SilentlyContinue)
$hasRustup = [bool](Get-Command rustup -ErrorAction SilentlyContinue)
$hasCMake = [bool](Get-Command cmake -ErrorAction SilentlyContinue)
$hasClangCl = [bool](Get-Command clang-cl -ErrorAction SilentlyContinue)
$hasGit = [bool](Get-Command git -ErrorAction SilentlyContinue)
$vsPath = Get-AeroVsInstallPath

Write-Host ("rustc    : " + ($(if ($hasRust) { (rustc --version) } else { "MANQUANT" })))
Write-Host ("cargo    : " + ($(if ($hasCargo) { (cargo --version) } else { "MANQUANT" })))
Write-Host ("cmake    : " + ($(if ($hasCMake) { ((cmake --version | Select-Object -First 1)) } else { "MANQUANT" })))
Write-Host ("clang-cl : " + ($(if ($hasClangCl) { ((clang-cl --version | Select-Object -First 1)) } else { "MANQUANT (requis ARM64 pour aws-lc-sys)" })))
Write-Host ("git      : " + ($(if ($hasGit) { (git --version) } else { "MANQUANT" })))
Write-Host ("MSVC     : " + ($(if ($vsPath) { $vsPath } else { "MANQUANT" })))

if ($hasRustup) {
    $installed = rustup target list --installed
    Write-Host "Cibles Rust installées : $($installed -join ', ')"
}

if (-not $Install) {
    Write-Host ""
    Write-Host "Pour installer automatiquement les outils manquants via winget (téléchargement volumineux) :" -ForegroundColor Yellow
    Write-Host "  powershell -ExecutionPolicy Bypass -File scripts\win\setup-tools.ps1 -Install"
    exit 0
}

Assert-AeroCommand -Name "winget" -Hint "Installez 'App Installer' depuis le Microsoft Store."

if (-not $hasGit) {
    Write-Host "Installation de Git..." -ForegroundColor Cyan
    winget install --id Git.Git -e --accept-package-agreements --accept-source-agreements
}
if (-not $hasCMake) {
    Write-Host "Installation de CMake..." -ForegroundColor Cyan
    winget install --id Kitware.CMake -e --accept-package-agreements --accept-source-agreements
}
if (-not $hasClangCl) {
    Write-Host "Installation de LLVM (clang-cl requis par aws-lc-sys sous Windows ARM64)..." -ForegroundColor Cyan
    winget install --id LLVM.LLVM -e --accept-package-agreements --accept-source-agreements
}
if (-not $hasRustup) {
    Write-Host "Installation de Rustup..." -ForegroundColor Cyan
    winget install --id Rustlang.Rustup -e --accept-package-agreements --accept-source-agreements
}
if (-not $vsPath) {
    Write-Host "Installation de Visual Studio 2022 Build Tools (C++ ARM64 + x64)..." -ForegroundColor Cyan
    Write-Host "Remarque : ce téléchargement nécessite plusieurs Go et peut prendre quelques minutes." -ForegroundColor Yellow
    $override = "--quiet --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --add Microsoft.VisualStudio.Component.VC.Tools.ARM64 --add Microsoft.VisualStudio.Component.VC.Tools.x86.x64 --add Microsoft.VisualStudio.Component.Windows11SDK.22621 --includeRecommended"
    winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override $override --accept-package-agreements --accept-source-agreements
}

# Recharger ~/.cargo/bin puis ajouter les cibles Rust ARM64 et x64
$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if (Test-Path $cargoBin) {
    $env:PATH = "$cargoBin;$env:PATH"
}
if (Get-Command rustup -ErrorAction SilentlyContinue) {
    # Isoler le self-update pour éviter le bug Windows ARM64 de rustup lors d'un appel enchaîné.
    rustup self update 2>$null | Out-Null
    rustup toolchain install stable
    if ($LASTEXITCODE -ne 0) {
        Write-Host "Nouvelle tentative après mise à jour de rustup..." -ForegroundColor Yellow
        rustup toolchain install stable
    }
    rustup target add aarch64-pc-windows-msvc x86_64-pc-windows-msvc
    if ($LASTEXITCODE -ne 0) {
        throw "Impossible d'installer les cibles Rust ARM64 / x64."
    }
}

Write-Host ""
Write-Host "Installation terminée. Ouvrez un nouveau terminal puis exécutez scripts\win\build-arm64.ps1." -ForegroundColor Green
