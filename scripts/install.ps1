# Mini Player installer. Run in PowerShell:
#   irm https://github.com/namcao502/mini-player-taskbar/releases/latest/download/install.ps1 | iex
# Installs into %LOCALAPPDATA%\Programs\MiniPlayer\<version>, registers the deskband per user
# (regsvr32 writes HKCU, no UAC) and adds it to "Apps & features". Migrating from the old .NET
# band costs one UAC prompt (RegAsm /unregister writes HKLM). Windows 10 only.
# ASCII only: text piped through "irm | iex" may be decoded with the wrong code page.

& {
    $ErrorActionPreference = 'Stop'
    # Windows PowerShell 5 downloads very slowly while drawing a progress bar.
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    # MINIPLAYER_INSTALL_BASE points at a local folder of release assets, for testing.
    $base = 'https://github.com/namcao502/mini-player-taskbar/releases/latest/download'
    if ($env:MINIPLAYER_INSTALL_BASE) { $base = $env:MINIPLAYER_INSTALL_BASE }
    $zipName = 'MiniPlayer-win10-x64.zip'
    $clsid = '{18288a0f-d0a9-4fa1-8e9f-909409ace35f}'
    $legacyClsid = '{d7b2e4a1-3f56-4c8b-9e0d-2a6c1f5b8e44}'
    $root = Join-Path $env:LOCALAPPDATA 'Programs\MiniPlayer'
    $regAsm = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\RegAsm.exe'

    # Deskbands were removed from the Windows 11 taskbar; the DLL would never load.
    if ([Environment]::OSVersion.Version.Build -ge 22000) {
        throw 'Mini Player needs Windows 10: Windows 11 no longer supports taskbar toolbars (deskbands).'
    }

    $temp = Join-Path ([IO.Path]::GetTempPath()) ('miniplayer-install-' + [Guid]::NewGuid())
    New-Item -ItemType Directory -Force $temp | Out-Null
    try {
        Write-Host 'Downloading Mini Player...'
        if (Test-Path $base) {
            Copy-Item (Join-Path $base $zipName), (Join-Path $base 'SHA256SUMS.txt') $temp
        } else {
            Invoke-WebRequest "$base/$zipName" -OutFile "$temp\$zipName" -UseBasicParsing
            Invoke-WebRequest "$base/SHA256SUMS.txt" -OutFile "$temp\SHA256SUMS.txt" -UseBasicParsing
        }
        $expected = Get-Content "$temp\SHA256SUMS.txt" |
            Where-Object { ($_ -split '\s+')[1] -eq $zipName } |
            ForEach-Object { ($_ -split '\s+')[0] } | Select-Object -First 1
        $actual = (Get-FileHash "$temp\$zipName" -Algorithm SHA256).Hash
        if (-not $expected -or $actual -ne $expected) {
            throw "Checksum mismatch for $zipName (expected '$expected', got '$actual'). Nothing was installed."
        }

        # One folder per version: Explorer locks the loaded DLL, so an update cannot overwrite it.
        Expand-Archive "$temp\$zipName" -DestinationPath "$temp\unzipped"
        $version = (Get-Content "$temp\unzipped\VERSION.txt" | Select-Object -First 1).Trim()
        $installDir = Join-Path $root $version
        $dll = Join-Path $installDir 'miniplayer_band.dll'
        New-Item -ItemType Directory -Force $installDir | Out-Null
        Copy-Item "$temp\unzipped\*" $installDir -Force
        Copy-Item "$temp\unzipped\uninstall.ps1" $root -Force

        # A registered Rust band means update; a registered .NET band means migration.
        $rustDll = (Get-ItemProperty "Registry::HKEY_CURRENT_USER\Software\Classes\CLSID\$clsid\InprocServer32" -ErrorAction SilentlyContinue).'(default)'
        $isUpdate = [bool]$rustDll
        $legacyCodeBase = (Get-ItemProperty "Registry::HKEY_CLASSES_ROOT\CLSID\$legacyClsid\InprocServer32" -ErrorAction SilentlyContinue).CodeBase
        $legacyDll = $null
        if ($legacyCodeBase) { $legacyDll = ([Uri]$legacyCodeBase).LocalPath }

        if ($legacyDll) {
            if ((Test-Path $regAsm) -and (Test-Path $legacyDll)) {
                Write-Host 'Removing the old .NET band (accept the administrator prompt)...'
                $proc = Start-Process $regAsm -ArgumentList '/unregister', "`"$legacyDll`"" -Verb RunAs -Wait -PassThru -WindowStyle Hidden
                if ($proc.ExitCode -ne 0) { throw "RegAsm /unregister failed (exit code $($proc.ExitCode)). Nothing was changed." }
            } else {
                Write-Host "The old .NET band is registered but its files are gone; delete HKLM\SOFTWARE\Classes\CLSID\$legacyClsid as administrator to clear it."
            }
        }

        # regsvr32 is a GUI app: PowerShell neither waits for it nor sets $LASTEXITCODE.
        Write-Host 'Registering the deskband...'
        $proc = Start-Process regsvr32.exe -ArgumentList '/s', "`"$dll`"" -Wait -PassThru
        if ($proc.ExitCode -ne 0) { throw "regsvr32 failed (exit code $($proc.ExitCode)). The deskband is not registered." }

        # Explorer keeps the old DLL (Rust or .NET) loaded; restart it, and only then are old
        # version folders deletable. The .NET band also leaves the taskbar only on this restart.
        if ($isUpdate -or $legacyDll) {
            Write-Host 'Restarting Explorer to unload the old version...'
            Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
            Start-Sleep -Seconds 2
            if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer }
            # The tray must exist again before ShowDeskBand below can reach it.
            Start-Sleep -Seconds 3
            Get-ChildItem $root -Directory | Where-Object { $_.Name -ne $version } |
                Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
        }
        if (-not $isUpdate) {
            # Ask Windows to show the "enable toolbar?" prompt; failure only costs the manual toolbar step.
            try {
                if (-not ('MiniPlayerSetup.TrayDeskBand' -as [type])) {
                    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
namespace MiniPlayerSetup {
    [ComImport, Guid("6D67E846-5B9C-4db8-9CBC-DDE12F4254F1"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ITrayDeskBand {
        void ShowDeskBand(ref Guid clsid);
        void HideDeskBand(ref Guid clsid);
        void IsDeskBandShown(ref Guid clsid);
        void DeskBandRegistrationChanged();
    }
    [ComImport, Guid("E6442437-6C68-4f52-94DD-2CFED267EFB9")]
    class TrayDeskBandClass { }
    public static class TrayDeskBand {
        public static void Show(Guid clsid) {
            ITrayDeskBand band = (ITrayDeskBand)new TrayDeskBandClass();
            band.DeskBandRegistrationChanged();
            band.ShowDeskBand(ref clsid);
        }
    }
}
'@
                }
                [MiniPlayerSetup.TrayDeskBand]::Show([Guid]$clsid)
            } catch {
                Write-Host "Could not ask Windows to show the toolbar: $($_.Exception.Message)"
            }
        }

        $uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\MiniPlayer'
        New-Item -Force $uninstallKey | Out-Null
        $uninstall = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$root\uninstall.ps1`""
        Set-ItemProperty $uninstallKey -Name DisplayName -Value 'Mini Player (taskbar)'
        Set-ItemProperty $uninstallKey -Name DisplayVersion -Value $version
        Set-ItemProperty $uninstallKey -Name Publisher -Value 'namcao502'
        Set-ItemProperty $uninstallKey -Name InstallLocation -Value $root
        Set-ItemProperty $uninstallKey -Name UninstallString -Value $uninstall
        Set-ItemProperty $uninstallKey -Name NoModify -Value 1 -Type DWord
        Set-ItemProperty $uninstallKey -Name NoRepair -Value 1 -Type DWord

        Write-Host "Mini Player $version installed to $installDir."
        Write-Host 'If the toolbar is not showing: right-click the taskbar > Toolbars > Mini Player.'
    } finally {
        Remove-Item -Recurse -Force $temp -ErrorAction SilentlyContinue
    }
}
