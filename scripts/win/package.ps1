<#
.SYNOPSIS
    Assemble un package Windows autonome et séparé par architecture pour AERO.
.PARAMETER Target
    aarch64-pc-windows-msvc ou x86_64-pc-windows-msvc.
.PARAMETER Profile
    debug ou release (défaut : debug pour des compilations itératives rapides).
.PARAMETER NoSandbox
    Assemble le binaire sans sandbox (diagnostic uniquement).
#>
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet("aarch64-pc-windows-msvc", "x86_64-pc-windows-msvc")]
    [string]$Target,

    [ValidateSet("debug", "release")]
    [string]$Profile = "debug",

    [switch]$NoSandbox
)

. (Join-Path $PSScriptRoot "common.ps1")

$meta = Get-AeroPackageMeta -Target $Target
$buildDir = Join-Path $env:CARGO_TARGET_DIR "$Target\$Profile"
$packageDir = Join-Path $env:AERO_DIST_DIR "$($meta.DistSubdir)\$($meta.PackageName)"

# Trouver le dossier CEF exact pour CETTE architecture uniquement (sans jamais mélanger).
$cefCandidates = @(
    (Join-Path $env:CEF_PATH "$script:AeroCefVersion\$($meta.CefDirName)")
)
# Repli : OUT_DIR généré par cef-dll-sys dans CARGO_TARGET_DIR\<target>\<profile>\build\cef-dll-sys-*
$sysBuildRoot = Join-Path $buildDir "build"
if (Test-Path $sysBuildRoot) {
    Get-ChildItem $sysBuildRoot -Directory -Filter "cef-dll-sys-*" | ForEach-Object {
        $candidate = Join-Path $_.FullName "out\$($meta.CefDirName)"
        if (Test-Path $candidate) {
            $cefCandidates += $candidate
        }
    }
}

$cefDir = $cefCandidates | Where-Object { Test-Path (Join-Path $_ "libcef.dll") } | Select-Object -First 1
if (-not $cefDir) {
    throw "Binaires CEF introuvables pour $($meta.Target) ($($meta.CefDirName)). Vérifiez que la compilation a réussi et que CEF_PATH=$env:CEF_PATH est accessible."
}

Write-Host "=== Packaging $($meta.PackageName) ($Profile) ===" -ForegroundColor Cyan
Write-Host "CEF source : $cefDir"
Write-Host "Build dir  : $buildDir"
Write-Host "Destination: $packageDir"

if (Test-Path $packageDir) {
    Remove-Item $packageDir -Recurse -Force
}
New-Item -ItemType Directory -Path $packageDir -Force | Out-Null

# 1. Copier les DLL et ressources CEF (en excluant les exécutables d'exemple CEF)
Get-ChildItem -Path $cefDir -File | Where-Object { $_.Extension -ne ".exe" } | ForEach-Object {
    Copy-Item -Path $_.FullName -Destination (Join-Path $packageDir $_.Name) -Force
}

# 2. Copier les locales Chromium
$localesSrc = Join-Path $cefDir "locales"
if (-not (Test-Path $localesSrc)) {
    throw "Dossier locales introuvable dans $cefDir"
}
Copy-Item -Path $localesSrc -Destination (Join-Path $packageDir "locales") -Recurse -Force

# 2 bis. Copier les listes du bloqueur, avec leurs licences
Copy-Item -Path (Join-Path $script:AeroRoot "assets\filters") -Destination (Join-Path $packageDir "filters") -Recurse -Force

# 2 ter. La licence d'AERO et celles des autres. Pas en « .txt » : l'installateur les écarterait
Copy-Item -Path (Join-Path $script:AeroRoot "LICENSE"), (Join-Path $script:AeroRoot "THIRD_PARTY.md") -Destination $packageDir -Force

# 3. Copier le manifeste Win32 (Common Controls v6 + DPI PerMonitorV2)
$manifestSrc = Join-Path $script:AeroRoot "config\aero.manifest"
Copy-Item -Path $manifestSrc -Destination (Join-Path $packageDir "$script:AeroExeName.exe.manifest") -Force

