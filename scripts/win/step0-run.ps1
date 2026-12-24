<#
.SYNOPSIS
    Lance un prototype de l'etape 0 depuis la copie locale NTFS (%LOCALAPPDATA%\AERO\step0).
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\win\step0-run.ps1 -Mode render -Backend win -Out docs\step0\measurements\render-win.json -Wait
#>
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet("render", "icons", "shell", "bridge", "bench")]
    [string]$Mode,

    [ValidateSet("aarch64-pc-windows-msvc", "x86_64-pc-windows-msvc")]
    [string]$Target = "aarch64-pc-windows-msvc",

    [string]$Backend = "win",
    [string]$Out = "",
    [int]$Tabs = 10,
    [int]$Cycles = 3,
    [double]$DpiScale = 1.0,
    [int]$HoldMs = 0,
    [int]$AutoExitMs = 0,
    [switch]$Demo,
    [switch]$NativeTitlebar,
    [switch]$AllLive,
    [switch]$Wait,
    [int]$TimeoutSec = 240,
    [switch]$KillExisting
)

. (Join-Path $PSScriptRoot "common.ps1")

$archLabel = if ($Target -eq "aarch64-pc-windows-msvc") { "ARM64" } else { "x64" }
$localDir = Join-Path $env:AERO_LOCAL_RUN_DIR "step0\AERO-STEP0-$archLabel"
$exePath = Join-Path $localDir "AERO-STEP0.exe"
if (-not (Test-Path $exePath)) {
    throw "Prototype non deploye : $exePath. Lancez d'abord scripts\win\step0-build.ps1 -Target $Target."
}

if ($KillExisting) {
    Get-Process -Name "AERO-STEP0" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 400
}

$launchArgs = @("--mode=$Mode")
if ($Mode -in @("render", "icons")) { $launchArgs += "--backend=$Backend" }
if ($Out) { $launchArgs += "--out=$Out" }
if ($Mode -eq "bench") { $launchArgs += @("--tabs=$Tabs", "--cycles=$Cycles") }
if ($DpiScale -ne 1.0) { $launchArgs += "--dpi-scale=$DpiScale" }
if ($HoldMs -gt 0) { $launchArgs += "--hold-ms=$HoldMs" }
if ($AutoExitMs -gt 0) { $launchArgs += "--auto-exit-ms=$AutoExitMs" }
if ($Demo) { $launchArgs += "--demo" }
if ($Mode -eq "shell" -and $NativeTitlebar) { $launchArgs += "--native-titlebar" }
if ($Mode -eq "bench" -and $AllLive) { $launchArgs += "--all-live" }

$logDir = Join-Path $env:AERO_LOCAL_RUN_DIR "step0\logs"
New-Item -ItemType Directory -Path $logDir -Force | Out-Null
$stamp = Get-Date -Format "yyyyMMdd-HHmmss-fff"
$stdoutPath = Join-Path $logDir "$Mode-$stamp.out.log"
$stderrPath = Join-Path $logDir "$Mode-$stamp.err.log"

Write-Host "Lancement : $exePath $($launchArgs -join ' ')"
$proc = Start-Process -FilePath $exePath -ArgumentList $launchArgs -WorkingDirectory $localDir -PassThru -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath

if ($Wait) {
    $exited = $proc.WaitForExit($TimeoutSec * 1000)
    if (-not $exited) {
        Write-Host "TIMEOUT apres $TimeoutSec s - arret force du processus $($proc.Id)." -ForegroundColor Red
        & taskkill /PID $proc.Id /T /F | Out-Null
        Start-Sleep -Milliseconds 500
        Get-Process -Name "AERO-STEP0" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    }
    if (Test-Path $stdoutPath) { Get-Content $stdoutPath -ErrorAction SilentlyContinue | ForEach-Object { Write-Output $_ } }
    if (Test-Path $stderrPath) {
        $err = Get-Content $stderrPath -ErrorAction SilentlyContinue
        if ($err) { $err | ForEach-Object { Write-Output ("STDERR: " + $_) } }
    }
    if ($exited) {
        Write-Output "EXIT_CODE=$($proc.ExitCode)"
        exit $proc.ExitCode
    }
    exit 124
}
Write-Output "PID=$($proc.Id)"
