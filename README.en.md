<div align="center">

<img src="assets/edgewave.ico" width="76" alt="EdgeWave Logo" />

# EdgeWave

**Give the desktop back to your wallpaper, keep your apps at your fingertips.**

Windows 11 · Small-footprint Pure-Rust Native Edge Launcher · Zero WebView2 / Electron

<img src="https://img.shields.io/badge/Platform-Windows%2011%20x64-0078D4?style=flat-square" alt="Platform: Windows 11 x64" /> <img src="https://img.shields.io/badge/Built%20with-Rust-B7410E?style=flat-square" alt="Built with: Rust" /> <img src="https://img.shields.io/badge/Size-2.22%20MiB-0F766E?style=flat-square" alt="Size: 2.22 MiB" /> <img src="https://img.shields.io/badge/Release-v1.1.1-1E40AF?style=flat-square" alt="Release: v1.1.1" /> <img src="https://img.shields.io/badge/License-MIT-475569?style=flat-square" alt="License: MIT" />

<br />

[简体中文](./README.md) · English | [Download](#quick-start) · [Performance](#measured-performance) · [Privacy](#privacy-and-data) · [Build](#build-from-source) · [Changelog](./CHANGELOG.md)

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
| **Edge Wave Scrubbing** | Hover the left or right screen edge to glide open a dual-layer frameless feathered click-through panel that leaves top-right window buttons, blank desktop areas, and the system tray unobstructed; clicking an empty click-through area collapses the panel immediately; scrub `★` / `A–Z` / `#` with a Gaussian wave supporting English and Chinese pinyin initials. |
| **Pop-Out Folders** | Downloads, Documents, and Pictures (resolved via Windows Known Folders for OneDrive compatibility) preview on hover with diagonal exit-locking to prevent accidental dismissal; supports in-panel top glass-capsule native renaming (with cursor editing and Chinese IME candidate-window following) and sort switching (by modified time / by name); left-clicking an expanded folder row again collapses it (the top-right "Open Folder" action and right-click still open the directory). |
| **Capsule Text Editing & Chinese IME** | The top glass capsule supports native single-line cursor editing for renaming and input: `←` / `→`, `Home` / `End`, click-to-place-caret, `Delete`, `Ctrl+Backspace`, and `Ctrl+A/C/X/V`, with horizontal scrolling and clipping for long text; the Chinese IME composition and candidate windows follow the caret, and typing after Select All overwrites the selection. |
| **Hybrid Search** | Click the magnifying-glass icon in the top-right corner of the expanded panel, or enable and press the global search hotkey (`Alt+Z` by default, off out of the box) for live pinyin initials, multi-token space-separated matching, and local privacy-hashed recent-launch ranking; right-clicking search results keeps the panel open. |
| **Liquid Glass 2.0** | Native D3D11 / HLSL optical refraction and crisp highlights, with three visual densities and `crystal` / `soft` / `subtle` reflection levels. |
| **Wallpaper & Bilingual UI** | Auto light/dark tone from the wallpaper, optional wallpaper accent color following, and frameless Ambient Mode (supports static, slideshow, and dynamic wallpapers); built-in Simplified Chinese and English UI (`language = "auto" \| "zh-CN" \| "en-US"`, following Windows display language by default and switchable live from the tray). |
| **Multi-Monitor & Control** | Switch between Desktop mode and Apps mode (Desktop + Start Menu + optional UWP) with automatic duplicate merging; pin/reorder favorites, hide/restore items, native shell context menus, multi-monitor trigger modes, sensitivity presets, and a per-app Quiet List; on mixed-DPI setups the edge trigger band is normalized per display scale, and left/right/top non-bottom taskbars (including the 4K 200% tray zone) are supported. |

---

## Visual Density

Out-of-the-box defaults are `glass_density = "crystal"`, `glass_reflection = "soft"`, `follow_wallpaper_accent = false`, and `live_backdrop_refresh = false` (all switchable live under the tray **"外观与玻璃" (Appearance & Glass)** submenu).

| Mode | Refraction Scope | Refraction Screen Capture | Best For |
| :--- | :--- | :---: | :--- |
| `crystal` (default) | Native D3D11 / HLSL refraction and highlights across panels and row pills | Yes (trigger-side 620 DIP wide × full display height, captured before opening, memory only) | Full liquid-glass optical fidelity on GPU-accelerated setups |
| `balanced` | Real refraction on the letter rail, search pill, pop-out folders, and menus; regular rows stay minimal at rest and refract on hover, press, or focus | Yes (trigger-side 620 DIP wide × full display height, captured before opening, memory only) | Balanced depth with calmer everyday readability |
| `minimal` | Disables D3D11 refraction; uses only the feathered scrim and minimal D2D semi-transparent surfaces / hover pills | **No** (disables refraction capture only) | Preferences against refraction backdrop capture, lower GPU load, or minimalist styling |

> The "Refraction Screen Capture" column covers glass refraction backdrop sampling only; in `crystal` / `balanced` modes, the visible expanded panel also refreshes refraction on demand (governed by density and the `live_backdrop_refresh` toggle). Wallpaper theme color sampling is a separate path controlled by theme settings and enabled by default; see [Privacy and Data](#privacy-and-data).

---

## Quick Start

1. Download `EdgeWave-v1.1.1-windows-x64.zip` from the [Releases page](https://github.com/brokenstring777/EdgeWave/releases) and extract it to a permanent location (for example, `D:\Apps\`).
2. *(Optional)* Verify download integrity: get `SHA256SUMS.txt` from the same Release's Assets, place it next to the zip, and run `certutil -hashfile .\EdgeWave-v1.1.1-windows-x64.zip SHA256`; compare the result with the matching zip line in `SHA256SUMS.txt`.
3. The archive already contains one top-level folder. The extracted layout is:

   ```text
   EdgeWave-v1.1.1-windows-x64/
   ├── EdgeWave.exe
   ├── README.md
   ├── LICENSE
   └── THIRD-PARTY-NOTICES.txt
   ```

   Launch `D:\Apps\EdgeWave-v1.1.1-windows-x64\EdgeWave.exe` (adjust for your extraction location). A blue wave badge appears in the system tray, and a brief onboarding card is shown once on first open. Auto-start and the global search hotkey are both off by default.
4. To launch at sign-in, right-click the tray icon and enable **"登录 Windows 后自动启动" (Start with Windows)**.

> **First-run notice (unsigned)**: This build is not Authenticode-signed, so Windows SmartScreen may show "Windows protected your PC". After confirming you used the Release link above and verified `SHA256SUMS.txt`, click **More info → Run anyway**. See "Unsigned Binary Notice" for details.
>
> **System Requirements**: Windows 11 x64 (hardware-accelerated GPU recommended).

---

## Controls & Shortcuts

| Action | Behavior |
| :--- | :--- |
| Move cursor to left/right edge (default left, 2px) | Expand panel after ~100 ms dwell (presets: Fast 60 ms / Standard 100 ms / Guarded 180 ms); supports all outer edges or primary monitor only; on mixed DPI the trigger band is normalized per display scale, and left/right/top non-bottom taskbars are supported |
| Scrub vertically along the letter rail | Gaussian wave focuses the active letter group or `★ Favorites` |
| Hover a folder row | Expand pop-out folder preview after ~150 ms; right-click to rename natively via the top glass capsule or switch sort order (modified time / name); left-clicking an expanded folder row again collapses it (the top-right "Open Folder" action and right-click still open the directory) |
| Left-click an app or file | Launch target and auto-hide panel |
| Left-click an empty click-through area of the panel | Collapse the panel immediately |
| Rename / type in the top capsule | `←` / `→`, `Home` / `End`, click text to place the caret, `Delete`, `Ctrl+Backspace`, `Ctrl+A/C/X/V`; long text scrolls horizontally and is clipped; the Chinese IME composition and candidate windows follow the caret, and typing after Select All overwrites the selection |
| Right-click an app, folder, or empty space | Pin/unpin `★ Favorites`, reorder, rename, hide, or open shell options (does not dismiss search results prematurely) |
| Click top-right magnifying glass / press enabled search hotkey (`Alt+Z`) | Enter live pinyin / multi-token space-separated search (weighted by hashed recent launches) |
| `↑` / `↓`, `Enter`, `Esc` | Move selection, launch selected item, clear search or dismiss |
| Move cursor away from panel | Auto-hide after ~250 ms |

<details>
<summary><strong>System Tray Menu Details</strong> (click to expand all settings)</summary>

<br />

Right-click the EdgeWave blue wave badge in the notification area (supports Simplified Chinese and English, following your Windows display language by default and switchable live under **Language (语言)**):

- **Quick Controls**: Expand immediately, pause edge wake, fullscreen do-not-disturb, **Quiet List** submenu (one-click mute/unmute current foreground app, remove individual entries, clear all), toggle/change search hotkey.
- **Content**: Add shortcut to `★ Favorites`, add shortcut to panel, add folder, remove custom shortcut (shown when manually added items exist, supports cleaning up missing paths).
- **App Sources** (submenu): Desktop mode, Apps mode, include Microsoft Store (UWP) apps.
- **Appearance & Glass** (submenu): Visual density (`minimal` no refraction capture / `balanced` / `crystal`), reflection strength (`crystal` / `soft` / `subtle`), theme (`auto` / `light` / `dark`), liquid-glass icon plate, follow wallpaper accent, ambient mode, live wallpaper follow (`live_backdrop_refresh`, off by default).
- **Edge & Trigger** (submenu): Switch left/right edge, monitor mode (All Outer Edges / Primary Only), sensitivity presets (Fast 60 ms / Standard 100 ms / Guarded 180 ms).
- **Language (语言)** (submenu): Follow System (Auto, default), 简体中文, English — switches live without restart.
- **Hidden Items** (submenu): Restore individual or all hidden items.
- **Maintenance**: Rescan apps & icons, open config file, open logs folder, start with Windows, exit.

</details>

---

## Privacy and Data

- **100% Local & Offline**: Zero telemetry, zero analytics, zero network requests. Configuration, icon cache, and logs stay strictly on your machine.
- **Screen Refraction Sampling vs. Wallpaper Theme Sampling**:
  - **Screen Background Refraction Sampling (controlled by glass density)**: Only in `crystal` and `balanced` modes, in addition to capturing one frame of the trigger side's 620 DIP-wide, full-display-height region right before opening, while expanded EdgeWave refreshes the in-memory refraction texture on underlying window switches/minimizes, wallpaper changes, or when "live wallpaper follow" (`live_backdrop_refresh = true`, off by default, ~850 ms cadence) is enabled. Refresh prefers temporary `WDA_EXCLUDEFROMCAPTURE` for zero-flicker capture (falling back to a brief hide only on event-driven paths when unsupported), and passes the image to the GPU in memory for Gaussian blur and optical refraction compositing. It is **never written to disk, transmitted, or persisted**. The captured backdrop texture is released as soon as the panel is hidden (both normal collapse and Ambient Mode hide) and is captured afresh on the next open. Switching to `minimal` disables this refraction capture path only (even when `live_backdrop_refresh` is enabled); the glass visuals retain the feathered scrim and minimal D2D translucent surfaces.
  - **Wallpaper Theme Sampling (controlled by theme settings, independent of glass density)**: Following the wallpaper (`theme = "auto"`) is **on by default**, and `follow_wallpaper_accent = true` also enables sampling. When enabled, static/slideshow wallpaper colors are sampled by reading the wallpaper file, while dynamic wallpapers are sampled by capturing frames of the wallpaper host window. When `live_backdrop_refresh` is enabled and the panel exposes pure wallpaper, EdgeWave reuses a low-resolution sample of that frame to update theme tone and accent color (still independently gated by the theme and accent toggles). `minimal` does not disable this path. Setting the theme to fixed `light` or `dark` and turning off "follow wallpaper accent" stops wallpaper sampling.
- **Log Redaction & Rotation**: Logs default to `%LOCALAPPDATA%\EdgeWave\logs\edgewave.log` with user paths redacted and automatic `1 MiB` rotation. Detailed diagnostic logging is opt-in via `diagnostic_logging = true` (or `EDGEWAVE_DIAGNOSTIC=1`).
- **Local Recent-Launch Ranking**: Stored in `%LOCALAPPDATA%\EdgeWave\recent_launches.toml` (capped at 64 entries with oldest-entry eviction). It stores **only FNV-1a 64-bit hashes of normalized target paths, launch counts, and timestamps — never raw paths or app names** — and is never uploaded or sent over the network.
- **Folder Opening Handoff (Rust Explorer)**: If Rust Explorer is detected on this machine, opening a folder or revealing a file is handed off to `rust-explorer.exe` (with `--select` when revealing a file) instead of the system Explorer; it falls back to the system method only if launching the handoff fails. Detection checks only `%ProgramFiles%\rust-explorer\rust-explorer.exe`, `C:\Program Files\rust-explorer\rust-explorer.exe`, and `%LOCALAPPDATA%\Programs\rust-explorer\rust-explorer.exe`.
- **No Global Input Hooks**: Edge activation uses 30 Hz `GetCursorPos` polling — never `WH_MOUSE_LL` or keyboard hooks, and never replaces `explorer.exe`.

---

## Measured Performance

> Built with pure Rust (Direct3D 11 + DXGI + DirectComposition + Direct2D 1.1 + DirectWrite) using a `WS_EX_NOREDIRECTIONBITMAP` frameless window. Measured on the `v1.0.1` stable release using the **authoritative Release Build CI artifact** (MSVC build; `EdgeWave-v1.0.1-windows-x64.zip` downloaded from the Release assets, SHA-256 `8e35cf90…d4350ba`) in an isolated run: the hidden panel stops frame rendering, but independent edge monitoring still polls at about 30 Hz, so this is not "literally 0% CPU/GPU"; resident memory is also not a 10–20 MB low-residency footprint. The measured figures are below.

- **Test Environment**: Windows 11 Home x64 (Build 26300) · 2560×1600 @ 192 DPI (200%, single display) · AMD Ryzen 7 8845H (16 logical cores) · D3D11 hardware acceleration enabled (Radeon 780M / RTX 4070 Laptop GPU, live wallpaper active)
- **Sampling Config**: A fresh empty config with out-of-the-box defaults: `glass_density = "crystal"`, `glass_reflection = "soft"`, `theme = "auto"`, `follow_wallpaper_accent = false`, `live_backdrop_refresh = false` (verified against the generated `config.toml`; all switchable live under the tray **"外观与玻璃" (Appearance & Glass)** submenu). Sampling used isolated temporary `APPDATA` / `LOCALAPPDATA` directories and never touched the daily local configuration. The hidden-idle run was started without `--show` but with `--smoke-ms 30000` (in the isolated setup this skips the single-instance wake guard and first-run onboarding) and ended by an explicit `WM_CLOSE` before the timer fired.

> **Size vs. residency**: The authoritative `v1.0.1` CI release executable is `2.12 MiB` (`2,217,984` bytes), a small native footprint on disk; that does not imply low memory residency. Hidden idle still uses about `65.27 MiB` working set (private about `64.91 MiB`). "Small-footprint" in the heading refers only to disk size and does not vouch for resident memory.

| Metric | Measured | Notes |
| :--- | :--- | :--- |
| Single `.exe` size | `2.12 MiB` (`2,217,984` bytes) | `EdgeWave.exe` inside the authoritative Release Build CI (MSVC) package; `opt-level = "s"`, `lto = true`, `strip = true` |
| Release `.zip` size | ~`0.85 MiB` (`893,020` bytes) | Includes `EdgeWave.exe`, `README.md`, `LICENSE`, `THIRD-PARTY-NOTICES.txt`; exact bytes & SHA-256 in the Release asset `SHA256SUMS.txt` |
| Expanded smoke working set (`--smoke-ms 4000 --show`) | `106.13 MiB` (Private `96.32 MiB`) | Fresh empty config (39 desktop icons), mid-run (+2.0 s) expanded sample; both the main window and `ScrimOverlay` were visible |
| Hidden idle working set | `65.27 MiB` (Private `64.91 MiB`) | Rendering stopped; sampled 12.0 s apart after stabilization: working set `65.24 → 65.27 MiB` (+28,672 B), private `64.91 → 64.91 MiB` (Δ 0 B) |
| Hidden idle CPU time delta | `63 ms / 12.0 s` (actual interval 12.03 s) | ~`0.52%` of 1 core (~`0.033%` total across 16 logical cores) with 30 Hz edge polling & default wallpaper listener |
| GDI / USER handles | hidden `51 / 14`, expanded `55 / 18` | Zero growth over 12.0 s idle (`ΔGDI = 0, ΔUSER = 0`); the expanded-state increment corresponds to the separate bottom feathered scrim `ScrimOverlay` (memory DC + DIB and layered-window objects) |
| `WM_CLOSE` exit check | Clean exit in `52.36 ms` (`ExitCode = 0`) | Zero leftover processes; redacted default-log check found `0` personal-path hits (each log contains one redaction marker) |

---

## Unsigned Binary Notice

The `v1.1.1` release of `EdgeWave.exe` is **currently not Authenticode-signed**. Windows SmartScreen may display an "Unknown publisher" warning on first launch.

1. Verify the SHA-256 digest of the downloaded zip against `SHA256SUMS.txt` from the same Release's Assets; once it matches, click **More info → Run anyway** to continue.
2. Or expand **Build from Source** below to audit and compile it yourself.

---

## Build from Source

<details>
<summary>Expand prerequisites, build commands, and release outputs</summary>

<br />

### Prerequisites

- **Build environment**: Windows 10/11 (x64). This only states where compilation is supported; it does not mean the resulting app supports Windows 10.
- **Runtime requirement**: The built app supports Windows 11 (x64, hardware-accelerated GPU recommended) only, matching Quick Start above.
- Stable Rust toolchain (`x86_64-pc-windows-gnu` or `x86_64-pc-windows-msvc`)
- PowerShell 5.1 or PowerShell 7+

> `build.rs` prefers an installed resource compiler (`windres`, `x86_64-w64-mingw32-windres`, `llvm-windres`, or MSVC `rc.exe`). If none is found, it automatically falls back to a built-in pure-Rust x86_64 COFF `.rsrc` emitter with zero extra dependencies so `assets/edgewave.ico` and `VERSIONINFO` are always embedded.

### Commands

```powershell
# Run tests and static analysis
cargo test
cargo clippy --all-targets -- -D warnings

# Path-scrubbed local packaging (--locked + path remapping; validates staged-exe VersionInfo, icon, and known build-root paths before zip / SHA256SUMS)
pwsh -File .\scripts\build-release.ps1
```

> **Single version source**: The version comes only from `Cargo.toml`'s `package.version` (currently `1.1.1`). `build.rs` derives `ProductVersion` and `FileVersion` from `CARGO_PKG_VERSION` (`major.minor.patch.0`; `VS_FF_PRERELEASE` is set for prereleases). The packaging script's default version, package name, and VersionInfo expectations derive from the same source; an explicit `-Version` that disagrees with Cargo aborts immediately. For future version bumps, the build chain needs only the one `Cargo.toml` edit; everything else follows automatically (the badge at the top and example names below are static documentation for the current version).
>
> **Path-scrubbed local packaging, not a byte-for-byte reproducible build**: The script only pins dependencies with `--locked` and scrubs known build roots with `--remap-path-prefix`. Before compression it checks the staged executable's VersionInfo and icon and runs a **known build-root path scan** (screening known build roots only; not an exhaustive guarantee against every possible path leak). The Rust toolchain version is not pinned, PE timestamps and zip entry mtimes are uncontrolled, and `build.rs` has two artifact paths (resource compiler vs. pure-Rust COFF). A third party rebuilding this source is therefore not guaranteed to obtain the same SHA-256. `SHA256SUMS.txt` is for verifying download/transfer integrity, not a reproducible-build claim.

Outputs in `dist/`:
- `dist/EdgeWave-v1.1.1-windows-x64.zip`
- `dist/EdgeWave-v1.1.1-windows-x64/EdgeWave.exe`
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
   - `%LOCALAPPDATA%\EdgeWave` (icon cache, logs & hashed recent-launch ranking)

</details>

---

## Credits & License

- Licensed under the **MIT License** — see [LICENSE](./LICENSE).
- The native liquid-glass refraction and motion modules (`src/core/qyin_glass.rs`, `src/render/glass_renderer.rs`, and `src/render/glass/`) are ported from [`Qyin24/qyin-liquid-glass`](https://github.com/Qyin24/qyin-liquid-glass) **v2.0.0 (MIT License)** runtime sources. No GPL-3.0-only v1.0 samples, HTML previews, or third-party photography assets are included.
- Full third-party notices: [THIRD-PARTY-NOTICES.txt](./THIRD-PARTY-NOTICES.txt).
- Architecture and technical specs live in [`docs/`](./docs/).
- The edge `A–Z` wave-scrubbing and pop-out folder interaction draws inspiration from Niagara Launcher on Android. EdgeWave is an independent pure-Rust implementation for Windows 11 containing no code or assets from it, and is not affiliated with or endorsed by Niagara Launcher or its developers.