# 4. Copier l'exécutable et la DLL applicative selon le mode sandbox
if ($NoSandbox) {
    $exeSrc = Join-Path $buildDir "$script:AeroSetupName.exe"
    if (-not (Test-Path $exeSrc)) {
        throw "Exécutable introuvable : $exeSrc"
    }
    Copy-Item -Path $exeSrc -Destination (Join-Path $packageDir "$script:AeroExeName.exe") -Force
} else {
    $bootstrapSrc = Join-Path $cefDir "bootstrap.exe"
    $dllSrc = Join-Path $buildDir "$script:AeroCrateName.dll"
    if (-not (Test-Path $bootstrapSrc)) {
        throw "bootstrap.exe introuvable dans $cefDir (requis pour le mode sandbox)."
    }
    if (-not (Test-Path $dllSrc)) {
        throw "Bibliothèque applicative introuvable : $dllSrc"
    }
    Copy-Item -Path $bootstrapSrc -Destination (Join-Path $packageDir "$script:AeroExeName.exe") -Force
    Copy-Item -Path $dllSrc -Destination (Join-Path $packageDir "$script:AeroExeName.dll") -Force

    $pdbSrc = Join-Path $buildDir "$script:AeroCrateName.pdb"
    if (Test-Path $pdbSrc) {
        Copy-Item -Path $pdbSrc -Destination (Join-Path $packageDir "$script:AeroExeName.pdb") -Force
    }
}

& (Join-Path $PSScriptRoot "set-icon.ps1") -Exe (Join-Path $packageDir "$script:AeroExeName.exe") -Ico (Join-Path $script:AeroRoot "assets\brand\aero.ico")

# 5. Lanceur simple (copie en local si exécuté depuis un partage réseau)
$launcherContent = @"
@echo off
setlocal
set "SRC=%~dp0"
set "DST=%LOCALAPPDATA%\AERO\$($meta.PackageName)"
if not exist "%DST%" mkdir "%DST%"
robocopy "%SRC%." "%DST%" /MIR /NFL /NDL /NJH /NJS /NC /NS /NP >nul
if errorlevel 8 (
  echo AERO could not be copied to %DST%
  pause
  exit /b 1
)
start "" "%DST%\$script:AeroExeName.exe" %*
"@
Set-Content -Path (Join-Path $packageDir "LANCER-AERO.cmd") -Value $launcherContent -Encoding ASCII

# 6. Métadonnées du package
$sandboxLabel = if ($NoSandbox) { "desactive (diagnostic)" } else { "active (bootstrap.exe + AERO.dll)" }
$info = @"
Package      : $($meta.PackageName)
Cible Rust   : $($meta.Target)
Architecture : $($meta.ArchLabel)
Profil Cargo : $Profile
CEF version  : $script:AeroCefVersion ($($meta.CefDirName))
Sandbox      : $sandboxLabel
Date (UTC)   : $((Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ"))
"@
Set-Content -Path (Join-Path $packageDir "BUILD_INFO.txt") -Value $info -Encoding UTF8

# 7. Vérification stricte des fichiers indispensables
$requiredFiles = @(
    "$script:AeroExeName.exe",
    "$script:AeroExeName.exe.manifest",
    "libcef.dll",
    "chrome_elf.dll",
    "icudtl.dat",
    "resources.pak",
    "v8_context_snapshot.bin",
    "locales\en-GB.pak",
    "locales\fr.pak",
    "filters\easylist.list",
    "filters\danger.list",
    "LICENSE",
    "THIRD_PARTY.md"
)
if (-not $NoSandbox) {
    $requiredFiles += "$script:AeroExeName.dll"
}

$missing = @($requiredFiles | Where-Object { -not (Test-Path (Join-Path $packageDir $_)) })
if ($missing.Count -gt 0) {
    throw "Package incomplet — fichiers manquants : $($missing -join ', ')"
}

Write-Host "Package prêt et vérifié : $packageDir" -ForegroundColor Green

# 8. Installateur : le programme, son icône, puis le package à sa suite
if ($Profile -eq "release" -and -not $NoSandbox) {
    $setup = Join-Path (Split-Path $packageDir) "AERO-Setup-$($meta.DistSubdir -replace 'windows-').exe"
    # Pas « AERO-Setup.exe » : Windows ne distingue pas les majuscules, ce serait le même fichier.
    $stub = Join-Path $buildDir "setup-stub.exe"
    Copy-Item (Join-Path $buildDir "$script:AeroSetupName.exe") $stub -Force
    foreach ($file in $stub, (Join-Path $packageDir "$script:AeroExeName.dll")) {
        if ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($file)).Contains($env:USERPROFILE)) {
            throw "$file contient le dossier personnel de ce compte : à ne pas publier."
        }
    }
    & (Join-Path $PSScriptRoot "set-icon.ps1") -Exe $stub -Ico (Join-Path $script:AeroRoot "assets\brand\aero.ico")
    # Un programme à fenêtre ne fait pas attendre PowerShell de lui-même.
    $run = Start-Process $stub -ArgumentList "--pack", "`"$packageDir`"", "`"$setup`"" -Wait -PassThru
    if ($run.ExitCode -ne 0) { throw "L'installateur n'a pas pu être fabriqué." }
    Write-Host "Installateur prêt : $setup" -ForegroundColor Green
}
