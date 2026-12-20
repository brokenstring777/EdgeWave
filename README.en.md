# EdgeWave

[简体中文](./README.md) | **English**

> **Give the desktop back to your wallpaper, keep your apps at your fingertips.**  
> A lightweight, 100% pure-Rust native edge launcher for Windows 11 — single `.exe`, zero WebView2 / Electron, never replaces `explorer.exe`.

| Blue Rain · `★ Favorites`, Pop-Out Folders & Minimal Search | Red Rain · Wave Scrubbing & Qyin Liquid Glass 2.0 Refraction |
| :---: | :---: |
| ![EdgeWave Blue Rain: Favorites, pop-out folders, and search entry](docs/screenshots/preview-blue.jpg) | ![EdgeWave Red Rain: Letter rail wave scrubbing and liquid-glass refraction](docs/screenshots/preview-red.jpg) |

---

## Key Features

- **Edge Wave & Pinyin Scrubbing**: Hover the left or right screen edge to glide open a frameless feathered panel. Scrub along the `★` / `A–Z` / `#` rail with a Gaussian wave lens supporting both English initials and Chinese pinyin initials.
- **Pop-Out Folders**: Frequently used folders (Downloads, Documents, Pictures by default, resolved via Windows Known Folders for OneDrive compatibility) expand on hover with diagonal exit-locking to prevent accidental dismissal.
- **Hybrid Keyboard & Mouse Search**: Click the magnifying-glass icon in the top-right corner of the expanded panel, or enable and press the customizable global search hotkey (`Alt+Z` by default, disabled out of the box to avoid conflicts) to enter live pinyin/keyword search. Navigate with arrow keys, launch with `Enter`, and step back with `Esc`.
- **Qyin Liquid Glass 2.0 (Native D3D11 Refraction) + Three Visual Densities**:
  - `crystal` (default): Native D3D11 / HLSL optical refraction and crisp specular highlights.
  - `balanced`: Letter rail, search pill, pop-out folders, and context menus keep real D3D11 refraction; regular app and folder rows keep only a very subtle base at rest and reveal the full refracted pill on hover, press, or focus.
  - `minimal` (**Zero Screen Capture**): Completely disables screen-strip capture and D3D11 refraction, using only the feathered scrim and lightweight D2D semi-transparent surfaces / hover pills.
  - Default out-of-the-box visual config: `glass_density = "crystal"`, `glass_reflection = "soft"`, `follow_wallpaper_accent = false` (all switchable live under the tray **"外观与玻璃" (Appearance & Glass)** submenu).
- **Wallpaper Adaptation & Ambient Mode**: Automatically switches light/dark tone from the wallpaper, with optional wallpaper accent color following (off by default; supports static, slideshow, and dynamic wallpapers). Optional Ambient Mode reveals a frameless clock and `★ Favorites` when the desktop is exposed.
- **Source Deduplication & Context Menu**: Switch between Desktop mode and Apps mode (Desktop + Start Menu + optional Microsoft Store UWP) with automatic duplicate merging. Supports pinning/reordering favorites, hiding/restoring items, and native Windows shell context menus.
- **Pure Native & Lightweight**: Built with pure Rust (Direct3D 11 + DXGI + DirectComposition + Direct2D 1.1 + DirectWrite) using a `WS_EX_NOREDIRECTIONBITMAP` frameless window, zero low-level mouse hooks (`WH_MOUSE_LL`), and automatic fullscreen game/video suppression.

---

## Quick Start

