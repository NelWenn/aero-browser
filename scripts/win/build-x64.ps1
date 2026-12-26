<#
.SYNOPSIS
    Compile AERO pour Windows x64 (x86_64-pc-windows-msvc) et génère AERO-Windows-x64.
.DESCRIPTION
    Fonctionne nativement sur un PC Windows x64, ou en compilation croisée depuis
    Windows ARM64 si les composants MSVC x64 (arm64_amd64 / x86.x64) sont installés.
#>
param(
    [ValidateSet("debug", "release")]
    [string]$Profile = "debug",

    [switch]$NoSandbox
)

. (Join-Path $PSScriptRoot "common.ps1")

$target = "x86_64-pc-windows-msvc"

Assert-AeroCommand -Name "cargo" -Hint "Exécutez scripts\win\setup-tools.ps1."
Assert-AeroCommand -Name "rustup" -Hint "Exécutez scripts\win\setup-tools.ps1."

$installedTargets = rustup target list --installed
if ($installedTargets -notcontains $target) {
    Write-Host "Ajout de la cible Rust $target..." -ForegroundColor Cyan
    rustup target add $target
}

New-Item -ItemType Directory -Path $env:CARGO_TARGET_DIR -Force | Out-Null
New-Item -ItemType Directory -Path $env:CEF_PATH -Force | Out-Null

try {
    Import-AeroMsvcEnv -Target $target
} catch {
    Write-Host "Prérequis MSVC x64 manquants : $($_.Exception.Message)" -ForegroundColor Yellow
    Write-Host "Installez le composant Visual Studio 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64'" -ForegroundColor Yellow
    Write-Host "ou exécutez ce script sur un PC Windows x64." -ForegroundColor Yellow
    exit 2
}

Assert-AeroCommand -Name "cmake" -Hint "CMake est requis par cef-dll-sys pour compiler libcef_dll_wrapper."

$cargoArgs = @("build", "--target", $target) + (Get-AeroCargoPrivacy $target)
if ($Profile -eq "release") {
    $cargoArgs += "--release"
}
if ($NoSandbox) {
    $cargoArgs += @("--no-default-features", "--bin", $script:AeroSetupName)
} else {
    $cargoArgs += @("--lib", "--bin", $script:AeroSetupName)
}

Write-Host "=== Compilation AERO Windows x64 ($Profile) ===" -ForegroundColor Cyan
Write-Host "CARGO_TARGET_DIR = $env:CARGO_TARGET_DIR"
Write-Host "CEF_PATH         = $env:CEF_PATH"
Write-Host "Commande         : cargo $($cargoArgs -join ' ')"

Push-Location $script:AeroRoot
try {
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) {
        throw "La compilation x64 a échoué (code $LASTEXITCODE)."
    }
} finally {
    Pop-Location
}

$pkgArgs = @{
    Target  = $target
    Profile = $Profile
}
if ($NoSandbox) { $pkgArgs.NoSandbox = $true }
& (Join-Path $PSScriptRoot "package.ps1") @pkgArgs
