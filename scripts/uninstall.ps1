# Mini Player uninstaller, run from "Apps & features" or directly. Unregisters the deskband
# (one UAC prompt), restarts Explorer to release the DLL, then deletes the install folder.

& {
    $ErrorActionPreference = 'Stop'
    $clsid = '{d7b2e4a1-3f56-4c8b-9e0d-2a6c1f5b8e44}'
    $root = Join-Path $env:LOCALAPPDATA 'Programs\MiniPlayer'
    $regAsm = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\RegAsm.exe'

    $codeBase = (Get-ItemProperty "Registry::HKEY_CLASSES_ROOT\CLSID\$clsid\InprocServer32" -ErrorAction SilentlyContinue).CodeBase
    if ($codeBase) {
        $dll = ([Uri]$codeBase).LocalPath
        Write-Host 'Unregistering the deskband (accept the administrator prompt)...'
        $proc = Start-Process $regAsm -ArgumentList '/unregister', "`"$dll`"" -Verb RunAs -Wait -PassThru -WindowStyle Hidden
        if ($proc.ExitCode -ne 0) { throw "RegAsm failed (exit code $($proc.ExitCode)). Nothing was removed." }
    }

    # Explorer keeps the DLL loaded for its whole lifetime; only a restart unlocks the folder.
    Write-Host 'Restarting Explorer...'
    Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Seconds 2
    if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer }

    Remove-Item 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\MiniPlayer' -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
    if (Test-Path $root) { Write-Host "Some files are still in use; delete $root after signing out." }
    Write-Host 'Mini Player was uninstalled.'
}
