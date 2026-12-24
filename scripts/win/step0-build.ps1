<#
.SYNOPSIS
    Compile et package les prototypes techniques de l'etape 0 (package isole prototypes\step0).
.DESCRIPTION
    Ne modifie ni le Cargo.toml ni les sources de l'application racine. Reutilise
    CARGO_TARGET_DIR et CEF_PATH definis par common.ps1. Le package produit suit
    le modele sandbox (bootstrap.exe renomme AERO-STEP0.exe + AERO-STEP0.dll).
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\win\step0-build.ps1
    powershell -ExecutionPolicy Bypass -File scripts\win\step0-build.ps1 -Target x86_64-pc-windows-msvc
#>
param(
    [ValidateSet("aarch64-pc-windows-msvc", "x86_64-pc-windows-msvc")]
    [string]$Target = "aarch64-pc-windows-msvc",

    [ValidateSet("debug", "release")]
    [string]$Profile = "debug"
)

. (Join-Path $PSScriptRoot "common.ps1")

Assert-AeroCommand -Name "cargo" -Hint "Executez scripts\win\setup-tools.ps1."
Assert-AeroCommand -Name "rustup" -Hint "Executez scripts\win\setup-tools.ps1."

$installedTargets = rustup target list --installed
if ($installedTargets -notcontains $Target) {
    Write-Host "Ajout de la cible Rust $Target..." -ForegroundColor Cyan
    rustup target add $Target
}

New-Item -ItemType Directory -Path $env:CARGO_TARGET_DIR -Force | Out-Null
New-Item -ItemType Directory -Path $env:CEF_PATH -Force | Out-Null

Import-AeroMsvcEnv -Target $Target
Assert-AeroCommand -Name "cmake" -Hint "CMake est requis par cef-dll-sys pour compiler libcef_dll_wrapper."

$manifestPath = Join-Path $script:AeroRoot "prototypes\step0\Cargo.toml"
$cargoArgs = @("build", "--manifest-path", $manifestPath, "--target", $Target, "--lib")
if ($Profile -eq "release") {
    $cargoArgs += "--release"
}

Write-Host "=== Compilation AERO Etape 0 ($Target, $Profile) ===" -ForegroundColor Cyan
Write-Host "CARGO_TARGET_DIR = $env:CARGO_TARGET_DIR"
Write-Host "CEF_PATH         = $env:CEF_PATH"
Write-Host "Commande         : cargo $($cargoArgs -join ' ')"

Push-Location $script:AeroRoot
try {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    & cargo @cargoArgs
    $code = $LASTEXITCODE
    $sw.Stop()
    if ($code -ne 0) {
        throw "La compilation des prototypes de l'etape 0 a echoue (code $code)."
    }
    Write-Host ("Compilation reussie en {0:N1} s." -f $sw.Elapsed.TotalSeconds) -ForegroundColor Green
} finally {
    Pop-Location
}

# --- Packaging isole (dist\step0\...) ---
$meta = Get-AeroPackageMeta -Target $Target
$buildDir = Join-Path $env:CARGO_TARGET_DIR "$Target\$Profile"
$archLabel = if ($Target -eq "aarch64-pc-windows-msvc") { "ARM64" } else { "x64" }
$subDir = if ($Target -eq "aarch64-pc-windows-msvc") { "windows-arm64" } else { "windows-x64" }
$packageName = "AERO-STEP0-$archLabel"
$packageDir = Join-Path $env:AERO_DIST_DIR "step0\$subDir\AERO-STEP0"
$cefDir = Join-Path $env:CEF_PATH "$script:AeroCefVersion\$($meta.CefDirName)"
if (-not (Test-Path (Join-Path $cefDir "libcef.dll"))) {
    throw "Binaires CEF introuvables : $cefDir. Verifiez la compilation cef-dll-sys."
}
$dllSrc = Join-Path $buildDir "aero_step0.dll"
$bootstrapSrc = Join-Path $cefDir "bootstrap.exe"
if (-not (Test-Path $dllSrc)) { throw "DLL prototype introuvable : $dllSrc" }
if (-not (Test-Path $bootstrapSrc)) { throw "bootstrap.exe introuvable : $bootstrapSrc" }

Write-Host "=== Packaging $packageName ($Profile) ===" -ForegroundColor Cyan
if (Test-Path $packageDir) { Remove-Item $packageDir -Recurse -Force }
New-Item -ItemType Directory -Path $packageDir -Force | Out-Null

Get-ChildItem -Path $cefDir -File | Where-Object { $_.Extension -ne ".exe" } | ForEach-Object {
    Copy-Item -Path $_.FullName -Destination (Join-Path $packageDir $_.Name) -Force
}
Copy-Item -Path (Join-Path $cefDir "locales") -Destination (Join-Path $packageDir "locales") -Recurse -Force
Copy-Item -Path (Join-Path $script:AeroRoot "config\aero.manifest") -Destination (Join-Path $packageDir "AERO-STEP0.exe.manifest") -Force
Copy-Item -Path $bootstrapSrc -Destination (Join-Path $packageDir "AERO-STEP0.exe") -Force
Copy-Item -Path $dllSrc -Destination (Join-Path $packageDir "AERO-STEP0.dll") -Force
$pdbSrc = Join-Path $buildDir "aero_step0.pdb"
if (Test-Path $pdbSrc) { Copy-Item -Path $pdbSrc -Destination (Join-Path $packageDir "AERO-STEP0.pdb") -Force }

$info = @"
Package      : $packageName
Cible Rust   : $Target
Architecture : $archLabel
Profil Cargo : $Profile
CEF version  : $script:AeroCefVersion ($($meta.CefDirName))
Modele       : sandbox (bootstrap.exe + AERO-STEP0.dll)
Date (UTC)   : $((Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ"))
"@
Set-Content -Path (Join-Path $packageDir "BUILD_INFO.txt") -Value $info -Encoding UTF8

$required = @("AERO-STEP0.exe", "AERO-STEP0.dll", "AERO-STEP0.exe.manifest", "libcef.dll", "chrome_elf.dll", "icudtl.dat", "resources.pak", "v8_context_snapshot.bin", "locales\fr.pak")
$missing = @($required | Where-Object { -not (Test-Path (Join-Path $packageDir $_)) })
if ($missing.Count -gt 0) { throw "Package incomplet : $($missing -join ', ')" }

# Deploiement local NTFS pour l'execution (un dossier réseau n'est pas fiable pour le sandbox).
$localDir = Join-Path $env:AERO_LOCAL_RUN_DIR "step0\$packageName"
New-Item -ItemType Directory -Path $localDir -Force | Out-Null
robocopy "$packageDir" "$localDir" /MIR /NFL /NDL /NJH /NJS /NC /NS /NP | Out-Null
if ($LASTEXITCODE -ge 8) { throw "Echec de la copie locale (robocopy $LASTEXITCODE)" }

Write-Host "Package pret : $packageDir" -ForegroundColor Green
Write-Host "Copie locale : $localDir" -ForegroundColor Green
