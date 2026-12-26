# Utilitaires communs pour les scripts Windows d'AERO.
# Aucun chemin utilisateur n'est codé en dur.

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

# Racine du projet détectée dynamiquement depuis scripts/win/common.ps1
$script:AeroRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path

# Charger la surcharge locale optionnelle si présente
$localEnvFile = Join-Path $script:AeroRoot "config\aero.env.ps1"
if (Test-Path $localEnvFile) {
    . $localEnvFile
}

# Version CEF alignée sur Cargo.toml (cef = "=158.1.1+158.0.7")
$script:AeroCefVersion = "158.0.7"
$script:AeroCrateName = "aero"
# Installateur, et navigateur sans sandbox avec -NoSandbox.
$script:AeroSetupName = "aero-setup"
$script:AeroExeName = "AERO"

# Emplacements locaux par défaut (disque NTFS local Windows)
if (-not $env:AERO_CARGO_TARGET_DIR) {
    $env:AERO_CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA "AERO-Build\target"
}
if (-not $env:AERO_CEF_PATH) {
    $env:AERO_CEF_PATH = Join-Path $env:LOCALAPPDATA "AERO-Build\cef"
}
if (-not $env:AERO_LOCAL_RUN_DIR) {
    $env:AERO_LOCAL_RUN_DIR = Join-Path $env:LOCALAPPDATA "AERO"
}
if (-not $env:AERO_DIST_DIR) {
    $env:AERO_DIST_DIR = Join-Path $script:AeroRoot "dist"
}

# Export vers les variables standard lues par Cargo et cef-dll-sys
$env:CARGO_TARGET_DIR = $env:AERO_CARGO_TARGET_DIR
$env:CEF_PATH = $env:AERO_CEF_PATH

# Le compilateur écrit dans le programme le chemin des bibliothèques Rust, donc le nom du compte
# Windows : « ~ » le remplace. S'ajoute aux options de .cargo/config.toml.
function Get-AeroCargoPrivacy([string]$Target) {
    @("--config", "target.$Target.rustflags=['--remap-path-prefix=$($env:USERPROFILE)=~']")
}

# Ajouter ~/.cargo/bin au PATH de la session si présent
$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if ((Test-Path $cargoBin) -and ($env:PATH -notlike "*$cargoBin*")) {
    $env:PATH = "$cargoBin;$env:PATH"
}

# Ajouter CMake s'il est installé hors PATH global (ex. Program Files ou Build Tools VS)
if (-not (Get-Command cmake -ErrorAction SilentlyContinue)) {
    $cmakeCandidates = @(
        "${env:ProgramFiles}\CMake\bin",
        "${env:ProgramFiles(x86)}\CMake\bin",
        "${env:ProgramFiles(x86)}\Microsoft Visual Studio\2022\BuildTools\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin",
        "${env:ProgramFiles}\Microsoft Visual Studio\2022\BuildTools\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin",
        "${env:ProgramFiles}\Microsoft Visual Studio\2022\Community\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin"
    )
    foreach ($dir in $cmakeCandidates) {
        if (Test-Path (Join-Path $dir "cmake.exe")) {
            $env:PATH = "$dir;$env:PATH"
            break
        }
    }
}

# Ajouter LLVM / clang-cl s'il est installé hors PATH global (requis par aws-lc-sys sur Windows ARM64)
if (-not (Get-Command clang-cl -ErrorAction SilentlyContinue)) {
    $llvmCandidates = @(
        "${env:ProgramFiles}\LLVM\bin",
        "${env:ProgramFiles(x86)}\Microsoft Visual Studio\2022\BuildTools\VC\Tools\Llvm\ARM64\bin",
        "${env:ProgramFiles(x86)}\Microsoft Visual Studio\2022\BuildTools\VC\Tools\Llvm\x64\bin",
        "${env:ProgramFiles(x86)}\Microsoft Visual Studio\2022\BuildTools\VC\Tools\Llvm\bin",
        "${env:ProgramFiles}\Microsoft Visual Studio\2022\BuildTools\VC\Tools\Llvm\ARM64\bin"
    )
    foreach ($dir in $llvmCandidates) {
        if (Test-Path (Join-Path $dir "clang-cl.exe")) {
            $env:PATH = "$dir;$env:PATH"
            break
        }
    }
}

