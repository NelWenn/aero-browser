<#
.SYNOPSIS
    Déploie AERO-Windows-ARM64 dans un répertoire NTFS local (%LOCALAPPDATA%\AERO) et lance AERO.exe.
.DESCRIPTION
    Évite la lenteur des dossiers réseau et les blocages du sandbox Chromium sur ces chemins.
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\win\run-arm64.ps1
    powershell -ExecutionPolicy Bypass -File scripts\win\run-arm64.ps1 -Url "https://example.com"
#>
param(
    [string]$Url = ""
)

. (Join-Path $PSScriptRoot "common.ps1")

$meta = Get-AeroPackageMeta -Target "aarch64-pc-windows-msvc"
$packageDir = Join-Path $env:AERO_DIST_DIR "$($meta.DistSubdir)\$($meta.PackageName)"
$localDir = Join-Path $env:AERO_LOCAL_RUN_DIR $meta.PackageName
$exePath = Join-Path $localDir "$script:AeroExeName.exe"

if (-not (Test-Path (Join-Path $packageDir "$script:AeroExeName.exe"))) {
    throw "Package introuvable dans $packageDir. Lancez d'abord scripts\win\build-arm64.ps1."
}

New-Item -ItemType Directory -Path $localDir -Force | Out-Null
Write-Host "Synchronisation vers $localDir..." -ForegroundColor Cyan
robocopy "$packageDir" "$localDir" /MIR /NFL /NDL /NJH /NJS /NC /NS /NP | Out-Null
if ($LASTEXITCODE -ge 8) {
    throw "Échec de la copie locale vers $localDir (robocopy code $LASTEXITCODE)."
}

$launchArgs = @()
if ($Url) {
    $launchArgs += "--url=$Url"
}

Write-Host "Lancement de $exePath..." -ForegroundColor Green
if ($launchArgs.Count -gt 0) {
    Start-Process -FilePath $exePath -ArgumentList $launchArgs -WorkingDirectory $localDir
} else {
    Start-Process -FilePath $exePath -WorkingDirectory $localDir
}
