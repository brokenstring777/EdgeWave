# EdgeWave — AI 协作开发全局准则（AGENTS.md）

> **致任何参与本项目开发的 AI 编程助手**：
> **EdgeWave** 是一个 **100% 纯 Rust 原生（Direct3D 11 + DXGI + DirectComposition + Direct2D 1.1 + DirectWrite）** 构建的 Windows 11 无框羽化边缘波浪启动器——单 `.exe`、零 WebView2、零 Electron、兼容 WinRust、极致展示桌面壁纸与美学细节。
> 开始任何编码任务前，**必须先阅读本文件与当前里程碑对应的规格文档**，严格遵守以下架构边界与红线。

**视觉与隐私定位**：玻璃质感由青音液态玻璃 2.0 的原生 D3D11 / HLSL 真实折射与 Direct2D / DirectComposition 透明合成实现。抓屏只存在两条独立路径：一是**玻璃折射背景采样**，仅 `crystal` / `balanced` 档在面板展开前抓取触发侧 620 DIP 宽、显示器全高的单帧折射背景，并在展开期间按需零闪烁刷新（`v1.0.1` 起：底层窗口切换/最小化、切换壁纸时，或显式开启 `live_backdrop_refresh = true`（默认关闭 `false`；节拍由 `appearance.live_backdrop_interval_ms` 控制，默认 `850`、夹紧 `150~5000`，`0` 回退 `850`）时，优先通过临时 `WDA_EXCLUDEFROMCAPTURE` 抓屏，不支持时仅事件触发路径回退临时隐藏，并原地复用 GPU 纹理），抓屏仅驻留内存并在面板隐藏时释放，`minimal` 关闭这条折射抓屏路径（即使开启 `live_backdrop_refresh` 也不抓屏）；二是**壁纸主题取色**，由主题设置独立控制（`theme = "auto"` 默认开启，`minimal` 不关闭）。未知或非法玻璃密度必须 fail-closed 回退 `minimal`，全局热键仅在显式 `hotkey_enabled = true` 且键位有效时启用；`v1.1.1` 起青音折射着色器按需延迟编译（`minimal` 档永不触发 `D3DCompile`），隐藏与收起态自动将 SwapChain 缩容至 `1×1` 并释放临时 GPU 资源与 `ScrimOverlay` DIB 后备位图；**`v1.3.0` 起新增运行态自动省电（`appearance.auto_power_saver`，默认 `true`；仅用本地只读 `GetSystemPowerStatus` 判断电池/节能，电池时放慢动态刷新与取色轮询至 `1.5s`，Windows 节能模式开启时临时生效 `minimal` 并暂停动态刷新与动效，退出节能或插电自动恢复，绝不改写用户保存的外观配置），且版本化配置备份导出默认不含最近启动记录 `recent_launches`、导入前留底仅存本机 `%APPDATA%\EdgeWave\backups\`**；**`v1.8.0` 起新增可选内置更新器（`updates.auto_check = false` 默认关闭，默认零后台网络请求；仅手动触发或显式开启后每 24 小时经 Windows 原生 WinHTTP 访问官方 GitHub Releases 4 域名 HTTPS 白名单并执行 ZIP + EXE 双重纯 Rust SHA-256 校验，检查时间戳存于独立 `update_state.txt` 不改写 `config.toml`）**；完整说明以中英文 README 的「隐私与数据 / Privacy and Data」为准。

---

## 一、角色分工与文档导航

本项目采用**与具体模型、供应商和版本无关的角色分工**；不同角色可由不同模型、同一模型的不同会话，或人类工程师承担：
- **架构 / 审查角色**：维护架构边界、视觉模型、数据结构与 Win32/D2D 管线规范，直接读取本地代码审查 `unsafe`、资源生命周期、渲染画质、隐私默认值、交互手感与发布信任链，并给出最小返工指令。
- **编码 / 验证角色**：按锁定规格实现代码、补全单元测试、修复编译错误，并在本地运行测试、静态检查与相关打包验证；不得只在回复中声称通过。
- **未经明确指令，禁止擅自更换技术栈、引入 GUI 框架（如 Tauri / egui / iced / GPUI / Slint）或擅自修改模块分层。**

| 文档 | 权威范围 | 何时必读 |
| :--- | :--- | :--- |
| `docs/01-PRD-AND-UX.md` | 无框羽化美学、去盒化视觉规范、状态机、高斯波浪公式、斜向移出锁定、图标归一化、桌面欣赏态、合规红线 | 编写布局、动效、绘制、交互前 |
| `docs/02-ARCHITECTURE-AND-CONTRACTS.md` | 纯 Rust 极简依赖清单、分层目录、`core/` 纯逻辑模型、线程与消息通道契约、`config.toml` Schema | 新建模块、调整数据结构或配置前 |
| `docs/03-WINDOWS-NATIVE-SPEC.md` | DirectComposition + Direct2D 1.1 + DirectWrite 渲染管线、DPI、Grayscale 抗锯齿、SwapChain 安全 Resize、COM STA 扫描与图标缓存、12 大避坑表 | 编写或调试 `src/platform/` 与 `src/render/` 时 |

---

## 二、不可违背的 10 条工程红线

1. **100% 纯 Rust 原生，零前端/WebView 依赖**：严禁引入 Node.js、Tauri、WebView2、Electron 或任何第三方重型 GUI 框架。全部图形渲染统一走 `windows` crate 的 **Direct3D 11 + DXGI + DirectComposition + Direct2D 1.1 + DirectWrite**；真实折射走 D3D11 / HLSL，纯逻辑与 `unsafe` 的边界不得打破。
2. **绝不触碰系统外壳**：不修改 `HKLM`、不替换 `explorer.exe`、不与 WinRust 争抢任务栏。主交互窗口必须严格设置 `WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE`（绝不混用 `WS_EX_LAYERED`）；底层纯视觉羽化幕由独立窗口 `ScrimOverlay`（`src/render/window/scrim_layer.rs`，`WS_EX_LAYERED | WS_EX_TRANSPARENT`，不带 `WS_EX_NOREDIRECTIONBITMAP`）承担，始终鼠标穿透且不接收交互，不属于主交互窗口，不得误判为违背本红线。
3. **严禁使用全局低级鼠标钩子（`WH_MOUSE_LL`）**：边缘唤醒、自动收起与外部点击检测统一由 `platform/edge_watcher.rs` 的 30Hz `GetCursorPos` 轮询线程通过 `PostMessageW` 驱动，保证零杀软误报、零鼠标卡顿。
4. **纯逻辑与 `unsafe` 彻底物理隔离**：
   - `src/core/` 目录下**禁止出现任何 `unsafe` 代码或 `windows` crate 导入**！波浪物理、斜向移出锁、布局坐标与命中测试、拼音分组、图标视觉归一化、玻璃档位与配置读写全部位于 `core/`，必须可脱离 Windows GUI 直接通过 `cargo test` 完整测试。
   - 全部 `unsafe` Win32/COM/D2D/D3D11 调用严格收口在 `src/platform/` 与 `src/render/` 内。
5. **按需渲染：隐藏停帧 + 30Hz 边缘轮询**：面板收起态（`Collapsed`）必须 `SW_HIDE` 且停止渲染定时器；展开态仅在波浪/入场动画未收敛时以帧循环驱动，所有弹簧/阻尼进入误差阈值（`0.05px`）后**立刻停帧休眠**，禁止后台空转 `Present`。隐藏停帧不等于整进程“静默 0% CPU/GPU”：独立边缘监控线程仍以约 30 Hz 轮询 `GetCursorPos` 并检查全屏/配置状态；实测口径以 README「实测性能」的 `v1.8.1` 权威 CI MSVC 包实测数字为准（`v1.5.0` 起 M6 隐藏冷启动延迟初始化 GPU/DirectWrite/ScrimOverlay，`v1.6.0` 加入 M23 分层休眠，`v1.8.1` 将 SMTC 延迟至首次展开按需启动；隐藏冷启动静置工作集 `28,106,752` B 约 `26.80 MiB`、私有 `6,840,320` B 约 `6.52 MiB`，`12.034 s` CPU 时间增量 `0.000 ms` / `0` tick、实测单核 `0.000%`，1 tick 理论上界 `15.625 ms` / `0.130%`，不得据此宣称绝对 0% CPU/GPU；展开后工作集约 `103.01 MiB`，收起后保留复用图形设备约 `90.46 MiB`）。
6. **GDI / COM / DXGI 资源零泄漏与安全 Resize**：
   - `IShellItemImageFactory::GetImage` 返回的 `HBITMAP` 必须立即用 RAII `HBitmapGuard` 包装并在 `Drop` 时 `DeleteObject`。
   - 调用 `IDXGISwapChain::ResizeBuffers` 前**必须**先 `d2d_ctx.SetTarget(None)` 并释放旧目标 `ID2D1Bitmap1`。
   - 后台扫描与图标提取必须运行在独立 **STA COM 线程**（`COINIT_APARTMENTTHREADED`），禁止阻塞主 UI 渲染线程。
7. **透明合成画质铁律**：
   - 启动入口 `main()` 第一行必须启用 `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`。
   - 透明 DirectComposition 表面文字抗锯齿**必须**使用 `D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE`（严禁 ClearType 防止彩边）。
   - 上传 PNG 图标至 `ID2D1Bitmap` 前**必须**完成 Premultiplied Alpha 预乘且通道顺序为 BGRA。
8. **中英双语与合规原创**：界面文案、右键菜单、托盘菜单通过 `src/core/i18n.rs` 集中托管简体中文与英文（默认跟随系统界面语言），内部诊断日志保持中文；软件索引继续兼容英文首字母与汉字拼音首字母。对外名称统一为 **EdgeWave**，严禁在代码、注释、文案或资源中出现任何抄袭/冒用其他启动器商标或复用第三方素材的行为。
9. **失败优雅降级，绝不静默崩溃**：单个 `.lnk` 损坏、某个图标提取失败、配置目录缺失、甚至显卡重置（`D2DERR_RECREATE_TARGET`）都必须安全跳过或自动重建，并记录日志到 `%LOCALAPPDATA%\EdgeWave\logs\edgewave.log`，绝不允许 `unwrap()` 击穿主循环。
10. **严格按任务边界单步推进**：一次只做当前明确授权的里程碑或修复范围，禁止顺手夹带未批准的功能、重构或格式化。每项改动必须运行对应验收命令，再把结果交给审查角色复核放行。

---

## 三、代码体量与风格约束

- **文件体量：500 行软上限，入口与历史大文件例外。** 新增或重构的生产代码模块以 **500 行**为软上限，优先按职责拆成内聚子模块；超过时须在评审中说明原因。以下情况可超过：只保留公共类型、模块接线与薄编排的入口/公共门面（如 `src/main.rs`、`src/render/window.rs`、`src/app.rs`、`src/core/config.rs`），独立测试模块（如 `src/core/config/tests.rs`，只放测试、不承载生产逻辑），以及明确豁免的例外。`v1.4.0`（G2-A / G2-B）已将 `src/core/config/ops.rs`、`src/render/painter/top_bar_painter.rs`、`src/platform/worker.rs`、`src/platform/fullscreen.rs`、`src/platform/app_scanner.rs`、`src/platform/edge_watcher.rs`、`src/render/window/scrim_layer.rs`、`src/core/icon_normalize.rs` 与 `src/core/config/schema.rs` 全部零行为变化拆回 500 行以内；运行时 `src/` 非测试生产文件已全部 `<= 500` 行（原明确豁免的 `src/core/qyin_glass.rs` 在 `ea0c596` 外提测试后已降至 462 行）；根目录构建脚本 `build.rs`（502 行）另行保留。入口文件不得借例外回填已拆出的实现，历史大文件只做局部修改。
- **局部修改优先，不整文件重写。** V1.1-A/B/C 后，`src/render/painter.rs` 约 200 行、`src/render/window.rs` 约 180 行、`src/app.rs` 约 85 行、`src/core/config.rs` 约 240 行；具体实现位于 `src/render/painter/`、`src/render/window/`（含独立底层羽化幕 `src/render/window/scrim_layer.rs` 的 `ScrimOverlay` 与按需刷新子模块 `src/render/window/backdrop_refresh.rs`）、`src/app/`、`src/core/config/`（含文件夹操作子模块 `src/core/config/folders.rs`）子模块，玻璃渲染位于 `src/render/glass/`；B1–B3 新增/拆出的职责子模块还包括 `src/core/i18n.rs`、`src/core/recent_launches.rs`、`src/platform/tray_zone.rs`；`v1.1.1`（A4）新增子模块还包括 `src/core/text_edit.rs`、`src/platform/ime.rs`、`src/render/painter/editor_field_painter.rs`、`src/render/window/text_input.rs`；`v1.2.0`（C1–C4）新增/拆出的职责子模块还包括 `src/platform/tray/{commands,icon,menu,tests}.rs`、`src/render/window/msg_handlers/{pointer,keyboard,system}.rs`、`src/core/toast.rs`、`src/render/painter/toast_painter.rs`、`src/render/window/context_actions.rs`、`src/render/window/tray_actions.rs`；`v1.2.1`（D1–D5）新增/拆出的职责子模块还包括 `src/core/micro_ui.rs`（含 `micro_ui/tests.rs`）、`src/app/micro_ui.rs`、`src/app/group_picker.rs`、`src/render/painter/micro_ui_painter.rs`、`src/render/window/group_picker.rs`，以及 D3 拆瘦后的 `src/core/i18n/{tests}.rs`、`src/app/pointer/{tests}.rs`、`src/core/context_menu/{builder,tests}.rs`、`src/core/layout/{ambient,hit,popover,tests}.rs`、`src/platform/wallpaper/{bounded,dynamic,tests}.rs` 子模块——上述历史大文件（`i18n.rs`、`pointer.rs`、`context_menu.rs`、`layout.rs`、`wallpaper.rs`）均已落回 500 行软上限以内。`v1.3.0`（E1–E6）新增子模块包括 `src/core/{edge_guard,search_match,folder_search,quick_actions,ambient_clock,drag_reorder,power_mode,config_backup}`、`src/core/config/{defaults,aliases,icon_overrides,reorder}`、`src/platform/{power,backup_dialogs}`、`src/app/{drag_reorder,power_mode}`、`src/render/window/{alias_editor,quick_actions,icon_actions,drag_reorder,power_mode,backup_actions}`；`v1.4.0`（F1–F4、G1–G2）新增与拆出子模块包括 `src/core/settings_ui/{state,activate,compare,layout,pages,geometry,theme,texts,tests}.rs`、`src/core/window_switch.rs`、`src/core/config/{validate.rs,ops/live_backdrop.rs}`、`src/core/icon_normalize/{glass_plate,pixel_ops,png_io,tests}.rs`、`src/platform/{window_switch.rs,edge_watcher/*,app_scanner/sources.rs,fullscreen/*,worker/tests.rs}`、`src/render/settings_window/{surface,text,painter,wnd_proc,metrics,tests}.rs`、`src/render/window/{settings_actions.rs,scrim_layer/*}`、`src/render/painter/top_bar_painter/search_button.rs`；`v1.4.1`（V1–V3）拆出纯逻辑壁纸取色子模块 `src/core/theme_luminance/{oklch,hysteresis,tests}.rs`（运行时非测试生产文件仍全部 `<= 500` 行，除明确豁免的 `qyin_glass.rs`）；`v1.5.0`（M1–M18）新增与拆出子模块包括 `src/core/{drop_import,search_highlight,smooth_motion,popover_nav,paths,workspace_launch,popover_meta,popover_filter,shortcut_help}.rs`、`src/core/config/custom_apps.rs`、`src/core/layout/insets.rs`、`src/core/settings_ui/pages/content_page.rs`、`src/app/{motion,popover_nav,popover_filter,shortcut_help,pointer/middle_click}.rs`、`src/render/painter/{search_highlight_painter,popover_header,popover_filter_painter,shortcut_help_painter,top_bar_painter/pin_button}.rs`、`src/render/window/{drop_files,graphics_init,workspace_launch,custom_app_editor}.rs`（运行时非测试生产文件除明确豁免的 `qyin_glass.rs` 外仍全部 `<= 500` 行）。对既有大文件与已拆分入口均只改当前任务必要的最小 hunk，禁止以“拆分为名”顺手重排、重命名或重写整个文件，也禁止借局部修复翻新整文件换行符或格式；新增功能优先落在职责单一的新小模块中。
- **v1.6.0（M19–M23、0f829cf、d07e1c0）新增与拆出子模块**：包括 `src/core/{clipboard_hdrop,custom_target,gpu_lifecycle,theme_transition}.rs`、`src/core/theme_luminance/per_monitor.rs`、`src/platform/session_watch.rs`、`src/platform/wallpaper/desktop_com.rs`、`src/platform/launcher/{clipboard,shell,uri}.rs`、`src/platform/app_scanner/{desktop,scan}.rs`、`src/app/search_state/search_ops.rs`、`src/core/config/ops/{appearance_ops,favorites_ops}.rs`、`src/core/config_backup/paths.rs`、`src/core/context_menu/builder/{app_items,common,folder_items}.rs`、`src/core/i18n/lang_methods.rs`、`src/core/settings_ui/state/ids.rs`、`src/render/glass/d3d_helpers.rs`、`src/render/painter/icons/uri_placeholder.rs`、`src/render/window/graphics_init/hibernation.rs`、`src/render/window/ambient_theme/ambient_mode.rs`、`src/render/window/backdrop_refresh/decision.rs`、`src/render/window/panel_lifecycle/init.rs`、`src/render/window/context_actions/{dispatch,group_ops}.rs`、`src/render/window/host_actions/panel_ops.rs`、`src/render/window/msg_handlers/keyboard/{editor_modes,navigation}.rs`、`src/render/window/settings_actions/{effects,lifecycle}.rs`、`src/render/window/text_input/popover_filter.rs`，以及新增单测 `src/render/painter/glass_lenses_tests.rs` 等（运行时非测试生产文件仍全部 `<= 500` 行且纯 LF，除明确豁免的 `qyin_glass.rs` 外）。
- **v1.6.1（8aa581c、6fb5c68）新增模块与设置窗表面切换**：新增 `src/app/context_menu.rs`（含 `src/app/context_menu/tests.rs`）、`src/core/context_menu/scroll_tests.rs`、`src/render/window/msg_handlers/keyboard/context_menu.rs`，并将原生设置窗表面切换为纯软件 `ID2D1DCRenderTarget` + 32bpp `DIBSection` 离屏双缓冲（运行时非测试生产文件除明确豁免的 `qyin_glass.rs` 外仍全部 `<= 500` 行、纯 LF）。
- **v1.6.2（23a231f..4f5010a 共 6 笔纯修复）**：拆出 `src/core/wave_physics/tests.rs` 并完成 6 批纯 Bug 修复提交（`23a231f`、`d42d0d8`、`a5c6dd5`、`98aed36`、`7ad5473`、`4f5010a`），运行时非测试生产文件除明确豁免的 `qyin_glass.rs` 外均 `<= 500` 行、纯 LF。
- **v1.7.0（551855a、ea0c596、6aadb60、0b95824、0c64954、81700c0）新增与拆出模块**：新增 `src/core/{music,spectrum,spring}.rs`、`src/core/layout/music.rs`、`src/core/settings_ui/pages/appearance_page.rs`、`src/platform/{smtc/*,audio_loopback/*}`、`src/render/painter/music_painter/*`、`src/render/window/music_lifecycle.rs`，并拆出 `src/core/smooth_motion/tests.rs`（`ea0c596` 同时将 `qyin_glass` 等 9 个大文件的内联测试模块外提至同级 `tests.rs`）。全仓 `src/` 非测试生产文件均 `<= 500` 行（`qyin_glass.rs` 为 462 行），本次新增/修改文件纯 LF（历史文件 `src/core/icon_normalize.rs` 仍为 CRLF），`src/core/` 零 `unsafe` 与 `windows::` 导入。
- **v1.7.1（d34f3dd）新增与拆出模块**：新增 `src/platform/wallpaper/live_strip.rs`、`src/platform/wallpaper/live_strip/gdi_cache.rs`、`src/render/window/backdrop_refresh/live.rs`（将 `dynamic.rs` 与 `backdrop_refresh.rs` 分别压回 363 / 357 行），完成动态壁纸实时折射停刷/误杀/抢锁修复、GDI 复用与 `200 ms` 极速档；全仓 `src/` 非测试生产文件均 `<= 500` 行，本次新增/修改文件纯 LF，`src/core/` 零 `unsafe` 与 `windows::` 导入。
- **v1.8.0（810c8ef）新增与拆出模块**：新增 `src/core/updater.rs`、`src/core/updater/{sha256,tests}.rs`、`src/core/settings_ui/texts/updates.rs`、`src/platform/updater.rs`、`src/platform/updater/{job,winhttp,apply,tests}.rs`、`src/platform/updater/winhttp/support.rs`、`src/platform/updater/apply/stage.rs`、`src/render/window/updater_actions.rs`（仅 `windows = "0.58"` 追加 `Win32_Networking_WinHttp`，直接依赖严格维持 5 个不变）。全仓 `src/` 非测试生产文件均 `<= 500` 行，本次新增/修改文件纯 LF，`src/core/` 零 `unsafe` 与 `windows::` 导入。
- **v1.8.1（cb92c6b）新增子模块**：新增 `src/core/theme_luminance/log_gate.rs`（动态壁纸实时折射窄条主题日志每屏 10 s 冷却决策，零 `unsafe` / 零 `windows::` 导入）与 `src/platform/wallpaper/live_strip/bgra_pool.rs`（`live_strip` 双槽 BGRA 帧缓冲回收池与卸载语义，零 `unsafe` / 零 `windows::` 导入）。直接依赖严格维持 5 个不变，features 原样不动。
- **v1.8.2（d788d11）修复**：在 `src/platform/app_scanner/desktop.rs` 新增 `clean_launch_display_name` 并统一接入桌面、开始菜单、自定义项与文件选择器展示名清理，修复资源管理器开启「显示文件扩展名」时展示 `.exe` / `.lnk` / `.url` 后缀的问题；无新增文件，直接依赖与 features 原样不动。
- **格式约束尊重历史现状**：仓库存在已知历史 `rustfmt` 漂移，格式化另行决策；局部修复只处理自己改动的必要区域，不顺手全仓格式化。
- **控制依赖数量**：`Cargo.toml` 保持极致精简（直接依赖仅 `serde`、`toml`、`pinyin`、`png`、`windows` 五个 crate），未经架构审查角色批准不得私自新增依赖；传递依赖清单以 `Cargo.lock` 与 `THIRD-PARTY-NOTICES.txt` 为准。
- **不猜 API 签名**：写 `windows` crate 调用时若不确定 0.58.x 具体参数类型（如 `Option` / `PCWSTR` / `BOOL`），以本地 `cargo check` 编译器反馈为准小步验证，禁止盲写大段未编译代码。

---

## 四、角色协作标准循环

1. **派工（架构 / 审查角色 → 编码 / 验证角色）**：交付当前任务的范围、禁止事项、验收标准与对应规格文档；角色不绑定任何具体模型型号或供应商。
2. **实现与自检（编码 / 验证角色）**：按规格做最小改动，本地运行相关测试、静态检查与验证命令，并如实报告结果与未验证项。
3. **审查（架构 / 审查角色）**：直接读取本地代码与验证证据，审计 `unsafe`、资源生命周期、隐私默认值、渲染画质、交互手感与发布产物，必要时产出最小返工指令。
4. **验收与锁版**：仅在明确授权的提交范围内 `git commit`；未经明确指令不推送、不发布 Release、不打新 tag。
