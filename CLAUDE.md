# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

A Windows taskbar **deskband**: a native COM in-proc server written in Rust (repo root, crate
`miniplayer-band`, output `miniplayer_band.dll`) that docks *inside* the Windows 10 taskbar and
shows the current media session: track title + artist on two rows, with the text itself acting
as three invisible click zones (left 1/4 previous, middle play/pause, right 1/4 next). It reads
the active session through Windows SMTC (System Media Transport Controls) over WinRT,
event-driven. Works with any app that reports to SMTC (YouTube Music in a browser, Spotify, ...).
The mouse wheel over the band changes system volume.

**Windows 10 only.** Deskbands were removed from the Windows 11 taskbar; the DLL never loads
there. x64 only.

History: versions up to 1.1.1 were a C# `net48` band (CSDeskBand, CLSID
`{d7b2e4a1-3f56-4c8b-9e0d-2a6c1f5b8e44}`, registered with RegAsm). It was removed from the repo;
the installer still detects and unregisters it on machines that have it.

## Commands

All from the repo root:

- Test: `cargo test` (unit tests cover `src/logic/` and a few pure helpers).
- Build: `cargo build --release` -> `target\release\miniplayer_band.dll`.
- Dev register (once, HKCU, no admin): `scripts\dev-register.ps1` registers `deploy\miniplayer_band.dll`.
- Rebuild while loaded: `scripts\dev-reload.ps1` builds, stops Explorer, copies the DLL into
  `deploy\`, restarts Explorer. Explorer keeps the DLL locked while it is loaded (it unloads it
  only ~7 minutes after the toolbar is turned off), so a plain copy fails.
- Enable: right-click the taskbar > Toolbars > Mini Player.

CI: `.github/workflows/build-and-test.yml` runs `cargo test` on `windows-latest`.
`.github/workflows/release.yml` runs on a `v*` tag: test, build with `MINIPLAYER_VERSION` = tag
without `v` (read by `option_env!` in `src/sys/update.rs`; a local build reports the
`Cargo.toml` version), and publish `install.ps1`, `MiniPlayer-win10-x64.zip`
(DLL + `uninstall.ps1` + `VERSION.txt`) and `SHA256SUMS.txt`.

## Layout

| Path | Holds |
|---|---|
| `src/lib.rs` | DLL exports (`DllGetClassObject`, `DllCanUnloadNow`, `DllRegisterServer`, ...), CLSID `{18288a0f-d0a9-4fa1-8e9f-909409ace35f}`, live-object count. Never change the CLSID: installed copies and the installer use it. |
| `src/registry.rs` | Self-registration in HKCU (CLSID keys + CATID_DeskBand), drops Explorer's component-category cache. |
| `src/band.rs` | The COM object: `IDeskBand2`, `IDockingWindow`, `IOleWindow`, `IObjectWithSite`, `IPersistStream`. Creates the player window. |
| `src/player/` | The band window: `mod.rs` (state, wndproc, timers, SMTC snapshots), `paint.rs`, `input.rs` (zones, tooltip, seek, wheel, mute, hotkeys, readout), `menu.rs` (right-click menu, copy, update check), `theme.rs` (taskbar color, hidden listener window). |
| `src/smtc.rs` | SMTC worker thread (MTA). Talks to the UI only through a channel + `PostMessage`. |
| `src/sys/` | Thin Win32 wrappers: `taskbar.rs` (color sample, height), `tooltip.rs`, `volume.rs` (Core Audio), `clipboard.rs`, `update.rs` (WinHTTP + installer launch). |
| `src/logic/` | Pure, unit-tested logic: session pick, timeline/progress, layout and row split, color, version compare, click zones. Put new logic here, keep the Win32 side a thin caller. |
| `scripts/dev-register.ps1`, `scripts/dev-reload.ps1` | Dev loop (see Commands). |
| `scripts/install.ps1`, `scripts/uninstall.ps1` | `irm ... \| iex` installer and its uninstaller. ASCII only (text piped through `iex` may be decoded with the wrong code page). |

## Installer

- One folder per version under `%LOCALAPPDATA%\Programs\MiniPlayer\<version>`: Explorer locks the
  loaded DLL, so an update cannot overwrite it. On update the installer restarts Explorer, then
  deletes the old folders.
- Registers with `regsvr32 /s` (HKCU, no UAC). `regsvr32` is a GUI app: use
  `Start-Process -Wait -PassThru` and check `ExitCode`; `$LASTEXITCODE` is never set.
- If the old .NET band is registered (`CodeBase` under its CLSID), one UAC prompt runs
  `RegAsm /unregister` on it, then Explorer restarts so it leaves the taskbar.
- Fresh install or migration calls `ITrayDeskBand.ShowDeskBand`, which shows Windows' own
  "enable this toolbar?" confirmation. `HideDeskBand` (used by the uninstaller) does not prompt.
- `MINIPLAYER_INSTALL_BASE` points the installer at a local folder of release assets for testing.

## Traps (most learned the hard way)

- **A panic crossing the COM shim aborts Explorer.** No `unwrap` / `expect` / unchecked indexing
  in code that runs inside Explorer; the wndproc is wrapped in `catch_unwind`.
- **windows-rs 0.101 requires `#[implement]` objects to be `Send + Sync`**: band fields are
  atomics or wrapped in `ApartmentBound`. Trait impls go on `Band_Impl`; WinRT async waits use
  `.join()`.
- **Paint only through `BeginBufferedPaint` + `BufferedPaintSetAlpha(255)`.** Plain GDI leaves the
  alpha byte at 0, which the composited taskbar renders as nearly invisible.
- `draw_text` clips with `IntersectClipRect`: keep it wrapped in `SaveDC` / `RestoreDC`, or
  everything drawn after it (the progress bar) is clipped away.
- `GetBandInfo` must clear `DBIM_TITLE`, or Explorer draws a caption beside the band. The name in
  the Toolbars menu comes from the registry.
- **Child windows get no broadcasts** (`WM_SETTINGCHANGE`, `WM_THEMECHANGED`,
  `WM_DWMCOLORIZATIONCOLORCHANGED`), so a hidden top-level window listens, plus WTS session
  notifications for unlock.
- **The taskbar color sample can fail**, and a failure must never become a color: the screen
  cannot be read while the workstation is locked, and an auto-hidden taskbar is mostly
  off-screen (reads as transparent black). Keep the current colors and retry; a periodic poll
  is the safety net that lets a wrong color heal. Text color follows the sampled background.
- **The UI thread never blocks on WinRT.** SMTC lives on its own MTA thread; snapshots arrive by
  `PostMessage`. On band close the UI joins the worker (the DLL must not unload under a running
  thread), so a WinRT call that never returns would stall Explorer.
- An empty title or a transient null session while skipping tracks is debounced (800ms) so the
  old track stays shown instead of flashing "No media".
- Only rows that overflow scroll on hover; the volume / mute readout on row 2 never scrolls.
  Row widths are measured with `DrawTextW(DT_CALCRECT)`.
- Background threads (update check) count as live objects so `DllCanUnloadNow` keeps the DLL
  mapped while they run.
- Global hotkeys Ctrl+Left/Right (prev/next, no repeat) and Ctrl+Up/Down (volume) are
  system-wide on purpose (user's choice), so they replace word-jump in every app.
- The update check uses WinHTTP `HEAD` on `releases/latest` and reads the `.../tag/vX.Y.Z`
  redirect: no API, no JSON.
