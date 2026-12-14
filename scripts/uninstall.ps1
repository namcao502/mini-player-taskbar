# Mini Player uninstaller, run from "Apps & features" or directly. Hides and unregisters the
# deskband (per user, no UAC), restarts Explorer to release the DLL, then deletes the install folder.
# ASCII only.

& {
    $ErrorActionPreference = 'Stop'
    $clsid = '{18288a0f-d0a9-4fa1-8e9f-909409ace35f}'
    $root = Join-Path $env:LOCALAPPDATA 'Programs\MiniPlayer'

    # Take the band off the taskbar first; failure here is harmless (unregistering removes it anyway).
    try {
        if (-not ('MiniPlayerSetup.TrayDeskBandHide' -as [type])) {
            Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
namespace MiniPlayerSetup {
    [ComImport, Guid("6D67E846-5B9C-4db8-9CBC-DDE12F4254F1"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ITrayDeskBandHide {
        void ShowDeskBand(ref Guid clsid);
        void HideDeskBand(ref Guid clsid);
        void IsDeskBandShown(ref Guid clsid);
        void DeskBandRegistrationChanged();
    }
    [ComImport, Guid("E6442437-6C68-4f52-94DD-2CFED267EFB9")]
    class TrayDeskBandHideClass { }
    public static class TrayDeskBandHide {
        public static void Hide(Guid clsid) {
            ITrayDeskBandHide band = (ITrayDeskBandHide)new TrayDeskBandHideClass();
            band.HideDeskBand(ref clsid);
        }
    }
}
'@
        }
        [MiniPlayerSetup.TrayDeskBandHide]::Hide([Guid]$clsid)
    } catch {
        Write-Host "Could not hide the toolbar: $($_.Exception.Message)"
    }

    # The DLL path is what regsvr32 /u needs; take it from the registration, else search the folder.
    $dll = (Get-ItemProperty "Registry::HKEY_CURRENT_USER\Software\Classes\CLSID\$clsid\InprocServer32" -ErrorAction SilentlyContinue).'(default)'
    if (-not $dll -or -not (Test-Path $dll)) {
        $dll = Get-ChildItem $root -Recurse -Filter miniplayer_band.dll -ErrorAction SilentlyContinue |
            Select-Object -First 1 -ExpandProperty FullName
    }
    if ($dll) {
        Write-Host 'Unregistering the deskband...'
        # regsvr32 is a GUI app: PowerShell neither waits for it nor sets $LASTEXITCODE.
        $proc = Start-Process regsvr32.exe -ArgumentList '/u', '/s', "`"$dll`"" -Wait -PassThru
        if ($proc.ExitCode -ne 0) { throw "regsvr32 /u failed (exit code $($proc.ExitCode)). Nothing was removed." }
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
