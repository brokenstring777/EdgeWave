<div align="center">

<img src="assets/edgewave.ico" width="76" alt="EdgeWave Logo" />

# EdgeWave

**Give the desktop back to your wallpaper, keep your apps at your fingertips.**

Windows 11 · Pure-Rust Native Edge Launcher · Zero WebView2 / Electron

<img src="https://img.shields.io/badge/Platform-Windows%2011%20x64-0078D4?style=flat-square" alt="Platform: Windows 11 x64" /> <img src="https://img.shields.io/badge/Built%20with-Rust-B7410E?style=flat-square" alt="Built with: Rust" /> <img src="https://img.shields.io/badge/Size-1.89%20MB-0F766E?style=flat-square" alt="Size: 1.89 MB" /> <img src="https://img.shields.io/badge/Release-v1.0.0--rc.1-1E40AF?style=flat-square" alt="Release: v1.0.0-rc.1" /> <img src="https://img.shields.io/badge/License-MIT-475569?style=flat-square" alt="License: MIT" />

<br />

[简体中文](./README.md) · English | [Download](#quick-start) · [Performance](#measured-performance) · [Privacy](#privacy-and-data) · [Build](#build-from-source)

</div>

---

<div align="center">

<img src="docs/screenshots/preview-blue.jpg" width="92%" alt="EdgeWave Blue Rain: Favorites, pop-out folders, and minimal search entry" />

<sub>Blue Rain · <code>★ Favorites</code>, pop-out folders, and minimal search entry</sub>

<br />
<br />

<img src="docs/screenshots/preview-red.jpg" width="92%" alt="EdgeWave Red Rain: Letter rail wave scrubbing and Qyin Liquid Glass 2.0 real refraction" />

<sub>Red Rain · Letter rail wave scrubbing and Qyin Liquid Glass 2.0 real refraction</sub>

</div>

---

## Key Features

| Feature | Highlight |
| :--- | :--- |
| **Edge Wave Scrubbing** | Hover the left or right screen edge to glide open a frameless feathered panel; scrub `★` / `A–Z` / `#` with a Gaussian wave supporting English and Chinese pinyin initials. |
| **Pop-Out Folders** | Downloads, Documents, and Pictures (resolved via Windows Known Folders for OneDrive compatibility) preview on hover with diagonal exit-locking to prevent accidental dismissal. |
| **Hybrid Search** | Click the magnifying-glass icon in the top-right corner of the expanded panel, or enable and press the global search hotkey (`Alt+Z` by default, off out of the box) for live pinyin/keyword search. |
| **Liquid Glass 2.0** | Native D3D11 / HLSL optical refraction and crisp highlights, with three visual densities and `crystal` / `soft` / `subtle` reflection levels. |
| **Wallpaper Adaptation** | Auto light/dark tone from the wallpaper, optional wallpaper accent color following, and frameless Ambient Mode (supports static, slideshow, and dynamic wallpapers). |
| **Deduplication & Control** | Switch between Desktop mode and Apps mode (Desktop + Start Menu + optional UWP) with automatic duplicate merging; pin/reorder favorites, hide/restore items, native shell context menus, and fullscreen do-not-disturb. |

---

## Visual Density

Out-of-the-box defaults are `glass_density = "crystal"`, `glass_reflection = "soft"`, and `follow_wallpaper_accent = false` (all switchable live under the tray **"外观与玻璃" (Appearance & Glass)** submenu).

| Mode | Refraction Scope | Refraction Screen Capture | Best For |
| :--- | :--- | :---: | :--- |
| `crystal` (default) | Native D3D11 / HLSL refraction and highlights across panels and row pills | Yes (trigger-side 620 DIP wide × full display height, captured before opening, memory only) | Full liquid-glass optical fidelity on GPU-accelerated setups |
| `balanced` | Real refraction on the letter rail, search pill, pop-out folders, and menus; regular rows stay minimal at rest and refract on hover, press, or focus | Yes (trigger-side 620 DIP wide × full display height, captured before opening, memory only) | Balanced depth with calmer everyday readability |
| `minimal` | Disables D3D11 refraction; uses only the feathered scrim and lightweight D2D semi-transparent surfaces / hover pills | **No** (disables refraction capture only) | Preferences against refraction backdrop capture, lower GPU load, or minimalist styling |

> The "Refraction Screen Capture" column covers glass refraction backdrop sampling only. Wallpaper theme color sampling is a separate path controlled by theme settings and enabled by default; see [Privacy and Data](#privacy-and-data).

---

## Quick Start

1. Download `EdgeWave-v1.0.0-rc.1-windows-x64.zip` from the Releases page and extract it to a permanent folder (for example, `D:\Apps\EdgeWave\`).
2. *(Optional)* Verify checksum: place `SHA256SUMS.txt` next to the zip and run `certutil -hashfile EdgeWave-v1.0.0-rc.1-windows-x64.zip SHA256`.
3. Launch `EdgeWave.exe`. A blue wave badge appears in the system tray, and a lightweight onboarding card is shown once on first open. Auto-start and the global search hotkey are both off by default.
4. To launch at sign-in, right-click the tray icon and enable **"登录 Windows 后自动启动" (Start with Windows)**.

> **System Requirements**: Windows 11 x64 (hardware-accelerated GPU recommended).

---

## Controls & Shortcuts

| Action | Behavior |
| :--- | :--- |
| Move cursor to left/right edge (default left, 2px) | Expand panel after ~100 ms dwell |
| Scrub vertically along the letter rail | Gaussian wave focuses the active letter group or `★ Favorites` |
| Hover a folder row | Expand pop-out folder preview after ~150 ms |
| Left-click an app or file | Launch target and auto-hide panel |
| Right-click an app, folder, or empty space | Pin/unpin `★ Favorites`, reorder, hide, or open shell options |
| Click top-right magnifying glass / press enabled search hotkey (`Alt+Z`) | Enter live pinyin / keyword search |
| `↑` / `↓`, `Enter`, `Esc` | Move selection, launch selected item, clear search or dismiss |
| Move cursor away from panel | Auto-hide after ~250 ms |

<details>
<summary><strong>System Tray Menu Details</strong> (click to expand all settings)</summary>

<br />

Right-click the EdgeWave blue wave badge in the notification area (UI copy is currently Simplified Chinese):

- **Quick Controls**: Expand immediately, pause edge wake, fullscreen do-not-disturb, toggle/change search hotkey.
- **Content**: Add shortcut to `★ Favorites`, add shortcut to panel, add folder, remove custom shortcut (shown when manually added items exist, supports cleaning up missing paths).
- **App Sources** (submenu): Desktop mode, Apps mode, include Microsoft Store (UWP) apps.
- **Appearance & Glass** (submenu): Visual density (`minimal` no refraction capture / `balanced` / `crystal`), reflection strength (`crystal` / `soft` / `subtle`), theme (`auto` / `light` / `dark`), liquid-glass icon plate, follow wallpaper accent, ambient mode.
- **Screen Side / Hidden Items** (submenus): Switch left/right edge, restore individual or all hidden items.
- **Maintenance**: Rescan apps & icons, open config file, open logs folder, start with Windows, exit.

</details>

---

## Privacy and Data

- **100% Local & Offline**: Zero telemetry, zero analytics, zero network requests. Configuration, icon cache, and logs stay strictly on your machine.
- **Screen Refraction Sampling vs. Wallpaper Theme Sampling**:
  - **Screen Background Refraction Sampling (controlled by glass density)**: Only in `crystal` and `balanced` modes, right before the panel opens EdgeWave captures one frame of the trigger side's 620 DIP-wide, full-display-height region and passes it to the GPU in memory for Gaussian blur and optical refraction compositing. It is **never written to disk, transmitted, or persisted**. The captured backdrop texture is released as soon as the panel is hidden (both normal collapse and Ambient Mode hide) and is captured afresh on the next open. Switching to `minimal` disables this refraction capture path only; the glass visuals retain the feathered scrim and lightweight D2D translucent surfaces.
  - **Wallpaper Theme Sampling (controlled by theme settings, independent of glass density)**: Following the wallpaper (`theme = "auto"`) is **on by default**, and `follow_wallpaper_accent = true` also enables sampling. When enabled, static/slideshow wallpaper colors are sampled by reading the wallpaper file, while dynamic wallpapers are sampled by capturing frames of the wallpaper host window. `minimal` does not disable this path. Setting the theme to fixed `light` or `dark` and turning off "follow wallpaper accent" stops wallpaper sampling.
- **Log Redaction & Rotation**: Logs default to `%LOCALAPPDATA%\EdgeWave\logs\edgewave.log` with user paths redacted and automatic `1 MiB` rotation. Detailed diagnostic logging is opt-in via `diagnostic_logging = true` (or `EDGEWAVE_DIAGNOSTIC=1`).
- **Folder Opening Handoff (Rust Explorer)**: If Rust Explorer is detected on this machine, opening a folder or revealing a file is handed off to `rust-explorer.exe` (with `--select` when revealing a file) instead of the system Explorer; it falls back to the system method only if launching the handoff fails. Detection checks only `%ProgramFiles%\rust-explorer\rust-explorer.exe`, `C:\Program Files\rust-explorer\rust-explorer.exe`, and `%LOCALAPPDATA%\Programs\rust-explorer\rust-explorer.exe`.
- **No Global Input Hooks**: Edge activation uses lightweight 30 Hz `GetCursorPos` polling — never `WH_MOUSE_LL` or keyboard hooks, and never replaces `explorer.exe`.

---

## Measured Performance

> Built with pure Rust (Direct3D 11 + DXGI + DirectComposition + Direct2D 1.1 + DirectWrite) using a `WS_EX_NOREDIRECTIONBITMAP` frameless window. Measured on an isolated `v1.0.0-rc.1` Release run (not claimed as "literally 0% CPU" — the hidden panel stops frame rendering completely and keeps only lightweight edge polling and low resident memory).

- **Test Environment**: Windows 11 Home x64 (Build 26300) · 2560×1600 @ 192 DPI (200%) · AMD Ryzen 7 8845H (16 logical cores) · D3D11 hardware acceleration enabled (Radeon 780M / RTX 4070 Laptop GPU, live wallpaper active)
- **Sampling Config**: Baseline sample ran with `glass_density = "crystal"`, `glass_reflection = "crystal"`, `theme = "auto"`, and `follow_wallpaper_accent = true`. Current default out-of-the-box config is `glass_density = "crystal"`, `glass_reflection = "soft"`, `follow_wallpaper_accent = false` (all switchable live under the tray **"外观与玻璃" (Appearance & Glass)** submenu).

| Metric | Measured | Notes |
| :--- | :--- | :--- |
| Single `.exe` size | `1.89 MB` (`1,981,952` bytes) | `opt-level = "s"`, `lto = true`, `strip = true` |
| Release `.zip` size | ~`0.84 MB` | Includes `EdgeWave.exe`, `README.md`, `LICENSE`, `THIRD-PARTY-NOTICES.txt`; exact bytes & SHA-256 in Releases & `SHA256SUMS.txt` |
| Expanded smoke working set (`--smoke-ms 4000 --show`) | `90.85 MB` (Private `89.37 MB`) | Fresh empty config (18 desktop icons), mid-run expanded sample |
| Hidden idle working set | `57.04 MB` (Private `61.67 MB`) | Rendering stopped, unchanged across 12.0 s sample |
| Hidden idle CPU time delta | `62.5 ms / 12.0 s` | ~`0.52%` of 1 core (~`0.033%` total across 16 logical cores) with lightweight edge polling & default wallpaper listener |
| GDI / USER handles | `49 / 11` (expanded USER `15`) | Zero growth over 12.0 s idle (`ΔGDI = 0, ΔUSER = 0`) |
| `WM_CLOSE` exit check | Clean exit in `64 ms` (`ExitCode = 0`) | Zero leftover processes; `0` personal path leaks in redacted logs |

---

## Unsigned Binary Notice

The `v1.0.0-rc.1` release of `EdgeWave.exe` is **currently not Authenticode-signed**. Windows SmartScreen may display an "Unknown publisher" warning on first launch.

1. Verify the SHA-256 digest against `dist/SHA256SUMS.txt` on the Releases page.
2. Or expand **Build from Source** below to audit and compile it yourself.

---

## Build from Source

<details>
<summary>Expand prerequisites, build commands, and release outputs</summary>

<br />

### Prerequisites

- Windows 10/11 (x64)
- Stable Rust toolchain (`x86_64-pc-windows-gnu` or `x86_64-pc-windows-msvc`)
- PowerShell 5.1 or PowerShell 7+

> `build.rs` prefers an installed resource compiler (`windres`, `x86_64-w64-mingw32-windres`, `llvm-windres`, or MSVC `rc.exe`). If none is found, it automatically falls back to a built-in pure-Rust x86_64 COFF `.rsrc` emitter with zero extra dependencies so `assets/edgewave.ico` and `VERSIONINFO` are always embedded.

### Commands

```powershell
# Run tests and static analysis
cargo test
cargo clippy --all-targets -- -D warnings

# Reproducible release build (path remapping, zip, SHA256SUMS, VersionInfo & leak scan)
pwsh -File .\scripts\build-release.ps1
```

Outputs in `dist/`:
- `dist/EdgeWave-v1.0.0-rc.1-windows-x64.zip`
- `dist/EdgeWave-v1.0.0-rc.1-windows-x64/EdgeWave.exe`
- `dist/SHA256SUMS.txt`

</details>

---

## Clean Uninstall

<details>
<summary>Expand uninstall steps and data folder cleanup</summary>

<br />

EdgeWave never writes to `HKLM` and installs no services or drivers.

1. If auto-start was enabled, uncheck it from the tray menu and exit EdgeWave.
2. Delete `EdgeWave.exe` (and the extracted folder).
3. *(Optional)* Remove local config and cache folders:
   - `%APPDATA%\EdgeWave` (`config.toml`)
   - `%LOCALAPPDATA%\EdgeWave` (icon cache & logs)

</details>

---

## Credits & License

- Licensed under the **MIT License** — see [LICENSE](./LICENSE).
- The native liquid-glass refraction and motion modules (`src/core/qyin_glass.rs`, `src/render/glass_renderer.rs`) are ported from [`Qyin24/qyin-liquid-glass`](https://github.com/Qyin24/qyin-liquid-glass) **v2.0.0 (MIT License)** runtime sources. No GPL-3.0-only v1.0 samples, HTML previews, or third-party photography assets are included.
- Full third-party notices: [THIRD-PARTY-NOTICES.txt](./THIRD-PARTY-NOTICES.txt).
- Architecture and technical specs live in [`docs/`](./docs/).
- The edge `A–Z` wave-scrubbing and pop-out folder interaction draws inspiration from Niagara Launcher on Android. EdgeWave is an independent pure-Rust implementation for Windows 11 containing no code or assets from it, and is not affiliated with or endorsed by Niagara Launcher or its developers.
