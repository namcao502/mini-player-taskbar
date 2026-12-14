# Mini Player installer. Run in PowerShell:
#   irm https://github.com/namcao502/mini-player-taskbar/releases/latest/download/install.ps1 | iex
# Installs into %LOCALAPPDATA%\Programs\MiniPlayer\<version>, registers the deskband (one UAC
# prompt: RegAsm writes HKLM) and adds it to "Apps & features". Windows 10 only.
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
    $clsid = '{d7b2e4a1-3f56-4c8b-9e0d-2a6c1f5b8e44}'
    $root = Join-Path $env:LOCALAPPDATA 'Programs\MiniPlayer'
    $regAsm = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\RegAsm.exe'

    # Deskbands were removed from the Windows 11 taskbar; the DLL would never load.
    if ([Environment]::OSVersion.Version.Build -ge 22000) {
        throw 'Mini Player needs Windows 10: Windows 11 no longer supports taskbar toolbars (deskbands).'
    }
    if (-not (Test-Path $regAsm)) { throw ".NET Framework 4.8 (64-bit) was not found: $regAsm is missing." }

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
        $dll = Join-Path $installDir 'MiniPlayerBand.dll'
        New-Item -ItemType Directory -Force $installDir | Out-Null
        Copy-Item "$temp\unzipped\*" $installDir -Force
        Copy-Item "$temp\unzipped\uninstall.ps1" $root -Force

        # Whatever is registered now: an older install, or a dev build's bin folder.
        $oldDll = $null
        $codeBase = (Get-ItemProperty "Registry::HKEY_CLASSES_ROOT\CLSID\$clsid\InprocServer32" -ErrorAction SilentlyContinue).CodeBase
        if ($codeBase) { $oldDll = ([Uri]$codeBase).LocalPath }
        $isUpdate = [bool]$oldDll

        # A .cmd run elevated, so the whole registration costs a single UAC prompt.
        $cmd = Join-Path $temp 'register.cmd'
        $lines = @('@echo off')
        if ($oldDll -and (Test-Path $oldDll) -and $oldDll -ne $dll) { $lines += "`"$regAsm`" /unregister `"$oldDll`" >nul" }
        $lines += "`"$regAsm`" /codebase `"$dll`" >nul || exit /b 1"
        Set-Content $cmd $lines -Encoding Ascii
        Write-Host 'Registering the deskband (accept the administrator prompt)...'
        $proc = Start-Process cmd.exe -ArgumentList '/c', "`"$cmd`"" -Verb RunAs -Wait -PassThru -WindowStyle Hidden
        if ($proc.ExitCode -ne 0) { throw "RegAsm failed (exit code $($proc.ExitCode)). The deskband is not registered." }

        # Restart Explorer so it drops the old DLL; only then are older version folders deletable.
        if ($isUpdate) {
            Write-Host 'Restarting Explorer to load the new version...'
            Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
            Start-Sleep -Seconds 2
            if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer }
            Get-ChildItem $root -Directory | Where-Object { $_.Name -ne $version } |
                Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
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
        if ($isUpdate) {
            Write-Host 'If the toolbar is not showing: right-click the taskbar > Toolbars > Mini Player.'
        } else {
            Write-Host 'Turn it on: right-click the taskbar > Toolbars > Mini Player.'
        }
    } finally {
        Remove-Item -Recurse -Force $temp -ErrorAction SilentlyContinue
    }
}
