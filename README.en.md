<div align="center">

<img src="assets/edgewave.ico" width="76" alt="EdgeWave Logo" />

# EdgeWave

**Touch the screen edge, slide out your apps, click and watch them vanish.**

Give your desktop back to your wallpaper · Native Windows 11 edge launcher

<img src="https://img.shields.io/badge/Platform-Windows%2011%20x64-0078D4?style=flat-square" alt="Platform: Windows 11 x64" /> <img src="https://img.shields.io/badge/Built%20with-Rust-B7410E?style=flat-square" alt="Built with: Rust" /> <img src="https://img.shields.io/badge/Size-3.53%20MiB-0F766E?style=flat-square" alt="Size: 3.53 MiB" /> <img src="https://img.shields.io/badge/Release-v1.8.2-1E40AF?style=flat-square" alt="Release: v1.8.2" /> <img src="https://img.shields.io/badge/WinGet-brokenstring777.EdgeWave-0078D4?style=flat-square" alt="WinGet: brokenstring777.EdgeWave" /> <img src="https://img.shields.io/badge/License-MIT-475569?style=flat-square" alt="License: MIT" />

<br />

[简体中文](./README.md) · English | [Quick Start](#quick-start) · [Key Features](#key-features) · [Performance](#measured-performance) · [Privacy](#privacy-and-data) · [Security & Verify](#security--verify) · [Build](#build-from-source) · [Changelog](./CHANGELOG.md)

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

## Quick Start

> **Trust at a glance**　`3.53 MiB` single-file, portable, extract-and-run · Available on WinGet · Local-first by default, zero telemetry (opt-in native update check) · Zero WebView2 / Electron · Auto-start off by default · Currently unsigned (transparent SmartScreen notice + `SHA256SUMS.txt` verification; see [Unsigned Binary Notice](#unsigned-binary-notice))

### Option 1: Install via WinGet (Recommended)

EdgeWave is officially published in `microsoft/winget-pkgs`. Install with one command:

```powershell
winget install brokenstring777.EdgeWave
```

To upgrade later, run `winget upgrade brokenstring777.EdgeWave`. WinGet source indexing may lag briefly right after a new GitHub Release; use Option 2 below if you want the latest Release immediately.

### Option 2: Portable ZIP (Extract & Run)

**Three steps**: get `EdgeWave-v1.8.2-windows-x64.zip` from the [Releases page](https://github.com/brokenstring777/EdgeWave/releases) → extract it to a permanent folder (for example, `D:\Apps\`) → run `EdgeWave.exe`.

1. Download `EdgeWave-v1.8.2-windows-x64.zip` from the [Releases page](https://github.com/brokenstring777/EdgeWave/releases) and extract it to a permanent location (for example, `D:\Apps\`).
2. *(Optional)* Verify download integrity: get `SHA256SUMS.txt` from the same Release's Assets, place it next to the zip, and run `certutil -hashfile .\EdgeWave-v1.8.2-windows-x64.zip SHA256`; compare the result with the matching zip line in `SHA256SUMS.txt` (the hash of the extracted `EdgeWave.exe` is listed in the same file; full steps, PowerShell equivalents, and scope are in the [Release Verification guide](./docs/RELEASE-VERIFICATION.md)).
3. The archive already contains one top-level folder. The extracted layout is:

   ```text
   EdgeWave-v1.8.2-windows-x64/
   ├── EdgeWave.exe
   ├── README.md
   ├── LICENSE
   └── THIRD-PARTY-NOTICES.txt
   ```

   Launch `D:\Apps\EdgeWave-v1.8.2-windows-x64\EdgeWave.exe` (adjust for your extraction location). A blue wave badge appears in the system tray, and a brief onboarding card is shown once on first open. Auto-start, the global search shortcut, and automatic update checks are all off by default.
4. To launch at sign-in, right-click the tray icon and enable **"开机自动启动" (Start with Windows)**.

> **Built-in updater & package-manager distribution**: Starting in `v1.8.0`, EdgeWave ships a native WinHTTP update checker with dual SHA-256 verification and atomic in-place replacement (`updates.auto_check` defaults to `false`; read-only HTTPS requests to official GitHub Releases happen only on manual trigger or opt-in 24 h checks). When installed via **WinGet** (`winget install brokenstring777.EdgeWave`), Scoop, or inside any read-only folder, the built-in updater automatically falls back to saving and revealing the verified archive without overwriting in place; the `packaging/` directory also maintains WinGet and Scoop manifest templates validated by `scripts/validate-manifests.ps1`.
>
> **First-run notice (unsigned)**: This build is not Authenticode-signed, so Windows SmartScreen may show "Windows protected your PC". After confirming you used the Release link above and verified `SHA256SUMS.txt`, click **More info → Run anyway**. See "Unsigned Binary Notice" for details; for the security architecture and vulnerability reporting, see [SECURITY.md](./SECURITY.md).
>
> **System Requirements**: Windows 11 x64 (hardware-accelerated GPU recommended).

---

## Architecture Highlights (for Developers)

If you are here to check whether EdgeWave is genuinely native, how the glass is built, or why the binary is so small, start with these four points:

- **Pure-Rust native pipeline**: Direct3D 11 + DXGI + DirectComposition + Direct2D 1.1 + DirectWrite behind a `WS_EX_NOREDIRECTIONBITMAP` frameless transparent window; no WebView2 or Electron. The `EdgeWave.exe` inside the authoritative `v1.8.2` CI package is only `3.53 MiB` (`3,701,248` bytes).
- **Qyin Liquid Glass 2.0**: native D3D11 / HLSL optical refraction and crisp highlights, with three visual densities (`crystal`, the default; `balanced`; `minimal` plain solid) and three reflection levels (`crystal`, `soft` — the default — and `subtle`); `minimal` performs zero refraction capture and never triggers `D3DCompile`.
- **Restrained runtime**: frame rendering sleeps while the panel is hidden, and the lightweight glass toast and scroll indicator fade out on one-shot timers only; edge activation polls `GetCursorPos` at 30 Hz — never `WH_MOUSE_LL` or keyboard hooks.
- **Publicly checkable build chain**: official Release zips are built from public source with `--locked` dependencies by the Release Build workflow on GitHub Actions `windows-latest`, together with `SHA256SUMS.txt`; see [Release Verification](./docs/RELEASE-VERIFICATION.md) for the path-scrubbed packaging boundary and verification steps.

> Just want to use it? Jump to [Controls & Shortcuts](#controls--shortcuts). Want real resource numbers? See [Measured Performance](#measured-performance): building on M6 lazy cold-start GPU initialization, M23 tiered hibernation, and the opt-in native WinHTTP updater (off by default), `v1.8.1` defers SMTC until the first drawer expand — hidden cold-start idle is about `26.80 MiB` working set (`6.52 MiB` private, `9` threads, `0` `edgewave-smtc`, `0` `ew-updater`, `0` background requests), and the expanded panel uses about `103.01 MiB` — every number is published below.

---

## Key Features

| Feature | Highlight |
| :--- | :--- |
| **Clean Launch Display Names (v1.8.2)** | Fixes `.exe` / `.lnk` / `.url` suffixes (and residual `.exe` on `.exe.lnk` shortcuts) appearing in desktop, Start Menu, custom-import, and picker display names when Windows Explorer's "Show file extensions" is enabled, while preserving localized names, document extensions, and folder names (zero new dependencies). |
| **Runtime Resource Governance, Log Throttling & Updater Status Refinement (v1.8.1)** | Pure optimization and robustness patch (zero new dependencies): SMTC starts lazily on first panel expansion (no WinRT warmup on hidden cold start); `live_strip` adds a dual-slot BGRA buffer pool with disarm-on-clear semantics to avoid per-frame heap churn and post-collapse retention; live-strip accent-only theme logs cool down per monitor for `10 s` into opt-in diagnostic logging; resting spectrum cadence calibrates to `29 ms` (two Windows timer ticks / ~`32 Hz`); `UpToDate` distinguishes "already on latest" from "newer than latest release"; hardens cover-stream close, sticky `TaskbarCreated` tray state, and settings-window resize target reset. |
| **Native Built-In Updater with Dual SHA-256 & Hot Replacement (v1.8.0)** | Zero new third-party crates (adds only native `Win32_Networking_WinHttp` to `windows = "0.58"`), with auto-check off by default and zero background network activity out of the box; reads `/releases/latest` redirect headers (no GitHub API rate limit), validates every redirect hop against 4 official GitHub HTTPS hosts, verifies both the `.zip` and `%SystemRoot%\System32\tar.exe`-extracted `EdgeWave.exe` via pure-Rust FIPS 180-4 SHA-256, and performs same-volume atomic replacement with rollback plus `--wait-pid` race-free handoff and `.old` cleanup; read-only or Scoop / WinGet / WindowsApps folders automatically fall back to saving and revealing the verified archive; wired into Settings page 3 and the tray menu. |
| **Live Wallpaper Refraction Fix, GDI Reuse & 200ms Ultra Preset (v1.7.1)** | Removes the `!anim_running` gate (with a `1000 ms` in-flight guard) so live dynamic-wallpaper refraction keeps updating during active WASAPI music spectrum, wave/spring motion, and theme transitions; scopes external-window occlusion to the actual visible panel width (`360 / 620 DIP`) with flicker-free fallback refresh when popovers expand over windows; caches the `WorkerW` render `HWND` and reuses GDI strip buffers inside a lazy 5 s idle-shutdown worker released on hide/hibernation/exit, yielding `TIMER_WALLPAPER_POLL` to eliminate lock contention; lowers the minimum interval to `150 ms` and adds a `0.2s` Ultra preset in Settings page 3 and the tray menu (still throttled to `1.5s` on battery and paused in Energy Saver). |
| **Offline Music Pulse Strip & On-Demand WASAPI Spectrum Ribbon (v1.7.0)** | Hooks native Windows SMTC sessions (zero network, fully offline): a resting capsule expands on hover to show two-line track metadata, three playback buttons, and a real-duration progress bar, with audio-focus priority, 5-minute paused suppression, offline album-art GPU rounded-corner caching, and top-taskbar avoidance; an on-demand WASAPI loopback capture feeds a zero-dependency pure-Rust radix-2 FFT (`2048/4096/8192`-point adaptive, 20 logarithmic bands, 40 dB relative-peak AGC) driving a Catmull-Rom glowing ribbon wave and releases `IAudioClient` immediately when hidden or in power-saver mode; Settings page 3 adds linked bilingual toggles ("Top Music Pulse Strip" / "Audio Spectrum Ribbon Wave"). |
| **Smooth Jelly-Spring Motion & Flicker-Free Backdrop Refresh (v1.7.0)** | Unified second-order underdamped jelly-spring primitive (`src/core/spring.rs`) drives staggered main-list entrance, pop-out folder opening, and music-strip hover expansion — pixel-locked to D3D11 refractive lenses and strictly gated by `reduce_motion` and `EnergySaver`; live backdrop capture adds debounced scene-change throttling to eliminate flicker and black frames, alongside `IContextMenu2/3` message forwarding and wrapped empty popover hints. |
| **Pure Bug Fixes & Robustness Hardening (v1.6.2)** | Six feature-frozen batches of pure bug fixes covering 50+ defects and logic/usability hardening: drag-capture race and GPU circuit-breaker hiding, `TaskbarCreated` tray rebuild after Explorer restart, three-way settings draft merge and pure visual preview, cross-monitor/mixed-DPI and portrait 4K capture, URI/icon-cache/KnownFolder validation loops, plus extremely short/narrow layout clamping and log path redaction. |
| **Work-Area-Clamped Context Menu & Keyboard Loop (v1.6.1)** | The self-drawn menu clamps its position and maximum height to the safe work area (minus top/bottom taskbars), enabling in-menu wheel scrolling, a 3 DIP right-edge scrollbar, and D2D/D3D11 pixel-locked clipping on overflow; keys, characters, and IME are suppressed while the menu is open, with `↑` / `↓` / `Home` / `End` / `Enter` / `Space` / `Esc` navigation and `Shift+F10` / `Apps` invocation from the current focused row; empty-panel right-click adds "Add link..." and "Settings...", virtual-group apps gain "Open New Instance" and "Run as administrator" where eligible, and "Manage more groups..." opens Settings page 2 when more than 6 app groups exist. |
| **Native Settings White-Screen Fix, Click-to-Expand Ambient Clock & Readability Polish (v1.6.1)** | The native settings surface switches to a pure-software `ID2D1DCRenderTarget` + 32bpp `DIBSection` offscreen double buffer, eliminating the dual-GPU Windows 11 white screen and re-entrant resize message loss, while the 640 DIP narrow-width 5-button custom-shortcut row switches to a two-tier overlap-free layout; clicking the clock/date in the pure-clock ambient mode expands the full panel, and lock/wake recovery happens safely via the watcher without prematurely rebuilding the GPU. Extreme bright/dark wallpaper compensation, a pure-D2D ultra-light `minimal` row backing, OKLCH accent lightness `0.88` on dark neutral wallpapers, a dedicated 38.0 DIP right-side bubble corridor, global ellipsis trimming, and directory error states with parent-path breadcrumbs complete the polish. |
| **Pop-Out File-Body Copy & Allowlisted URI Shortcuts (v1.6.0)** | In real-directory popovers, `Ctrl+C` (without conflicting with quick-filter select-all or IME composition) and the right-click "Copy file" action copy file bodies as `CF_HDROP`; pure logic encodes the 20-byte `DROPFILES` UTF-16LE header and rejects empty strings / embedded NUL / `..` (M19). Custom shortcuts allow only `https://`, `http://`, and `ms-settings:`; disallowed schemes warn, skip, and never rewrite config; `http(s)` logs strip path / query / fragment; URI items disallow default elevation, Explorer reveal, and file-body copy, and receive a placeholder icon (M20). |
| **Per-Monitor Wallpaper Sampling & OKLab Theme Transition (v1.6.0)** | Supports `IDesktopWallpaper` monitor-rectangle exact / largest-area matching, `DWPOS_SPAN` span and virtual-desktop cropping, direct solid `COLORREF` sampling, and per-monitor independent hysteresis caching (M21); a 420 ms theme transition (Ease-Out Cubic surfaces, `[0.30, 0.70]` S-curve foreground crossing to avoid gray-on-gray, OKLab accent interpolation) works with a D3D11 dual-backdrop crossfade that releases the old backdrop after convergence (M22). |
| **Tiered Hidden GPU Hibernation & Device-Lost Recovery (v1.6.0)** | Collapse shrinks the SwapChain to `1×1` and releases the backdrop; 5 hidden minutes clear icon GPU bitmaps and `Trim`; 20 hidden minutes, session lock, or system suspend unloads the entire GPU / DComp / DirectWrite / Scrim pipeline. `LoadLibraryExW(..., LOAD_LIBRARY_SEARCH_SYSTEM32)` dynamically watches `wtsapi32.dll` (zero new dependency); ordered `detach_composition` unbinding eliminates `0x88980800`; device loss uses atomic teardown/rebuild with a 3 attempts / 10 s → 30 s cooldown circuit breaker (M23). |
| **Directory-Open Hardening & Liquid-Glass Scrub Bubble (v1.6.0)** | Directory opening normalizes the trailing backslash through `format_dir_path_for_shell_open` and uses `ShellExecuteExW` with an explicit `folder` shell class (falling back to `explore`) to prevent same-named sibling `.lnk` / `.exe` hijacking (0f829cf); with a backdrop, the letter-rail bubble uses a real D3D11 refractive lens (fallback `draw_liquid_glass_pill`, `minimal` keeps `draw_pill`) with a 32.0 diameter / 16.0 radius and 17.0 font size; display/DPI changes reuse the backdrop texture in place through `refresh_backdrop_if_visible_ex(true, true, false)` (d07e1c0). |
| **External Drag-and-Drop into the Drawer (v1.5.0)** | Pure Win32 `WM_DROPFILES` intake for files, folders, and programs with zero OLE COM; 64-item per-batch cap and deduplication, with folder drops creating pop-out folders and program drops adding shortcuts or idempotently joining virtual groups (M4). |
| **Per-Monitor Fullscreen & Switch to Running 2.0 (v1.5.0)** | Fullscreen blocking is evaluated independently per display, so a fullscreen app on a secondary monitor no longer blocks primary-monitor activation (M2); switch-to-running gains multi-window cycling, an open-time window snapshot, and a 3px theme-accent running indicator dot (M3). |
| **Runtime Pin-Panel, Middle-Click & Workspace Launch-All (v1.5.0)** | The top-bar pin button or a right-click on empty panel space temporarily pins the panel (runtime-only, no disk writes), enabling continuous cross-window drops and multi-app launches; middle-click forces a new instance (M7); virtual app groups support one-click 120 ms staggered launch-all capped at 12 items, integrated with switch-to-running and Shift launch-all (M8). |
| **In-Place Directory Drill-Down, Quick Filter & Terminal (v1.5.0)** | Real-directory popovers 2.0/2.5 add in-place subdirectory drill-down with a navigation stack, async `request_id` guard against stale responses, a bottom hover detail strip, an in-place top-bar modified-time/name sort toggle, and an in-place quick filter (magnifier micro-button / `Ctrl+F` / `/` reusing unified segmented highlighting and IME); directory right-click "Open in Terminal" follows the `wt` / `pwsh` / `powershell` / `cmd` fallback chain (M10 / M13 / M16 / M17). |
| **Segmented Highlight Instant Launch & Cheatsheet (v1.5.0)** | Unified pinyin / UTF-16 segmented highlighting across search results with `Ctrl+1..9` instant launch (M11); native `F1` / `?` keyboard shortcuts cheatsheet overlay (M18). |
| **Smooth Motion, Scrolling & Visual Density (v1.5.0)** | 120 ms smooth exit animation with interrupt rebound (M1); damped inertial smooth scrolling and popover enter/exit animations with pixel-locked D3D11 refraction and D2D painting plus `0.05px` frame-stop sleep (M9); Cozy (`42 DIP`) / Compact (`36 DIP`) list density with live zero-rescan settings preview (M14); Edge / Center / Opposite ambient composition with aligned centered refraction on an empty desktop (M15). |
| **Custom Shortcuts, Portable Mode & Settings Loop (v1.5.0)** | Custom shortcuts support arguments, working directory, and default administrator; placing a plain `portable.flag` file beside the exe enables green portable mode, consolidating config, backups, icon cache, logs, and recent launches into `./data` (M12); settings page 2 adds hidden-app restore, pop-out folder and group management, GUI editors for arguments / working directory / administrator, and one-click clearing of local recent-launch hash records; page 3 adds OKLCH + WCAG 4.5:1 wallpaper accent sync to the settings window solid-color tokens, list density, ambient position, portable-mode read-only hint, and one-click data / log folder shortcuts (M5 / M13 / M15 / M17). |
| **Lazy Cold-Start GPU Initialization (v1.5.0)** | `DCompDevice`, `DirectWrite TextCache`, and `ScrimOverlay` are initialized lazily on first show or ambient entry instead of at hidden cold start (M6). |
| **Edge Wave Scrubbing** | Hover the left or right screen edge to glide open a dual-layer frameless feathered click-through panel that leaves top-right window buttons, blank desktop areas, and the system tray unobstructed; clicking an empty click-through area collapses the panel immediately; scrub `★` / `A–Z` / `#` with a Gaussian wave supporting English and Chinese pinyin initials; scrolling the main list shows an ultra-thin scroll indicator on the inner edge opposite the letter rail (right edge when docked left, left edge when docked right) that fades out after 2 seconds (reusing the stop-frame one-shot timer, decoupled from click-through hit testing). |
| **Pop-Out Folders** | Downloads, Documents, and Pictures (resolved via Windows Known Folders for OneDrive compatibility) preview on hover with diagonal exit-locking to prevent accidental dismissal; the pop-out folder is scrollable: legacy defaults `max_items = 15` (and `0`) are lifted to 80 items with a hard cap of 200, the first 20 icons are predecoded, with independent wheel routing (never leaking to the main list), keyboard-follow scrolling, soft top/bottom fades, and a thin scroll indicator; supports in-panel top glass-capsule native renaming (with cursor editing and Chinese IME candidate-window following) and sort switching (by modified time / by name); left-clicking an expanded folder row again collapses it (the top-right "Open Folder" action and right-click still open the directory). |
| **Capsule Text Editing & Chinese IME** | The top glass capsule supports native single-line cursor editing for renaming, input, and creating a virtual app group: `←` / `→`, `Home` / `End`, click-to-place-caret, `Delete`, `Ctrl+Backspace`, and `Ctrl+A/C/X/V`, with horizontal scrolling and clipping for long text; the Chinese IME composition and candidate windows follow the caret, and typing after Select All overwrites the selection. |
| **Virtual App Groups & Top/Bottom Sorting** | Native `app_group` virtual app groups: right-click empty panel space, a folder, or an app row (including UWP) to create a group, one-click add/remove (up to 6 groups shown in the menu; when more than 6 exist, already-joined groups take priority and their original indices are preserved), or "New group with app..."; creation reuses the top glass capsule single-line editor and IME, and duplicate names are rejected. Virtual groups hide "Move to Recycle Bin" and offer "Remove from group" instead; group edits are saved in place without a full rescan. Favorites and folders gain right-click "Move to top / Move to bottom". |
| **Group Quick-Picker Mode** | A newly created virtual group **opens straight into** its fast check-and-build mode: the top capsule supports live pinyin / multi-word space-separated filtering, **joined items are always pinned to the top** (in stable in-group order), every toggle is saved in place without a full rescan, and leaving the mode shows a completion toast ("Updated group (N items)"). Both the pop-out "Manage" button and the group's "Manage members..." context entry open this mode. |
| **Optional Letter Scrub Bubble** | Scrubbing the letter rail can show the current letter as a bubble (`appearance.rail_scrub_bubble`, **off by default**): it hugs the right-hand panel without covering text and uses a dedicated corridor on the left without covering icons; a lightweight frosted round base, smooth follow, and scale-up pop-out, dimming only the active letter on the rail while visible to avoid duplicate letter visuals. |
| **Lightweight Glass Toast** | Action feedback appears as a lightweight glass toast at the bottom of the list: `FadeIn → Holding (animation paused) → FadeOut`, where the hold phase only wakes on a one-shot timer instead of spinning the frame loop; the toast is decoupled from `edge_watcher` click-through hit testing, never blocks clicks or auto-hide, and releases its window region on dismissal; bilingual high-frequency feedback covers path copied, hide, sort, pin/unpin, folder rename, switch to Apps mode, refresh, group add/remove, and move to top/bottom. |
| **Hybrid Search** | Click the magnifying-glass icon in the top-right corner of the expanded panel, or enable and press the global search hotkey (`Alt+Z` by default, off out of the box) for live pinyin initials, multi-token space-separated matching, and local privacy-hashed recent-launch ranking; right-clicking search results keeps the panel open. |
| **Accidental-Trigger Guards & Runtime Pause** | Tray **Edge Trigger** offers optional trigger-zone presets (standard `16%–84%` / center-guarded `28%–72%`, custom ranges preserved) plus a mouse-release short buffer (`edge.release_guard_ms`, default `350 ms`, `0` to disable, capped at `2000 ms`, a config option); the top-level tray action **Pause for 30 Minutes** shows a live remaining-minutes countdown, can be cancelled early, and auto-resumes on expiry without writing to disk or spawning a thread. |
| **Folder / Group Search, Quick Actions & Custom Aliases** | Search matches custom folders and virtual app groups by Chinese/English text, full pinyin, and initials, with unified selection, Enter to expand pop-outs, and layered `Esc` dismissal; adds `Ctrl+Shift+Enter` (run as administrator), `Ctrl+Enter` (open containing folder), and `Ctrl+Shift+C` (copy path, preserving `Ctrl+C` text copy); right-clicking an app allows custom search aliases (`overrides.<name>.aliases`) edited in the existing native top capsule. |
| **Per-Item Icon Repair & Ambient Clock Options** | Right-clicking an app offers "Choose custom icon…" (`.png` / `.ico` / `.exe`, auto-normalized to the current icon style with fallback to the original icon or a letter badge) and "Re-extract / Restore default icon" with deferred single-item cache invalidation (no flicker); Desktop Clock & Favorites gains a 12/24-hour format (`appearance.ambient_clock_format`, default `"auto"` following the system) and a clock-only mode (`appearance.ambient_clock_only`, hiding favorites), grouped under the tray **Desktop Ambient Mode ▸** submenu. |
| **Bounded Drag Reordering & Keyboard Fallback** | Mouse drag-and-drop reordering for pinned `★ Favorites`, custom folder/group order, and virtual-group membership (8 DIP dead zone, theme-colored insertion line, in-place save without rescan flicker, safe cancellation on `Esc` / right-click / focus loss; real directory file order is never draggable), backed by `Alt+↑` / `Alt+↓` keyboard reordering. |
| **Runtime Laptop Power Saver** | `appearance.auto_power_saver` (default `true`, toggleable under tray **System & Maintenance → Auto Power Saver on Battery**): full effect on AC power, dynamic wallpaper refresh and theme sampling slowed to `1.5 s` on battery, and a temporary switch to `minimal` plain solid with dynamic refresh and motion paused while Windows power-saver mode is active (light toast on first downgrade, auto-recovery on exit or AC power, never rewriting saved appearance settings). |
| **Local Config Backup, Restore & Missing-Path Relocation** | Tray **System & Maintenance → Config Backup & Migration** provides versioned `.toml` export (excluding personal recent-launch records by default), pre-import diff and missing-path preview, automatic pre-import snapshot + atomic write + read-back verification + rollback on failure, on-demand "Restore Pre-Import Backup...", and "Check & Relocate Missing Paths..." (skips UWP and virtual groups, never silently deletes, supports per-item relocation). |
| **Native 3-Page Settings Panel** | Opens on demand from tray **Settings...** as a minimal plain-solid Direct2D window with three pages — Trigger & Quiet / Content & Shortcuts / Appearance & Backup — supporting explicit preview, lossless cancel/restore, and save; closing the window immediately releases all graphics resources. |
| **Switch to Running Window** | Optional `edge.switch_to_running` switch, off by default and toggleable on page 2 of the settings panel; matches only argument-free ordinary desktop `.exe` / `.lnk` targets and skips shortcuts with arguments / UWP / documents; `Shift+click`, `Shift+Enter`, and the context-menu **Open New Instance** entry force a new instance. |
| **Liquid Glass 2.0** | Native D3D11 / HLSL optical refraction and crisp highlights, with three visual densities and `crystal` / `soft` / `subtle` reflection levels; the `minimal` mode is a plain solid look with zero refraction capture and never triggers `D3DCompile`. |
| **Wallpaper & Bilingual UI** | Auto light/dark tone from the wallpaper, optional wallpaper accent color following, and frameless Desktop Clock & Favorites mode (supports static, slideshow, and dynamic wallpapers); automatic sampling uses OKLCH perceptual color matching with hysteresis against misclassification, black-and-white / low-saturation wallpapers gracefully fall back to neutral silver / graphite accents, and dynamic and slideshow wallpapers transition smoothly with debouncing and automatic light/dark sync with the native settings window; live wallpaper glass refresh is off by default and, when explicitly enabled, offers five exclusive choices — off / power saver 1.5 s / standard 0.85 s / smooth 0.5 s / ultra 0.2 s; main-list and pop-out scrollbar colors follow the light/dark theme and wallpaper accent in one smooth transition; built-in Simplified Chinese and English UI (`language = "auto" \| "zh-CN" \| "en-US"`, following Windows display language by default and switchable live from the tray). |
| **Multi-Monitor & Control** | Switch between Desktop mode and Apps mode (Desktop + Start Menu + optional UWP) with automatic duplicate merging; pin/reorder favorites, hide/restore items, native shell context menus, multi-monitor trigger modes, sensitivity presets, and a per-app Quiet List; on mixed-DPI setups the edge trigger band is normalized per display scale, and left/right/top non-bottom taskbars (including the 4K 200% tray zone) are supported. |

---

## Visual Density

Out-of-the-box defaults are `glass_density = "crystal"`, `glass_reflection = "soft"`, `follow_wallpaper_accent = false`, and `live_backdrop_refresh = false` (all switchable live under the tray **"外观与玻璃" (Appearance & Glass)** submenu). When live wallpaper glass refresh is explicitly enabled, four exclusive choices are offered in the tray: off / power saver `1.5 s` / standard `0.85 s` / smooth `0.5 s`, mapped to `appearance.live_backdrop_interval_ms` (default `850`, clamped `250–5000`; `0` falls back to `850`).

| Mode | Refraction Scope | Refraction Screen Capture | Best For |
| :--- | :--- | :---: | :--- |
| `crystal` (default) | Native D3D11 / HLSL refraction and highlights across panels and row pills | Yes (trigger-side 620 DIP wide × full display height, captured before opening, memory only) | Full liquid-glass optical fidelity on GPU-accelerated setups |
| `balanced` | Real refraction on the letter rail, search pill, pop-out folders, and menus; regular rows stay minimal at rest and refract on hover, press, or focus | Yes (trigger-side 620 DIP wide × full display height, captured before opening, memory only) | Balanced depth with calmer everyday readability |
| `minimal` (plain solid) | Disables D3D11 refraction; uses only the feathered scrim and minimal D2D semi-transparent surfaces / hover pills | **No** (zero capture, and never triggers `D3DCompile`) | Preferences against refraction backdrop capture, lower GPU load, or minimalist styling |

> The "Refraction Screen Capture" column covers glass refraction backdrop sampling only; in `crystal` / `balanced` modes, the visible expanded panel also refreshes refraction on demand (governed by density, the `live_backdrop_refresh` toggle, and the `live_backdrop_interval_ms` cadence). Wallpaper theme color sampling is a separate path controlled by theme settings and enabled by default; see [Privacy and Data](#privacy-and-data).

---

## Controls & Shortcuts

| Action | Behavior |
| :--- | :--- |
| Move cursor to left/right edge (default left, 2px) | Expand panel after ≈100 ms dwell (presets: Fast 0.06 s / Default 0.10 s / Delayed 0.18 s); supports all outer edges or primary monitor only; on mixed DPI the trigger band is normalized per display scale, and left/right/top non-bottom taskbars are supported |
| Scrub vertically along the letter rail | Gaussian wave focuses the active letter group or `★ Favorites`; with "Letter Scrub Bubble" enabled the current letter also shows in a bubble (off by default) |
| Scroll the main list | An ultra-thin scroll indicator appears on the inner edge opposite the letter rail (right edge when docked left, left edge when docked right) and fades out after 2 seconds (never blocking clicks or auto-hide) |
| Hover a folder row | Expand pop-out folder preview after ≈150 ms; an overflowing pop-out folder is scrollable (legacy default 15 lifted to 80 items, hard cap 200); right-click to rename natively via the top glass capsule or switch sort order (modified time / name); left-clicking an expanded folder row again collapses it (the top-right "Open Folder" action and right-click still open the directory) |
| Scroll inside a pop-out folder / press `↑` `↓` `Home` `End` | Independent wheel routing scrolls only the pop-out folder and never leaks to the main list; arrow keys and `Home` / `End` move the selection and auto-scroll to follow; soft top/bottom fades and a thin scroll indicator show the scroll position |
| Left-click an app or file | Launch target and auto-hide panel |
| `Shift + click` / `Shift + Enter` / right-click **Open New Instance** | With `edge.switch_to_running` enabled, these three ways force a new instance instead of switching to a running window; only argument-free ordinary desktop `.exe` / `.lnk` targets are eligible for switching |
| Left-click an empty click-through area of the panel | Collapse the panel immediately |
| Rename / type / create a group in the top capsule | `←` / `→`, `Home` / `End`, click text to place the caret, `Delete`, `Ctrl+Backspace`, `Ctrl+A/C/X/V`; long text scrolls horizontally and is clipped; the Chinese IME composition and candidate windows follow the caret, and typing after Select All overwrites the selection; creating a virtual app group reuses the same editor and IME |
| Create / manage virtual app groups | Right-click empty space, a folder, or an app row (including UWP) and choose "New app group..." or "New group with app..."; duplicate names are rejected; app rows can one-click add/remove groups (up to 6 groups shown; when more than 6 exist, already-joined groups take priority and their original indices are preserved); inside a virtual group, right-click offers "Remove from group" and hides "Move to Recycle Bin"; group edits are saved in place without a full rescan |
| Group quick-picker mode | A newly created group opens straight into it; the pop-out "Manage" button or the group's "Manage members..." entry opens it as well; the top capsule filters live by pinyin / multi-word space-separated tokens, joined items stay pinned to the top, every toggle saves in place, and leaving shows a completion toast |
| Right-click an app, folder, or empty space | Pin/unpin `★ Favorites`, move to top / bottom, reorder, rename, hide, create an app group, or open shell options (does not dismiss search results prematurely); empty-panel right-click adds "Add link..." and "Settings...", and "Manage more groups..." opens Settings page 2 when more than 6 app groups exist |
| `Shift+F10` / `Apps` key, plus `↑` `↓` `Home` `End` `Enter` `Space` `Esc` in the menu | Invokes the self-drawn context menu from the current focused row; clamped to the work area with wheel scrolling, a 3 DIP scrollbar, and pixel-locked clipping, while suppressing keys / characters / IME passthrough while open (v1.6.1) |
| Click the clock / date in the pure-clock ambient mode | Expands the full panel directly; lock unlock or sleep wake restores the ambient state safely through the watcher without prematurely rebuilding the GPU (v1.6.1) |
| Real-directory popover error states and bottom micro-bar | `FolderReadError` distinguishes inaccessible directories from empty ones; with no hovered entry, the bottom bar falls back to the subdirectory parent-path breadcrumb (e.g. "Documents › Projects"), and renaming the root refreshes the navigation stack root name (v1.6.1) |
| Right-click an app: "Edit Search Aliases..." / "Choose custom icon…" / "Re-extract / Restore default icon" | Edit `overrides.<name>.aliases` in the native top capsule (Chinese/English, full pinyin, initials); custom `.png`/`.ico`/`.exe` icons are normalized to the current style with fallback to the original icon or a letter badge; single-item cache invalidation is deferred with no flicker |
| `Ctrl+Shift+Enter` / `Ctrl+Enter` / `Ctrl+Shift+C` / `Alt+↑` `Alt+↓` | Run as administrator / open containing folder / copy path (in pop-out directories, `Ctrl+C` copies file bodies while text-input `Ctrl+C` remains text copy) / keyboard reordering fallback; drag reordering is limited to pinned `★ Favorites`, custom folder/group order, and virtual-group membership — real directory file order is never draggable |
| `Ctrl+C` or right-click "Copy file" in a pop-out directory | Copies the selected file body as `CF_HDROP` so it can be pasted directly; does not conflict with quick-filter select-all or Chinese IME composition; distinct from `Ctrl+Shift+C` (copy path) (M19) |
| Custom shortcut URI (`https://` / `http://` / `ms-settings:`) | Opens directly through the protocol allowlist; disallowed schemes warn, skip, and never rewrite config, and `http(s)` logs keep only `scheme://host`; URI items offer no elevation, Explorer reveal, or file-body copy (M20) |
| Trigger high-frequency feedback | Path copied, hide, sort, pin/unpin, folder rename, switch to Apps mode, refresh, group add/remove, and move to top/bottom show a lightweight glass toast at the bottom of the list; it pauses animation while holding, stays outside interactive hit regions, and never blocks clicks or auto-hide |
| Click top-right magnifying glass / press enabled search hotkey (`Alt+Z`) | Enter live pinyin / multi-token space-separated search (weighted by hashed recent launches) |
| `Ctrl+1..9` | Instantly launch the matching search result, paired with unified pinyin / UTF-16 segmented highlighting |
| Middle-click an app | Force a new instance (bypassing switch-to-running) |
| Top-bar pin button / right-click empty panel space → pin panel temporarily | Runtime-only pin that writes nothing to disk, enabling continuous cross-window drops and multi-app launches |
| Magnifier micro-button / `Ctrl+F` / `/` inside a popover | In-place quick filter reusing unified segmented highlighting and Chinese IME |
| Click or press `Enter` on a subdirectory inside a popover / `Shift+Click` / `Backspace` / `Alt+←` | Drill down in place (`Shift+Click` or `Shift+Enter` opens in File Explorer); `Backspace` / `Alt+←` steps back along the navigation stack with an async `request_id` guard against stale responses |
| Right-click a pop-out folder / directory row → "Open in Terminal" | Opens that directory through the `wt` / `pwsh` / `powershell` / `cmd` fallback chain |
| Drop external files / folders / programs onto the panel | Pure Win32 `WM_DROPFILES` into the drawer (64-item per-batch cap and deduplication; folder drops create pop-out folders, program drops add shortcuts or idempotently join virtual groups) |
| Pop-over top bar "Launch" or right-click a virtual app group → "Launch All Apps" | 120 ms staggered launch of the whole group (capped at 12 items, integrated with switch-to-running and Shift launch-all) |
| `F1` / `?` | Open the native keyboard shortcuts cheatsheet overlay |
| `↑` / `↓`, `Enter`, `Esc` | Move selection, launch selected item, clear search or dismiss |
| Move cursor away from panel | Auto-hide after ≈250 ms |

<details>
<summary><strong>System Tray Menu Details</strong> (click to expand all settings)</summary>

<br />

Right-click the EdgeWave blue wave badge in the notification area. Since `v1.2.1` the menu is regrouped by task, and since `v1.3.0` it had 11 top-level items (adding the top-level **Pause for 30 Minutes** live countdown item); since `v1.4.0` it has **12 top-level items** (separators not counted, adding item 11 **Settings...** above **Exit EdgeWave**), fully rewritten in plain bilingual wording and collapsed back to **at most three levels** so it no longer zig-zags on high-DPI displays:

1. **Show Panel Now**
2. **Pause Edge Trigger** (checkable)
3. **Pause for 30 Minutes** (runtime dynamic remaining minutes, can be cancelled early, auto-resumes on expiry, no disk writes or extra threads)
4. **Search Shortcut ▸**: toggle the shortcut (shows current chord and conflict state), Change Shortcut...
5. **Fullscreen & Quiet ▸**: auto-pause in fullscreen toggle; quiet-list actions (one-click pause/resume for the current foreground app, remove individual entries, clear the pause list; shows a disabled hint when no foreground app is available and the list is empty)
6. **Content & Shortcuts ▸**: Add Shortcut to `★ Favorites`, Add Shortcut to Panel, Add Favorite Folder; when manual items exist, a "Remove Custom Shortcuts" submenu (including cleanup of missing entries), and when hidden items exist, a "Restore Hidden Items" submenu (individually or all at once)
7. **App Source ▸**: Desktop Icons Only, All Apps (Desktop, Start & Store), Include Microsoft Store Apps
8. **Appearance & Glass ▸**: **Color Mode** (Auto (Match Background) / Light / Dark), **Panel Glass Effect** (Minimal Solid (No Capture) / Light Frosted Glass / Crystal Frosted Glass), **Edge Highlight** (Bright / Soft / Subtle); Glass Icon Bases, **Letter Scrub Bubble** (off by default), Tint Accents to Wallpaper, **Desktop Ambient Mode ▸** (Desktop Clock & Favorites toggle, Clock Only (Time & Date), Follow System / 24-Hour Clock / 12-Hour Clock); **Live Wallpaper Blur** with four exclusive choices (Off (Power Saver · Default) / Power Saver (1.5 s) / Standard (0.85 s) / Smooth (0.5 s), mapped to `appearance.live_backdrop_interval_ms`)
9. **Edge Trigger ▸**: Left Edge / Right Edge, All Outer Screen Edges / Primary Screen Only, hover-open speed (Open After 0.06 s (Fast) / Open After 0.10 s (Default) / Open After 0.18 s (Delayed)), trigger zone presets (standard `16%–84%` / center-guarded `28%–72%`, custom ranges preserved)
10. **System & Maintenance ▸**: Refresh Apps & Icons, Open Config File, Open Logs Folder, **Config Backup & Migration ▸** (Export Config Backup..., Import Config Backup..., Restore Pre-Import Backup..., Check & Relocate Missing Paths...), **Auto Power Saver on Battery** (`appearance.auto_power_saver`, default on; slows refresh on battery and temporarily switches to `minimal` plain solid in Windows power-saver mode without rewriting saved settings), the **Language (语言)** submenu (Follow System (Auto) by default / 简体中文 / English, switching live), Start with Windows
11. **Settings...** (lazily creates the native 3-page plain-solid settings panel; closing destroys the window and releases all graphics resources)
12. **Exit EdgeWave**

> The mouse-release short buffer `edge.release_guard_ms` (default `350 ms`, `0` to disable, capped at `2000 ms`) is a `config.toml` option, not a tray menu item; custom trigger-zone ranges are likewise preserved in configuration, while the tray offers only the two presets.

</details>

---

## Privacy and Data

- **Local-First by Default, Zero Telemetry**: Zero telemetry, zero analytics, and zero background network requests out of the box (`updates.auto_check = false`). Only when you manually click "Check for Updates" or explicitly opt into the 24-hour check does EdgeWave make read-only HTTPS requests via native Windows WinHTTP to four allowlisted official GitHub Releases hosts (`github.com/brokenstring777/EdgeWave/`, `api.github.com/repos/brokenstring777/EdgeWave/`, `objects.githubusercontent.com`, `release-assets.githubusercontent.com`) with a version-only `EdgeWave/<version>` User-Agent and zero device identifiers. Both the archive and extracted `EdgeWave.exe` are verified via pure-Rust SHA-256, and check timestamps are stored separately in `update_state.txt` (`./data/update_state.txt` in portable mode) without modifying `config.toml`. Configuration, icon cache, and logs stay strictly on your machine.
- **Screen Refraction Sampling vs. Wallpaper Theme Sampling**:
  - **Screen Background Refraction Sampling (controlled by glass density)**: Only in `crystal` and `balanced` modes, in addition to capturing one frame of the trigger side's 620 DIP-wide, full-display-height region right before opening, while expanded EdgeWave refreshes the in-memory refraction texture on underlying window switches/minimizes, wallpaper changes, or when "live wallpaper glass refresh" (`live_backdrop_refresh = true`, off by default; when explicitly enabled the tray and Settings offer five exclusive choices — off / power saver 1.5 s / standard 0.85 s / smooth 0.5 s / ultra 0.2 s, mapped to `appearance.live_backdrop_interval_ms`, default 850 ms, clamped 150–5000 ms) is enabled. Refresh prefers temporary `WDA_EXCLUDEFROMCAPTURE` for zero-flicker capture (falling back to a brief hide only on event-driven paths when unsupported), and passes the image to the GPU in memory for Gaussian blur and optical refraction compositing. It is **never written to disk, transmitted, or persisted**. The captured backdrop texture is released as soon as the panel is hidden (both normal collapse and Desktop Clock & Favorites hide) and is captured afresh on the next open. Switching to `minimal` (plain solid) disables this refraction capture path only (even when `live_backdrop_refresh` is enabled); the glass visuals retain the feathered scrim and minimal D2D translucent surfaces, and the refraction shader is never compiled via `D3DCompile`.
  - **Wallpaper Theme Sampling (controlled by theme settings, independent of glass density)**: Following the wallpaper (`theme = "auto"`) is **on by default**, and `follow_wallpaper_accent = true` also enables sampling. When enabled, static/slideshow wallpaper colors are sampled by reading the wallpaper file, while dynamic wallpapers are sampled by capturing frames of the wallpaper host window. When `live_backdrop_refresh` is enabled and the panel exposes pure wallpaper, EdgeWave reuses a low-resolution sample of that frame to update theme tone and accent color (still independently gated by the theme and accent toggles). `minimal` does not disable this path. Setting the theme to fixed `light` or `dark` and turning off "Tint Accents to Wallpaper" stops wallpaper sampling. Main-list and pop-out scrollbar colors read from the same palette value and transition smoothly with the light/dark theme and wallpaper accent — a purely local color computation that adds no extra sampling and retains no data.
- **Log Redaction & Rotation**: Logs default to `%LOCALAPPDATA%\EdgeWave\logs\edgewave.log` with user paths redacted and automatic `1 MiB` rotation. Detailed diagnostic logging is opt-in via `diagnostic_logging = true` (or `EDGEWAVE_DIAGNOSTIC=1`).
- **Local Recent-Launch Ranking**: Stored in `%LOCALAPPDATA%\EdgeWave\recent_launches.toml` (capped at 64 entries with oldest-entry eviction). It stores **only FNV-1a 64-bit hashes of normalized target paths, launch counts, and timestamps — never raw paths or app names** — and is never uploaded or sent over the network.
  - On settings page 2 you can **clear all local recent-launch hash records with one click and delete `recent_launches.toml` from disk**. In green portable mode (a plain `portable.flag` file beside the exe), config, backups, icon cache, logs, and recent launches are consolidated into `./data` next to the executable.
- **Local Config Backup & Pre-Import Snapshot (v1.3.0)**: Versioned `.toml` backup export **excludes personal recent-launch records (`recent_launches`) by default**; pre-import snapshots are kept only on this machine under `%APPDATA%\EdgeWave\backups\`, with atomic write, read-back verification, and rollback on failure. Backup, diff preview, and missing-path relocation are entirely offline with zero network access.
- **Battery & Power-Saver Detection (v1.3.0)**: Runtime automatic power saving calls only the local read-only Win32 `GetSystemPowerStatus`; it collects no location data, makes no network requests, and never rewrites saved appearance settings.
- **Folder Opening Handoff (Rust Explorer)**: If Rust Explorer is detected on this machine, opening a folder or revealing a file is handed off to `rust-explorer.exe` (with `--select` when revealing a file) instead of the system Explorer; it falls back to the system method only if launching the handoff fails. Detection checks only `%ProgramFiles%\rust-explorer\rust-explorer.exe`, `C:\Program Files\rust-explorer\rust-explorer.exe`, and `%LOCALAPPDATA%\Programs\rust-explorer\rust-explorer.exe`.
- **External Drag-and-Drop**: Uses pure Win32 `WM_DROPFILES` only (zero OLE COM), reads dropped paths locally, and writes to local configuration idempotently — no network access or uploads.
- **Pop-Out File-Body Copy (M19, v1.6.0)**: Encodes only validated local file paths as `CF_HDROP` into the local clipboard — no network access or uploads; empty or whitespace-only paths, embedded NUL, and `..` parent entries are rejected.
- **Custom Shortcut URI Allowlist & Log Redaction (M20, v1.6.0)**: Allows only `https://`, `http://`, and `ms-settings:`; disallowed schemes warn and are skipped without rewriting configuration; `http(s)` logs retain only `scheme://host`, stripping path / query / fragment; URI items offer no default elevation, Explorer reveal, or file-body copy.
- **Per-Monitor Wallpaper Sampling & Cache (M21, v1.6.0)**: `IDesktopWallpaper` samples wallpapers and solid colors per monitor locally and keeps an independent per-monitor hysteresis cache in memory; used solely for local theme colors, never written to disk or uploaded.
- **Session Lock Watch (M23, v1.6.0)**: `LoadLibraryExW(..., LOAD_LIBRARY_SEARCH_SYSTEM32)` loads `wtsapi32.dll` only from System32 to subscribe solely to this session's lock notification for GPU deep hibernation; zero new dependencies, and no data is collected or uploaded.
- **Top Music Pulse Strip & On-Demand WASAPI Audio Spectrum (v1.7.0)**: SMTC session reading, album-art decoding, and on-demand WASAPI loopback FFT analysis run 100% locally and offline with zero network requests. No audio samples are ever recorded, cached, or written to disk — frames are transformed into band magnitudes in memory and discarded immediately. Capture starts only when the panel is expanded and media is actively playing, and stops with `IAudioClient` released immediately when hidden, after ~2 s of pause convergence, or in power-saver mode.
- **No Global Input Hooks**: Edge activation uses 30 Hz `GetCursorPos` polling — never `WH_MOUSE_LL` or keyboard hooks, and never replaces `explorer.exe`.

---

## Measured Performance

> Pure Rust native pipeline (Direct3D 11 + DXGI + DirectComposition + Direct2D 1.1 + DirectWrite) behind a `WS_EX_NOREDIRECTIONBITMAP` transparent window. These are isolated measurements of the **authoritative `v1.8.1` Release Build CI MSVC artifact** (run `53097877303`, job `164423875015`, artifact `18385620505`, CI Runs `53097857194` (main) and `53097877324` (tag `v1.8.1`, `689 passed`); `EdgeWave-v1.8.1-windows-x64.zip`, SHA-256 `e15ce739df7f224eaf70d1076a9a1c51075f85d7b5faf7014ac2a254b917fcf4`, re-downloaded from the published Release and byte-for-byte identical). No local build is mixed in. Building on `v1.5.0` M6 lazy cold-start GPU / DirectWrite / ScrimOverlay initialization and `v1.6.0` M23 tiered hibernation, `v1.8.1` defers launching `edgewave-smtc` until the first drawer expand. Run B hidden cold-start idle uses **`26.80 MiB`** working set (`28,106,752 B`) and **`6.52 MiB`** private (`6,840,320 B`): down `33.21%` / `32.63%` from `v1.8.0`, and `56.84%` / `89.13%` from `v1.4.0` (`62.11` / `59.99 MiB`). Run B's `GetProcessTimes` CPU delta over `12.034 s` is `0.000 ms` (`0` accounting ticks, `0.000%` observed single-core; 1-tick ceiling `15.625 ms` / `0.130%`). The independent edge monitor still polls at about 30 Hz: **this is an accounting-quantum measurement, not literally 0% CPU/GPU**.

- **Test environment**: Windows 11 x64 · 2560×1600 @ 192 DPI (200%, single display) · D3D11 hardware acceleration (live wallpaper active).
- **Isolation**: Each of runs A / B / C / D had its own fresh isolated `APPDATA` / `LOCALAPPDATA` under `%TEMP%`, with no access to the daily profile. All launched with `--smoke-ms`; cursor position was restored afterwards. A: `4000 --show`, normal timer exit (3 desktop icons scanned, 3 extracted, 0 failures, 3 predecoded). B: `30000`, no `--show` (fresh default `config.toml` `5,773 B`, SHA-256 `d07b781c6d45c166f9b8ad1fba4bd13e2588fc36ad47210dd43b8b0c68890d0c`), closed via `PostMessageW(WM_CLOSE)` after T1. C: `25000 --show`, `VK_ESCAPE` posted to the main window after the expanded +3.0 s baseline, then `WM_CLOSE` at +10.0 s after collapse. D: `35000 --show`, dark theme + `en-US`, blank-area right-click opened Settings, verified page 1, page 3, exact `640×520 DIP` scrolled to the bottom "Version & Updates" card, and clicked to run a live WinHTTP HTTPS update check.

> **Size vs. residency**: The latest authoritative `v1.8.2` CI artifact (run `53117880949` / job `164486212258`) is `3.53 MiB` (`3,701,248 B`, SHA-256 `1dce50138fd5fb6762c0a8d9a7df36e80fde7df44ebbce0a5b2adf3ab1e5206a`) for `EdgeWave.exe`, `1,515,912 B` (≈`1.45 MiB`, SHA-256 `a41176754a11ed19c54d6966ff10ce6482823c6935f54814d20612a3f6d8dd84`) for the ZIP, and `205 B` for `SHA256SUMS.txt`. `v1.8.2` only fixes launch display-name suffix stripping with the same runtime pipeline as `v1.8.1` (isolated R3 smoke verified Run B at `34.24 / 9.41 MiB`, `0.000 ms` CPU delta, `0` `edgewave-smtc`/`ew-updater`; Run A `324.7 ms` GPU init, `114.22 / 94.62 MiB` at +2.0 s, 0 WARN / 0 ERROR). The full four-run (A/B/C/D) baseline below is from `v1.8.1`: `3.53 MiB` (`3,698,176 B`) executable, hidden cold-start idle about `26.80 MiB` working set / `6.52 MiB` private (`318` handles, `9` threads, `0` `edgewave-smtc`, `0` `ew-updater`, `0` background requests), first-show lazy graphics initialization `290.1–323.2 ms`, expanded panel about `103.01 MiB`, and collapsed panel about `90.46 MiB`.

| Metric | Measured | Notes |
| :--- | :--- | :--- |
| Single `.exe` size | `3.53 MiB` (`3,698,176 B`) | Authoritative MSVC `EdgeWave.exe`, SHA-256 `143263669c0a3c4dd2a187aec772039da8f04306ef1135d37c52879bfaa498c8`; `opt-level = "s"`, `lto = true`, `strip = true`; PE `FileVersion = 1.8.1.0`, `ProductVersion = 1.8.1`, `IsPreRelease = False`, Authenticode `NotSigned` |
| Release `.zip` size | ≈`1.44 MiB` (`1,514,607 B`) | Contains `EdgeWave.exe`, `README.md`, `LICENSE`, `THIRD-PARTY-NOTICES.txt`; SHA-256 `e15ce739df7f224eaf70d1076a9a1c51075f85d7b5faf7014ac2a254b917fcf4`. `SHA256SUMS.txt`: `205 B`, SHA-256 `0fad14c51d282478db83dbca21020c2f49c56712cb2760e66d0ee2279bc244dd` |
| Hidden idle (Run B, `--smoke-ms 30000`) | T0 / T1: `28,106,752 B` (**`26.80 MiB`**) working set / `6,840,320 B` (**`6.52 MiB`**) private | Main window invisible; `ScrimOverlay` not created; 0 GPU initializations, 0 network requests, `0` `edgewave-smtc`, `0` `ew-updater`, no `update_state.txt` created; T0→T1 memory, GDI, USER, handles and threads show zero growth; `-33.21% / -32.63%` vs `v1.8.0`, `-56.84% / -89.13%` vs `v1.4.0`; GDI/USER `49/10`, Handles `318`, Threads `9`; `WM_CLOSE` `29.36 ms`, ExitCode `0` |
| Hidden idle CPU delta (Run B) | `0.000 ms / 12.034 s` (`0` ticks, `0.000%` observed single-core; 1-tick upper bound `15.625 ms` / `0.130%`) | `GetProcessTimes` kernel + user delta (`203.125 → 203.125 ms`); **not evidence of absolute 0% CPU/GPU**; the independent edge monitor still polls at about 30 Hz |
| First-show lazy GPU initialization | Run A `290.1 ms` / Run C `323.2 ms` | DComp/D2D `286.5 / 319.5 ms`, DirectWrite `2.6 / 2.7 ms`, Scrim `1.0 / 1.1 ms`; `720×1600 px @ 192 DPI` (`360×800 DIP`) |
| Expanded smoke (Run A, `--smoke-ms 4000 --show`) | +2.0 s main value `103.01 / 91.20 MiB` (WorkingSet / Private) | First visible `615.40 ms` (Scrim `636.94 ms`), `edgewave-smtc` lazily started (`1`); +1.0 s `102.99 / 91.16 MiB`, +2.0 s `103.01 / 91.20 MiB`, +3.0 s `103.00 / 91.16 MiB`; both windows visible; normal timer exit, ExitCode `0`, `4,689.43 ms` |
| Expand and collapse recovery (Run C, `--smoke-ms 25000 --show`) | Expanded +3.0 s `103.80 / 92.89 MiB` → collapsed +10.0 s `90.46 / 66.03 MiB`; reclaimed `13,991,936 B` (`13.34 MiB`) WS / `28,160,000 B` (`26.86 MiB`) private | Esc hides both main and Scrim in `136.06 ms`; both invisible at +0.5 s (`90.73 / 66.31 MiB`) and +10.0 s (`0.000 ms` idle CPU delta); reusable graphics device retained; `WM_CLOSE` `50.31 ms`, ExitCode `0` |
| GDI / USER and threads | Run A +2.0 s `59 / 18`, `36` threads; Run B `49 / 10`, `9`; Run C collapsed +10.0 s `53 / 16`, `36` | Run B `12.034 s`: zero delta for every counter; Run C both windows hidden after collapse |
| `WM_CLOSE` exit | Run B `29.36 ms`, Run C `50.31 ms`, Run D `70.78 ms`, Run A normal timer exit | All `ExitCode = 0`; no leftover test process |
| Default-log and privacy health | A/B/C/D: `0` WARN, `0` ERROR | All four valid UTF-8 (B `991 B / 9`, A `1,310 B / 12`, C `1,310 B / 12`, D `1,460 B / 15`); zero local-path leakage, zero device loss / `0x88980800`; daily config SHA-256 unchanged; cursor restored |
| Native Settings dark + live WinHTTP check (Run D) | Page 1, page 3, `640×520 DIP` bottom updates card, and post-check: `0/42` pure-white `PrintWindow(2)` samples | Dark + `en-US` (`sidebar 25,25,25` / `win 43,43,46`); opened in `333.07 ms` (`1520×1160 px @ 192 DPI`); page-3 diff ratio `24.7807%`; live HTTPS check completed in `1,036.16 ms`, logged `当前版本 v1.8.1 高于线上最新 v1.8.0` and rendered `Current v1.8.1 is newer than latest release v1.8.0`, `ew-updater` exited, `update_state.txt` written without modifying `config.toml`; GDI `63→59` (`-4`) / USER `24→23` (`-1`) on close |

**Run A: expanded smoke (both windows visible at all three samples; cumulative CPU `750.000 / 781.250 / 843.750 ms`; `edgewave-smtc` = `1`)**

| Sample | WorkingSet | Private Bytes | GDI | USER | Handles | Threads |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| +1.0 s | 107,991,040 B (102.99 MiB) | 95,584,256 B (91.16 MiB) | 54 | 17 | 557 | 35 |
| **+2.0 s (main value)** | **108,015,616 B (103.01 MiB)** | **95,629,312 B (91.20 MiB)** | **59** | **18** | **561** | **36** |
| +3.0 s | 108,003,328 B (103.00 MiB) | 95,584,256 B (91.16 MiB) | 54 | 17 | 557 | 35 |

**Run B: hidden idle (main window invisible; `ScrimOverlay` not created; `0` `edgewave-smtc`, `0` `ew-updater` threads)**

| Sample | WorkingSet | Private Bytes | Cumulative CPU | GDI | USER | Handles | Threads |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| T0 | 28,106,752 B (26.80 MiB) | 6,840,320 B (6.52 MiB) | 203.125 ms | 49 | 10 | 318 | 9 |
| T1 | 28,106,752 B (26.80 MiB) | 6,840,320 B (6.52 MiB) | 203.125 ms | 49 | 10 | 318 | 9 |
| **Delta (`12.034 s`)** | **0 B** | **0 B** | **0.000 ms (0 ticks)** | **0** | **0** | **0** | **0** |

**Run C: expanded then collapsed (both windows invisible at +0.5 s and +10.0 s)**

| Sample | WorkingSet | Private Bytes | Cumulative CPU | GDI | USER | Handles | Threads |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Expanded +3.0 s | 108,843,008 B (103.80 MiB) | 97,398,784 B (92.89 MiB) | 1,078.125 ms | 54 | 17 | 563 | 37 |
| Collapsed +0.5 s | 95,141,888 B (90.73 MiB) | 69,533,696 B (66.31 MiB) | 1,156.250 ms | 53 | 16 | 558 | 36 |
| Collapsed +10.0 s | 94,851,072 B (90.46 MiB) | 69,238,784 B (66.03 MiB) | 1,156.250 ms | 53 | 16 | 558 | 36 |

Measured extended styles: main window `0x08200098`, `ScrimOverlay` `0x080800A8`, consistent with `AGENTS.md` red line 2. Run A/B/C/D used the authoritative CI executable; no local build is substituted.

## Unsigned Binary Notice

The `v1.8.2` release of `EdgeWave.exe` is **currently not Authenticode-signed**. Windows SmartScreen may display an "Unknown publisher" warning on first launch.

1. Verify the SHA-256 digest of the downloaded zip against `SHA256SUMS.txt` from the same Release's Assets (the hash of the extracted `EdgeWave.exe` is listed in the same file); for full verification steps, PE version-property checks, and scope notes, see the [Release Verification guide](./docs/RELEASE-VERIFICATION.md).
2. Or expand **Build from Source** below to audit and compile it yourself.
3. For the security and privacy architecture (local-first by default, zero telemetry, opt-in allowlisted update check, no global input hooks, path-redacted logs by default) and the private vulnerability reporting channel, see [SECURITY.md](./SECURITY.md).

---

## Security & Verify

- [SECURITY.md](./SECURITY.md): supported versions (`1.8.x`), vulnerability reporting via GitHub Security Advisories / Private vulnerability reporting, security and privacy architecture, binary authenticity, and code signing status.
- [docs/RELEASE-VERIFICATION.md](./docs/RELEASE-VERIFICATION.md): the authoritative build chain (GitHub Actions `windows-latest` · `Release Build`), step-by-step checks of `SHA256SUMS.txt` and PE version properties, the boundary that path-scrubbed packaging is not a byte-for-byte reproducible build, and the roadmap for applying for free open-source code signing from the SignPath Foundation.
- The current signing status is stated plainly as **unsigned**: EdgeWave does not ask users to disable any Windows security feature. If SignPath is approved and integrated in the future, the signing certificate publisher will be shown as the SignPath Foundation, signing will happen at the CI boundary, and it will not change EdgeWave's runtime commitments of zero telemetry and zero background network requests by default.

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

> **Single version source**: The version comes only from `Cargo.toml`'s `package.version` (currently `1.8.2`). `build.rs` derives `ProductVersion` and `FileVersion` from `CARGO_PKG_VERSION` (`major.minor.patch.0`; `VS_FF_PRERELEASE` is set for prereleases). The packaging script's default version, package name, and VersionInfo expectations derive from the same source; an explicit `-Version` that disagrees with Cargo aborts immediately. For future version bumps, the build chain needs only the one `Cargo.toml` edit; everything else follows automatically (the badge at the top and example names below are static documentation for the current version).
>
> **Path-scrubbed local packaging, not a byte-for-byte reproducible build**: The script only pins dependencies with `--locked` and scrubs known build roots with `--remap-path-prefix`. Before compression it checks the staged executable's VersionInfo and icon and runs a **known build-root path scan** (screening known build roots only; not an exhaustive guarantee against every possible path leak). The Rust toolchain version is not pinned, PE timestamps and zip entry mtimes are uncontrolled, and `build.rs` has two artifact paths (resource compiler vs. pure-Rust COFF). A third party rebuilding this source is therefore not guaranteed to obtain the same SHA-256. `SHA256SUMS.txt` is for verifying download/transfer integrity, not a reproducible-build claim.

Outputs in `dist/`:
- `dist/EdgeWave-v1.8.2-windows-x64.zip`
- `dist/EdgeWave-v1.8.2-windows-x64/EdgeWave.exe`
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
   - `%LOCALAPPDATA%\EdgeWave` (icon cache, logs, hashed recent-launch ranking & update-check timestamp)

</details>

---

## Credits & License

- Licensed under the **MIT License** — see [LICENSE](./LICENSE).
- The native liquid-glass refraction and motion modules (`src/core/qyin_glass.rs`, `src/render/glass_renderer.rs`, and `src/render/glass/`) are ported from [`Qyin24/qyin-liquid-glass`](https://github.com/Qyin24/qyin-liquid-glass) **v2.0.0 (MIT License)** runtime sources. No GPL-3.0-only v1.0 samples, HTML previews, or third-party photography assets are included.
- Full third-party notices: [THIRD-PARTY-NOTICES.txt](./THIRD-PARTY-NOTICES.txt).
- Architecture and technical specs live in [`docs/`](./docs/).
- Security policy and vulnerability reporting: [SECURITY.md](./SECURITY.md); release verification, download integrity checks, and the code signing roadmap: [docs/RELEASE-VERIFICATION.md](./docs/RELEASE-VERIFICATION.md).
- The edge `A–Z` wave-scrubbing and pop-out folder interaction draws inspiration from Niagara Launcher on Android. EdgeWave is an independent pure-Rust implementation for Windows 11 containing no code or assets from it, and is not affiliated with or endorsed by Niagara Launcher or its developers.
