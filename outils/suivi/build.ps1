# Compile « AERO Suivi.exe » avec le compilateur C# fourni avec Windows et le depose dans Documents, a cote du dossier Aero.
$ErrorActionPreference = 'Stop'
$net = @('FrameworkArm64', 'Framework64') | ForEach-Object { "$env:windir\Microsoft.NET\$_\v4.0.30319" } | Where-Object { Test-Path "$_\csc.exe" } | Select-Object -First 1
$tmp = Join-Path $env:TEMP 'AERO Suivi.exe'
$cible = Join-Path (Split-Path (Split-Path (Split-Path $PSScriptRoot))) 'AERO Suivi.exe'
& "$net\csc.exe" /nologo /target:winexe /platform:anycpu /optimize+ /codepage:65001 /warnaserror+ "/out:$tmp" `
  "/win32manifest:$PSScriptRoot\Suivi.manifest" "/win32icon:$PSScriptRoot\Suivi.ico" "/resource:$PSScriptRoot\Suivi.xaml,Suivi.xaml" `
  "/lib:$net\WPF" /r:PresentationFramework.dll /r:PresentationCore.dll /r:WindowsBase.dll /r:System.Xaml.dll "$PSScriptRoot\Suivi.cs"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$test = Start-Process $tmp '--test' -PassThru -Wait
if ($test.ExitCode) { throw 'La verification interne a echoue' }
Copy-Item $tmp $cible -Force
Remove-Item $tmp
"Pret : $cible"
