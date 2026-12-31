# 更新日志 · Changelog

本文件记录 EdgeWave 的重要变更。格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循[语义化版本](https://semver.org/lang/zh-CN/)。每个版本附一句英文摘要（English summary）。

## [未发布 / Unreleased]

## [v1.8.0] - 2027-01-01

### 新增 Added

- **原生 WinHTTP 内置检查更新与一键热替换重启（810c8ef）**：
  - **零新增第三方依赖**：直接依赖严格维持 5 个不变，仅在 `windows = "0.58"` 追加系统原生 `Win32_Networking_WinHttp` 特性；纯逻辑层 `src/core/updater.rs` 与 `src/core/updater/sha256.rs` 实现零 `unsafe` 的 FIPS 180-4 流式 SHA-256、稳定版 `SemVer` 严格比较（拒绝预发布/构建元数据）、4 域名 HTTPS 重定向白名单、`SHA256SUMS.txt` 双行严格解析及安装目录资格判定；
  - **防限流只读检查与严格校验**：主通道请求 `/releases/latest` 禁自动重定向提取 `Location` 标签（不消耗 GitHub API 60 次/小时额度）；下载 `SHA256SUMS.txt`（上限 16 KiB）与 `.zip`（上限 32 MiB）时手动逐跳（最多 5 跳）复核 HTTPS 白名单并同步计算流式 SHA-256，校验通过后方调用 `%SystemRoot%\System32\tar.exe` 绝对路径无黑框解压，再对包内 `EdgeWave.exe` 做非符号链接、体积区间、`MZ` 头及第二次完整 SHA-256 核验；
  - **同卷原子热替换、无竞态重启与只读降级**：可写普通目录执行 `.exe → .old` / `.new → .exe` 原子替换并拉起新进程携带 `--wait-pid <old_pid>`（拉起或替换任一步失败完整回滚），新进程在单实例检测前有界等待旧进程退出并自动清理 `.old` / `.new` 残留（零批处理/PowerShell 自删脚本）；检测到只读目录或 Scoop / WinGet / WindowsApps 托管路径时，自动降级为将已校验压缩包与 `SHA256SUMS.txt` 复制至下载目录并在资源管理器定位；
  - **隐私默认值与双语 UI 接线**：`[updates] auto_check = false` 默认关闭（默认零后台网络请求、隐藏冷启动 0 额外更新线程）；上次检查时间戳独立存入 `update_state.txt`（便携模式落 `./data`）绝不改写 `config.toml`；原生设置窗第 3 页底部新增「版本与更新」卡片（支持自动检查开关、版本与实时进度显示、状态切换主钮与「打开发布页」，`640×520 DIP` 中英零重叠），系统托盘菜单同步新增「检查更新... / Check for Updates...」。

### 变更 Changed

- **隐私与网络声明同步**：同步更新中英文 `README`、`SECURITY.md`、`docs/RELEASE-VERIFICATION.md`、`packaging/` 清单模板与 Issue 模板，如实将原「零联网 / 无内置更新器」口径更新为「零遥测、默认不产生后台网络请求；仅在手动点击『检查更新』或显式开启可选自动检查时通过原生 WinHTTP 访问 GitHub 官方 Releases 白名单域名」。

### 发布说明 Release Notes

- 版本号由 `1.7.1` 升至 `1.8.0`；直接依赖维持 5 个不变（`serde`、`toml`、`pinyin`、`png`、`windows`），其中 `windows = "0.58"` 仅追加 `Win32_Networking_WinHttp` 纯系统原生特性，`Cargo.lock` 第三方传递依赖零变化。
- 权威 CI MSVC 产物校验和、包体积与 R3 隔离性能实测留待 `v1.8.0` Release Build CI 完成后于 R4 回填；本阶段不写入任何本机 GNU 构建体积或哈希。

**English summary**: v1.8.0 introduces a native, zero-extra-crate built-in updater (810c8ef) powered only by `windows = "0.58"`'s `Win32_Networking_WinHttp` feature alongside pure-Rust FIPS 180-4 streaming SHA-256 and strict SemVer / allowlist logic in `src/core/updater/` (zero `unsafe`). Checks read `/releases/latest` redirect `Location` headers without consuming GitHub REST API quotas; downloads manually validate up to 5 HTTPS redirect hops against 4 official GitHub hosts, enforce size caps (`16 KiB` / `32 MiB`), verify both archive and extracted `EdgeWave.exe` SHA-256 against `SHA256SUMS.txt` using absolute `%SystemRoot%\System32\tar.exe`, perform same-volume atomic `.exe -> .old` / `.new -> .exe` replacement with rollback on launch failure, and hand off cleanly via `--wait-pid` cleanup without batch scripts. Read-only or Scoop / WinGet / WindowsApps directories automatically fall back to copying the verified archive to Downloads and revealing it in Explorer. `updates.auto_check` defaults to `false` (zero background network requests or threads on hidden cold start), timestamps are stored separately in `update_state.txt`, Settings page 3 adds a bilingual "Version & Updates" card, and the tray menu adds "Check for Updates...". Public privacy and packaging docs are updated accordingly; authoritative CI MSVC checksums and R3 measurements will be filled in after the v1.8.0 Release Build CI completes.

## [v1.7.1] - 2026-12-31

### 修复 Fixed

- **动态壁纸实时折射停刷、误杀与抢锁彻底修复（d34f3dd）**：
  - 解除 `on_live_backdrop_tick()` 对 `!self.anim_running` 的误拦截，修复听歌开启 WASAPI 频谱、鼠标波浪、果冻弹簧及 420 ms 主题色渐变期间动态壁纸实时刷新停刷或丢拍的问题，并补齐 `pending_hide` 守卫与在途保护阈值（`1000 ms`，搭配 `AppEvent::LiveBackdropFinished` 结束回执）防止高频节拍废帧饥饿；
  - 外部窗口遮挡判定改用面板当前真实可见矩形（`360 DIP` / 展开弹出层时 `620 DIP`），消除中左区域普通窗口对单列面板的大面积误杀；弹出层或分组勾选器由 `360 DIP` 扩至 `620 DIP` 且扩展区下方存在真实窗口时，自动触发零闪烁兜底重抓防穿帮；
  - `TIMER_WALLPAPER_POLL` 在实时折射启用、无遮挡且无连续失败时自动让路，并在面板展开后立即派发首拍，消除双线争抢 `PrintWindow` 单飞锁导致的静默丢帧。
- **配置默认注释校准**：修正 `src/core/config/defaults.rs` 中 `music.spectrum_enabled` 残留的旧阶段占位注释。

### 优化与新增 Added / Changed

- **可复用 GDI 窄条缓存与 `WorkerW` 句柄缓存（d34f3dd）**：拆出 `src/platform/wallpaper/live_strip.rs` 与 `src/platform/wallpaper/live_strip/gdi_cache.rs`，以 `AtomicIsize` 缓存动态壁纸渲染子窗 `HWND`（O(1) 探活失效再重扫），并通过懒驻留专用线程 `ew-wp-strip` 复用 `LiveStripGdiCache`（仅尺寸变化重建）；支持 `5 s` 空闲超时自毁与面板收起 / 停用实时刷新 / 深休眠 / 退出显式释放，保留 `400 ms` C1 超时熔断。
- **节拍下限放宽至 `150 ms` 并新增 `200 ms` 极速档（d34f3dd）**：`MIN_LIVE_BACKDROP_INTERVAL_MS` 由 `250 ms` 降至 `150 ms`，新增 `LiveBackdropIntervalPreset::Ultra`（`200 ms`）；设置窗第 3 页「动态壁纸玻璃刷新」升级为 5 分段 `[关闭 | 1.5s | 0.85s | 0.5s | 0.2s]`（640 DIP 窄宽零重叠），托盘菜单同步新增「极速 (0.2秒) / Ultra (0.2 s)」。插电生效，电池供电仍自动放慢至 `1.5s`，节能模式自动暂停。

### 发布说明 Release Notes

- 版本号由 `1.7.0` 升至 `1.7.1`；直接依赖严格维持 5 个不变（`serde`、`toml`、`pinyin`、`png`、`windows`），依赖 features 原样不动。
- **权威 CI MSVC 产物（Release Build CI run `52996285912`，job `164091075374`，artifact `18342856791`，CI Run `52996193886`（main）与 `52996285821`（tag `v1.7.1`）均 success）**：`EdgeWave-v1.7.1-windows-x64.zip` 1,471,683 B（约 1.40 MiB，SHA-256 `ebce1cea2cef320b4d1cd348f82c2f032978f6bd90768c61f01348a87b30edef`）；包内 `EdgeWave.exe` 3,584,512 B（约 3.42 MiB，SHA-256 `0f29c5dab6e079b986401b3bfd63b303948b63a7b916c3165c7dace63d5e371f`）；`SHA256SUMS.txt` 205 B（SHA-256 `ec784ba44b8ac372cebddc11780077c38e6ca28ee5c51efa4a4216cfb634e29f`）。PE `FileVersion = 1.7.1.0`、`ProductVersion = 1.7.1`、`IsPreRelease = False`，Authenticode `NotSigned`。
- **GitHub Release**：`v1.7.1` Release ID `505576752`，`published_at = 2026-12-31T16:15:40Z`；两个附件 ID `978992756`（ZIP）与 `978992757`（`SHA256SUMS.txt`），双重哈希校验通过。
- **隔离实测摘要**（隔离 `APPDATA` / `LOCALAPPDATA`，全新默认 `config.toml` `5,658 B`，SHA-256 `760fe3b70d1c3c300ae72ef4bde48bf870caa65618e85d1aaf9d5338dea67990`；表面 `720×1600 px @ 192 DPI`）：Run B 隐藏冷启动静置（`--smoke-ms 30000`，`30.310 s`）峰值 WorkingSet `41,824,256 B`（`39.89 MiB`）/ 峰值 Private `10,326,016 B`（`9.85 MiB`），主窗 `0x08200098` 不可见、`ScrimOverlay` 未创建、`ExitCode = 0`（峰值口径，未逐 tick 统计 CPU 增量）；Run A 展开冒烟（`--smoke-ms 4000 --show`）首次图形初始化 `294.6 ms`（DComp/D2D `290.1 ms`、DirectWrite `1.8 ms`、Scrim `2.7 ms`），扫描 42 项桌面图标，峰值 WorkingSet `116,731,904 B`（`111.33 MiB`）/ 峰值 Private `98,934,784 B`（`94.36 MiB`），`ex_style` `0x08200098` / `0x080800A8`，`ExitCode = 0`；两组日志（B `993 B`、A `1,312 B`）严格 UTF-8 有效，0 `[WARN]` / 0 `[ERROR]` / 0 本机路径泄漏 / 0 设备丢失。

**English summary**: v1.7.1 fixes live dynamic-wallpaper backdrop refresh stalls, false occlusion, and single-flight contention (d34f3dd): it removes the `!anim_running` gate so live refraction keeps updating during active WASAPI music spectrum, wave/spring motion, and theme transitions (with a `1000 ms` in-flight guard and `LiveBackdropFinished` completion ack); scopes external-window occlusion to the actual visible panel width (`360` vs `620 DIP`) with a flicker-free fallback refresh when popovers expand over windows; yields `TIMER_WALLPAPER_POLL` while live refraction is healthy and dispatches an immediate first tick on panel open; caches the `WorkerW` render child `HWND` and reuses GDI strip buffers inside a lazy 5 s idle-shutdown worker (`live_strip.rs` / `gdi_cache.rs`) with explicit release on hide/hibernation/exit; and lowers the minimum interval to `150 ms` with a new `Ultra (0.2 s / 200 ms)` preset across Settings page 3 and the tray menu (while preserving battery `1.5 s` throttling and Energy Saver pause). Authoritative CI MSVC artifacts (run `52996285912`, job `164091075374`, artifact `18342856791`; CI Runs `52996193886` and `52996285821`) are `1,471,683` bytes for the ZIP (SHA-256 `ebce1cea2cef320b4d1cd348f82c2f032978f6bd90768c61f01348a87b30edef`) and `3,584,512` bytes for `EdgeWave.exe` (SHA-256 `0f29c5dab6e079b986401b3bfd63b303948b63a7b916c3165c7dace63d5e371f`), with `SHA256SUMS.txt` at 205 bytes (SHA-256 `ec784ba44b8ac372cebddc11780077c38e6ca28ee5c51efa4a4216cfb634e29f`), published as GitHub Release `v1.7.1` (ID `505576752`, `published_at = 2026-12-31T16:15:40Z`, assets `978992756` and `978992757`). Isolated checks report Run B hidden-idle peak `39.89 MiB` WS / `9.85 MiB` private (`ScrimOverlay` not created, `ExitCode = 0`) and Run A first-show graphics init `294.6 ms` with peak `111.33 MiB` WS / `94.36 MiB` private (`ExitCode = 0`), with valid UTF-8 zero-WARN/ERROR logs.

## [v1.7.0] - 2026-12-31

### 新增 Added

- **顶部离线 SMTC 音乐脉动带（0b95824）**：接入 Windows 原生 `Media_Control` 会话监听，提供静息胶囊与悬停展开双行信息 / 三键播控 / 真实时长进度条；实现音频焦点优先级与暂停 5 分钟自动抑制（`paused_hide_minutes`）、纯离线专辑封面解码与 GPU 圆角缓存、顶部任务栏避让及搜索 / 顶置态自动让位；`[music]` 配置段支持旧配置缺省自动补齐与忽略应用列表（`ignored_apps`）。
- **按需 WASAPI 音频回环与零依赖纯 Rust FFT 液态丝带波浪（0c64954）**：在 `src/core/spectrum.rs` 实现原地基-2 Cooley-Tukey FFT（按采样率自适应 `2048 / 4096 / 8192` 点）、`20` 段对数频带（`45 Hz–14 kHz`）、`40 dB` 相对峰值 AGC（`-72 dBFS` 静音门限）及非对称阻尼（快起 `28 s⁻¹` / 缓落 `7.5 s⁻¹`）；绘制 Catmull-Rom 三次贝塞尔微光丝带波浪；仅面板展开且播放音乐时按需唤醒采集，隐藏 / 节能立即停采释放 `IAudioClient`，暂停 2 秒收敛停采，静止 30 Hz 节流，交互期间视觉让渡，设备热插拔 3 次有界退避与优雅降级。
- **原生设置窗「外观与备份」页音乐双开关（0c64954）**：拆出 `src/core/settings_ui/pages/appearance_page.rs`，新增中英双语开关「顶部音乐脉动带 / Top Music Pulse Strip」及从属联动开关「音频频谱丝带波浪 / Audio Spectrum Ribbon Wave」（主开关关闭时自动禁用并拦截从开关点击与焦点），接入纯视觉预览与草稿合并闭环。
- **Smooth 风格二阶欠阻尼果冻弹簧弹出动效（81700c0）**：新增纯数学原语 `src/core/spring.rs`（`OMEGA_N = 26.0 rad/s`、`ZETA = 0.64`，半隐式欧拉最大子步 `4 ms`、约 7.3% 柔和过冲与 280–320 ms 视觉收口），覆盖主面板列表行错峰弹出、文件夹弹出层与顶部音乐带悬停展开，与 D3D11 青音折射透镜像素级锁步，并严格联动系统 `reduce_motion` 与运行态 `EnergySaver` 自动降级。

### 修复 Fixed

- **折射底图按需刷新消除黑帧与闪烁（6aadb60）**：改进实时折射抓屏与动态壁纸更新路径，消除捕获闪烁 / 黑帧，引入场景变化防抖与冷却节流决策（`src/render/window/backdrop_refresh/decision.rs`）。
- **既有修复与结构整理归档（551855a / ea0c596）**：通过线程局部 RAII 守卫在 `TrackPopupMenuEx` 期间转发 `IContextMenu2`/`IContextMenu3` 消息并支持空弹出层多行提示换行（`551855a`）；将 9 个大文件的内联测试模块原样外提至同级 `tests.rs`（`ea0c596`），消除生产文件超长。

### 发布说明 Release Notes

- 版本号由 `1.6.2` 升至 `1.7.0`；直接依赖严格维持 5 个不变（`serde`、`toml`、`pinyin`、`png`、`windows`），其中 `windows = "0.58"` 仅追加 `Foundation_Collections`、`Media_Control`、`Storage_Streams`、`Win32_Media_Audio`、`Win32_Media_Audio_Endpoints` 纯系统原生 API 特性，未引入任何第三方依赖。
- **权威 CI MSVC 产物（Release Build CI run `52972297576`，job `164010982383`，artifact `18331618980`，CI Run `52971694387`（main）与 `52972297611`（tag `v1.7.0`）均 success，`646 passed; 0 failed; 0 ignored`）**：`EdgeWave-v1.7.0-windows-x64.zip` 1,461,702 B（约 1.39 MiB，SHA-256 `1e672b18261cd8bb29dfe454b39087b23f65a55ed7b1359cdc995cb4da9d07ef`）；包内 `EdgeWave.exe` 3,561,472 B（约 3.40 MiB，SHA-256 `40735307e9316bc525d2a4f6e943e2c1d1823b91a0d6f133a66ce0bb7cf78874`）；`SHA256SUMS.txt` 205 B（SHA-256 `9efee3e38a325f36a0b0569d0fa33803dbab8b18f767b8e0aa8f14c87e779ac6`）。PE `FileVersion = 1.7.0.0`、`ProductVersion = 1.7.0`、`IsPreRelease = False`，Authenticode `NotSigned`。
- **GitHub Release**：`v1.7.0` Latest Release ID `505411588`，`published_at = 2026-12-31T13:43:32Z`；两个附件 ID `978281550`（ZIP）与 `978281549`（`SHA256SUMS.txt`），发布后复下载与权威 CI 包逐字节一致（ZIP / EXE / `SHA256SUMS.txt` 三项全部 IDENTICAL）；`v1.6.2` 历史 Release（ID `502271662`）保持未动。
- **R3 权威包实测摘要**（各组隔离 `APPDATA` / `LOCALAPPDATA`，全新默认 `config.toml` 5,625 B、SHA-256 `e8d681ed6c4f26e62ee7de4d6619a012c2de861a97ad39ff77855bb402e89b80`；扫描 42 项桌面图标，新提取 42 / 失败 0 / 预解码 6；表面 `720×1600 px @ 192 DPI` / `360×800 DIP`）：Run B 隐藏冷启动静置（`--smoke-ms 30000`，`12,000.166 ms` / `12.000 s` 间隔）WorkingSet `41,668,608 B`（`39.74 MiB`）/ Private `9,809,920 B`（`9.36 MiB`），较 `v1.4.0` 的 `62.11 / 59.99 MiB` 分别下降约 `36.02%` / `84.41%`；GDI/USER `50/13`、Handles `408`、Threads `14`；主窗不可见、`ScrimOverlay` 未创建，0 次 GPU 初始化、0 次 WASAPI 启动，T0→T1 内存 / GDI / USER / 句柄 / 线程零增长，CPU 增量 `0.000 ms` / 0 tick（实测单核 `0.000%`，理论上界 1 tick `15.625 ms` / `0.130%`，不等同于绝对 0% CPU/GPU），`WM_CLOSE` 退出 `45.92 ms`，`ExitCode = 0`。Run A 首次展开初始化 `299.2 ms`（DComp/D2D `294.8 ms`、DirectWrite `2.0 ms`、Scrim `2.3 ms`），主窗首次可见 `747.03 ms`；+1.0 s `113.76 / 96.99 MiB`，+2.0 s 主值 `114.50 / 97.79 MiB`（GDI/USER `55/20`、Handles `640`、Threads `35`），+3.0 s `114.12 / 97.53 MiB`，总耗时 `4,835.49 ms`，`ExitCode = 0`。Run C 首次展开初始化 `316.6 ms`（DComp/D2D `311.7 ms`、DirectWrite `2.2 ms`、Scrim `2.8 ms`），首次可见 `672.40 ms`，展开 +3.0 s 基线 `114.18 / 98.38 MiB`（GDI/USER `55/20`、Handles `646`、Threads `37`），`VK_ESCAPE` 后主窗 `148.34 ms`、`ScrimOverlay` `138.64 ms` 隐藏；收起 +0.5 s `89.28 / 72.18 MiB`、+10.0 s `89.13 / 72.03 MiB`（GDI/USER `54/17`、Handles `627`、Threads `36`），相对基线回收 WS `26,267,648 B`（`25.05 MiB`）/ Private `27,631,616 B`（`26.35 MiB`）；`WM_CLOSE` 退出 `67.31 ms`，`ExitCode = 0`；`ex_style` 主窗 `0x08200098` / `ScrimOverlay` `0x080800A8`，符合 `AGENTS.md` 红线 2。Run D 暗色 + `en-US` 第 1 → 第 3 页（外观与备份，含音乐双开关）+ 滚动 + 窄宽：`614.15 ms` 打开设置窗（含菜单键等待，客户区 `1520×1160 px @ 192 DPI`），第 1 页（`sidebar 25,25,25` / `win 32,32,32` / `card 43,43,46`）、第 3 页（差异率 `0.2564`）、滚轮下滚（差异率 `0.3983`）与窄宽 `1286×1047 px` 均 `PrintWindow(2)` 纯白 `0/42`；关窗 GDI `64 → 60`（`-4`）/ USER `27 → 26`（`-1`），`WM_CLOSE` 退出 `92.59 ms`，`ExitCode = 0`。四组日志（B `993 B / 9`、A `1,312 B / 12`、C `1,312 B / 12`、D `1,238 B / 12`）均严格 UTF-8 有效，0 `[WARN]` / 0 `[ERROR]` / 0 本机路径泄漏 / 0 设备丢失 / 0 WASAPI 异常告警；日常 `config.toml` 前后 SHA-256 一致（2,077 B），光标还原，无残留测试进程。自动化隔离环境未注入活跃音频播放，播放态 SMTC 悬停展开与 WASAPI 实时丝带波浪待本机播放音频时快速目视抽验。

**English summary**: v1.7.0 adds an offline SMTC top music pulse strip with hover controls, track progress, pure-offline album-art caching, focus priority, and 5-minute paused suppression (0b95824); an on-demand WASAPI loopback audio spectrum ribbon wave powered by a zero-dependency pure-Rust radix-2 FFT (`2048/4096/8192`-point adaptive, 20 logarithmic bands, 40 dB relative-peak AGC, Catmull-Rom cubic ribbon) that releases `IAudioClient` immediately when hidden or in power-saver mode (0c64954); two linked bilingual toggles in Settings page 3 ("Top Music Pulse Strip" / "Audio Spectrum Ribbon Wave") (0c64954); and unified Smooth second-order underdamped jelly-spring animations (`src/core/spring.rs`, pixel-locked to D3D11 lenses and gated by `reduce_motion` and `EnergySaver`) (81700c0). It also eliminates live backdrop capture flicker with debounced scene-change throttling (6aadb60), and archives earlier commits forwarding `IContextMenu2`/`IContextMenu3` shell-menu messages with wrapped empty popover hints (551855a) and extracting inline tests from 9 large source files (ea0c596). Version bumped from `1.6.2` to `1.7.0` with the 5 direct dependencies unchanged (`windows = "0.58"` adds only native SMTC/WASAPI API features). Authoritative CI MSVC artifacts (run `52972297576`, job `164010982383`, artifact `18331618980`; CI Runs `52971694387` and `52972297611`) are `1,461,702` bytes for the ZIP (SHA-256 `1e672b18261cd8bb29dfe454b39087b23f65a55ed7b1359cdc995cb4da9d07ef`) and `3,561,472` bytes for `EdgeWave.exe` (SHA-256 `40735307e9316bc525d2a4f6e943e2c1d1823b91a0d6f133a66ce0bb7cf78874`), with `SHA256SUMS.txt` at 205 bytes (SHA-256 `9efee3e38a325f36a0b0569d0fa33803dbab8b18f767b8e0aa8f14c87e779ac6`); GitHub Latest Release `v1.7.0` (ID `505411588`, `published_at = 2026-12-31T13:43:32Z`, assets `978281550` and `978281549`) re-downloaded byte-for-byte identical, preserving `v1.6.2` (ID `502271662`). Isolated R3 measurements on the authoritative package: Run B hidden idle uses `39.74 MiB` / `9.36 MiB` (`-36.02%` / `-84.41%` vs `v1.4.0`), `50/13` GDI/USER, `408` handles, `14` threads, zero growth and `0.000 ms` CPU delta over `12.000 s` (0 accounting ticks; one-tick upper bound `15.625 ms` / `0.130%`, not literally 0% CPU/GPU), 0 GPU init / 0 WASAPI start, and `ExitCode = 0`; Run A initializes graphics in `299.2 ms`, first visible at `747.03 ms`, at `+2.0 s` uses `114.50 MiB` working set / `97.79 MiB` private (`55/20` GDI/USER, `640` handles, `35` threads), `ExitCode = 0`; Run C initializes in `316.6 ms`, expanded `+3.0 s` baseline `114.18` / `98.38 MiB`, Esc hides main/Scrim in `148.34` / `138.64 ms`, collapse settles at `89.13` / `72.03 MiB` at `+10.0 s` (reclaims `26,267,648 B` / `27,631,616 B`), `ExitCode = 0`; Run D dark `en-US` Settings page 1, page 3, scrolled page 3, and narrow `1286×1047 px` all report `0/42` pure-white `PrintWindow(2)` samples, GDI `-4` / USER `-1` on close, `ExitCode = 0`. All four logs are valid UTF-8 with zero WARN/ERROR, zero leaked paths, zero device loss, and zero WASAPI abnormal alerts; daily config is unchanged. Live audio playback was not injected during automated R3, so playing-state SMTC hover expansion and live WASAPI ribbon visuals remain for a quick manual spot-check.

## [v1.6.2] - 2026-12-29

### 修复 Fixed

- **第 1 批（23a231f）窗口、拖拽与配置保存稳健性**：修复 `WM_LBUTTONUP` 提前 `ReleaseCapture` 击穿拖拽重排（P0）；GPU 熔断 / 卸载后隐藏主窗与 `ScrimOverlay` 并守卫 `ShowWindow`；`HostSlot` 拆分 `DEFERRED_WORKAREA_CHANGE` / `DEFERRED_WALLPAPER_CHANGE` 保留 `wparam`；`pending_hide` 停帧兜底与可取消退场保留交互焦点；便携模式（`portable.flag`）双层拦截自启同步 / 修改；`save_config_noted` 等失败传播与双语告警；录键冲突撤定时器、壁纸轮询节能早退与托盘省电去重。
- **第 2 批（d42d0d8）设置窗草稿、跨屏与异步代数**：新增设置窗纯视觉预览（`build_visual_preview_config`）与三方字段级草稿合并（外部写入不清空未保存草稿、欣赏态原地预览、子动作结束回焦）；跨屏底图强制重抓与混合 DPI `WM_DPICHANGED` 签名去重；钉住态切窗退出交互焦点；工作区齐发区分同权限未确认前台锁防重复拉起；`ScanApps` generation 与 `SampleWallpaper` `request_id` 异步代数；`event_pump` / `watcher_loop` 二次守门；热重载退出裸下标编辑器；`SelfConfigSaveGuard` 防 TOCTOU；`pending_hide` 拦按键；延后电源 / 会话收敛最终态；`EdgeWatcherHandle` 1.5 s 有界退出与 `desktop_watcher` 2 s 防抖上限。
- **第 3A 批（a5c6dd5）数据与全屏过滤**：白名单 URI 保留大小写去重与定位；带外层双引号本地路径全链路 `strip_outer_quotes`；`overrides.display_name` 与 `favorites.apps` 对称（`toggle_favorite_matching`）与重命名迁移引用 / 清理自动命名孤儿收藏；磁盘图标缓存键归一化 + PNG 头校验自愈 + pid/seq 防撞名临时文件 + 弹出层位图保留；多 Profile `recent_launches` 哈希隔离；UWP 自定义项清空 `args` / `working_dir` / `admin` 与 `supports_run_as_admin` 对齐可执行 / 脚本扩展名；拖放隐藏去重收窄至桌面目录；KnownFolder 体检对齐与目录型自定义项兼容；0 字节 `config.toml` 允许事务导入；`config_version` 上限护栏与 `sync_all` 错误传播；托盘豁免 URI；`ApplicationFrameHost` 穿透 `CoreWindow` 与 Z 序黑名单 / `quns_fullscreen` 对齐；`GW_OWNER` 过滤及半成品 GPU 清理。
- **第 3B 批（98aed36）虚拟分组、波浪锁与窄宽布局**：虚拟分组失效成员显式占位展示与一键清理（及全失效分组提示）；`WavePhysics` 160 ms 斜向锁时间窗（拆出 `wave_physics/tests.rs` 并转纯 LF）与按住拖轨尊重 `exit_lock_ms`；长列表 / 弹出层拖拽边缘自动滚动与指示线视口夹紧；设置窗 640/760 DIP 二选分段动态并排 / 双层与紧凑侧栏扩至 184 DIP 防英文截断。
- **第 4A 批（7ad5473）托盘重建、竖屏 4K 与输入边界**：监听并延后处理 `TaskbarCreated` 支持 Explorer 重启后自动重建托盘图标（P0，`NIM_ADD` 失败回退 `NIM_MODIFY` + 安全替换 `HICON`）；折射抓屏高度上限放开至 4320 px 并对齐签名校验；动态壁纸按 7680×2160 总像素预算动态限高兼容竖屏 4K 与双 4K 纵向；`pending_high_surrogate` 失焦 / 切模式 / 早退清零；IME preedit 组合期间跳过点击重定位光标。
- **第 4B 批（4f5010a）菜单、焦点、极矮屏与日志脱敏**：虚拟分组弹出层 URI/UWP 隐藏文件系统菜单项与快操拦截 `RevealInExplorer` / `CopyFile`；`is_favorite_matching` 反查收藏防重复追加自定义项；修复 `on_keyboard_tab` 空主列表死锁与 home/end 弹出层守卫；引导态与右键菜单 / 普通导航键互斥；`launch_targets_match` URI 大小写敏感；设置页非法外部 URI 显示警告徽标；极矮屏列表避让图标 / 任务栏夹紧字母轨 / 极矮弹出层隐藏底栏与裁剪保护；`logger` 脱敏用户根目录与盘符相对路径；设置窗 `WM_MOUSELEAVE` / `WM_KILLFOCUS` 对称清理 `pressed_id` 与 `dragging_scrollbar`。

### 发布说明 Release Notes

- 版本号由 `1.6.1` 升至 `1.6.2`，直接依赖维持 5 个不变（`serde`、`toml`、`pinyin`、`png`、`windows`），依赖 features 原样不动。
- **权威 CI MSVC 产物（Release Build CI run `52505862422`，job `162439200350`，artifact `18137243595`，CI Run `52505862426`）**：`EdgeWave-v1.6.2-windows-x64.zip` 1,385,293 B（约 1.32 MiB，SHA-256 `a8e6eda86ffbd61ce8c5034fabc81b7efb6c8a47513a1c8036e39140b6f6534d`）；包内 `EdgeWave.exe` 3,369,472 B（约 3.21 MiB，SHA-256 `eabd31248c72424555a6dad24abdee6340257ced5488edd7857bdc0c5cf37674`）；`SHA256SUMS.txt` 205 B（SHA-256 `a2662a881ddce9094da2f11e0f82741a477b069079e2f4142cb219269148398b`）。PE `FileVersion = 1.6.2.0`、`ProductVersion = 1.6.2`、`IsPreRelease = False`，Authenticode `NotSigned`。
- **GitHub Release**：`v1.6.2` Latest Release ID `502271662`，`published_at = 2026-12-29T11:14:49Z`；两个附件 ID `964624323`（ZIP）与 `964624315`（`SHA256SUMS.txt`），发布后复下载与权威 CI 包逐字节一致（ZIP / EXE / `SHA256SUMS.txt` 三项全部 IDENTICAL）。
- **R3 权威包实测摘要**（各组隔离 `APPDATA` / `LOCALAPPDATA`，默认 `config.toml` 5,139 B、SHA-256 `58b974efc33da8ce881e2bd209176d9c87e023dce4fd6184989c6b46de4401b6`；扫描 42 项桌面图标，新提取 42 / 失败 0 / 预解码 6；表面 `720×1600 px @ 192 DPI` / `360×800 DIP`）：Run A 首次展开初始化 `438.0 ms`（DComp/D2D `433.2 ms`、DirectWrite `3.5 ms`、Scrim `1.3 ms`），主窗首次可见 `908.04 ms`；+1.0 s `106.38 / 89.80 MiB`，+2.0 s 主值 `110.23 / 95.16 MiB`（GDI/USER `55/17`、Handles `641`、Threads `35`），+3.0 s `110.23 / 95.16 MiB`，定时器正常退出 `ExitCode = 0`（总耗时 `4,978.90 ms`）。Run B 隐藏冷启动静置（`--smoke-ms 30000`，12.000 s 间隔）WorkingSet `35,983,360 B`（`34.32 MiB`）/ Private `9,871,360 B`（`9.41 MiB`），较 `v1.4.0` 的 `62.11 / 59.99 MiB` 分别下降约 `44.75%` / `84.31%`；GDI/USER `50/11`、Handles `397`、Threads `12`；主窗不可见、`ScrimOverlay` 未创建，0 次 GPU 初始化、0 次 M23 误触发，T0→T1 内存 / GDI / USER / 句柄 / 线程零增长，CPU 增量 `0.000 ms` / 0 tick（实测单核 `0.000%`，理论上界 1 tick `15.625 ms` / `0.130%`，不等同于绝对 0% CPU/GPU），`WM_CLOSE` 退出 `22.78 ms`，`ExitCode = 0`。Run C 首次展开初始化 `351.8 ms`（DComp/D2D `346.5 ms`、DirectWrite `3.5 ms`、Scrim `1.8 ms`），展开 +3.0 s 基线 `109.44 / 93.73 MiB`，`VK_ESCAPE` 后 `131.78 ms` 隐藏主窗与 `ScrimOverlay`（Scrim `131.09 ms`）；收起 +0.5 s `97.48 / 68.33 MiB`、+10.0 s `97.32 / 68.17 MiB`，相对基线回收 WS `12,705,792 B`（`12.12 MiB`）/ Private `26,800,128 B`（`25.56 MiB`），两者均不可见；`WM_CLOSE` 退出 `55.72 ms`，`ExitCode = 0`；`ex_style` 主窗 `0x08200098` / `ScrimOverlay` `0x080800A8`，符合 `AGENTS.md` 红线 2。Run D 暗色 + `en-US` + 带 `args` / `working_dir` / `run_as_admin=true` 自定义快捷方式及故意注入的非法 URI：空白右键 `4 ms` 打开设置窗，第 1 页与 `640×520 DIP`（`1280×1040 px @ 192 DPI`）英文第 2 页 42 点网格纯白均 `0/42`（`PrintWindow(2)` 同样 `0/42`），切页像素差异率 `0.2595`，非法 URI 行显示 Amber「Missing」警告徽标，关闭 GDI `-4` / USER `-1`，`WM_CLOSE` 退出 `42.47 ms`，`ExitCode = 0`；2 条 `[WARN]` 为设计内非法 URI 拦截，`[ERROR]` 0。Run E 真实鼠标拖拽重排回归（P0）：收藏 `["Antigravity","ArtCraft","Steam"]` 拖动第 1 项到底部释放（`(372,742)→(372,1012)`，18 步），落盘为 `["ArtCraft","Steam","Antigravity"]`，日志出现「拖拽排序」记录，`ExitCode = 0`。日志健康：A/B/C/E 均 0 WARN / 0 ERROR，五组均严格 UTF-8 有效、0 本机路径泄漏、0 设备丢失 / `0x88980800`；日常 `config.toml` 前后 SHA-256 一致（2,076 B），光标与剪贴板还原，无残留测试进程。

**English summary**: v1.6.2 is a pure bug-fix and robustness hardening release spanning six batches of commits (`23a231f..4f5010a`) with zero new features and zero new dependencies: it closes drag-reorder capture races and GPU circuit-breaker hiding gaps, adds `TaskbarCreated` tray-icon rebuilding, hardens settings drafts (three-way merge and pure visual preview), cross-monitor/high-DPI and portrait 4K capture, URI/icon-cache/KnownFolder validation, focus/keyboard mutual exclusion, extremely short/narrow layouts, and log path redaction. Version bumped from `1.6.1` to `1.6.2` while the 5 direct dependencies and their features remain unchanged. Authoritative CI MSVC artifacts (run `52505862422`, job `162439200350`, artifact `18137243595`, CI Run `52505862426`) are `1,385,293` bytes for the ZIP (SHA-256 `a8e6eda86ffbd61ce8c5034fabc81b7efb6c8a47513a1c8036e39140b6f6534d`) and `3,369,472` bytes for `EdgeWave.exe` (SHA-256 `eabd31248c72424555a6dad24abdee6340257ced5488edd7857bdc0c5cf37674`), with `SHA256SUMS.txt` at 205 bytes (SHA-256 `a2662a881ddce9094da2f11e0f82741a477b069079e2f4142cb219269148398b`); GitHub Latest Release `v1.6.2` (ID `502271662`, `published_at = 2026-12-29T11:14:49Z`, assets `964624323` and `964624315`) re-downloaded byte-for-byte identical. Isolated R3 measurements on the authoritative package: Run A initializes graphics in `438.0 ms`, first visible at `908.04 ms`, at `+2.0 s` uses `110.23 MiB` working set / `95.16 MiB` private (`55/17` GDI/USER, `641` handles, `35` threads), with `ExitCode = 0`; Run B hidden idle uses `34.32 MiB` / `9.41 MiB` (`-44.75%` / `-84.31%` vs `v1.4.0`), `50/11` GDI/USER, `397` handles, `12` threads, zero growth and `0.000 ms` CPU delta over `12.000 s` (0 accounting ticks; one-tick upper bound `15.625 ms` / `0.130%`, not literally 0% CPU/GPU), and `ExitCode = 0`; Run C initializes in `351.8 ms`, expanded `+3.0 s` baseline `109.44` / `93.73 MiB`, Esc hides in `131.78 ms`, collapse settles at `97.32` / `68.17 MiB` at `+10.0 s` (reclaims `12,705,792 B` / `26,800,128 B`), with `ExitCode = 0`; Run D settings-window `0/42` pure-white samples on both pages at `640×520 DIP`, `PrintWindow(2)` also `0/42`, `0.2595` pixel-diff ratio, Amber Missing badge for the deliberately injected invalid URI (two expected warnings, zero errors), `ExitCode = 0`; Run E real mouse drag reorders favorites from `["Antigravity","ArtCraft","Steam"]` to `["ArtCraft","Steam","Antigravity"]`, persists to disk, logs drag-reorder, and exits with `ExitCode = 0`. All five logs are valid UTF-8 with zero leaked local paths, zero device loss, zero WARN/ERROR in A/B/C/E; daily config is unchanged.

## [v1.6.1] - 2026-12-29

### 新增 Added

- **面板自绘右键菜单可达性与键盘闭环（8aa581c）**：按工作区安全高度（扣除上下任务栏）夹紧菜单位置与最大高度，溢出时启用菜单内滚轮滚动、右缘 3 DIP 极细滚动条与 D2D/D3D11 像素锁步裁剪；菜单打开期间截断按键 / 字符 / IME 防穿透，支持 `↑` / `↓` / `Home` / `End` / `Enter` / `Space` / `Esc` 导航及 `Shift+F10` / `Apps` 键从当前焦点行唤起；面板空白右键补齐「添加链接...」与「设置...」，虚拟分组内应用按同源资格补齐「打开新实例」与「以管理员身份运行」；超过 6 个应用分组时追加「管理更多分组...」直达设置第 2 页。
- **空桌面欣赏态纯时钟档点击展开与锁屏唤醒安全恢复（6fb5c68）**：新增 `AmbientClockArea` 命中区与轻悬停微底，点击时钟 / 日期可直接展开完整面板；锁屏解锁或睡眠唤醒后仅通过 watcher 重置桌面露出检查标记自然恢复欣赏态，严守 M23 解锁不抢跑重建 GPU 红线。
- **真实目录弹出层错误态与父级路径面包屑（6fb5c68）**：新增 `FolderReadError`（`NotFound` / `PermissionDenied` / `IoError`）区分不可访问目录与空目录；底部微条未悬停条目时回退显示子目录父级面包屑（如「文档 › 项目」），重命名根目录同步刷新导航栈根名。

### 优化与重构 Changed

- **右键菜单 IA 整理与系统桥接反馈（8aa581c）**：自定义本地应用「属性」归位至红色移除项之前；收藏与文件夹边界排序去重（消除第 2 项置顶与倒数第 2 项置底重复）；已加入分组文案加 `✓` 标记；原生 `IContextMenu` 桥接改用三态 `ShellMenuOutcome`，绑定 / 查询 / 执行失败记录中文脱敏日志并弹双语 Toast（仅 `Executed` 触发刷新）。
- **分档视觉可读性与排版打磨（6fb5c68）**：温和抬高羽化幕中后段渐变与浅色文字阴影；`minimal` 静态行补充纯 D2D 极轻衬底（零抓屏、零 `D3DCompile`）；`crystal` / `balanced` HLSL 调整极端亮 / 暗壁纸压暗与提亮补偿；深色中性壁纸强调色 OKLCH 明度提至 `0.88`，运行微点与焦点环补充反相托底 / 衬边；全局 DirectWrite 启用 `CreateEllipsisTrimmingSign` 省略号截断；设置窗 640 DIP 窄宽 5 按钮自定义快捷方式行自动切换双层布局零重叠。
- **细节体验优化（8aa581c / 6fb5c68）**：非钉住一键齐发支持 Toast 缓存（下次展开补发且不覆盖节能 Toast）；拖放重开虚拟分组前原位同步快照；添加常用文件夹统一斜杠与尾斜杠归一化去重。

### 修复 Fixed

- **根治双显卡 Win11 原生设置窗白屏与缩放重入吞消息（6fb5c68）**：`SettingsSurface` 从 `ID2D1HwndRenderTarget` 切换为纯软件 `ID2D1DCRenderTarget` + RAII 32bpp `DIBSection` 离屏双缓冲，彻底消除 Win11 Build 26300 / 双显卡环境下客户区全白问题（零 D3D11 / 显存 / 抓屏，GDI / COM 零泄漏）；`wnd_proc` 在转发 `DefWindowProcW` 前先释放 `SettingsSlot` 借用锁，修复 `WM_WINDOWPOSCHANGED` 同步派发 `WM_SIZE` 被吞导致缩放未重排的问题。
- **焦点、键盘与弹出层路由闭环（8aa581c / 6fb5c68）**：修复钉住面板失焦（`WA_INACTIVE`）后重新点击 7 种顶栏输入框无法恢复键盘与中文 IME（失焦同时退出热键录制态）、搜索态 `Ctrl+C` 被快操吞掉、自定义链接编辑框漏接 `?` 速查守卫与顶部确认按钮、搜索态打开弹出层后的键盘 / 快操 / `Shift+F10` 路由断链、弹出层快筛退出 / 钻取抢回后台前台焦点、编辑器快捷键误吞 `Alt` / `Win` 修饰键、热键录制入口漏门禁、跨屏 / 热键展开时 `panel_pinned` 与 watcher 失步、热重载清除防收起保护，以及显示 / DPI / 工作区变化后右键菜单悬空不关闭。
- **视觉与交互细节修复（6fb5c68）**：修复右侧停靠开启水珠气泡时气泡侵入列表 15 DIP（右侧走廊对称扩至 38.0 DIP）、URI 占位图标画刷未重设导致的白底白标、同名应用拖拽重排误移首项，以及首次运行引导卡与零桌面图标空态叠压。

### 发布说明 Release Notes

- 版本号由 `1.6.0` 升至 `1.6.1`，直接依赖维持 5 个不变（`serde`、`toml`、`pinyin`、`png`、`windows`），依赖 features 原样不动。
- **权威 CI MSVC 产物（Release Build CI run `52338761744`，job `161876314290`，artifact `18066813741`，CI Run `52338761955`）**：`EdgeWave-v1.6.1-windows-x64.zip` 1,358,121 B（约 1.30 MiB，SHA-256 `3601e45c60f2bf9bd078f31694ad7d36fcaf41fbb45fbb9645a0bcc6ffa45e24`）；包内 `EdgeWave.exe` 3,324,928 B（约 3.17 MiB，SHA-256 `fbb9aed83427b73c88fb2cfb1bb690c3c31ce6adcfb3cdbd2ab009fe56212eb8`）；`SHA256SUMS.txt` 205 B（SHA-256 `0860a29343db2718b642300301f829af99728654b5bd192d29634631af315f47`）。PE `FileVersion = 1.6.1.0`、`ProductVersion = 1.6.1`、`IsPreRelease = False`，Authenticode `NotSigned`。
- **GitHub Release**：`v1.6.1` Latest Release ID `501178865`，`published_at = 2026-12-28T16:52:43Z`；两个附件 ID `959691953`（ZIP）与 `959691952`（`SHA256SUMS.txt`），发布后复下载与权威 CI 包逐字节一致（ZIP / EXE / `SHA256SUMS.txt` 三项全部 IDENTICAL）。
- **R3 权威包实测摘要**（隔离 `APPDATA` / `LOCALAPPDATA`，全新默认配置 `config.toml` 5,139 B、SHA-256 `58b974efc33da8ce881e2bd209176d9c87e023dce4fd6184989c6b46de4401b6`；扫描 42 项桌面图标，新提取 42 / 失败 0 / 预解码 6；表面 `720×1600 px @ 192 DPI` / `360×800 DIP`）：Run B 隐藏冷启动静置 T0 @ `10,000.00 ms`、T1 @ `22,000.00 ms`（精确间隔 `11,999.9989 ms` / `12.000 s`），WorkingSet `35,901,440 B`（`34.24 MiB`，较 `v1.4.0` 的 `62.11 MiB` 下降 `44.87%`）/ Private `10,014,720 B`（`9.55 MiB`，较 `59.99 MiB` 下降 `84.08%`），GDI/USER `50 / 11`、Handles `396`、Threads `13`，`ScrimOverlay` 未创建（`null`）、日志 0 次 GPU 初始化与 0 次 M23 休眠误触发，12.000 s 内内存/GDI/USER/Handles/Threads 零增长，`GetProcessTimes` CPU 累计 `1,093.750 → 1,140.625 ms`（增量 `46.875 ms`、3 个 15.625 ms 记账 tick，实测单核 `0.391%`，理论 4 tick 上界 `62.5 ms` / `0.521%`，不等同于绝对 0% CPU/GPU），`WM_CLOSE` 退出 `27.95 ms`，`ExitCode = 0`；Run A 首次展开图形管线初始化 `594.8 ms`（DComp/D2D `580.8 ms`、DirectWrite `12.2 ms`、Scrim `1.8 ms`），主窗首次可见 `1,137.71 ms`，+1.0 s `114,434,048 B`（`109.13 MiB`）/ Private `95,981,568 B`（`91.54 MiB`）、CPU `2,656.250 ms`、GDI/USER/H/T `55/17/641/35`，+2.0 s 主值 `119,218,176 B`（`113.70 MiB`）/ Private `102,211,584 B`（`97.48 MiB`）、CPU `3,046.875 ms`、GDI/USER/H/T `55/18/652/39`，+3.0 s `119,218,176 B`（`113.70 MiB`）/ Private `102,211,584 B`（`97.48 MiB`）、CPU `3,062.500 ms`、GDI/USER/H/T `55/18/652/39`，4 s 定时器正常退出 `ExitCode = 0`（总耗时 `5,208.00 ms`）；Run C 首次展开初始化 `367.4 ms`（DComp/D2D `362.3 ms`、DirectWrite `3.6 ms`、Scrim `1.5 ms`），展开 +3.0 s 基线 `114,286,592 B`（`108.99 MiB`）/ Private `98,267,136 B`（`93.71 MiB`）、CPU `1,781.250 ms`、GDI/USER/H/T `55/17/646/38`，`VK_ESCAPE` 后 `137.19 ms` 隐藏主窗与 `ScrimOverlay`（Scrim `135.78 ms`，含 120 ms 退场动画），收起 +0.5 s `101,937,152 B`（`97.21 MiB`）/ Private `71,843,840 B`（`68.52 MiB`）、CPU `1,875.000 ms`、GDI/USER/H/T `54/16/641/37`，收起 +10.0 s `101,777,408 B`（`97.06 MiB`）/ Private `71,680,000 B`（`68.36 MiB`）、CPU `1,875.000 ms`、GDI/USER/H/T `54/16/641/37`，相对基线回收 WS `12,509,184 B`（`11.93 MiB`）/ Private `26,587,136 B`（`25.36 MiB`），`WM_CLOSE` 退出 `89.28 ms`，`ExitCode = 0`；Run D 权威 MSVC 包原生设置窗非白屏与 640 DIP 布局复验（暗色 + `en-US` + 带 `args` / `working_dir` / `run_as_admin=true` 自定义快捷方式）：空白右键 `5 ms` 打开，第 1 页与 `640×520 DIP`（`1280×1040 px @ 192 DPI`）英文第 2 页 42 点网格纯白均 `0/42`（`PrintWindow(2)` 同为 `0/42`），切页像素差异率 `0.2401`，5 按钮双层布局完整绘制，关闭 GDI `-4` / USER `-1`，主窗 `WM_CLOSE` `60.94 ms`，`ExitCode = 0`；A/B/C/D 日志分别 `1,313 B/12 行`、`993 B/9 行`、`1,312 B/12 行`、`1,156 B/11 行`，A/B/C 各 1 处 `[已脱敏]`，`[WARN]` 0、`[ERROR]` 0、本机路径 0 命中、0 设备丢失 / `0x88980800`。

**English summary**: v1.6.1 upgrades the self-drawn panel context menu with work-area clamping and scrolling, full keyboard navigation (`↑`/`↓`/`Home`/`End`/`Enter`/`Space`/`Esc`, `Shift+F10`/`Apps`), IME passthrough suppression, and expanded empty-space / virtual-group / group-management entries (8aa581c), alongside IA deduplication and three-state `ShellMenuOutcome` feedback. It also adds click-to-expand ambient clock handling with safe lock/wake recovery, `FolderReadError` states and parent-path breadcrumbs, and tiered readability / typography polish (6fb5c68). Fixes include eliminating the dual-GPU Windows 11 native settings window white screen via a pure-software `ID2D1DCRenderTarget` + 32bpp `DIBSection` double buffer, releasing the settings borrow before `DefWindowProcW` to prevent re-entrant `WM_SIZE` loss, and closing focus / IME / search / popover routing gaps plus bubble-corridor, URI placeholder, drag-reorder, and onboarding overlap issues. Authoritative CI MSVC artifacts (run `52338761744`, job `161876314290`, artifact `18066813741`) are `1,358,121` bytes for the ZIP (SHA-256 `3601e45c60f2bf9bd078f31694ad7d36fcaf41fbb45fbb9645a0bcc6ffa45e24`) and `3,324,928` bytes for `EdgeWave.exe` (SHA-256 `fbb9aed83427b73c88fb2cfb1bb690c3c31ce6adcfb3cdbd2ab009fe56212eb8`), with `SHA256SUMS.txt` at 205 bytes (SHA-256 `0860a29343db2718b642300301f829af99728654b5bd192d29634631af315f47`); GitHub Latest Release `v1.6.1` (ID `501178865`, `published_at = 2026-12-28T16:52:43Z`, assets `959691953` and `959691952`) re-downloaded byte-for-byte identical, and isolated R3 measurements show `34.24 MiB` working set / `9.55 MiB` private bytes at hidden cold start (`46.875 ms` CPU delta over `12.000 s`, 3 ticks, `0.391%` observed single-core, not literally 0% CPU/GPU), `113.70 MiB` expanded, `97.06 MiB` after collapse, and `0/42` pure-white grid samples on the native settings window at `640×520 DIP`.

## [v1.6.0] - 2026-12-25

### 新增 Added

- **真实目录弹出层 CF_HDROP 文件本体复制（M19）**：弹出目录支持 `Ctrl+C` 与右键菜单「复制文件」触发文件本体复制，`Ctrl+C` 不与快筛全选及中文 IME 组合态冲突；纯逻辑编码 20 字节 `DROPFILES` 头与 UTF-16LE 路径（双 NUL 结尾），并拒绝空串、仅空白、内嵌 NUL 及 `..` 返回上级路径。
- **自定义快捷方式白名单 URI 直达（M20）**：仅放行 `https://`、`http://`、`ms-settings:`；非白名单协议告警后跳过，不改写配置。日志对 `http(s)` 仅保留 `scheme://host`，剥离 path、query、fragment 完成脱敏；URI 项禁止默认提权、资源管理器定位与复制文件本体，并补齐占位图标。
- **多屏异壁纸独立取色与缓存（M21）**：支持 `IDesktopWallpaper` 屏幕矩形精确匹配与最大面积匹配、`DWPOS_SPAN` 跨屏及虚拟桌面裁剪、纯色 `COLORREF` 直接采样，以及按屏独立迟滞状态机缓存。
- **平滑 OKLab 主题过渡与 D3D11 双底图交叉淡入（M22）**：新增 420 ms 色彩过渡（表面走 Ease-Out Cubic，跨明暗前景走 `[0.30, 0.70]` S 曲线跨越以避免灰底灰字，强调色走 OKLab 插值）；D3D11 双纹理平滑切换，并在收敛后释放旧底图。
- **隐藏态分层 GPU 显存休眠与设备丢失自愈（M23）**：Tier 1 收起时 SwapChain 缩容 1×1 并释放底图；Tier 2 隐藏 5 分钟清理图标 GPU 位图并 `Trim`；Tier 3 隐藏 20 分钟、锁屏（`WTS_SESSION_LOCK`）或系统挂起时即刻卸载整条 GPU / DComp / DirectWrite / Scrim 管线。通过 `LoadLibraryExW(..., LOAD_LIBRARY_SEARCH_SYSTEM32)` 动态监听 `wtsapi32.dll`（零新依赖）；`DCompDevice::detach_composition` 有序解绑消除 `0x88980800`；设备丢失时按原子卸载重建，并配置 3 次 / 10 秒 → 30 秒冷却熔断。

### 优化与重构 Changed

- **同源液态玻璃水珠气泡**：有底图时采用 D3D11 真实折射透镜水珠（降级走 `draw_liquid_glass_pill`，`minimal` 保持轻透 `draw_pill`），同步调整气泡直径（32.0 / 半径 16.0）、间距与字号（17.0）。
- **显示与 DPI 变化原地复用底图纹理**：移除 `handle_display_change` / `handle_dpi_changed` 前置 `clear_backdrop()`，改走 `refresh_backdrop_if_visible_ex(true, true, false)` 原地更新 GPU 纹理。
- **持续拆瘦**：全仓非测试生产文件（除豁免的 `qyin_glass.rs` 外）均保持 `<= 500` 行、纯 LF。

### 修复 Fixed

- **目录打开防同级快捷方式劫持（0f829cf）**：新增 `format_dir_path_for_shell_open` 规范化尾反斜杠，`open_folder` 改走 `ShellExecuteExW` 显式 `folder` 壳类（失败回退 `explore`），避免同级同名 `.lnk` / `.exe` 抢先匹配。

### 发布说明 Release Notes

- 版本号由 `1.5.0` 升至 `1.6.0`，直接依赖维持 5 个不变（`serde`、`toml`、`pinyin`、`png`、`windows`），依赖 features 原样不动。
- **权威 CI MSVC 产物（Release Build CI run `51797241593`，job `160131984600`，artifact `17853066779`）**：`EdgeWave-v1.6.0-windows-x64.zip` 1,327,952 B（约 1.27 MiB，SHA-256 `c690f50108790bfedf342db874adefbe4ffa66afd9975bdbd298d74853d1fbf7`）；包内 `EdgeWave.exe` 3,265,024 B（约 3.11 MiB，SHA-256 `603fa6651cf3cd347bf0bd462d4b4f61da7a41ecaef765a868f567131efae51e`）；`SHA256SUMS.txt` 205 B（SHA-256 `ec2942a50ab6597edebdc40b78d148c4fe929f6ff618a6391d2307241a00c957`）。PE `FileVersion = 1.6.0.0`、`ProductVersion = 1.6.0`、`IsPreRelease = False`，Authenticode `NotSigned`。
- **GitHub Release**：`v1.6.0` Latest Release ID `497425921`，`published_at = 2026-12-25T14:55:35Z`；两个附件 ID `941161865`（ZIP）与 `941161867`（`SHA256SUMS.txt`），发布后复下载与权威 CI 包逐字节一致（ZIP / EXE / `SHA256SUMS.txt` 三项全部 IDENTICAL）。
- **R3 权威包实测摘要**（隔离 `APPDATA` / `LOCALAPPDATA`，全新默认配置 `config.toml` 5,139 B、SHA-256 `58b974efc33da8ce881e2bd209176d9c87e023dce4fd6184989c6b46de4401b6`）：隐藏冷启动静置 WorkingSet `36,007,936 B`（`34.34 MiB`，较 `v1.4.0` 下降 `44.71%`）/ Private `9,859,072 B`（`9.40 MiB`，下降 `84.33%`），Handles `396` / Threads `12`（M23 订阅本会话锁屏通知加载 `wtsapi32.dll`），`ScrimOverlay` 未创建且日志 0 次 GPU 初始化，`12.000 s`（`11,999.9995 ms`）内存/句柄/线程零增长，`GetProcessTimes` CPU 累计 `921.875 → 921.875 ms`（增量 `0.000 ms`、0 tick，低于 15.625 ms 记账粒度，理论单核上限 `<0.131%`，不宣称绝对 0% CPU/GPU）；首次展开按需初始化图形管线合计 `332.4 ms`（Run A）/ `330.5 ms`（Run C）；展开 +2.0 s 主值 WorkingSet `115,187,712 B`（`109.85 MiB`）/ Private `99,151,872 B`（`94.56 MiB`）；`Esc` 收起 `138.93 ms`（含 M1 120 ms 退场动画）并回收 WorkingSet `12,832,768 B`（`12.24 MiB`）/ Private `26,705,920 B`（`25.47 MiB`）；`WM_CLOSE` 退出 `27.10 ms`（Run B）/ `83.60 ms`（Run C），`ExitCode = 0`。

**English summary**: v1.6.0 adds local `CF_HDROP` file copying in directory popovers (M19) and allowlisted URI shortcuts with redacted logging (M20), per-monitor wallpaper theme sampling and caching (M21), a 420 ms OKLab theme transition with D3D11 dual-backdrop crossfade (M22), and tiered hidden GPU hibernation with device-lost self-recovery (M23). It also ships the liquid-glass scrub bubble, in-place backdrop texture reuse on display/DPI changes, and explicit `folder` shell-class opening to prevent sibling shortcut hijacking. The authoritative CI MSVC package (Release Build run `51797241593`, job `160131984600`, artifact `17853066779`) is published as GitHub Latest Release `v1.6.0` (ID `497425921`, `2026-12-25T14:55:35Z`): ZIP `1,327,952 B` / ~`1.27 MiB` (SHA-256 `c690f50108790bfedf342db874adefbe4ffa66afd9975bdbd298d74853d1fbf7`), EXE `3,265,024 B` / ~`3.11 MiB` (SHA-256 `603fa6651cf3cd347bf0bd462d4b4f61da7a41ecaef765a868f567131efae51e`), and `SHA256SUMS.txt` `205 B` (SHA-256 `ec2942a50ab6597edebdc40b78d148c4fe929f6ff618a6391d2307241a00c957`), byte-for-byte identical on post-publication re-download. Isolated R3 measurements (default `config.toml` `5,139 B`, SHA-256 `58b974efc33da8ce881e2bd209176d9c87e023dce4fd6184989c6b46de4401b6`): hidden cold-start idle drops to `34.34 MiB` WS (`-44.71%` vs `v1.4.0`) / `9.40 MiB` Private (`-84.33%`) with `396` handles, `12` threads, no `ScrimOverlay` created, zero GPU initialization in logs, and `0.000 ms` CPU delta over `12.000 s` (0 ticks, theoretical single-core ceiling `<0.131%`, not literally 0% CPU/GPU); first-show lazy graphics initialization takes `332.4 ms` (Run A) / `330.5 ms` (Run C); expanded +2.0 s main value reaches `109.85 MiB` WS / `94.56 MiB` Private; `Esc` collapse finishes in `138.93 ms` (including the 120 ms M1 exit animation) reclaiming `12.24 MiB` WS / `25.47 MiB` Private; `WM_CLOSE` exits in `27.10 ms` / `83.60 ms` (`ExitCode = 0`).

## [v1.5.0] - 2026-12-25

### 新增 Added

- **效率、拖放与键盘流（M3 / M4 / M7 / M8 / M10 / M11 / M16 / M17 / M18）**：已运行切回 2.0 支持多窗轮换切回、展开一次性窗口快照与 3px 主题色运行微点（M3）；纯 Win32 `WM_DROPFILES` 外部拖放直达抽屉，零 OLE COM，64 项批上限与去重，拖目录建弹出文件夹、拖程序加快捷方式或幂等入虚拟分组（M4）；临时钉住面板（纯运行态不写盘，打通跨窗连续拖放与连开多应用）+ 鼠标中键强制新开实例（M7）；场景工作区 120ms 错峰一键齐发（上限 12 项、联动已运行切回与 Shift 全开）（M8）；搜索同源拼音 UTF-16 分段高亮 + `Ctrl+1..9` 瞬开（M11）；弹出层原地即时快筛（放大镜微钮 / `Ctrl+F` / `/`，复用分段高亮与 IME）（M16）；原生 `F1` / `?` 快捷键速查浮层（M18）。
- **真实目录弹出层 2.0/2.5（M10 / M13 / M17）**：原地子目录钻取与返回栈、异步 `request_id` 防串台、底部悬停详情微条、顶栏原地切换时间/名称排序；目录右键「在终端打开」按 `wt` / `pwsh` / `powershell` / `cmd` 回退链执行。
- **自定义、便携模式与设置面板闭环（M5 / M12 / M13 / M15 / M17）**：新增自定义快捷方式参数 / 工作目录 / 默认管理员选项与绿色便携模式（exe 同目录存在 `portable.flag` 普通文件时，将配置 / 备份 / 图标缓存 / 日志 / 最近启动统一收口至 `./data` 目录）（M12）；设置面板第 2 页补齐已隐藏应用恢复 / 全部恢复、弹出文件夹与分组管理、自定义快捷方式参数 / 工作目录 / 默认管理员 GUI 编辑闭环及一键清空本地最近启动哈希记录；第 3 页支持 OKLCH + WCAG 4.5:1 壁纸强调色同步设置窗纯色 Token、列表密度、欣赏态位置、便携模式只读提示与一键打开数据 / 日志目录（M5 / M13 / M15 / M17）。
- **视觉密度与空桌面构图选项（M14 / M15）**：列表舒适 Cozy（42 DIP）/ 紧凑 Compact（36 DIP）视觉密度与实时预览（零重扫）；空桌面欣赏态同侧 / 居中 / 对侧构图自适应（含居中 D3D11 折射对齐）。

### 优化与重构 Changed

- **动效与视觉（M1 / M9 / M14 / M15）**：120ms 丝滑收起退场动画与中断回弹（M1）；惯性阻尼平滑滚动与弹出层进出动画（D3D11 折射与 D2D 像素级锁步、0.05px 停帧休眠）（M9）；Cozy / Compact 密度切换在设置面板内即时预览、零重扫，欣赏态位置切换即时生效并同步折射对齐（M14 / M15）。
- **多屏与性能（M2 / M6）**：按显示器独立全屏判定，副屏全屏不再误伤主屏唤出（M2）；隐藏冷启动延迟初始化 `DCompDevice` / `DirectWrite TextCache` / `ScrimOverlay`，首次展开或进入欣赏态按需一次性建到位（M6）。

### 发布说明 Release Notes

- 版本号由 `1.4.1` 升至 `1.5.0`，直接依赖维持 5 个不变（`serde`、`toml`、`pinyin`、`png`、`windows`），依赖 features 原样不动。
- **权威 CI MSVC 产物（Release Build CI run `51738025080`，job `159942144507`，artifact `17829911461`）**：`EdgeWave-v1.5.0-windows-x64.zip` 1,298,702 B（约 1.24 MiB，SHA-256 `2e96179f2a46adb436f69608edcce95a49388428cc095f572a2922ad7d7cf5b2`）；包内 `EdgeWave.exe` 3,187,712 B（约 3.04 MiB，SHA-256 `c0e47a848f0c396a4ea14efc8f7dd640902491ff752fef933bf950d4a6109a69`）；`SHA256SUMS.txt` 205 B（SHA-256 `6567bb4b2040b8039c409b4fc9de58e70d6d8930015f238c2c682ad0d4cdfeeb`）。PE `FileVersion = 1.5.0.0`、`ProductVersion = 1.5.0`、`IsPreRelease = False`，大/小图标句柄均非零，Authenticode `NotSigned`。
- **GitHub Release**：`v1.5.0` Latest Release ID `497062732`，`published_at = 2026-12-25T07:31:32Z`；两个附件 ID `939240780`（ZIP）与 `939240714`（`SHA256SUMS.txt`），发布后复下载与权威 CI 包逐字节一致（ZIP / EXE / `SHA256SUMS.txt` 三项全部 IDENTICAL）。
- **R3 权威包实测摘要**（隔离 `APPDATA` / `LOCALAPPDATA`，全新默认配置 `config.toml` 5,139 B、SHA-256 `58b974efc33da8ce881e2bd209176d9c87e023dce4fd6184989c6b46de4401b6`）：隐藏冷启动静置 WorkingSet `35,336,192 B`（`33.70 MiB`，较 `v1.4.0` 下降 `45.74%`）/ Private `9,371,648 B`（`8.94 MiB`，下降 `85.10%`），Handles `378` / Threads `12`，`ScrimOverlay` 未创建且日志 0 次 GPU 初始化，`11.986 s` 内存/句柄/线程零增长，`GetProcessTimes` CPU 增量 `0.000 ms`（0 tick，低于 15.625 ms 记账粒度，理论单核上限 `<0.130%`，不宣称绝对 0% CPU/GPU）；首次展开按需初始化图形管线合计 `392.6 ms`（Run A）/ `362.1 ms`（Run C）；展开 +2.0 s 主值 WorkingSet `112,193,536 B`（`107.00 MiB`）/ Private `99,299,328 B`（`94.70 MiB`）；`Esc` 收起 `144.33 ms`（含 M1 120 ms 退场动画）并回收 WorkingSet `13,295,616 B`（`12.68 MiB`）/ Private `27,287,552 B`（`26.02 MiB`）；`WM_CLOSE` 退出 `21.93 ms`（Run B）/ `81.65 ms`（Run C），`ExitCode = 0`。

**English summary**: v1.5.0 completes the M1–M18 feature pack. Motion and visuals gain a 120 ms smooth exit animation with interrupt rebound (M1), damped inertial smooth scrolling and popover enter/exit animations with pixel-locked D3D11 refraction and D2D painting plus `0.05px` frame-stop sleep (M9), Cozy (`42 DIP`) / Compact (`36 DIP`) list density with live zero-rescan settings preview (M14), and Edge / Center / Opposite ambient positioning on an empty desktop with aligned centered D3D11 refraction (M15). Multi-monitor and performance improve with per-monitor independent fullscreen detection so a secondary-monitor fullscreen app no longer blocks the primary monitor (M2), and lazy cold-start initialization of `DCompDevice`, `DirectWrite TextCache` and `ScrimOverlay` on first show or ambient entry (M6). Efficiency, drag-and-drop and keyboard flow add running-window switch-back 2.0 with multi-window cycling, an open-time window snapshot and a 3px accent running indicator dot (M3); pure Win32 `WM_DROPFILES` external drag-and-drop into the drawer with zero OLE COM, a 64-item batch cap and deduplication, directory drops creating popover folders and program drops adding shortcuts or idempotently joining virtual groups (M4); a runtime-only pin-panel toggle that writes nothing to disk and enables cross-window continuous drops and multi-app launches plus middle-click force-new launch (M7); 120 ms staggered one-click workspace launch-all capped at 12 items with running switch-back and Shift-launch-all integration (M8); unified pinyin/UTF-16 segmented search highlighting with `Ctrl+1..9` instant launch (M11); in-place popover quick filter via magnifier button / `Ctrl+F` / `/` reusing segmented highlighting and IME support (M16); and a native `F1` / `?` keyboard shortcuts cheatsheet overlay (M18). Real-directory popovers 2.0/2.5 add in-place subdirectory drill-down with a navigation stack and async `request_id` guard, a bottom hover detail strip, in-place top-bar time/name sort toggle and a directory context-menu "Open in Terminal" fallback chain `wt` / `pwsh` / `powershell` / `cmd` (M10 / M13 / M17). Customization and settings close the loop with custom shortcut args / working directory / default administrator options and portable mode that consolidates config, backups, icon cache, logs and recent launches into `./data` when a plain `portable.flag` file sits beside the exe (M12); settings page 2 gains hidden-app restore / restore all, popover folder and group management, GUI editors for custom shortcut args / working directory / default administrator and a one-click clear of local recent-launch hash records; settings page 3 gains OKLCH + WCAG 4.5:1 wallpaper accent sync to the settings window solid-color tokens, list density, ambient position, a portable-mode read-only hint and one-click data / log folder shortcuts (M5 / M13 / M15 / M17). Version bumped from `1.4.1` to `1.5.0` with the five direct dependencies (`serde`, `toml`, `pinyin`, `png`, `windows`) unchanged. The authoritative CI MSVC package (Release Build run `51738025080`, job `159942144507`, artifact `17829911461`) is published as GitHub Latest Release `v1.5.0` (ID `497062732`, `2026-12-25T07:31:32Z`): ZIP `1,298,702 B` / ~`1.24 MiB` (SHA-256 `2e96179f2a46adb436f69608edcce95a49388428cc095f572a2922ad7d7cf5b2`), EXE `3,187,712 B` / ~`3.04 MiB` (SHA-256 `c0e47a848f0c396a4ea14efc8f7dd640902491ff752fef933bf950d4a6109a69`), and `SHA256SUMS.txt` `205 B` (SHA-256 `6567bb4b2040b8039c409b4fc9de58e70d6d8930015f238c2c682ad0d4cdfeeb`), byte-for-byte identical on post-publication re-download. Isolated R3 measurements (default `config.toml` `5,139 B`, SHA-256 `58b974efc33da8ce881e2bd209176d9c87e023dce4fd6184989c6b46de4401b6`): hidden cold-start idle drops to `33.70 MiB` WS (`-45.74%` vs `v1.4.0`) / `8.94 MiB` Private (`-85.10%`) with `378` handles, `12` threads, no `ScrimOverlay` created, zero GPU initialization in logs, and `0.000 ms` CPU delta over `11.986 s` (0 ticks, theoretical single-core ceiling `<0.130%`, not literally 0% CPU/GPU); first-show lazy graphics initialization takes `392.6 ms` (Run A) / `362.1 ms` (Run C); expanded +2.0 s main value reaches `107.00 MiB` WS / `94.70 MiB` Private; `Esc` collapse finishes in `144.33 ms` (including the 120 ms M1 exit animation) reclaiming `12.68 MiB` WS / `26.02 MiB` Private; `WM_CLOSE` exits in `21.93 ms` / `81.65 ms` (`ExitCode = 0`).

## [v1.4.1] - 2026-12-24

### 优化与重构 Changed

- **全自动壁纸取色与明暗引擎升级（V1）**：将壁纸像素由 sRGB 去 gamma 线性化后转 CIE 感知明度，并以非对称截尾均值（`10%..85%`）与中位数 `P50` 融合抑制角落亮斑干扰；重标定迟滞带（`0.60 / 0.66 / 0.70`），杜绝中等偏暗壁纸被误判为浅色主题。新增 36 桶（每桶 `10°`）环状平滑直方图，按面积占比主导并配温和彩度加分提取主氛围色；为黑白与极低饱和壁纸增设彩度面积门槛，不再硬抠杂色。新增纯 Rust OKLab / OKLCH 转换与保色相二分色域映射，在深 / 浅模式下分别锚定柔和可读的感知明度与彩度区间，消除黄青刺眼与蓝紫发灰。
- **感知过渡与双采样路径口径统一（V2）**：`Palette::lerp` 的彩色与氛围字段切为 OKLab 感知插值，自动壁纸主题过渡柔化至 `0.55s`、手动切换 `0.22s`，并遵守系统减少动效与省电模式。开启随壁纸取色时，有效黑白 / 低饱和壁纸优雅回落至 OKLCH 零彩度灰银 / 石墨强调色，不再被 DWM 覆盖；合并幻灯片与 `SPI_SETDESKWALLPAPER` 重复事件为 `450ms` 防抖采样，避开半成品淡入帧。
- **动态壁纸防抖、黑帧保底与抓帧优化（V1–V3）**：引入单一 `WallpaperThemeStabilizer` 状态机，跨色相切换需显著占优（`1.25×`）且连续 2 帧稳定才切；动态壁纸偶发黑帧（`1..5` 次）优先保持上次有效主题色而非闪回系统主题，无历史或连续 6 次失败再回退系统 + DWM 并触发轮询退避（`>= 3s` / `>= 8s`）。实时折射窄条产出新鲜有效采样时跳过冗余 WorkerW 抓帧；收紧 `wallpaper/dynamic.rs` 中 4K 临时位图与 GDI 选入对象 RAII 作用域并补齐 `HALFTONE` 后的 `SetBrushOrgEx`。

### 修复 Fixed

- 修复中等偏暗壁纸误判浅色、黑白与极低饱和壁纸被硬抠杂色、OKLCH 映射前黄青刺眼与蓝紫发灰，以及随壁纸取色时黑白 / 低饱和壁纸强调色被 DWM 覆盖的问题（V1–V2）。
- 修复 `on_live_backdrop_tick` 对已裁剪触发侧窄条二次裁边 `25%` 的问题，改走独立窄条采样口径 `sample_strip_theme_bgra`，并补齐黑帧检测、DWM 回退与原生设置窗自动明暗同步（`sync_settings_theme_if_auto`）（V2）。
- 修复动态壁纸偶发黑帧导致的主题闪回与幻灯片 / `SPI_SETDESKWALLPAPER` 重复事件引发的半成品淡入帧采样，并补齐 `wallpaper/dynamic.rs` 中 `HALFTONE` 缩放后缺失的 `SetBrushOrgEx` 调用（V1–V3）。

### 发布说明 Release Notes

- 版本号由 `1.4.0` 升至 `1.4.1`；零新增 UI 控件、零新增依赖（直接依赖仍为 `serde`、`toml`、`pinyin`、`png`、`windows` 五个 crate）。
- 权威 CI MSVC 产物校验和与隔离性能实测：待 v1.4.1 Release Build CI 完成后于 R4 回填（本阶段不写入任何本地构建数字，也不预填体积、哈希或性能数据）。

**English summary**: v1.4.1 upgrades the automatic wallpaper color and light/dark engine (V1): wallpaper luminance is linearized from sRGB by removing gamma and converted to CIE perceptual lightness, combining an asymmetric trimmed mean (`10%..85%`) with the median `P50` to resist bright corner artifacts, and recalibrating the hysteresis bands (`0.60 / 0.66 / 0.70`) to stop medium-dark wallpapers from being misclassified as light. A 36-bin (`10°` per bin) smooth circular hue histogram extracts the dominant mood color by area share with a mild chroma bonus, while a chroma-area threshold keeps black-and-white and near-neutral wallpapers from picking up stray colors. Pure-Rust OKLab / OKLCH conversion with hue-preserving binary gamut mapping anchors soft, readable perceptual lightness and chroma ranges in dark and light modes, eliminating harsh yellow/cyan and washed-out blue/purple accents. Perceptual transitions and the dual sampling paths are unified (V2): `Palette::lerp` switches its color and mood fields to OKLab perceptual interpolation, softening automatic wallpaper theme transitions to `0.55s` and manual switches to `0.22s` while honoring reduced-motion and power-saver settings. When accent-following is enabled, effective black-and-white / low-saturation wallpapers gracefully fall back to OKLCH zero-chroma silver / graphite accents instead of being overridden by DWM; `on_live_backdrop_tick` no longer trims an already-cropped trigger-side strip by another `25%`, instead using the dedicated narrow-strip sampling path `sample_strip_theme_bgra`, with black-frame detection, DWM fallback, and native settings-window auto theme sync (`sync_settings_theme_if_auto`) completed. Slideshow and `SPI_SETDESKWALLPAPER` duplicate events are coalesced into a `450ms` debounced sample to avoid half-finished fade-in frames. Dynamic wallpaper debouncing, black-frame safety, and capture optimization (V1–V3) introduce a single `WallpaperThemeStabilizer` state machine: cross-hue switches require a significant margin (`1.25×`) and two consecutive stable frames; occasional black frames (`1..5`) keep the last valid theme color rather than flashing back to the system theme, while no history or 6 consecutive failures fall back to system + DWM with polled backoff (`>= 3s` / `>= 8s`). Fresh valid samples from the live-refraction strip skip redundant WorkerW capture, and `wallpaper/dynamic.rs` tightens the RAII scope of 4K temporary bitmaps and GDI selected objects and adds `SetBrushOrgEx` after `HALFTONE`. Version bumped from `1.4.0` to `1.4.1`, with zero new UI controls and zero new dependencies (still the five direct crates `serde`, `toml`, `pinyin`, `png`, `windows`); authoritative CI MSVC checksums and isolated performance measurements will be backfilled in R4 after the v1.4.1 Release Build CI completes (no local build numbers, sizes, hashes, or performance figures are pre-filled at this stage).

## [v1.4.0] - 2026-12-24

### 新增 Added

- **原生 3 页极简纯色设置面板（F1–F4）**：托盘倒数第二项新增「设置... / Settings...」，按需创建标准桌面窗口（`WS_OVERLAPPEDWINDOW`，默认 `760×580 DIP`、最小 `640×460 DIP`，浅 / 深两套高对比纯色 Direct2D Token 与 Win11 原生深浅标题栏，零 WebView2 / Electron、零玻璃折射与背景抓屏）。固定 3 页覆盖呼出与屏蔽、内容与习惯、外观与备份；草稿 / 显式预览 / 取消还原 / 保存应用四态严格隔离（预览零落盘，取消、关窗或退出全路径无损还原基线，并封堵托盘 / 主面板右键 / 拖拽旁路写盘）；接通全部 8 项宿主联动动作与双向同步；关闭设置窗口立即销毁 HWND 并释放全部 Direct2D / DirectWrite 资源，绝不留常驻窗口。
- **普通桌面应用「已运行则切回窗口」（G1）**：新增可选配置 `edge.switch_to_running`（默认 `false`，可在设置面板第 2 页一键开关）。开启后点击无参 `.exe` 或无参 `.lnk` 桌面程序时，按 Z 序查找匹配完整路径的正常窗口并还原 / 切回前台（跳过隐藏窗、工具窗、非当前虚拟桌面 cloaked 窗、UWP、目录、`.url`、文档及带启动参数的 `.lnk`）；提供 `Shift + 左键`、`Shift + Enter` 及右键「打开新实例 / Open New Instance」三种强制新开方式。
- **公开安全政策与发布校验指南（H2）**：新增中英双语 `SECURITY.md` 与 `docs/RELEASE-VERIFICATION.md`，公开 GitHub Actions Release Build 构建链路、`SHA256SUMS.txt` 与 PE 属性分步校验方法、路径脱敏打包边界以及 SignPath Foundation 申请路线。

### 优化与重构 Changed

- **双语 README 首屏转化改版（H1）**：前置直白价值钩子、可信要点条与快速开始，将开发者架构亮点与详尽特性表顺移其后，降低普通用户上手门槛。
- **全仓运行时超大生产文件零行为变化拆瘦（G2-A / G2-B）**：将 `config/schema.rs`（拆出 `validate.rs`）、`config/ops.rs`、`top_bar_painter.rs`、`worker.rs`、`fullscreen.rs`、`app_scanner.rs`、`edge_watcher.rs`、`scrim_layer.rs`、`icon_normalize.rs` 全部零行为变化拆回 500 行软上限以内（运行时 `src/` 非测试生产文件除明确豁免的 `qyin_glass.rs` 外已全部 `<= 500` 行）。

### 发布说明 Release Notes

- 版本号由 `1.3.0` 升至 `1.4.0`。
- **权威 CI MSVC 产物（Release Build CI run `51595177337`，job `159469997155`）**：`EdgeWave-v1.4.0-windows-x64.zip` 1,175,725 B（约 1.12 MiB，SHA-256 `114dee7570bcc0a97fadd352342fef0b2f02b354c7743f32f3e5ef84b6424d64`）；包内 `EdgeWave.exe` 2,896,384 B（2.76 MiB，SHA-256 `4e912741cbab09919543bdfaff81c531657d669edc9e5e50f6e7c529556afa33`）；`SHA256SUMS.txt` 205 B（SHA-256 `e57cfd7086e1717eca77cd627c35e9bc2e5382db1acd8b63ffc7620b06c52532`）。PE `FileVersion = 1.4.0.0`、`ProductVersion = 1.4.0`、`IsPreRelease = False`，大/小图标句柄均非零，Authenticode `NotSigned`。
- **GitHub Release**：`v1.4.0` Latest Release ID `496167679`，`published_at = 2026-12-24T13:42:51Z`，URL `https://github.com/brokenstring777/EdgeWave/releases/tag/v1.4.0`；两个附件 ID `934749695`（ZIP）与 `934749896`（SHA256SUMS.txt），发布后复下载与权威 CI 包逐字节一致（ZIP / EXE / SHA256SUMS.txt 三项字节数与 SHA-256 全部 IDENTICAL）。
- **R3 权威包实测摘要**（隔离 `APPDATA` / `LOCALAPPDATA`，默认配置 4,872 B、SHA-256 `93356339ccb3f3fc85dbff8866161fde2822729edd30e8e80fc13ecb9c01892e`）：展开 +2.0 s 主值 WorkingSet `111,316,992 B`（106.16 MiB）/ Private `97,615,872 B`（93.09 MiB）；隐藏冷启动静置 WorkingSet `65,126,400 B`（62.11 MiB）/ Private `62,906,368 B`（59.99 MiB），12.001 s 内存/句柄/线程零增长，`GetProcessTimes` CPU 增量 `31.25 ms`（2 个 15.625 ms tick，单核 `0.2604%`、16 逻辑核整机 `0.01627%`，为记账粒度实测，不宣称绝对 0% CPU/GPU）；`Esc` 收起 `3.87 ms` 并回收 WorkingSet `13,008,896 B`（12.41 MiB）/ Private `26,980,352 B`（25.73 MiB）；`WM_CLOSE` 退出 `66.03 ms` / `55.99 ms`，`ExitCode = 0`。「小体积」仅指磁盘体积，常驻内存非 10–20 MB 级。

**English summary**: v1.4.0 adds a native three-page plain-solid settings panel (F1–F4): a "Settings..." entry is placed second from the bottom in the tray menu and lazily creates a standard desktop window (`WS_OVERLAPPEDWINDOW`, default `760×580 DIP`, minimum `640×460 DIP`) with light and dark high-contrast plain-solid Direct2D tokens and native Windows 11 light/dark title bars — zero WebView2 / Electron, zero glass refraction, and zero backdrop capture. Its fixed three pages cover Trigger & Quiet, Content & Shortcuts, and Appearance & Backup; draft, explicit preview, cancel-restore, and save-apply are strictly isolated (preview never writes to disk; cancel, window close, or exit restores the baseline losslessly and closes tray / main-panel context-menu / drag write-through paths); all eight host-linked actions and two-way synchronization are wired; closing the settings window immediately destroys its HWND and releases all Direct2D / DirectWrite resources, never leaving a resident window. It adds "Switch to Running Window" for ordinary desktop apps (G1): the opt-in `edge.switch_to_running` option (default `false`, toggled on page 2 of the settings panel) makes a plain click on an argument-free `.exe` or argument-free `.lnk` search windows in Z order for a normal window matching the full executable path and restore or bring it to the foreground (skipping hidden windows, tool windows, cloaked windows on other virtual desktops, UWP, directories, `.url` files, documents, and shortcuts with launch arguments); `Shift + click`, `Shift + Enter`, and the context-menu "Open New Instance" entry force a new instance in three ways. It also publishes a bilingual `SECURITY.md` and `docs/RELEASE-VERIFICATION.md` (H2) covering the GitHub Actions Release Build pipeline, step-by-step `SHA256SUMS.txt` and PE attribute verification, the path-redacted packaging boundary, and the SignPath Foundation application route. The bilingual README landing sections are reworked (H1) to lead with a plain value hook, trust points, and Quick Start, moving developer architecture highlights and the detailed feature table further down. Oversized runtime production files are slimmed with zero behavior change (G2-A / G2-B): `config/schema.rs` (with `validate.rs` split out), `config/ops.rs`, `top_bar_painter.rs`, `worker.rs`, `fullscreen.rs`, `app_scanner.rs`, `edge_watcher.rs`, `scrim_layer.rs`, and `icon_normalize.rs` all return under the 500-line soft cap (every non-test runtime production file under `src/` is now `<= 500` lines except the explicitly exempt `qyin_glass.rs`). Version bumped from `1.3.0` to `1.4.0`. The authoritative CI MSVC package (Release Build run `51595177337`, job `159469997155`) is published as GitHub Release `v1.4.0` (ID `496167679`, `2026-12-24T13:42:51Z`): ZIP `1,175,725 B` (SHA-256 `114dee7570bcc0a97fadd352342fef0b2f02b354c7743f32f3e5ef84b6424d64`), EXE `2,896,384 B` / 2.76 MiB (SHA-256 `4e912741cbab09919543bdfaff81c531657d669edc9e5e50f6e7c529556afa33`), and `SHA256SUMS.txt` `205 B` (SHA-256 `e57cfd7086e1717eca77cd627c35e9bc2e5382db1acd8b63ffc7620b06c52532`), byte-for-byte identical on post-publication re-download. Isolated R3 measurements: expanded +2.0 s 106.16 MiB WS / 93.09 MiB Private; hidden cold-start idle 62.11 MiB WS / 59.99 MiB Private with 12.001 s CPU delta 31.25 ms (2 ticks, 0.2604% single core / 0.01627% across 16 logical cores; accounting-quantum reading, not absolute 0% CPU/GPU); Esc collapse in 3.87 ms reclaiming 12.41 MiB WS / 25.73 MiB Private; `WM_CLOSE` exit 66.03 ms / 55.99 ms. Small footprint refers only to disk size, not 10–20 MB residency.

## [v1.3.0] - 2026-12-24

### 新增 Added

- **防误触护栏补全（E1）**：托盘「贴边唤出」新增可选触发区范围预设（常规 `16%–84%` / 仅中部防误触 `28%–72%`，对应 `edge.vertical_range`；自定义区间原样保留不覆写）；鼠标拖放松手短缓冲 `edge.release_guard_ms`（默认 `350ms`、`0` 关闭、上限 `2000ms`），避免松手瞬间误触面板；托盘运行态新增「暂停 30 分钟」（动态显示剩余分钟、可提前取消、到期自动恢复，不写盘、不新增线程）。
- **搜索升级、键盘快操与自定义别名（E2）**：搜索框支持命中自定义文件夹与虚拟应用分组（中英文、全拼与首字母），合并选区贯通、回车展开弹出层、`Esc` 分层关闭；补齐键盘快操（`Ctrl+Shift+Enter` 管理员运行、`Ctrl+Enter` 打开所在位置、`Ctrl+Shift+C` 复制路径，保留 `Ctrl+C` 文本复制）；右键应用支持设置自定义搜索别名（`overrides.<name>.aliases`），复用顶部原生单行输入框与 IME。
- **单项图标修复与空桌面时钟选项（E3）**：右键应用支持「自选图标…」（`.png` / `.ico` / `.exe`，自动按当前图标风格归一化，异常回退原图标或字母兜底）与「重新提取图标 / 恢复默认图标」（延后式单项缓存失效，无闪烁）；空桌面欣赏模式新增 12/24 小时制（`appearance.ambient_clock_format`，默认 `"auto"` 跟随系统）与纯时钟档（`appearance.ambient_clock_only`，默认 `false`，隐藏常用列表），收纳至托盘二级子菜单。
- **有限拖拽排序与键盘排位（E4）**：`★ 常用`（仅已固定项）、自定义文件夹/分组顺序、虚拟分组内部成员支持鼠标拖拽排序（8 DIP 死区、主题色插入指示线、原位落盘无重扫闪烁、`Esc` / 右键 / 失焦全路径安全取消；严禁拖拽真实磁盘目录文件顺序）；补齐 `Alt+↑` / `Alt+↓` 键盘排序后备。
- **笔记本运行态自动省电模式（E5）**：新增 `appearance.auto_power_saver` 总开关（默认 `true`，托盘「系统与维护」可切换）；插电全效，电池供电时动态壁纸刷新与取色轮询放慢至 `1.5s`，Windows 节能模式开启时临时切为「极简纯色」并暂停动态刷新与动效（首次降级展开轻弹 Toast，退出节能或插电自动恢复，绝不改写用户保存的外观配置）。
- **本地配置备份、恢复与失效路径重定位（E6）**：托盘「系统与维护 → 配置备份与迁移」支持版本化 `.toml` 导出（默认不含个人最近启动记录 `recent_launches`）、导入前差异与失效路径预览、导入前自动留底至 `%APPDATA%\EdgeWave\backups\` + 原子写入 + 写后校验 + 失败自动回滚、随时「恢复导入前备份」以及「检查并修复失效路径…」（跳过 UWP 与虚拟分组、绝不静默删除，支持逐项重定位）。

### 发布说明 Release Notes

- 版本号由 `1.2.1` 升至 `1.3.0`。
- 权威 Release Build CI（MSVC，run `51570184630`，job `159386703639`）产物：`EdgeWave-v1.3.0-windows-x64.zip` 1,102,991 字节 / 约 1.05 MiB（SHA-256 `5d1de016289b06195e91e048ed27abb7a1ef2daf6cd24e176365e9a504333494`），包内 `EdgeWave.exe` 2,710,528 字节 / 2.58 MiB（SHA-256 `93b7296578d3cf376a89988ea24688a0551682b61fd659c0ac2fcd73733a3250`），`SHA256SUMS.txt` 205 字节（SHA-256 `225f58303438a32492ff652a952fe9d4a1d0e5532d59ac5cc7fc75682658c997`）。GitHub Release 已发布为 Latest（Release ID `495999260`，published `2026-12-24T11:07:26Z`），复下载产物与上述权威包逐字节一致。
- 权威包实测性能（隔离 `APPDATA` / `LOCALAPPDATA`，全新默认配置 `config.toml` 4,731 字节，SHA-256 `cf71fab7e69349a39c930ce56863db59ec765598d9139d9efaf958d77335e000`）：展开冒烟 +2.0 s 主值 WorkingSet `110,223,360` 字节（105.12 MiB）、Private `98,902,016` 字节（94.32 MiB）、累计 CPU `2,109.375 ms`；隐藏冷启动静置 WorkingSet `65,155,072` 字节（62.14 MiB）、Private `62,124,032` 字节（59.25 MiB），12.000 s 间隔 CPU 增量读数 `0.000 ms`（低于本机 15.625 ms 记账粒度、0 tick，理论单核上限 `<0.130%`，不等同于绝对 0% CPU/GPU），工作集 / 私有内存 / 句柄 / 线程均零增长；展开后收起回收 WorkingSet `12,894,208` 字节（12.30 MiB）、Private `26,931,200` 字节（25.68 MiB）；`WM_CLOSE` 退出耗时 `38.03 ms` / `75.74 ms`，`ExitCode = 0`。「小体积」仅指磁盘体积，常驻内存非 10–20 MB 级。

**English summary**: v1.3.0 completes accidental-trigger guards (E1) with tray presets for the edge trigger zone (`edge.vertical_range`: standard `16%–84%` / center-guarded `28%–72%`, custom ranges preserved), a mouse-release short buffer (`edge.release_guard_ms`, default `350 ms`, `0` to disable, capped at `2000 ms`), and a runtime "Pause for 30 Minutes" tray action with live countdown, early cancel, and disk/thread-free auto-resume; upgrades search (E2) to match custom folders and virtual app groups by Chinese/English text, full pinyin, and initials with unified selection, Enter to expand pop-outs, layered Esc dismissal, adds keyboard quick actions (`Ctrl+Shift+Enter` run as admin, `Ctrl+Enter` open containing folder, `Ctrl+Shift+C` copy path while preserving `Ctrl+C` text copy), and per-app custom search aliases (`overrides.<name>.aliases`) edited in the existing top capsule; adds per-item icon repair (E3) via "Choose custom icon…" (`.png` / `.ico` / `.exe`, normalized to the current icon style with fallback to the original icon or letter badge) and "Re-extract / Restore default icon" with deferred single-item cache invalidation, plus ambient desktop 12/24-hour format (`appearance.ambient_clock_format`, default `"auto"`) and clock-only mode (`appearance.ambient_clock_only`, hiding favorites); enables bounded drag-and-drop reordering (E4) for pinned `★ Favorites`, custom folder/group order, and virtual-group membership (8 DIP dead zone, theme-colored insertion line, in-place save without rescan flicker, safe cancellation on `Esc` / right-click / focus loss; real directory file order is never draggable) with `Alt+↑` / `Alt+↓` keyboard fallback; adds a runtime laptop power saver (E5, `appearance.auto_power_saver`, default `true`) that slows dynamic wallpaper refresh and theme sampling to `1.5 s` on battery and temporarily switches to `minimal` plain solid with dynamic refresh and motion paused while Windows power-saver mode is active (auto-recovers on exit or AC power, never rewriting saved appearance settings); and introduces local versioned config backup, restore, and missing-path relocation (E6) via the tray "System & Maintenance → Config Backup & Migration", including `.toml` export excluding `recent_launches`, pre-import diff and missing-path preview, automatic pre-import snapshot under `%APPDATA%\EdgeWave\backups\`, atomic write with read-back verification and rollback on failure, on-demand pre-import restore, and per-item relocation that skips UWP and virtual groups and never silently deletes. Version bumped from `1.2.1` to `1.3.0`. The authoritative Release Build CI (MSVC, run `51570184630`, job `159386703639`) shipped `EdgeWave-v1.3.0-windows-x64.zip` at 1,102,991 bytes (SHA-256 `5d1de016…3494`), `EdgeWave.exe` at 2,710,528 bytes / 2.58 MiB (SHA-256 `93b72965…3250`), and `SHA256SUMS.txt` at 205 bytes (SHA-256 `225f5830…8c997`); GitHub Release ID `495999260` published `2026-12-24T11:07:26Z`, with post-publication re-download byte-for-byte identical. Measured on that artifact with an isolated default config (`config.toml` 4,731 bytes, SHA-256 `cf71fab7…35e000`), the expanded panel reaches 105.12 MiB working set / 94.32 MiB private at +2.0 s, hidden cold-start idle holds 62.14 MiB working set / 59.25 MiB private with a 0.000 ms CPU delta over 12.000 s (below the host's 15.625 ms accounting quantum, 0 ticks, theoretical single-core ceiling <0.130%, not literally 0% CPU/GPU), and collapsing reclaims 12.30 MiB of working set and 25.68 MiB of private memory; small footprint refers only to disk size, not a 10–20 MB residency.

## [v1.2.1] - 2026-12-23

### 新增 Added

- **虚拟应用分组「快速勾选组建模式」（Group Picker，D2）**：新建虚拟应用分组后**自动进入**该分组的快速勾选模式；弹出层右上角新增「管理」入口，分组右键新增「管理成员...」，两条路径均可进入。模式内顶部胶囊支持拼音 / 多词空格分词实时筛选，**已加入项恒置顶**（组内稳定顺序），连续勾选即原位轻量保存（不重扫全盘），退出时给出完成汇总 Toast（「已更新分组（N 项）」）。
- **主列表 2 秒极细滚动指示条（D1）**：主列表滚动时在远离字母轨一侧的内缘显示极细滚动指示条（左面板在右缘、右面板在左缘），2 秒后自动淡出；复用停帧一次性定时器实现（与 `edge_watcher` 穿透判定解耦，不进入交互命中区，不空转帧循环）。
- **可选「滑动字母显示气泡」（D2）**：新增配置项 `appearance.rail_scrub_bubble`（**默认关闭 `false`**）。开启后沿字母轨滑动时显示当前字母气泡：右侧面板紧凑贴合不压文字，左侧为独立走廊不压图标；轻量化磨砂圆底、平滑跟随与缩放弹出，激活时压暗轨道内对应激活字母，避免重复显示同字母视觉。

### 优化与重构 Changed

- **托盘菜单全量信息架构精简与中英双语白话化（D2）**：拆掉「高级细节」多余中转层，整棵菜单**压回 3 层以内**，消除高 DPI 下的菜单折返；「动态壁纸玻璃刷新」合并为 **关闭 / 省电 1.5s / 标准 0.85s / 流畅 0.5s 四选一互斥单选**（关闭为默认）；「面板玻璃效果 / 明暗模式 / 边缘高光强弱 / 高亮与滚动条随壁纸 / 空桌面时钟与常用 / 贴边唤出 / 全屏与免打扰」等全量去黑话，改用中英双语白话文案；`minimal` 档明确为「极简纯色」，零抓屏且永不触发 `D3DCompile`。
- **统一主列表与弹出层滚动条配色（D2）**：滚动条颜色统一取自 `Palette.scroll_thumb`，随深 / 浅明暗主题与壁纸强调色平滑联动（过渡插值与主题切换一致）。
- **历史大文件零行为变化拆瘦（D3-A / D3-B）**：`i18n.rs`、`pointer.rs`、`context_menu.rs`、`layout.rs`、`wallpaper.rs` 全部落回 **500 行软上限以内**，拆分过程中业务行为零变化。

### 修复 Fixed

- **修复动态壁纸有界抓帧熔断门竞态（D3-B）**：修复 `wallpaper::bounded::run_bounded_with_cancel` 的熔断门在 `tx.send` 之后才释放所留下的竞态窗口。
- **修复超过 6 个 `app_group` 时上游提前截断（D5）**：右键菜单在分组数超过 6 时不再由上游提前截断，改为**优先展示已加入的分组**，并严格保留原始下标 `orig_idx`，避免加入 / 移出操作作用到错误的分组。
- **修复混合 DPI 与异位任务栏下的弹出层与 Toast 越界（D5）**：修复混合 DPI 以及顶部 / 底部异位任务栏下弹出层未随工作区缩进夹紧、滚动到底部提前截停的问题；修复极矮高 DPI 屏幕上 Toast 顶部安全区未夹紧的问题。
- **修正分组相关文案错位与英文单复数（D5）**：修正虚拟分组右键菜单、空状态提示、重命名与移除 Toast 中把「分组」误称为「文件夹」的文案错位，并修正英文单复数。

### 发布说明 Release Notes

- 版本号由 `1.2.0` 升至 `1.2.1`。
- 权威 Release Build CI（MSVC，run `51350932786`，job `158646087891`）产物：`EdgeWave-v1.2.1-windows-x64.zip` 1,007,145 字节 / 约 0.96 MiB（SHA-256 `14124a9c7acc13018de286739c083a982f45e5d05556c46a319aae72f5f3afda`），包内 `EdgeWave.exe` 2,477,056 字节 / 2.36 MiB（SHA-256 `7591a66d6d49b81597c1140d550405c9873c8bf8f48c9dd262733373ef3dbcb7`），`SHA256SUMS.txt` 205 字节（SHA-256 `b90cfac1e1dd8bc37a50b0c78a609e765250ec4e70b12bfe8f6b9487ce0e02b6`）。GitHub Release 已发布为 Latest（Release ID `494723375`，published `2026-12-23T14:34:20Z`），复下载产物与上述权威包逐字节一致。
- 权威包实测性能（隔离 `APPDATA` / `LOCALAPPDATA`，全新默认配置 `config.toml` 4,184 字节，含 `rail_scrub_bubble = false`）：展开冒烟 +2.0 s 主值 WorkingSet `114,229,248` 字节（108.94 MiB）、Private `99,438,592` 字节（94.83 MiB）、累计 CPU `1,718.750 ms`；隐藏冷启动静置 WorkingSet `64,737,280` 字节（61.74 MiB）、Private `62,029,824` 字节（59.16 MiB），11.998 s 间隔 CPU 增量 `31.250 ms`（单核 `0.2605%`、16 逻辑核心整机 `0.01628%`），工作集 / 私有内存 / 句柄 / 线程均零增长；展开后收起回收 WorkingSet `13,078,528` 字节（12.47 MiB）、Private `27,115,520` 字节（25.86 MiB）；`WM_CLOSE` 退出耗时 `52.37 ms` / `58.05 ms`，`ExitCode = 0`。

**English summary**: v1.2.1 adds a Group Picker for virtual app groups — newly created groups open straight into a fast check-and-build mode, reachable from the pop-out "Manage" button or the group's "Manage members..." context entry, with pinyin / multi-word live filtering, joined items pinned to the top, in-place lightweight saves on every toggle, and a completion toast; it also adds a 2-second ultra-thin main-list scroll indicator (reusing the stop-frame one-shot timer, decoupled from `edge_watcher` hit testing) and an optional Letter Scrub Bubble (`appearance.rail_scrub_bubble`, off by default) that stays compact on the right and uses a dedicated corridor on the left. The tray menu is rebuilt into a plain-language bilingual IA collapsed back to at most three levels, the live-wallpaper glass refresh becomes a four-way exclusive choice (off / 1.5 s / 0.85 s / 0.5 s), and scrollbar colors now follow the theme and wallpaper accent through `Palette.scroll_thumb`; five oversized modules (`i18n`, `pointer`, `context_menu`, `layout`, `wallpaper`) are slimmed below the 500-line soft cap with zero behavior change. Fixes cover the bounded-capture circuit-breaker race released after `tx.send`, upstream truncation of more than six `app_group` entries (joined groups now take priority and `orig_idx` is preserved), mixed-DPI / non-bottom-taskbar popover clamping and bottom scroll truncation, Toast top safe-area clamping on very short high-DPI screens, and group-vs-folder wording mix-ups with English singular/plural corrections. The authoritative Release Build CI (MSVC, run `51350932786`, job `158646087891`) shipped `EdgeWave-v1.2.1-windows-x64.zip` at 1,007,145 bytes (SHA-256 `14124a9c…f3afda`), `EdgeWave.exe` at 2,477,056 bytes / 2.36 MiB (SHA-256 `7591a66d…3dbcb7`) and `SHA256SUMS.txt` at 205 bytes (SHA-256 `b90cfac1…e0e02b6`); measured on that artifact with an isolated default config, the expanded panel reaches 108.94 MiB working set at +2.0 s, hidden cold-start idle holds 61.74 MiB working set / 59.16 MiB private with a 31.250 ms CPU delta over 11.998 s (0.2605% of one core), and collapsing reclaims 12.47 MiB of working set and 25.86 MiB of private memory.

## [v1.2.0] - 2026-12-23

### 新增 Added

- **弹出文件夹可滚动化（C2）**：弹出文件夹不再在历史默认 15 项处硬截断——配置值 `0` / `15` 自动放宽至 80 项，显式自定义值保留并夹紧在 `1..=200`（硬上限 200）；`StaWorker` 仅预解码前 20 项图标。弹出层支持独立滚轮路由（不穿透主列表）、`↑` / `↓` / `Home` / `End` 键盘跟随滚动、顶部/底部柔和渐隐与极细滚动指示条，并在布局中新增 `list_clip_rect` / `scroll_offset` / `max_scroll` 视口裁切与命中。
- **玻璃轻量停帧 Toast（C2）**：新增纯逻辑 `src/core/toast.rs` 与绘制器 `src/render/painter/toast_painter.rs`，生命周期为 `FadeIn → Holding（停帧，一次性定时器 1600ms 后触发淡出）→ FadeOut`；与 `edge_watcher` 穿透判定解耦（不进入交互命中区，消失后回收窗口绘制区域），接入 12 条中英双语高频操作反馈（复制路径、隐藏、排序、固定/移除常用、文件夹重命名、切换应用模式、刷新等；C3 再为分组与置顶/置底补充 6 条，当前合计 18 条）。
- **虚拟应用分组 `app_group` 原生闭环（C3）**：新增 `add_app_group` / `toggle_app_in_group_by_id` / `remove_app_from_group_by_id` 与重命名防重名；新增 `TopBarMode::CreateAppGroup` 复用顶部玻璃胶囊单行编辑器与 IME 锚点。面板空白处、文件夹与应用行（含 UWP）右键可新建分组、一键加入/移出（最多展示 6 个分组）或「新建分组并加入...」；虚拟分组内隐藏「移至回收站」并提供「从当前分组移除」。分组增删改采用原位轻量保存，不重扫全盘。
- **收藏 / 文件夹右键「置顶 / 置底」（C3）**：常用应用与文件夹右键补齐「置顶 / 置底」快排与 Toast 反馈。
- **托盘菜单任务化重组与动态跟随频率档位（C4）**：托盘菜单按任务重组为 10 个顶层项（立即展开面板、暂停边缘唤醒、搜索与热键 ▸、全屏与免打扰 ▸、内容与快捷方式 ▸、应用来源 ▸、外观与玻璃 ▸、边缘与触发 ▸、系统与维护 ▸、退出 EdgeWave）；「外观与玻璃」拆为 6 个快速预设（3 档密度 + 3 档主题）+「高级细节 ▸」。新增 `appearance.live_backdrop_interval_ms`（默认 `850`，夹紧 `250~5000`，`0` 回退 `850`），托盘提供流畅 `500ms` / 标准 `850ms`（默认）/ 省电 `1500ms` 三档预设；`live_backdrop_refresh` 默认仍关闭，`minimal` 档零抓屏红线不变。
- **Scoop / WinGet 清单模板与校验脚本（C5）**：新增 `packaging/` 下 Scoop 与 WinGet 1.9.0 清单模板（说明见 `packaging/README.md`）及 `scripts/validate-manifests.ps1`，以 CI MSVC `SHA256SUMS.txt` 为权威校验和来源，校验占位符、JSON/YAML 结构、URL/哈希、ZIP 内 EXE 与路径脱敏；不引入任何内置联网更新器。

### 优化与重构 Changed

- **StaWorker 协作式退出取消与动态壁纸有界抓帧（C1）**：`WorkerSync` 新增 `shutdown: AtomicBool`，`ScanApps` / `ReadFolder` / `SampleWallpaper` 接入协作式取消；`wallpaper.rs` 以 `SendMessageTimeoutW(WM_NULL, SMTO_ABORTIFHUNG | SMTO_BLOCK, 120ms)` 探活动态壁纸宿主窗口树，抓帧隔离到短命线程并设 `400ms` 上限 / `20ms` 取消片与单次在途熔断，超时回退 DWM/系统主题，避免跨进程 `PrintWindow` 拖死 STA 线程。
- **四处大模块拆瘦（C1/C3/C4）**：`src/platform/tray.rs` 拆出 `tray/{commands,icon,menu,tests}.rs`；`src/render/window/msg_handlers.rs` 拆出 `msg_handlers/{pointer,keyboard,system}.rs`；右键动作分发拆出 `src/render/window/context_actions.rs`；托盘动作分发拆出 `src/render/window/tray_actions.rs`。
- 版本号由 `1.1.1` 升至 `1.2.0`，同步 `Cargo.lock`（仅 `edgewave` 自身条目）、双语 README、`AGENTS.md` 与 `docs/02-ARCHITECTURE-AND-CONTRACTS.md`。

### 修复 Fixed

- **退出阶段 STA 线程阻塞（C1）**：退出信号发出后，进行中的扫描、目录读取与壁纸采样可在取消片内及时中止，缩短 `WM_CLOSE` 收尾等待；卡死或无响应的动态壁纸宿主不再长期占住 STA 工作线程。
- **弹出文件夹内容被静默截断且不可滚动（C2）**：历史默认配置只读取前 15 项；现默认放宽至 80 项（硬上限 200），超出视口的内容可通过独立滚轮或键盘滚动查看。
- **虚拟应用分组重名与误删风险（C3）**：新建与重命名 `app_group` 时拒绝重名；虚拟分组内不提供「移至回收站」，仅允许移出分组，避免把分组关系误当文件删除。

### 发布 Release

- 版本号由 `1.1.1` 升至 `1.2.0`。权威 Release Build CI（MSVC，run `51245488760`，job `158291933910`）产物：`EdgeWave-v1.2.0-windows-x64.zip` 987,755 字节 / 0.94 MiB（SHA-256 `4970bd31acd59599415ed7a5a9ba9824e7bda43ea19150870cc8e0640a37b3d1`），包内 `EdgeWave.exe` 2,430,464 字节 / 2.32 MiB（SHA-256 `0e0ce31bb15a8f2e530bef936a48b3add3885cca1b8988892a8a2b4c67ba4988`），`SHA256SUMS.txt` 205 字节（SHA-256 `f5d400750fd4a68495e6a87e38f1c6f58c7ff2a366dfbc4db7a9505702bbdbda`）。GitHub Release 已发布为 Latest（Release ID `494021060`，published `2026-12-23T04:42:03Z`）。

**English summary**: v1.2.0 adds a scrollable pop-out folder (legacy default 15 lifted to 80, hard cap 200, first 20 icons predecoded, independent wheel routing, keyboard follow, edge fades and a thin scrollbar), a lightweight glass action toast that pauses its animation while holding and stays decoupled from click-through hit testing, native virtual app groups (`app_group`) with top/bottom sorting, a task-grouped 10-item tray menu with configurable `appearance.live_backdrop_interval_ms` (default 850 ms, clamped 250–5000 ms; `live_backdrop_refresh` still off by default), and Scoop / WinGet 1.9.0 manifest templates with a checksum-bound validation script and no built-in updater; it also makes the STA worker exit cooperatively, bounds dynamic-wallpaper probing (120 ms) and capture (400 ms), and splits oversized tray, message-handler, context-action, and tray-action modules.

## [v1.1.1] - 2026-12-22

### 新增 Added

- **顶部玻璃胶囊原生单行光标编辑与 Win32 IME 候选窗跟随（A4）**：新增 `src/core/text_edit.rs`、`src/platform/ime.rs`、`src/render/window/text_input.rs` 与 `src/render/painter/editor_field_painter.rs`，顶部玻璃胶囊支持原生单行光标编辑：`←` / `→`、`Home` / `End`、点击文字定位光标、`Delete`、`Ctrl+Backspace`、`Ctrl+A` / `Ctrl+C` / `Ctrl+X` / `Ctrl+V`，超长文本横向滚动并按可视区裁切；通过 Win32 IMM32 以 `CFS_POINT` / `CFS_EXCLUDE` 锚定组合窗与候选窗并跟随光标，全选后可继续输入中文直接覆盖。
- **空列表可交互与一键切换「应用模式」胶囊按钮（A1）**：空列表状态不再只是被动提示，可正常响应交互；并新增「切换为应用模式」胶囊按钮，空列表时一键切换到应用模式。
- **英文 Windows 首次启动默认文件夹本地化（A4）**：英文界面的 Windows 首次启动自动生成的默认文件夹名称本地化为 `Downloads` / `Documents` / `Pictures`；仅在 `config.toml` 尚不存在时生效，已有配置不受影响。

### 优化与重构 Changed

- **常驻内存与资源真实压降（M1–M5）**：隐藏冷启动与收起态自动将 SwapChain 缩容至 `1×1` 并执行 `ClearState` / `Flush` + `IDXGIDevice3::Trim()`；`ScrimOverlay` 收起即释放 DIB 后备位图；青音折射着色器改为按需延迟编译（`minimal` 档永不触发 `D3DCompile`）；折射抓屏升级为 `CreateDIBSection` + `GdiFlush` 单缓冲直传并消除 7.94 MiB 冗余拷贝；`BitmapCache` 改为首页优先预解码、快照剪枝与收起态回收非首页图标。
- **文件夹重命名原位轻量保存（A2）**：重命名改为原位轻量保存与局部布局更新，不再触发全量应用与图标重扫。
- **混合 DPI 与异位任务栏适配（D4–D5）**：混合 DPI 下按显示器缩放归一化边缘触发带宽度；适配左/右竖直异位任务栏与 4K 200% 任务栏托盘区豁免。
- 版本号由 `1.1.0` 升级至 `1.1.1`，同步双语 README、`AGENTS.md` 与 `docs/02-ARCHITECTURE-AND-CONTRACTS.md`；权威性能表待 `v1.1.1` Release Build CI 产物同口径重测后刷新。

### 修复 Fixed

- **统一命中区域与空白穿透区点击收起（A1）**：统一 `SetWindowRgn` 精确控件区域与 `edge_watcher` 外部点击判定，点击面板空白穿透区立即收起面板，彻底解决 `TOPMOST` 悬空；空列表提示区纳入交互区域，修复「右键此处」穿透死锁。
- **拆分顶部胶囊输入区与右侧操作区（A2–A3）**：搜索非空点击清空、空搜索点击退回/收起、重命名点击提交，修复点击输入框清空搜索词或打断重命名的缺陷；补齐 `WM_ACTIVATE`（`WA_INACTIVE`）失焦清理与焦点归还闭环。
- **已展开弹出文件夹行再次左键折叠（A3）**：已展开弹出文件夹行再次左键改为折叠关闭，并抑制原地瞬时重开；右上角「打开文件夹」与右键仍可打开目录。
- **混合 DPI 双屏副屏展开被拉回主屏（D1）**：修复混合 DPI 双屏下在副屏贴边展开时被 `WM_DPICHANGED` → `refresh_monitors()` 拉回主屏的问题。
- **异位任务栏工作区锚点与滚动偏移（D2）**：修复左/右/顶异位任务栏下工作区锚点、列表滚动偏移保留与同侧任务栏展开防误收起。
- **隐藏态误扩容 `1×1` SwapChain（D3）**：修复隐藏态 `WM_SIZE` / `WM_DPICHANGED` 误扩容 `1×1` SwapChain。

### 发布 Release

- 版本号由 `1.1.0` 升至 `1.1.1`。权威 Release Build CI（MSVC，run `51050429485`，job `157620876799`）产物：`EdgeWave-v1.1.1-windows-x64.zip` 955,922 字节 / 0.91 MiB（SHA-256 `770e6634394341bafdfb508998cecc0484bb319a5adc5284ff54c68d3085794f`），包内 `EdgeWave.exe` 2,361,856 字节 / 2.25 MiB（SHA-256 `eccd6711e23074c5748a9b8ab626c02721fd70b76e105707b01709b926eddd42`），`SHA256SUMS.txt` 205 字节（SHA-256 `eab1abf09772ed051f91dc739095d30e30ffcc878f6cf69fe9ef2889ca9146fa`）。GitHub Release 已发布为 Latest（Release ID `492755748`，published `2026-12-22T11:55:30Z`）。

**English summary**: v1.1.1 adds native single-line cursor editing to the top glass capsule with Win32 IME candidate-window anchoring, an interactive empty list with a one-click switch to Apps mode, and localized default folder names on first English-language launch; it cuts resident memory and resources by shrinking hidden/collapsed swapchains to 1×1 with GPU trim, releasing the scrim DIB, compiling the glass shader lazily (`minimal` never triggers `D3DCompile`), replacing refraction capture with a zero-copy single-buffer DIB upload, and predecoding first-page icons with snapshot pruning; folder renaming is now saved in place, edge trigger bands scale per monitor on mixed-DPI setups, and vertical/top taskbars are supported. Fixes cover click-through dismissal and hit regions, top-bar input/action separation, focus cleanup, collapse-on-second-click for expanded folders, secondary-monitor snapping under mixed DPI, workspace anchors, and hidden-state swapchain growth.

## [v1.1.0] - 2026-12-22

### 新增 Added

- **中英双语界面与托盘实时切换（B1）**：新增 `src/core/i18n.rs` 与 `src/platform/lang.rs` 集中托管简体中文与英文文案（涵盖界面、右键菜单、托盘菜单与引导卡片，内部诊断日志保持中文）；新增配置项 `appearance.language = "auto" | "zh-CN" | "en-US"`（默认 `"auto"` 跟随 Windows 系统界面语言），并在系统托盘新增「语言 (Language)」子菜单支持免重启实时切换。
- **边缘与触发设置及免打扰名单（B2）**：原「屏幕侧边」升级为「边缘与触发」子菜单，新增多屏触发策略（`edge.primary_monitor_only`，支持全部外边缘 / 仅主显示器）与三档触发灵敏度预设（敏捷 60ms / 标准 100ms / 防误触 180ms）；「快捷控制」新增「免打扰名单」子菜单（一键静默/恢复当前前台应用、逐项移除、清空名单）。
- **多词分词搜索与隐私哈希最近启动加权（B3）**：搜索支持多词空格分词匹配（兼容拼音首字母与全拼/关键词）；新增 `src/core/recent_launches.rs`，在 `%LOCALAPPDATA%\EdgeWave\recent_launches.toml`（上限 64 条，自动淘汰最旧项）仅记录规范化目标路径的 FNV-1a 64-bit 哈希、启动次数与时间戳，用于本地最近启动排序加权，绝不落盘原始路径或应用名。
- **弹出文件夹排序与顶部玻璃胶囊原生重命名（B3）**：弹出文件夹支持按修改时间 / 按名称切换排序，并支持通过面板内顶部玻璃胶囊进行原生重命名。

### 优化与重构 Changed

- **第三方顶栏 / 停靠栏与非应用窗口过滤（B2）**：完善 `src/platform/fullscreen.rs` 前台应用识别，跳过外壳窗口、`TOOLWINDOW | NOACTIVATE | LAYERED | TOPMOST` 非应用样式窗口与贴边细长停靠栏/顶栏（如第三方 topbar/dock），避免误加入免打扰名单或误判全屏。
- **3 处超线模块拆瘦（B3）**：将文件夹配置操作从 `src/core/config/ops.rs` 拆出为 `src/core/config/folders.rs`，将托盘区域判断从 `src/platform/edge_watcher.rs` 拆出为 `src/platform/tray_zone.rs`，将展开态折射背景按需刷新逻辑从 `src/render/window/ambient_theme.rs` 拆出为 `src/render/window/backdrop_refresh.rs`。
- 版本号唯一来源 `Cargo.toml` 由 `1.0.1` 升级至 `1.1.0`，同步更新 `Cargo.lock`（仅 `edgewave` 自身条目）、双语 README、`AGENTS.md` 与 `docs/02-ARCHITECTURE-AND-CONTRACTS.md` 示例；`v1.0.1` 实测性能历史数据保持原样。

### 修复 Fixed

- 修复在搜索结果列表中右键点击条目时提前收起搜索态 / 面板的交互问题（B3）。

### 发布 Release

- 版本号由 `1.0.1` 升至 `1.1.0`。权威 Release Build CI（MSVC，run `50984402438`）产物：`EdgeWave-v1.1.0-windows-x64.zip` 938,808 字节（SHA-256 `2fb04bd012d2356472e79ef745f8518585f072d1198ae6d9863f0e9adf157469`），包内 `EdgeWave.exe` 2,329,088 字节 / 2.22 MiB（SHA-256 `ca168f142b31920e18634a1c576fabd75b491b15614369374b3837cd2e4ac57d`），`SHA256SUMS.txt` 205 字节（SHA-256 `014b4c06810978457e3e69b5e197aebb77b0bb6f068461e1db32ffa4e06cd1c0`）。

**English summary**: v1.1.0 adds bilingual zh-CN/en-US UI with live tray language switching (`language = "auto"` by default), multi-monitor edge trigger modes and sensitivity presets, a per-app Quiet List with taskbar/dock/topbar filtering, multi-token search weighted by privacy-hashed recent launches, pop-out folder sorting and top glass-capsule native renaming, a search-context-menu dismissal fix, and three module slimming splits.

## [v1.0.1] - 2026-12-21

### 新增 Added

- **双层无框羽化穿透**：新增独立底层羽化幕窗口 `ScrimOverlay`（`src/render/window/scrim_layer.rs`，`WS_EX_LAYERED | WS_EX_TRANSPARENT`，始终鼠标穿透），保留贴顶贴底无框羽化幕视觉，同时不再遮挡右上角窗口控制按钮（最小化 / 最大化 / 关闭）、空桌面空白区与底部任务栏 / 系统托盘点击；主交互窗口仍严格为 `WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE`。
- **展开态零闪烁按需折射刷新**：底层窗口切换 / 最小化 / 关闭或壁纸更新后自动刷新折射，优先临时 `WDA_EXCLUDEFROMCAPTURE`（不支持时仅事件触发路径回退临时隐藏）并原地复用 GPU 纹理，消除切窗口后胶囊颜色滞留。
- **可选开关「动态壁纸实时跟随」**：新增 `live_backdrop_refresh = false`（默认关闭），可在托盘「外观与玻璃」子菜单实时开启；开启后展开态以约 850ms 节拍零闪烁同步动态壁纸折射，露出纯壁纸时复用低分辨率采样更新明暗与强调色；`minimal` 档仍关闭折射抓屏。

### 修复 Fixed

- 修复展开态点击或右键系统托盘时可能提前收起面板的竞态，并对齐工作区边界避免覆盖托盘图标。
- 修复托盘将可见档位从 `minimal` 切回 `crystal` / `balanced` 时折射恢复延后至下次展开的已知问题。
- 壁纸更换响应提速：壁纸指纹精度提升至毫秒级，展开态轮询缩短至 400ms、动态取色轮询至 700ms、调色板过渡调整为 0.18s；托盘自写配置不再触发 2 秒后无意义的重复热重载。

### 发布 Release

- 版本号由 `1.0.0` 升至 `1.0.1`。权威 Release Build CI（MSVC）产物：`EdgeWave-v1.0.1-windows-x64.zip` 893,020 字节（SHA-256 `8e35cf90ecec751dd159908d878a5ff91c9252b3d7853d83835cf97a5d4350ba`），包内 `EdgeWave.exe` 2,217,984 字节（SHA-256 `5a75f4b74b9da22ad801e5374225c430d369923866f2b9b0d79a58fc4a58a705`）。`v1.0.1` 隔离性能实测见 README「实测性能 / Measured Performance」。

**English summary**: v1.0.1 adds a separate click-through feathered scrim layer (`ScrimOverlay`), on-demand zero-flicker refraction refresh while expanded (temporary `WDA_EXCLUDEFROMCAPTURE`), faster wallpaper tracking, tray/taskbar interaction fixes, and the opt-in `live_backdrop_refresh` toggle (off by default).

## [v1.0.0] - 2026-12-21

### 新增 Added

- 首个稳定正式版（`1.0.0`）：面向 Windows 11 x64 的纯 Rust 原生液态玻璃边缘启动器，基于 Direct3D 11 + Direct2D 1.1 + DirectComposition + DirectWrite，单 `.exe`、零 WebView2 / Electron。
- 单一版本真相与发布链路：`Cargo.toml` 为版本唯一来源（`build.rs` 派生 PE `VersionInfo`）；新增 `scripts/build-release.ps1`（先校验后打包、路径脱敏）与 GitHub Actions CI / `v*` tag 的 Release Build；补全 `THIRD-PARTY-NOTICES.txt` 依赖许可清单。
- README 网页端排版与预览大图优化，并补充对 Niagara Launcher 交互灵感的独立实现与致谢声明。

### 变更 Changed

- 隐私默认值 fail-closed：未知或非法玻璃密度回退 `minimal` 并关闭折射抓屏；全局热键仅在显式开启且键位有效时注册。
- `unsafe` 与原生生命周期加固：STA 初始化失败回退、托盘退出事件消费、`WM_SIZE` 诊断日志、DirectComposition Resize 边界与窗口宿主生命周期回归；桌面监听与 STA 队列同步强化。
- 模块解耦（V1.1-A/B/C）：玻璃渲染拆入 `src/render/glass/`，绘制器拆入 `src/render/painter/`，窗口宿主拆入 `src/render/window/`，应用状态拆入 `src/app/`，配置实现拆入 `src/core/config/` 子目录。

**English summary**: v1.0.0 is the first stable release, hardening privacy fail-closed defaults and native lifetimes, splitting monolithic modules (V1.1-A/B/C), and adding single-source versioning, CI and release packaging.

## [v1.0.0-rc.1] - 2026-12-20

### 新增 Added

- 首个公开预发布版（Prerelease，tag `v1.0.0-rc.1`）。
- 纯 Rust 原生渲染管线与单文件绿色运行：Direct3D 11 + Direct2D 1.1 + DirectComposition + DirectWrite，零 WebView2 / Electron / 前端运行时。
- 贴边唤醒与高斯波浪字母轨滑选、英文与汉字拼音首字母分组；弹出文件夹与斜向移出锁定；桌面 / 应用（桌面 + 开始菜单 + 可选 UWP）双来源去重；收藏排序、隐藏 / 恢复、系统右键菜单、全屏免打扰与键鼠两栖搜索。
- 青音液态玻璃 2.0：D3D11 / HLSL 真实折射与高光，三档视觉密度与三档反光强度；默认 `glass_density = "crystal"`、`glass_reflection = "soft"`、`follow_wallpaper_accent = false`。

### 安全与隐私 Security & Privacy

- 100% 本地离线、零遥测零联网请求；日志默认路径脱敏并按 `1 MiB` 轮转；配置 `.bak` 防丢；尊重系统禁用开机自启；不使用全局低级鼠标 / 键盘钩子，不替换 `explorer.exe`。
- 液态玻璃模块移植自 `Qyin24/qyin-liquid-glass` v2.0.0（MIT），不含其 GPL-3.0-only v1.0 示例或第三方素材。

**English summary**: Initial public pre-release (rc.1) of the pure-Rust native liquid-glass edge launcher with local-only, zero-telemetry defaults.

[v1.3.0]: https://github.com/brokenstring777/EdgeWave/releases/tag/v1.3.0
[v1.2.1]: https://github.com/brokenstring777/EdgeWave/releases/tag/v1.2.1
[v1.2.0]: https://github.com/brokenstring777/EdgeWave/releases/tag/v1.2.0
[v1.1.1]: https://github.com/brokenstring777/EdgeWave/releases/tag/v1.1.1
[v1.1.0]: https://github.com/brokenstring777/EdgeWave/releases/tag/v1.1.0
[v1.0.1]: https://github.com/brokenstring777/EdgeWave/releases/tag/v1.0.1
[v1.0.0]: https://github.com/brokenstring777/EdgeWave/releases/tag/v1.0.0
[v1.0.0-rc.1]: https://github.com/brokenstring777/EdgeWave/releases/tag/v1.0.0-rc.1