1. Download `EdgeWave-v1.0.0-rc.1-windows-x64.zip` from the Releases page and extract it to a permanent folder (for example, `D:\Apps\EdgeWave\`).
2. Verify checksum (optional): place `SHA256SUMS.txt` next to the zip and run `certutil -hashfile EdgeWave-v1.0.0-rc.1-windows-x64.zip SHA256`.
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
| Click top-right search icon / press enabled search hotkey (`Alt+Z`) | Enter live pinyin / keyword search |
| `↑` / `↓`, `Enter`, `Esc` | Move selection, launch selected item, clear search or dismiss |
| Move cursor away from panel | Auto-hide after ~250 ms |

### System Tray Menu

Right-click the EdgeWave blue wave badge in the notification area (UI copy is currently Simplified Chinese):

- **Quick Controls**: Expand immediately, pause edge wake, fullscreen do-not-disturb, toggle/change search hotkey.
- **Content**: Add shortcut to `★ Favorites`, add shortcut to panel, add folder, remove custom shortcut (shown when manually added items exist, supports cleaning up missing paths).
- **App Sources** (submenu): Desktop mode, Apps mode, include Microsoft Store (UWP) apps.
- **Appearance & Glass** (submenu): Visual density (`minimal` no-capture / `balanced` / `crystal`), reflection strength (`crystal` / `soft` / `subtle`), theme (`auto` / `light` / `dark`), liquid-glass icon plate, follow wallpaper accent, ambient mode.
- **Screen Side / Hidden Items** (submenus): Switch left/right edge, restore individual or all hidden items.
- **Maintenance**: Rescan apps & icons, open config file, open logs folder, start with Windows, exit.

---

## Privacy & Data Transparency

- **100% Local & Offline**: Zero telemetry, zero analytics, zero network requests. Configuration, icon cache, and logs stay strictly on your machine.
- **Screen Refraction Sampling vs. Wallpaper Color Sampling**:
  - **Screen Background Refraction Sampling**: Only in `crystal` and `balanced` modes, EdgeWave briefly grabs a narrow edge strip in memory right before opening to compute GPU blur/refraction. It is **never written to disk, stored, or transmitted**. Switching to `minimal` **completely disables screen capture**.
  - **Wallpaper Layer Sampling**: Only when `theme = "auto"` or `follow_wallpaper_accent = true`, EdgeWave reads the desktop wallpaper layer to derive light/dark polarity and accent color. It **never captures foreground application windows**.
- **Log Redaction & Rotation**: Logs default to `%LOCALAPPDATA%\EdgeWave\logs\edgewave.log` with user paths redacted and automatic `1 MiB` rotation. Detailed diagnostic logging is opt-in via `diagnostic_logging = true` (or `EDGEWAVE_DIAGNOSTIC=1`).
- **No Global Input Hooks**: Edge activation uses lightweight 30 Hz `GetCursorPos` polling — never `WH_MOUSE_LL` or keyboard hooks.

---

## Measured Performance

> Measured on an isolated `v1.0.0-rc.1` Release run (not claimed as "literally 0% CPU" — the hidden panel stops frame rendering completely and keeps only lightweight edge polling and low resident memory).

- **Test Environment**: Windows 11 Home x64 (Build 26300) · 2560×1600 @ 192 DPI (200%) · AMD Ryzen 7 8845H (16 logical cores) · D3D11 hardware acceleration enabled (Radeon 780M / RTX 4070 Laptop GPU, live wallpaper active; baseline sample ran with `glass_density = "crystal"`, `glass_reflection = "crystal"`, `theme = "auto"`, and `follow_wallpaper_accent = true`. Current default out-of-the-box config is `glass_density = "crystal"`, `glass_reflection = "soft"`, `follow_wallpaper_accent = false`, all switchable live under the tray **"外观与玻璃" (Appearance & Glass)** submenu)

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

You can verify the SHA-256 digest against `dist/SHA256SUMS.txt` on the Releases page, or build directly from source below.

---

## Build from Source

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

---

## Clean Uninstall

EdgeWave never writes to `HKLM` and installs no services or drivers.

1. If auto-start was enabled, uncheck it from the tray menu and exit EdgeWave.
2. Delete `EdgeWave.exe` (and the extracted folder).
3. *(Optional)* Remove local config and cache folders:
   - `%APPDATA%\EdgeWave` (`config.toml`)
   - `%LOCALAPPDATA%\EdgeWave` (icon cache & logs)

---

## Credits & License

- Licensed under the **MIT License** — see [LICENSE](./LICENSE).
- The native liquid-glass refraction and motion modules (`src/core/qyin_glass.rs`, `src/render/glass_renderer.rs`) are ported from [`Qyin24/qyin-liquid-glass`](https://github.com/Qyin24/qyin-liquid-glass) **v2.0.0 (MIT License)** runtime sources. No GPL-3.0-only v1.0 samples, HTML previews, or third-party photography assets are included.
- Full third-party notices: [THIRD-PARTY-NOTICES.txt](./THIRD-PARTY-NOTICES.txt).
- Architecture and technical specs live in [`docs/`](./docs/).
