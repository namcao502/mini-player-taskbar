# Register the deploy/ copy of the band (HKCU, no admin needed).
$ErrorActionPreference = 'Stop'
$dll = Join-Path (Split-Path $PSScriptRoot -Parent) 'deploy\miniplayer_band.dll'
if (-not (Test-Path $dll)) { Write-Host "missing $dll -- run dev-reload.ps1 first"; exit 1 }
# regsvr32 is a GUI app: PowerShell neither waits for it nor sets $LASTEXITCODE.
$proc = Start-Process regsvr32.exe -ArgumentList '/s', "`"$dll`"" -Wait -PassThru
if ($proc.ExitCode -ne 0) { Write-Host "regsvr32 failed ($($proc.ExitCode))"; exit 1 }
Write-Host "registered $dll"