function Get-AeroVsInstallPath {
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    if (-not (Test-Path $vswhere)) {
        return $null
    }
    $path = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
    if (-not $path) {
        $path = & $vswhere -latest -products * -property installationPath 2>$null
    }
    if ($path -and (Test-Path $path)) {
        return $path.Trim()
    }
    return $null
}

function Import-AeroMsvcEnv {
    param(
        [Parameter(Mandatory = $true)]
        [ValidateSet("aarch64-pc-windows-msvc", "x86_64-pc-windows-msvc")]
        [string]$Target
    )

    $vsPath = Get-AeroVsInstallPath
    if (-not $vsPath) {
        throw "Visual Studio / Build Tools C++ introuvable. Exécutez scripts\win\setup-tools.ps1 pour vérifier les prérequis."
    }

    $vcvarsAll = Join-Path $vsPath "VC\Auxiliary\Build\vcvarsall.bat"
    if (-not (Test-Path $vcvarsAll)) {
        throw "vcvarsall.bat introuvable dans $vsPath."
    }

    $hostArch = $env:PROCESSOR_ARCHITECTURE.ToUpperInvariant()
    if ($Target -eq "aarch64-pc-windows-msvc") {
        $vcArg = if ($hostArch -eq "ARM64") { "arm64" } else { "amd64_arm64" }
    } else {
        $vcArg = if ($hostArch -eq "ARM64") { "arm64_amd64" } else { "amd64" }
    }

    Write-Host "Initialisation MSVC ($vcArg) depuis $vsPath..." -ForegroundColor Cyan
    $output = cmd /c "`"$vcvarsAll`" $vcArg >nul && set"
    if ($LASTEXITCODE -ne 0) {
        throw "Échec de l'initialisation MSVC pour '$vcArg' (composant ARM64 ou x64 manquant dans Visual Studio Build Tools ?)."
    }

    foreach ($line in $output) {
        if ($line -match "^([^=]+)=(.*)$") {
            [System.Environment]::SetEnvironmentVariable($Matches[1], $Matches[2], "Process")
        }
    }
}

function Assert-AeroCommand {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Name,
        [string]$Hint = ""
    )
    if (-not (Get-Command $Name -ErrorAction SilentlyContinue)) {
        $msg = "Outil requis introuvable : '$Name'."
        if ($Hint) { $msg += " $Hint" }
        throw $msg
    }
}

function Get-AeroCefArchDirName {
    param(
        [Parameter(Mandatory = $true)]
        [ValidateSet("aarch64-pc-windows-msvc", "x86_64-pc-windows-msvc")]
        [string]$Target
    )
    if ($Target -eq "aarch64-pc-windows-msvc") {
        return "cef_windows_aarch64"
    }
    return "cef_windows_x86_64"
}

function Get-AeroPackageMeta {
    param(
        [Parameter(Mandatory = $true)]
        [ValidateSet("aarch64-pc-windows-msvc", "x86_64-pc-windows-msvc")]
        [string]$Target
    )
    if ($Target -eq "aarch64-pc-windows-msvc") {
        return [pscustomobject]@{
            Target      = $Target
            DistSubdir  = "windows-arm64"
            PackageName = "AERO-Windows-ARM64"
            CefDirName  = "cef_windows_aarch64"
            ArchLabel   = "ARM64"
        }
    }
    return [pscustomobject]@{
        Target      = $Target
        DistSubdir  = "windows-x64"
        PackageName = "AERO-Windows-x64"
        CefDirName  = "cef_windows_x86_64"
        ArchLabel   = "x64"
    }
}
