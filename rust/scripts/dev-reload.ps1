# Build the Rust band, restart Explorer (it locks the loaded DLL), and swap the fresh DLL
# into deploy/ -- the path dev-register.ps1 registers -- so no re-registration is needed.
$ErrorActionPreference = 'Stop'
$root   = Split-Path $PSScriptRoot -Parent
$built  = Join-Path $root 'target\release\miniplayer_band.dll'
$deploy = Join-Path $root 'deploy'
$target = Join-Path $deploy 'miniplayer_band.dll'

cargo build --release --manifest-path (Join-Path $root 'Cargo.toml')
if ($LASTEXITCODE -ne 0) { Write-Host 'cargo build failed'; exit 1 }
New-Item -ItemType Directory -Force $deploy | Out-Null

Stop-Process -Name explorer -Force -ErrorAction SilentlyContinue
$ok = $false
for ($i = 0; $i -lt 100; $i++) {
  try { Copy-Item $built $target -Force -ErrorAction Stop; $ok = $true; break }
  catch { Start-Sleep -Milliseconds 50 }   # retry until we win the lock before Explorer reloads
}
if (-not (Get-Process -Name explorer -ErrorAction SilentlyContinue)) { Start-Process explorer }
if (-not $ok) { Write-Host 'FAILED to win the DLL lock'; exit 1 }
Write-Host "swapped, explorer restarted. DLL: $((Get-Item $target).LastWriteTime)"
