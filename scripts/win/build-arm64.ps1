<#
.SYNOPSIS
    Compile AERO pour Windows ARM64 (aarch64-pc-windows-msvc) et génère AERO-Windows-ARM64.
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\win\build-arm64.ps1
    powershell -ExecutionPolicy Bypass -File scripts\win\build-arm64.ps1 -Profile release
#>
param(
    [ValidateSet("debug", "release")]
    [string]$Profile = "debug",

    [switch]$NoSandbox
)

. (Join-Path $PSScriptRoot "common.ps1")

$target = "aarch64-pc-windows-msvc"

Assert-AeroCommand -Name "cargo" -Hint "Exécutez scripts\win\setup-tools.ps1."
Assert-AeroCommand -Name "rustup" -Hint "Exécutez scripts\win\setup-tools.ps1."

$installedTargets = rustup target list --installed
if ($installedTargets -notcontains $target) {
    Write-Host "Ajout de la cible Rust $target..." -ForegroundColor Cyan
    rustup target add $target
}

New-Item -ItemType Directory -Path $env:CARGO_TARGET_DIR -Force | Out-Null
New-Item -ItemType Directory -Path $env:CEF_PATH -Force | Out-Null

Import-AeroMsvcEnv -Target $target
Assert-AeroCommand -Name "cmake" -Hint "CMake est requis par cef-dll-sys pour compiler libcef_dll_wrapper."
Assert-AeroCommand -Name "clang-cl" -Hint "clang-cl (LLVM) est requis par aws-lc-sys sous Windows ARM64. Installez-le avec : winget install --id LLVM.LLVM -e"

$cargoArgs = @("build", "--target", $target) + (Get-AeroCargoPrivacy $target)
if ($Profile -eq "release") {
    $cargoArgs += "--release"
}
if ($NoSandbox) {
    $cargoArgs += @("--no-default-features", "--bin", $script:AeroSetupName)
} else {
    $cargoArgs += @("--lib", "--bin", $script:AeroSetupName)
}

Write-Host "=== Compilation AERO Windows ARM64 ($Profile) ===" -ForegroundColor Cyan
Write-Host "CARGO_TARGET_DIR = $env:CARGO_TARGET_DIR"
Write-Host "CEF_PATH         = $env:CEF_PATH"
Write-Host "Commande         : cargo $($cargoArgs -join ' ')"

Push-Location $script:AeroRoot
try {
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) {
        throw "La compilation ARM64 a échoué (code $LASTEXITCODE)."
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
