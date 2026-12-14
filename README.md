# Mini Player - Windows Taskbar Deskband

A tiny media player that docks **inside the Windows 10 taskbar**. It shows the
current track's title and artist on two rows, and the whole band acts as
invisible controls - click the **left / middle / right** of the title for
**previous / play-pause / next** - for any app that reports to Windows SMTC
(System Media Transport Controls): YouTube Music in a browser, Spotify, etc.

Scroll the mouse wheel over the band to change system volume.

Native Rust DLL, no .NET runtime needed.

> **Windows 10 only.** Deskbands (third-party taskbar toolbars) were **removed
> in Windows 11**, so the DLL will not load there. There is no Windows 11 build.

## Features

- Track title + artist on two rows (long rows scroll while hovered; dims while paused;
  collapses to one row on a taskbar too short for two)
- Gesture controls on the title: **left = previous, middle = play/pause, right = next**.
  Rest the pointer on a zone and a tooltip above the taskbar names it, anchored at that
  zone's left edge so it also shows where the split is. The pointer turns into a hand over
  the band. At rest the band is plain taskbar text - no buttons, no highlight
- Progress bar along the bottom edge - click it to seek within the track
- Mouse wheel over the band changes system volume by 2 units per notch (no OSD banner)
- Middle-click to mute / unmute. Volume and mute both report on the second row and keep
  the track title on the first
- Global hotkeys: **Ctrl+Left / Ctrl+Right** = previous / next, **Ctrl+Up / Ctrl+Down** =
  volume (system-wide while the band is loaded, so they replace word-jump in other apps)
- Right-click menu: previous / play-pause / next, copy title / artist, **Check for updates**
- Background samples and matches your taskbar color, light or dark
- Event-driven via SMTC (no polling)
- Adapts to normal and "Use small taskbar buttons" heights and DPI scaling

## Install

In PowerShell (Windows 10):

```
irm https://github.com/namcao502/mini-player-taskbar/releases/latest/download/install.ps1 | iex
```

It installs the latest release into `%LOCALAPPDATA%\Programs\MiniPlayer`, registers the
deskband per user (no administrator prompt) and adds **Mini Player (taskbar)** to
"Apps & features", which is also where you uninstall it. Windows then asks whether to enable
the toolbar; if it does not, **right-click the taskbar > Toolbars > Mini Player**.

Running the same command again updates it (Explorer restarts to load the new version). If an
old .NET version (1.1.1 or earlier) is installed, the installer removes it first, which costs
one administrator prompt.

## Build and test

Needs the [Rust toolchain](https://rustup.rs) (stable, MSVC target).

```
cd rust
cargo test
cargo build --release
```

The DLL lands in `rust\target\release\miniplayer_band.dll`.

## Develop

- `rust\scripts\dev-register.ps1` registers `rust\deploy\miniplayer_band.dll` (HKCU, no admin).
- `rust\scripts\dev-reload.ps1` rebuilds, restarts Explorer (it keeps the DLL locked) and swaps
  the fresh DLL into `rust\deploy\`, so no re-registration is needed.

Releases are published by `.github/workflows/release.yml` when a `v*` tag is pushed.
