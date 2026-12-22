# 更新日志 · Changelog

本文件记录 EdgeWave 的重要变更。格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循[语义化版本](https://semver.org/lang/zh-CN/)。每个版本附一句英文摘要（English summary）。

## [未发布 / Unreleased]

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

[v1.1.0]: https://github.com/brokenstring777/EdgeWave/releases/tag/v1.1.0
[v1.0.1]: https://github.com/brokenstring777/EdgeWave/releases/tag/v1.0.1
[v1.0.0]: https://github.com/brokenstring777/EdgeWave/releases/tag/v1.0.0
[v1.0.0-rc.1]: https://github.com/brokenstring777/EdgeWave/releases/tag/v1.0.0-rc.1
