# 02 — 纯 Rust 原生架构、模块边界与数据契约

> 本文档锁定 **100% 纯 Rust（无 Node / 无 WebView / 无第三方 GUI 框架）** 的极简架构、目录结构、线程通信模型与配置 Schema。DeepSeek 在编写任何文件前必须核对本契约。

---

## 一、极简依赖锁定（`Cargo.toml`）

整套工程直接依赖 **5 个 crate**（`serde`、`toml`、`pinyin`、`png`、`windows`；`Cargo.lock` 锁定图中含传递、平台与构建依赖共 45 个第三方包，见 `THIRD-PARTY-NOTICES.txt`），编译快、零前端构建链。Release 单 `.exe` 权威实测约 **3.42 MiB**（`v1.7.1` 正式包 `3,584,512` 字节；`v1.7.0` 正式包 `3,561,472` 字节）；得益于 `v1.5.0` M6 隐藏冷启动延迟初始化 GPU / DirectWrite / ScrimOverlay 与 `v1.6.0` M23 分层休眠，`v1.7.0` 完整 R3 实测隐藏冷启动静置工作集约 **39.74 MiB**（`41,668,608 B`，私有约 **9.36 MiB**、`9,809,920 B`，较 `v1.4.0` 的 `62.11 / 59.99 MiB` 分别下降约 `36.02%` / `84.41%`），`12.000 s` CPU 时间增量 `0.000 ms`（0 个 15.625 ms 记账 tick，实测单核 `0.000%`，理论 1 tick 上界 `15.625 ms` / `0.130%`，不等同于绝对 0% CPU/GPU），首次展开按需初始化图形管线约 `299.2–316.6 ms`、展开后工作集约 `114.50 MiB`（`v1.7.1` 隔离峰值隐藏 `39.89 MiB` / 展开 `111.33 MiB`），以 README「实测性能」为准：

```toml
[package]
name = "edgewave"
version = "1.8.0"
edition = "2021"

[dependencies]
serde = { version = "1", features = ["derive"] }
toml = "0.8"
pinyin = "0.11"
png = "0.17"

[target.'cfg(windows)'.dependencies]
windows = { version = "0.58", features = [
    "Win32_Foundation",
    "Win32_System_Com",
    "Win32_System_LibraryLoader",
    "Win32_System_Registry",
    "Win32_System_Threading",
    "Win32_UI_Shell",
    "Win32_UI_Shell_Common",
    "Win32_UI_Shell_PropertiesSystem",
    "Win32_UI_WindowsAndMessaging",
    "Win32_UI_Input_Ime",
    "Win32_UI_Input_KeyboardAndMouse",
    "Win32_UI_HiDpi",
    "Win32_Graphics_Gdi",
    "Win32_Graphics_Dwm",
    "Win32_Graphics_Dxgi",
    "Win32_Graphics_Dxgi_Common",
    "Win32_Graphics_Direct3D",
    "Win32_Graphics_Direct3D11",
    "Win32_Graphics_Direct2D",
    "Win32_Graphics_Direct2D_Common",
    "Win32_Graphics_DirectWrite",
    "Win32_Graphics_DirectComposition",
] }

[profile.release]
lto = true
codegen-units = 1
opt-level = "s"
strip = true
```

*(注：配置文件热重载直接用 `std::fs::metadata` 定时比对 `mtime` 实现，系统托盘直接用 `Shell_NotifyIconW` 实现，日志直接用轻量文件追加写入 `core/logger.rs` 实现——零多余 crate 风险，DeepSeek 不易踩依赖版本坑。)*

---

## 二、仓库目录结构（严格三层物理隔离）

```text
edgewave/
├── AGENTS.md                        # 角色分工、工程红线与协作流程
├── CHANGELOG.md                     # 更新日志（Keep a Changelog）
├── README.md                        # 中文公开说明
├── README.en.md                     # 英文公开说明
├── LICENSE                          # MIT 许可证
├── THIRD-PARTY-NOTICES.txt          # 第三方许可声明
├── build.rs                         # 从 Cargo.toml 版本派生并嵌入图标与 Windows 版本资源
├── assets/                          # 图标与由 build.rs 填充的 .rc 模板
├── packaging/                       # C5：外部包管理器清单模板（v1.8.0 起内置更新器在包管理器目录自动降级）
│   ├── README.md
│   ├── scoop/edgewave.json.template
│   └── winget/brokenstring777.EdgeWave.{yaml,installer.yaml,locale.en-US.yaml,locale.zh-CN.yaml}.template
├── .github/workflows/               # CI 与仅上传 artifact 的发版构建
│   ├── ci.yml
│   └── release-build.yml
├── scripts/
│   ├── build-release.ps1            # 先校验后压缩的本地路径脱敏打包脚本
│   └── validate-manifests.ps1       # C5：Scoop/WinGet 模板渲染与权威校验和/脱敏校验（PS 5.1/7+）
├── docs/                            # 架构与技术规范文档
│   ├── 01-PRD-AND-UX.md
│   ├── 02-ARCHITECTURE-AND-CONTRACTS.md
│   ├── 03-WINDOWS-NATIVE-SPEC.md
│   └── screenshots/                 # 实机展示图
├── Cargo.toml
├── Cargo.lock
└── src/
    ├── main.rs                      # #![windows_subsystem = "windows"]、DPI 初始化、装配启动
    ├── app.rs                       # 主 UI 状态协调器（连接 core、platform、render）
    ├── app/                         # drag_reorder / folders / group_picker / keyboard / micro_ui / motion / pointer / popover_filter / popover_nav / power_mode / search_state / shortcut_help / state_lifecycle / view_layout
    ├── app/pointer/middle_click.rs  # M7：中键强制新开实例判定
    ├── app/search_state/search_ops.rs # M19/M20：搜索态操作拆出子模块
    ├── app/context_menu.rs          # v1.6.1：自绘右键菜单工作区夹紧滚动与键盘导航宿主状态（含 context_menu/tests.rs）
    │
    ├── core/                        # 【纯 Rust，零 unsafe，零 windows 导入，100% cargo test】
    │   ├── mod.rs
    │   ├── model.rs                 # AppEntry / FolderSpec / FolderItem / LauncherSnapshot / Rect
    │   ├── app_dedup.rs             # 桌面、开始菜单、UWP 与自定义项的来源优先级去重
    │   ├── config.rs                # config.toml 读写门面、环境变量展开、默认配置生成、安全写回
    │   ├── config/defaults.rs       # E3：默认 config.toml 文本模板（含 v1.3.0 新增字段）
    │   ├── config/aliases.rs        # E2：overrides.<name>.aliases 自定义搜索别名读写
    │   ├── config/schema.rs         # AppConfig/AppearanceConfig 等结构、默认值与未知键检测
    │   ├── config/validate.rs       # G1：从 schema.rs 拆出的键名白名单校验与无效字段值告警
    │   ├── config/ops.rs            # 配置操作与 live_backdrop_interval_ms 夹紧/预设（C4）
    │   ├── config/ops/live_backdrop.rs # G2-A：从 ops.rs 拆出的动态壁纸跟随节拍夹紧/预设纯逻辑
    │   ├── config/ops/{appearance_ops,favorites_ops}.rs # M19/M20：配置操作拆出的外观/收藏子模块
    │   ├── config/icon_overrides.rs # E3：overrides.<name>.custom_icon 校验与路径展开
    │   ├── config/reorder.rs        # E4：常用/文件夹/虚拟分组原位轻量排序写回
    │   ├── config/folders.rs        # 文件夹与 app_group 虚拟分组增删改（C3）
    │   ├── config/custom_apps.rs    # M13：自定义快捷方式精确索引定位与参数 / 工作目录编辑（M12 扩展位于 schema.rs）
    │   ├── config/tests.rs          # 配置纯逻辑单测
    │   ├── config_backup.rs         # E6：ConfigBackupEnvelope、差异预览与失效路径检查
    │   ├── config_backup/{messages,txn}.rs  # 双语对话框文案与原子写/留底/回滚事务
    │   ├── config_backup/paths.rs   # M20：备份路径展开与失效路径展示拆出子模块
    │   ├── clipboard_hdrop.rs       # M19：CF_HDROP 20 字节 DROPFILES UTF-16LE 纯编码与路径校验
    │   ├── custom_target.rs         # M20：自定义快捷方式白名单 URI 分类与日志脱敏
    │   ├── gpu_lifecycle.rs         # M23：隐藏态分层 GPU 休眠与设备丢失自愈退避熔断纯逻辑
    │   ├── theme_transition.rs      # M22：420 ms OKLab 主题过渡纯状态机
    │   ├── context_menu.rs          # C3：右键菜单模型门面（含 app_group 菜单项裁剪）
    │   ├── context_menu/builder.rs  # D3-A：右键菜单条目构建与动作裁剪实现
    │   ├── context_menu/builder/{app_items,common,folder_items}.rs # M19/M20：右键菜单构建拆出子模块
    │   ├── context_menu/tests.rs    # 右键菜单纯逻辑单测
    │   ├── context_menu/scroll_tests.rs # v1.6.1：右键菜单工作区夹紧、滚动与 DIP 裁剪纯逻辑单测
    │   ├── drag_reorder.rs          # E4：有限拖拽排序纯状态机（8 DIP 死区/插入指示线/取消）
    │   ├── drop_import.rs           # M4：纯 Win32 WM_DROPFILES 拖放导入纯逻辑（64 项上限/去重）
    │   ├── edge_guard.rs            # E1：触发区范围预设与松手短缓冲纯逻辑
    │   ├── folder_reader.rs         # 目录读取与 app_group 解析；effective_popover_max_items（C2）
    │   ├── folder_search.rs         # E2：自定义文件夹与虚拟分组搜索命中纯逻辑
    │   ├── i18n.rs                  # 中英双语文案（含 Toast / 托盘 / 右键）
    │   ├── i18n/tests.rs            # D3-A：文案与单复数/一致性单测
    │   ├── i18n/lang_methods.rs     # M19/M20：UiLang 动态文案方法拆出子模块
    │   ├── logger.rs                # 轻量线程安全文件日志（%LOCALAPPDATA%\EdgeWave\logs\）
    │   ├── paths.rs                 # M12：便携模式 portable.flag -> ./data 路径单一真源
    │   ├── micro_ui.rs              # D1：滑动字母气泡与主列表滚动指示条纯状态逻辑
    │   ├── micro_ui/tests.rs        # micro_ui 纯逻辑单测
    │   ├── ambient_clock.rs         # E3：空桌面 12/24 小时制与纯时钟档纯逻辑
    │   ├── power_mode.rs            # E5：电池/节能运行态降级判定与恢复纯逻辑
    │   ├── quick_actions.rs         # E2：键盘快操动作映射纯逻辑
    │   ├── pinyin_index.rs          # 中英文首字母归类、多音字表、A–Z 分组、拼音过滤
    │   ├── popover_filter.rs        # M16：弹出层原地即时快筛纯逻辑（IME 兼容）
    │   ├── popover_meta.rs          # M13：弹出层底部悬停文件详情微条数据
    │   ├── popover_nav.rs           # M10：真实目录子目录钻取返回栈（异步 request_id 防串台位于 app/popover_nav.rs）
    │   ├── icon_normalize.rs        # 图标光学归一化（幽灵Alpha修复、裁边、方底圆角、居中缩放、软影）
    │   ├── icon_normalize/{glass_plate,pixel_ops,png_io,tests}.rs # G2-B：玻璃底座、像素操作、PNG 读写与单测
    │   ├── settings_ui.rs           # F1–F4：原生 3 页设置面板纯逻辑门面
    │   ├── settings_ui/state.rs     # F1：草稿 / 显式预览 / 取消还原 / 保存四态状态机
    │   ├── settings_ui/state/ids.rs # M19/M20：设置面板控件 ID 拆出子模块
    │   ├── settings_ui/activate.rs  # F1：控件点击与键盘激活分派
    │   ├── settings_ui/compare.rs   # F1：配置全字段对比、可预览视觉差异与滚动夹紧
    │   ├── settings_ui/layout.rs    # F2：控件清单、DIP 排版几何、命中测试与键盘导航
    │   ├── settings_ui/pages.rs     # F2：导航、底栏与 3 页卡片构建器
    │   ├── settings_ui/pages/content_page.rs # M5/M12/M13/M15：第 2 页闭环控件与动作（第 3 页位于 pages.rs）
    │   ├── settings_ui/geometry.rs  # F2：矩形交集、滚动条、命中与焦点顺序辅助
    │   ├── settings_ui/theme.rs     # F2：浅 / 深两套高对比纯色 Token 与排版尺寸
    │   ├── settings_ui/texts.rs     # F2：设置面板中英双语独立文案表
    │   ├── settings_ui/tests.rs     # 设置面板纯逻辑单测
    │   ├── window_switch.rs         # G1：已运行切回窗口的路径规范化与资格判定纯逻辑
    │   ├── qyin_glass.rs            # 青音玻璃 2.0 纯逻辑：密度/反光档位、抓屏开关、动效与弹簧状态
    │   ├── recent_launches.rs       # 最近启动哈希加权
    │   ├── search.rs                # 全局热键解析与拼音/关键词实时搜索
    │   ├── search_match.rs          # E2：搜索匹配与合并选区贯通纯逻辑
    │   ├── search_highlight.rs      # M11：统一拼音 / UTF-16 分段高亮纯逻辑
    │   ├── shortcut_help.rs         # M18：F1/? 快捷键速查浮层数据模型
    │   ├── smooth_motion.rs         # M9：惯性阻尼平滑滚动与 0.05px 停帧收敛
    │   ├── text_edit.rs             # 顶部胶囊单行光标编辑纯逻辑
    │   ├── theme_luminance.rs       # 壁纸亮度与主题色采样、迟滞阈值、UWP 过滤（v1.4.1 V1–V3 拆出子模块）
    │   ├── theme_luminance/{oklch,hysteresis,tests}.rs # v1.4.1（V1–V3）：纯 Rust OKLab/OKLCH 调色、色相迟滞/黑帧保底状态机与单测
    │   ├── theme_luminance/per_monitor.rs # M21：多屏壁纸矩形匹配、跨屏/虚拟桌面裁剪、COLORREF 与按屏迟滞缓存
    │   ├── theme_luminance/per_monitor_tests.rs # M21：多屏取色纯逻辑单测
    │   ├── toast.rs                 # C2：轻量 Toast 状态机（FadeIn/Holding/FadeOut）与定位
    │   ├── wave_physics.rs          # 高斯波浪状态机、帧率无关指数阻尼、斜向移出安全通道锁
    │   ├── wave_physics/tests.rs   # v1.6.2：波浪物理斜向锁定、阻尼与拖轨时间窗纯逻辑单测
    │   ├── workspace_launch.rs      # M8：120ms 错峰场景工作区齐发状态机（上限 12 项）
    │   ├── layout.rs                # 纯数学布局计算（左右镜像、垂直锚定、命中测试、弹出层滚动视口）
    │   ├── layout/insets.rs         # M7/M14：安全区工作区避让与空态布局（已适配 Cozy/Compact 动态行高）
    │   ├── layout/ambient.rs        # D3-A：引导卡与壁纸欣赏态布局子模块（OnboardingLayout / AmbientLayout）
    │   ├── layout/hit.rs            # D3-A：命中测试子模块
    │   ├── layout/popover.rs        # D3-A + D5：弹出层视口裁切与滚动到底部夹紧
    │   └── layout/tests.rs          # 布局纯逻辑单测
    │
    ├── platform/                    # 【Win32 / COM 系统层，隔离 unsafe】
    │   ├── mod.rs
    │   ├── monitor.rs               # EnumDisplayMonitors 多屏物理坐标、DPI 与外边缘拓扑
    │   ├── fullscreen.rs            # SHQueryUserNotificationState + 全屏窗口/黑名单检测 + 桌面露出检测
    │   ├── fullscreen/backdrop_scene.rs # G2-A：面板后方窗口 Z 序与几何指纹防抖跟踪
    │   ├── fullscreen/tests.rs      # G2-A：全屏 / 背景场景纯逻辑单测
    │   ├── edge_watcher.rs          # 30 Hz GetCursorPos 后台线程（唤醒/自动收起/外部点击/配置热重载）
    │   ├── edge_watcher/watcher_loop.rs # G2-B：从 edge_watcher.rs 拆出的边缘监控循环
    │   ├── edge_watcher/tests.rs    # G2-B：边缘监控纯逻辑单测
    │   ├── desktop_watcher.rs       # 桌面目录变更通知监听，向重置扫描队列投递事件
    │   ├── session_watch.rs         # M23：LoadLibraryExW(System32) 动态会话锁屏监听（零新依赖）
    │   ├── app_scanner.rs           # 开始菜单 .lnk 扫描 + shell:AppsFolder UWP 扫描（支持取消）
    │   ├── app_scanner/sources.rs   # G2-A：桌面 / 开始菜单 / 商店应用来源采集
    │   ├── app_scanner/{desktop,scan}.rs # M19/M20/M21：桌面/开始菜单扫描拆出子模块
    │   ├── backup_dialogs.rs        # E6：配置导出/导入/失效路径重定位原生文件对话框
    │   ├── icon_cache.rs            # IShellItemImageFactory 图标提取、归一化与 PNG 缓存
    │   ├── power.rs                 # E5：本地只读 GetSystemPowerStatus 电池/节能状态探测
    │   ├── worker.rs                # 后台 STA 工作线程、有界合并队列、WorkerSync.shutdown 协作取消（C1）
    │   ├── worker/tests.rs          # G2-A：STA 工作线程相关纯逻辑单测
    │   ├── window_switch.rs         # G1：按 Z 序查找匹配 exe 路径的正常窗口并安全切回前台
    │   ├── launcher.rs              # ShellExecuteW 启动 / 管理员运行 / 资源管理器定位 / UWP 激活
    │   ├── launcher/{clipboard,shell,uri}.rs # M19/M20/0f829cf：CF_HDROP 剪贴板、显式 folder 壳类与白名单 URI 直达
    │   ├── shell_menu.rs            # IContextMenu 系统右键菜单桥接与命令分发
    │   ├── tray.rs                  # C1 拆瘦后的薄门面（托盘图标/菜单/动作接线）
    │   ├── tray/commands.rs         # 托盘命令 ID 与 TrayAction 映射
    │   ├── tray/icon.rs             # Shell_NotifyIconW 图标与提示
    │   ├── tray/menu.rs             # D2：3 层白话托盘菜单 TrackPopupMenuEx 构建
    │   ├── tray/tests.rs            # 托盘菜单纯逻辑单测
    │   ├── tray_zone.rs             # 任务栏托盘区判定
    │   ├── ime.rs                   # Win32 IMM32 组合窗/候选窗定位
    │   ├── lang.rs                  # 系统界面语言探测
    │   ├── wallpaper.rs             # 壁纸明暗/主题色采样门面
    │   ├── wallpaper/bounded.rs     # D3-B：有界抓帧熔断门 run_bounded_with_cancel
    │   ├── wallpaper/dynamic.rs     # D3-B：动态壁纸宿主探测与抓帧
    │   ├── wallpaper/desktop_com.rs # M21：IDesktopWallpaper 按屏静态/幻灯片/纯色/DWPOS_SPAN 采样
    │   ├── wallpaper/tests.rs       # 壁纸子模块单测
    │   └── autostart.rs             # HKCU\...\Run 开机自启读写
    │
    └── render/                      # 【GPU 图形渲染层，隔离 D3D11/Direct2D/DirectWrite/DirectComposition】
        ├── mod.rs
        ├── dcomp_device.rs          # D3D11 + DXGI SwapChain + DirectComposition + D2D1 DeviceContext
        ├── glass_renderer.rs        # 青音玻璃 2.0 原生 D3D11/HLSL 真实折射、抓屏纹理生命周期
        ├── glass/                   # mod / capture / pipeline / shaders（按需延迟编译）
        ├── glass/d3d_helpers.rs     # M22：着色器编译与常量缓冲辅助（双底图交叉淡入位于 capture.rs / pipeline.rs）
        ├── text_cache.rs            # DirectWrite Factory + 预创建 TextFormat（Grayscale）
        ├── bitmap_cache.rs          # PNG 解码 -> 预乘 BGRA -> ID2D1Bitmap GPU 缓存（自动重建）
        ├── palette.rs               # 深色/浅色无框羽化色板与阴影颜色定义（含 scroll_thumb）
        ├── painter.rs               # 绘制器薄门面
        ├── painter/micro_ui_painter.rs # D1：滑动字母气泡与滚动指示条绘制
        ├── painter/toast_painter.rs # C2：列表底部玻璃轻量 Toast 绘制
        ├── painter/top_bar_painter/search_button.rs # G2-A：从 top_bar_painter.rs 拆出的搜索按钮绘制
        ├── painter/top_bar_painter/pin_button.rs # M7：临时钉住面板按钮绘制
        ├── painter/popover_header.rs # M8/M10/M13/M16：弹出层顶栏返回、快筛、排序、打开、齐发与管理按钮绘制
        ├── painter/popover_filter_painter.rs # M16：弹出层原地快筛绘制
        ├── painter/search_highlight_painter.rs # M11：分段高亮着色绘制
        ├── painter/shortcut_help_painter.rs # M18：原生速查浮层绘制
        ├── painter/icons/uri_placeholder.rs # M20：白名单 URI 占位图标
        ├── painter/glass_lenses_tests.rs # d07e1c0：液态玻璃透镜水珠单测
        ├── painter/…                # ambient/context_menu/editor_field/glass_lenses/helpers/icons/list/onboarding/popover/rail/surfaces/top_bar
        ├── window.rs                # Win32 无焦点置顶窗口创建与消息分发薄门面
        ├── window/settings_actions.rs # F3/F4：设置面板生命周期、预览/取消/保存与 8 项宿主联动动作闭环
        ├── window/settings_actions/{effects,lifecycle}.rs # M19/M20：设置面板副作用与生命周期拆出子模块
        ├── window/scrim_layer/*     # G2-B：scrim_layer 拆出的 {region,tests,micro_ui_tests}.rs（羽化幕区域计算与单测）
        ├── window/drop_files.rs     # M4：纯 Win32 WM_DROPFILES 消息接线（零 OLE COM）
        ├── window/graphics_init.rs  # M6：首次展开/欣赏态延迟初始化 DComp/DirectWrite/ScrimOverlay
        ├── window/graphics_init/hibernation.rs # M23：三层显存休眠、锁屏/挂起卸载与设备丢失自愈
        ├── window/ambient_theme/ambient_mode.rs # 欣赏态时钟文本与窗口显隐逻辑拆出
        ├── window/backdrop_refresh/decision.rs # HiddenCaptureAction / RefreshBackdropAction 刷新决策枚举拆出
        ├── window/panel_lifecycle/init.rs # 宿主状态字段初始化拆出
        ├── window/host_actions/panel_ops.rs # M19/M20：面板宿主操作拆出
        ├── window/msg_handlers/keyboard/{editor_modes,navigation}.rs # M19/M20：键盘编辑模式与导航拆出
        ├── window/msg_handlers/keyboard/context_menu.rs # v1.6.1：右键菜单键盘导航与 Shift+F10 / Apps 唤起拆出
        ├── window/text_input/popover_filter.rs # M19：弹出层快筛输入与 Ctrl+C 冲突保护拆出
        ├── window/workspace_launch.rs # M8：120ms 错峰齐发定时器接线
        ├── window/custom_app_editor.rs # M12/M13：自定义快捷方式参数/工作目录/提权 GUI 编辑
        ├── settings_window.rs       # F2：按需创建的独立纯色 Direct2D 设置窗口（WS_OVERLAPPEDWINDOW）门面
        ├── settings_window/{surface,text,painter,wnd_proc,metrics,tests}.rs # F2：纯软件 ID2D1DCRenderTarget + 32bpp DIBSection 双缓冲、DirectWrite 缓存、绘制器、独立消息过程、窗口换算与单测
        ├── window/alias_editor.rs   # E2：自定义搜索别名编辑器（复用顶部玻璃胶囊）
        ├── window/backup_actions.rs # E6：备份导出/导入预览/恢复与失效路径重定位动作分发
        ├── window/context_actions.rs# C3：自绘右键菜单动作分发与 app_group 原位轻量管理
        ├── window/context_actions/{dispatch,group_ops}.rs # M19/M20：右键动作分发与分组操作拆出子模块
        ├── window/drag_reorder.rs   # E4：鼠标拖拽排序宿主动作与插入指示线接线
        ├── window/icon_actions.rs   # E3：单项自选图标/重新提取/恢复默认动作
        ├── window/group_picker.rs   # D2：分组快速勾选组建模式宿主动作
        ├── window/power_mode.rs     # E5：运行态自动省电降级/恢复动作分发
        ├── window/quick_actions.rs  # E2：键盘快操宿主动作分发
        ├── window/tray_actions.rs   # C4：托盘动作分发（含 live_backdrop_interval_ms 预设）
        ├── window/tray_hotkey.rs    # 搜索热键与托盘动作辅助
        ├── window/msg_handlers.rs   # C1 拆瘦后的消息分发门面
        ├── window/msg_handlers/{pointer,keyboard,system}.rs  # C1 拆出的指针/键盘/系统消息处理
        └── window/…                 # ambient_theme/backdrop_refresh/event_pump/frame_render/host_actions/host_lifecycle/panel_lifecycle/scrim_layer/text_input
```

### 2.1 `v1.2.0` 新增 / 拆出模块与契约（C1–C5）

- **C1（退出取消与动态壁纸有界化）**：`platform/worker.rs` 的 `WorkerSync` 新增 `shutdown: AtomicBool`（`Shutdown` 入队即置位），`ScanApps` / `ReadFolder` / `SampleWallpaper` 均接收取消标志；`platform/wallpaper.rs` 以 `SendMessageTimeoutW(WM_NULL, SMTO_ABORTIFHUNG | SMTO_BLOCK, 120ms)` 探测动态壁纸宿主窗口树，`PrintWindow` 抓帧放入短命辅助线程，由 `run_bounded_with_cancel` 施加 `400ms` 总上限、`20ms` 取消轮询片与单次在途熔断门，超时/繁忙时回退 DWM 或系统主题。`platform/tray.rs` 拆出 `tray/{commands,icon,menu,tests}.rs`；`render/window/msg_handlers.rs` 拆出 `msg_handlers/{pointer,keyboard,system}.rs`。
- **C2（弹出文件夹滚动与轻量 Toast）**：`core/folder_reader.rs` 的 `effective_popover_max_items` 将历史默认 `0` / `15` 放宽至 `POPOVER_SCROLL_READ_CAP = 80`，显式自定义值夹紧在 `1..=POPOVER_HARD_READ_CAP(200)`；`platform/worker.rs` 的 `POPOVER_PREDECODE_LIMIT = 20` 仅预解码前 20 项图标。`core/layout.rs` 的 `PopoverLayout` 增加 `list_clip_rect` / `scroll_offset` / `max_scroll`，配合独立滚轮路由、键盘跟随与渐隐/极细滚动条。`core/toast.rs`（纯逻辑，`TOAST_HOLD_MS = 1600`，`FadeIn 0.14s → Holding 停帧 → FadeOut 0.24s`）与 `render/painter/toast_painter.rs` 负责绘制；Toast 不进入 `compute_interactive_rects_px` 交互命中区，但淡出前保留在窗口区域中，消失后回收。
- **C3（虚拟应用分组与置顶 / 置底）**：`core/config/folders.rs` 提供 `add_app_group` / `toggle_app_in_group_by_id` / `remove_app_from_group_by_id` 与重命名防重名；`TopBarMode::CreateAppGroup` 复用顶部玻璃胶囊编辑器与 IME；`render/window/context_actions.rs` 承载右键动作分发与分组原位轻量保存（不重扫全盘）；`core/context_menu.rs` 负责 `app_group` 菜单裁剪（最多展示 6 个分组、虚拟分组内隐藏回收站并提供「从当前分组移除」）。收藏与文件夹支持「置顶 / 置底」。
- **C4（任务化托盘与跟随节拍）**：`platform/tray/menu.rs` 将托盘重组为 10 个顶层项，「外观与玻璃」= 6 个快速预设（3 密度 + 3 主题）+「高级细节 ▸」；`render/window/tray_actions.rs` 分发托盘动作并处理 `LiveBackdropIntervalPreset`（500 / 850 / 1500ms）；`config/ops.rs` 的 `normalize_live_backdrop_interval_ms` 实现 `0 → 850`、夹紧 `250..=5000`。
- **C5（分发清单模板与校验）**：`packaging/` 仅存放 Scoop / WinGet 1.9.0 清单模板与说明；`scripts/validate-manifests.ps1`（兼容 PowerShell 5.1 / 7+）强制以 `-SumsFile` / `-ZipSha256` / `-ZipPath` 绑定 Release Build CI（MSVC）产出的 `SHA256SUMS.txt`，校验占位符、JSON/YAML、URL、哈希、ZIP 内 EXE 与零本机路径字面量。（注：C5 阶段本体未含更新器；`v1.8.0` 起新增默认关闭的可选原生 WinHTTP 更新器，且在 Scoop / WinGet 托管目录自动降级不原地覆写。）

### 2.2 `v1.2.1` 新增 / 拆出模块与契约（D1–D5）

- **D1（滑动字母气泡与主列表滚动指示条）**：`core/micro_ui.rs` 提供 `RailBubbleState`（`RAIL_BUBBLE_DIAMETER_DIP = 28`、缩放下限 `0.84`、淡入 `0.10s` / 淡出 `0.14s`、跟随速率 `24.0`）与 `compute_rail_bubble_rect_with_gap`：面板在右侧时气泡紧凑贴合右缘、不压列表文字；面板在左侧时走独立走廊、不压字母轨图标。同文件提供 `ListScrollCueState`（`LIST_SCROLL_CUE_HOLD_MS = 2000`、淡入 `0.10s` / 淡出 `0.25s`、条宽 `2.5 DIP`）与 `compute_list_scroll_cue_rect`：主列表滚动时在列表侧缘显示极细滚动指示条，2 秒后自动淡出；该状态复用停帧一次性定时器驱动，与 `edge_watcher` 穿透判定完全解耦，不进入交互命中区。绘制位于 `render/painter/micro_ui_painter.rs`，交互接线位于 `app/micro_ui.rs`。
- **D2（分组快速勾选组建模式、可选字母气泡、主题滚动条与 3 层白话托盘）**：`app/group_picker.rs` 提供 `enter_group_picker` / `exit_group_picker` / `refresh_group_picker_results`：`TopBarMode::EditAppGroup { group_id, group_name, initial_count }` 为快速勾选模式的唯一状态载体；空查询时按「已加入（组内稳定顺序）→ 未加入（拼音/名称序）」排列，非空查询复用拼音与多词空格分词过滤，**已加入项恒置顶**；每次勾选原位写回配置（不重扫全盘），退出时比较 `initial_count` 与最终成员数并在变化时给出汇总 Toast。`render/window/group_picker.rs` 负责宿主动作：新建分组成功后**自动进入**该模式，弹出层右上角「管理」与分组右键「管理成员...」均复用 `open_app_group_manage` 进入同一模式。`appearance.rail_scrub_bubble`（默认 `false`）控制字母气泡开关。`render/palette.rs` 新增 `scroll_thumb` 字段，主列表与弹出层滚动条统一取该值，随深/浅明暗与壁纸强调色平滑联动。`platform/tray/menu.rs` 将托盘菜单压回 **3 层以内**并全量白话化，「动态壁纸玻璃刷新」合并为 关闭 / 省电 1.5s / 标准 0.85s / 流畅 0.5s 的**四选一互斥单选**（关闭为默认）。
- **D3-A（i18n / pointer / context_menu / layout 拆瘦）**：`core/i18n.rs` 拆出 `i18n/tests.rs`；`app/pointer.rs` 拆出 `pointer/tests.rs`；`core/context_menu.rs` 拆出 `context_menu/{builder,tests}.rs`；`core/layout.rs` 拆出 `layout/{ambient,hit,popover,tests}.rs`。**纯拆瘦、零行为变化**，各文件均落回 500 行软上限以内。
- **D3-B（wallpaper 拆瘦与有界抓帧熔断竞态修复）**：`platform/wallpaper.rs` 拆出 `wallpaper/{bounded,dynamic,tests}.rs`；`bounded::run_bounded_with_cancel` 的熔断门改为在 `tx.send` **之前**释放，消除原先「发送完成后才释放」留下的竞态窗口。
- **D5（>6 分组索引、混合 DPI 夹紧与文案一致性）**：`core/context_menu/builder.rs` 修复分组数超过 6 时由上游提前截断的问题——右键菜单**优先展示已加入的分组**，并严格保留原始下标 `orig_idx`，确保加入/移出作用于正确分组；`core/layout/popover.rs` 在混合 DPI 与顶部/底部异位任务栏下按工作区缩进夹紧弹出层并修复滚动到底部提前截停；`core/toast.rs` 修复极矮高 DPI 屏上 Toast 顶部安全区未夹紧；`core/i18n.rs` 修正虚拟分组右键、空状态、重命名与移除 Toast 中把「分组」误称为「文件夹」的文案错位，并修正英文单复数。

### 2.3 `v1.3.0` 新增 / 拆出模块与契约（E1–E6）

- **E1（防误触护栏与运行态暂停）**：`core/edge_guard.rs` 提供触发区范围预设（`[0.16, 0.84]` 常规 / `[0.28, 0.72]` 仅中部防误触，自定义区间原样保留）与松手短缓冲状态机（`edge.release_guard_ms`，默认 `350`，`0` 关闭，上限 `2000`）；托盘「暂停 30 分钟」仅维护内存倒计时与剩余分钟显示，可提前取消、到期自动恢复，不写盘、不新增线程。
- **E2（搜索升级、键盘快操与自定义别名）**：`core/search_match.rs` 与 `core/folder_search.rs` 支持中英文 / 全拼 / 首字母命中自定义文件夹与虚拟应用分组、合并选区贯通、回车展开弹出层与 `Esc` 分层关闭；`core/quick_actions.rs` 与 `render/window/quick_actions.rs` 映射 `Ctrl+Shift+Enter`（管理员运行）、`Ctrl+Enter`（打开所在位置）、`Ctrl+Shift+C`（复制路径，保留 `Ctrl+C` 文本复制）；`core/config/aliases.rs` 与 `render/window/alias_editor.rs` 复用顶部原生单行编辑器编辑 `overrides.<name>.aliases`。
- **E3（单项图标修复与空桌面时钟选项）**：`core/config/icon_overrides.rs` 校验并展开 `overrides.<name>.custom_icon`（`.png` / `.ico` / `.exe`），`render/window/icon_actions.rs` 负责「自选图标…」与「重新提取图标 / 恢复默认图标」，异常回退原图标或字母兜底，单项缓存失效延后执行以避免闪烁；`core/ambient_clock.rs` 提供 `appearance.ambient_clock_format`（`"auto"` / `"24h"` / `"12h"`）与 `appearance.ambient_clock_only`，收口于托盘二级子菜单。
- **E4（有限拖拽排序与键盘排位）**：`core/drag_reorder.rs` 与 `app/drag_reorder.rs`、`render/window/drag_reorder.rs` 实现 8 DIP 死区、主题色插入指示线、原位落盘无重扫闪烁、`Esc` / 右键 / 失焦全路径安全取消；仅允许 `★ 常用`（已固定项）、自定义文件夹/分组顺序与虚拟分组内部成员排序，**严禁拖拽真实磁盘目录文件顺序**；`core/config/reorder.rs` 负责原位写回，`Alt+↑` / `Alt+↓` 为键盘排序后备。
- **E5（笔记本运行态自动省电）**：`platform/power.rs` 仅调用本地只读 `GetSystemPowerStatus`；`core/power_mode.rs`、`app/power_mode.rs`、`render/window/power_mode.rs` 依据 `appearance.auto_power_saver`（默认 `true`）实现插电全效、电池时动态壁纸刷新与取色轮询放慢至 `1.5s`、Windows 节能模式临时切 `minimal` 并暂停动态刷新与动效（首次降级轻弹 Toast，退出节能或插电自动恢复，**绝不改写用户保存的外观配置**）。
- **E6（配置备份、恢复与失效路径重定位）**：`core/config_backup.rs` 定义 `ConfigBackupEnvelope`（`backup_format_version = 1`、严格不含 `RecentLaunches`）、`BackupImportPreview` 与 `MissingPathItem`；`core/config_backup/txn.rs` 实现导入前自动留底、原子写入、写后校验与失败自动回滚；`platform/backup_dialogs.rs` 与 `render/window/backup_actions.rs` 承载「配置备份与迁移」全流程，失效路径检查跳过 UWP 与虚拟分组、绝不静默删除、支持逐项重定位。

### 2.4 `v1.4.0` 新增 / 拆出模块与契约（F1–F4、G1–G2）

- **F1–F4（原生 3 页极简纯色设置面板）**：`core/settings_ui/{state,activate,compare,layout,pages,geometry,theme,texts,tests}.rs` 承载纯逻辑门面（零 `unsafe`、零 Windows 依赖）。托盘倒数第二项「设置... / Settings...」按需创建标准桌面窗口（`WS_OVERLAPPEDWINDOW`，默认 `760×580 DIP`、最小 `640×460 DIP`），固定 3 页覆盖呼出与屏蔽 / 内容与习惯 / 外观与备份。草稿 / 显式预览 / 取消还原 / 保存应用四态严格隔离：编辑只改 `draft`；`previewed` 仅在显式点击「预览效果」时生成且零落盘；取消、关窗或退出全路径无损还原 `baseline`，并封堵托盘 / 主面板右键 / 拖拽旁路写盘。`render/settings_window/{surface,text,painter,wnd_proc,metrics,tests}.rs` 使用独立纯色 Direct2D `HwndRenderTarget`、Win11 原生深浅标题栏与浅 / 深两套高对比纯色 Token，零 WebView2 / Electron、零玻璃折射与背景抓屏；关闭窗口立即销毁 HWND 并释放全部 Direct2D / DirectWrite 资源，不留常驻窗口。`render/window/settings_actions.rs` 接通全部 8 项宿主联动动作（快捷键录入、添加快捷方式、编辑别名、检查失效路径、导出备份、导入备份、恢复导入前备份、开机自启切换）与双向同步。
- **G1（普通桌面应用「已运行则切回窗口」）**：`core/window_switch.rs` 负责路径规范化与资格判定（`normalize_exe_path_key` / `classify_switch_target` / `should_try_switch_to_running`），`platform/window_switch.rs` 负责按 Z 序 `EnumWindows` 查找匹配完整 exe 路径的正常窗口并还原 / 切回前台。仅对无参 `.exe` 与无参 `.lnk` 生效，跳过隐藏窗、工具窗、DWM cloaked（非当前虚拟桌面）窗、UWP、目录、`.url`、文档及带启动参数的 `.lnk`；命中失败或受 UIPI 前台限制时返回 `false` 并回退正常启动，不新增常驻线程或定时器。`Shift + 左键`、`Shift + Enter` 与右键「打开新实例 / Open New Instance」三种方式强制新开。
- **G2-A / G2-B（全仓运行时超大生产文件零行为变化拆瘦）**：`core/config/schema.rs` 拆出 `config/validate.rs`（键名白名单与无效字段值告警）；`config/ops.rs` 拆出 `ops/live_backdrop.rs`；`render/painter/top_bar_painter.rs` 拆出 `top_bar_painter/search_button.rs`；`platform/worker.rs` 拆出 `worker/tests.rs`；`platform/fullscreen.rs` 拆出 `fullscreen/{backdrop_scene,tests}.rs`；`platform/app_scanner.rs` 拆出 `app_scanner/sources.rs`；`platform/edge_watcher.rs` 拆出 `edge_watcher/{watcher_loop,tests}.rs`；`render/window/scrim_layer.rs` 拆出 `scrim_layer/{region,tests,micro_ui_tests}.rs`；`core/icon_normalize.rs` 拆出 `icon_normalize/{glass_plate,pixel_ops,png_io,tests}.rs`。全部零行为变化并落回 500 行软上限以内；运行时 `src/` 非测试生产文件除明确豁免的 `src/core/qyin_glass.rs`（588 行）外已全部 `<= 500` 行，根目录构建脚本 `build.rs`（502 行）另行保留。

### 2.5 `v1.5.0` 新增 / 拆出模块与契约（M1–M18）

- **纯 Win32 外部拖放（M4）**：`core/drop_import.rs`（纯逻辑）与 `render/window/drop_files.rs`（`WM_DROPFILES` 接线）实现零 OLE COM 的文件/目录/程序导入，单批上限 64 项与去重；拖目录建弹出文件夹，拖程序加快捷方式或幂等加入虚拟分组，仅在本地读取拖入路径并幂等写回本地配置。
- **隐藏冷启动延迟 GPU 初始化（M6）**：`render/window/graphics_init.rs` 将 `DCompDevice`、`DirectWrite TextCache` 与 `ScrimOverlay` 延后至首次展开或进入空桌面欣赏态一次性建到位，隐藏冷启动不预建 GPU 资源。
- **便携模式路径单一真源（M12）**：`core/paths.rs` 统一判定 exe 同目录是否存在普通文件 `portable.flag`，存在时将配置 / 备份 / 图标缓存 / 日志 / 最近启动统一收口至 `./data`，其余路径解析均经该单一真源。
- **目录原地钻取与异步防串台（M10 / M13）**：`core/popover_nav.rs` 维护子目录返回栈，`app/popover_nav.rs` 维护单调递增 `request_id`，后台目录读取回调携带原始 `request_id`，过期响应直接丢弃；`app/popover_nav.rs` 与 `core/layout/insets.rs`、`render/painter/popover_header.rs` 承接左键/回车钻取、`Shift+点击`/`Shift+Enter` 在资源管理器打开、`Backspace`/`Alt+←` 逐级回退、底部悬停详情微条（`core/popover_meta.rs`）与顶栏原地排序。
- **场景工作区错峰齐发（M8 / M7）**：`core/workspace_launch.rs` 与 `render/window/workspace_launch.rs` 以 120ms 错峰定时器齐发虚拟分组（上限 12 项，联动已运行切回与 Shift 全开）；`app/pointer/middle_click.rs` 与 `render/painter/top_bar_painter/pin_button.rs` 承载鼠标中键强制新开实例与纯运行态临时钉住面板（不写盘）。
- **搜索分段高亮与瞬开（M11 / M16 / M18）**：`core/search_highlight.rs` 计算统一拼音 / UTF-16 分段区间，`render/painter/search_highlight_painter.rs` 配合 DirectWrite 分段着色，`Ctrl+1..9` 瞬开对应结果；`core/popover_filter.rs` / `app/popover_filter.rs` / `render/painter/popover_filter_painter.rs` 提供弹出层原地即时快筛（放大镜微钮 / `Ctrl+F` / `/`，兼容 IME）；`core/shortcut_help.rs` / `app/shortcut_help.rs` / `render/painter/shortcut_help_painter.rs` 提供原生 `F1` / `?` 速查浮层。
- **动效、密度与构图（M1 / M9 / M14 / M15）**：`core/smooth_motion.rs` 与 `app/motion.rs` 实现惯性阻尼平滑滚动、120ms 收起退场与中断回弹、`0.05px` 停帧收敛（D3D11 折射与 D2D 像素级锁步）；`ListDensity` Cozy（42 DIP）/ Compact（36 DIP）与 `AmbientPosition` Edge / Center / Opposite 在设置面板实时预览、零重扫。
- **自定义快捷方式 2.0 与设置面板闭环（M5 / M12 / M13 / M15 / M17 / M2 / M3）**：`core/config/custom_apps.rs` 与 `render/window/custom_app_editor.rs` 管理参数 / 工作目录 / 默认管理员 GUI 编辑闭环；`core/settings_ui/pages/content_page.rs` 补齐隐藏应用恢复、弹出文件夹与分组管理、一键清空本地最近启动哈希记录，设置第 3 页支持 OKLCH + WCAG 4.5:1 强调色同步纯色 Token、密度、欣赏态位置与数据/日志目录一键打开；目录右键「在终端打开」按 `wt` / `pwsh` / `powershell` / `cmd` 回退链执行；按显示器独立全屏判定，已运行切回 2.0 支持多窗轮换、展开一次性窗口快照与 3px 主题色运行微点。
- 运行时 `src/` 非测试生产文件除明确豁免的 `qyin_glass.rs` 外仍全部 `<= 500` 行。

### 2.6 `v1.6.0` 新增 / 拆出模块与契约（M19–M23 与体验/安全修复）

- **M19 弹出目录 CF_HDROP 文件本体复制**：`core/clipboard_hdrop.rs` 负责纯逻辑编码与校验：20 字节小端 `DROPFILES` 头（`pFiles = 20`、`fWide = 1`）+ UTF-16LE 路径 + 双 NUL 终止，并拒绝空串、仅空白、内嵌 NUL 与 `..` 返回上级路径；`platform/launcher/clipboard.rs` 只将校验后的本地路径写入 `CF_HDROP` 剪贴板。弹出目录中 `Ctrl+C`（及右键「复制文件」）执行文件本体复制，且不与快筛全选或中文 IME 组合态冲突，区别于 `Ctrl+Shift+C` 复制路径。
- **M20 自定义快捷方式白名单 URI 与脱敏**：`core/custom_target.rs` 只放行 `https://`、`http://`、`ms-settings:`；非白名单协议告警后跳过，不改写配置。`http(s)` 日志仅保留 `scheme://host`，剥离 path / query / fragment。URI 项禁止默认提权、资源管理器定位与复制文件本体，`render/painter/icons/uri_placeholder.rs` 提供占位图标。
- **M21 按屏壁纸矩形匹配与迟滞缓存**：`platform/wallpaper/desktop_com.rs` 通过 STA COM `IDesktopWallpaper` 按屏采样静态 / 幻灯片 / 纯色 / `DWPOS_SPAN` 壁纸；`core/theme_luminance/per_monitor.rs` 负责屏幕矩形精确与最大面积匹配、`DWPOS_SPAN` 跨屏与虚拟桌面裁剪、纯色 `COLORREF` 直接采样及按屏独立迟滞缓存，全部仅在本机内存运行。
- **M22 OKLab 420 ms 过渡与双底图交叉淡入**：`core/theme_transition.rs` 驱动 420 ms 色彩过渡，表面/玻璃/遮罩走 Ease-Out Cubic，跨明暗前景在 `[0.30, 0.70]` 中段走 S 曲线跨越以避免灰底灰字，强调色在 OKLab 空间插值；`render/glass/{capture,pipeline,d3d_helpers}.rs` 实现 D3D11 双纹理交叉淡入，几何不同禁止交叉，收敛后立即释放旧底图。
- **M23 三层显存休眠、防劫持监听、原子卸载与熔断**：`core/gpu_lifecycle.rs` 固化 Tier 1 收起缩容 1×1 并释底图、Tier 2 隐藏 5 分钟清理图标 GPU 位图并 `Trim`、Tier 3 隐藏 20 分钟或锁屏 / 系统挂起即刻卸载整条 GPU / DComp / DirectWrite / Scrim 管线；`platform/session_watch.rs` 以 `LoadLibraryExW(..., LOAD_LIBRARY_SEARCH_SYSTEM32)` 动态加载 `wtsapi32.dll` 并仅注册本会话锁屏通知，零新依赖；`DCompDevice::detach_composition` 有序解绑消除 `0x88980800`；设备丢失走单一真源原子卸载后重建，按 10 秒滑窗最多 3 次自愈、超限进入 30 秒冷却熔断。
- **0f829cf 目录打开防同级劫持**：`core/paths.rs::format_dir_path_for_shell_open` 规范化目录路径并补尾反斜杠；`platform/launcher/shell.rs::open_folder` 改走 `ShellExecuteExW` 显式 `folder` 壳类，失败再回退 `explore`，避免同级同名 `.lnk` / `.exe` 抢先匹配。
- **d07e1c0 液态玻璃水珠气泡与显示/DPI 原地纹理复用**：有底图时字母轨水珠走 D3D11 真实折射透镜（降级 `draw_liquid_glass_pill`，`minimal` 保持轻透 `draw_pill`），气泡直径 32.0 / 半径 16.0、间距与字号 17.0 同步调整；`handle_display_change` / `handle_dpi_changed` 不再前置 `clear_backdrop()`，改为 `refresh_backdrop_if_visible_ex(true, true, false)` 原地更新 GPU 底图纹理。
- 持续拆瘦后，全仓非测试生产文件除明确豁免的 `src/core/qyin_glass.rs` 外均保持 `<= 500` 行、纯 LF。

### 2.7 v1.6.1 新增 / 拆出模块与契约（面板右键升级、焦点/视觉闭环与设置窗白屏根治）

- **右键菜单工作区夹紧滚动与键盘 / ShellMenuOutcome 契约（8aa581c）**：`app/context_menu.rs` 按工作区安全高度（扣除上下任务栏）夹紧菜单位置与最大高度，溢出时启用菜单内滚轮滚动、右缘 3 DIP 滚动条及 D2D/D3D11 像素锁步裁剪；菜单打开期间截断按键 / 字符 / IME 防穿透，支持 `↑` / `↓` / `Home` / `End` / `Enter` / `Space` / `Esc` 与 `Shift+F10` / `Apps` 从当前焦点行唤起；`platform/shell_menu.rs` 的 `ShellMenuOutcome` 三态（`Executed` / `Cancelled` / `Failed`）区分命令已执行、用户取消与桥接失败，绑定 / 查询 / 执行失败记录中文脱敏日志并弹双语 Toast，仅 `Executed` 触发刷新。`core/context_menu/scroll_tests.rs` 与 `render/window/msg_handlers/keyboard/context_menu.rs` 分别承载纯逻辑与键盘消息接线。
- **焦点与快筛 / 搜索弹出层状态机闭环（8aa581c、6fb5c68）**：钉住面板 `WA_INACTIVE` 失焦后重新点击顶栏输入框恢复键盘与中文 IME（失焦同时退出热键录制态），搜索态 `Ctrl+C` 不被快操吞掉，自定义链接编辑框接入 `?` 速查守卫与顶部确认按钮；搜索态打开弹出层后的键盘 / 快操 / `Shift+F10` 路由保持连续，弹出层快筛退出 / 钻取不抢回后台前台焦点，编辑器快捷键不误吞 `Alt` / `Win` 修饰键，热键录制入口受门禁保护；`panel_pinned` 与 watcher 跨屏 / 热键展开状态同步，热重载保留防收起保护，显示 / DPI / 工作区变化后右键菜单悬空即关闭。
- **分档对比度与目录错误态 / 父路径面包屑（6fb5c68）**：`AmbientClockArea` 命中区与轻悬停微底支持纯时钟欣赏态点击展开，锁屏解锁 / 睡眠唤醒后仅通过 watcher 重置桌面露出检查标记自然恢复，严守 M23 解锁不抢跑重建 GPU 红线；`minimal` 静态行补纯 D2D 极轻衬底（零抓屏、零 `D3DCompile`），`crystal` / `balanced` HLSL 与深色中性壁纸 OKLCH 强调色调整可读性，全局 DirectWrite 启用 `CreateEllipsisTrimmingSign` 省略号截断，设置窗 640 DIP 窄宽 5 按钮自定义快捷方式行自动双层布局零重叠；`core/folder_reader.rs::FolderReadError`（`NotFound` / `PermissionDenied` / `IoError`）区分不可访问目录与空目录，底部微条未悬停条目时回退显示子目录父级面包屑，重命名根目录同步刷新导航栈根名。
- **设置窗纯软件双缓冲与防重入契约（6fb5c68）**：`render/settings_window/surface.rs` 从 `ID2D1HwndRenderTarget` 切换为纯软件 `ID2D1DCRenderTarget` + RAII `DibBackBuffer`（32bpp `DIBSection` 离屏双缓冲），零 D3D11 / 显存 / 抓屏，GDI / COM 零泄漏，根治 Win11 Build 26300 / 双显卡客户区全白；`render/settings_window/wnd_proc.rs` 在转发 `DefWindowProcW` 前先释放 `SettingsSlot` 借用锁，修复 `WM_WINDOWPOSCHANGED` 同步派发 `WM_SIZE` 被吞导致缩放未重排的问题。

### 2.8 v1.6.2 纯 Bug 修复与稳健性加固契约

- **第 1 批（23a231f）窗口 / 拖拽 / 配置稳健性**：拖拽重排不再被 `WM_LBUTTONUP` 提前 `ReleaseCapture` 击穿；GPU 熔断或卸载后隐藏主窗与 `ScrimOverlay` 并守卫 `ShowWindow`；`HostSlot` 以独立的 `DEFERRED_WORKAREA_CHANGE` / `DEFERRED_WALLPAPER_CHANGE` 保留 `wparam`；`pending_hide` 停帧兜底与可取消退场保留交互焦点；便携模式 `portable.flag` 双层拦截自启同步 / 修改；`save_config_noted` 等失败传播与双语告警；录键冲突撤定时器、壁纸轮询节能早退与托盘省电去重。
- **第 2 批（d42d0d8）草稿合并 / 跨屏 / 异步代数**：设置窗以 `build_visual_preview_config` 提供纯视觉预览并做三方字段级草稿合并，外部写入不清空未保存草稿、欣赏态原地预览、子动作结束回焦；跨屏底图强制重抓与混合 DPI `WM_DPICHANGED` 签名去重；钉住态切窗退出交互焦点；工作区齐发区分同权限未确认前台锁；`ScanApps` generation 与 `SampleWallpaper` `request_id` 异步代数及 `event_pump` / `watcher_loop` 二次守门；热重载退出裸下标编辑器、`SelfConfigSaveGuard` 防 TOCTOU、`pending_hide` 拦按键、延后电源 / 会话收敛最终态、`EdgeWatcherHandle` 1.5 s 有界退出与 `desktop_watcher` 2 s 防抖上限。
- **第 3A 批（a5c6dd5）数据与全屏过滤契约**：白名单 URI 保留大小写去重定位，本地路径全链路 `strip_outer_quotes`；`overrides.display_name` 与 `favorites.apps` 通过 `toggle_favorite_matching` 对称并随重命名迁移 / 清理孤儿收藏；图标缓存键归一化、PNG 头校验自愈、pid/seq 临时文件防撞与弹出层位图保留；多 Profile `recent_launches` 哈希隔离；UWP 自定义项清空 `args` / `working_dir` / `admin` 且 `supports_run_as_admin` 对齐可执行 / 脚本扩展名；拖放隐藏去重收窄至桌面目录、KnownFolder 体检对齐并兼容目录型自定义项；0 字节 `config.toml` 允许事务导入、`config_version` 上限护栏与 `sync_all` 错误传播；托盘豁免 URI，`ApplicationFrameHost` 穿透 `CoreWindow`、Z 序黑名单与 `quns_fullscreen` 对齐，`GW_OWNER` 过滤及半成品 GPU 清理。
- **第 3B 批（98aed36）虚拟分组 / 波浪锁 / 窄宽布局**：虚拟分组失效成员显式占位与一键清理（含全失效分组提示）；`WavePhysics` 160 ms 斜向锁时间窗（拆出 `wave_physics/tests.rs` 并保持纯 LF）与按住拖轨尊重 `exit_lock_ms`；长列表 / 弹出层拖拽边缘自动滚动与指示线视口夹紧；设置窗 640/760 DIP 二选分段动态并排 / 双层与紧凑侧栏扩至 184 DIP 防英文截断。
- **第 4A 批（7ad5473）托盘重建 / 竖屏 4K / 输入边界**：通过 `RegisterWindowMessageW("TaskbarCreated")` 与 `HostSlot` bit 11 延后处理，`TrayIcon::re_register` 先 `NIM_ADD` 失败回退 `NIM_MODIFY` 并安全替换 `HICON`（P0）；折射抓屏高度上限放开至 4320 px 且签名以同一 `clamp_capture_size_px` 对齐；动态壁纸按 7680×2160 总像素预算动态限高兼容竖屏 4K 与双 4K 纵向；`pending_high_surrogate` 在失焦 / 进出交互焦点 / 模式切换 / 按键消费 / IME 结束与早退前清零；IME preedit 组合期间跳过点击重定位光标。
- **第 4B 批（4f5010a）菜单 / 焦点 / 极矮屏 / 脱敏**：虚拟分组弹出层对 URI / UWP 隐藏文件系统菜单项并在快操拦截 `RevealInExplorer` / `CopyFile`（仅放行 `CopyPath`）；`is_favorite_matching` 反查收藏阻止虚拟分组成员重复追加自定义项；`on_keyboard_tab` 以区域 tag 查真实下标修复空主列表死锁，`on_keyboard_home_end` 与弹出层 Home/End 路由对称；引导态与右键菜单 / 普通导航键互斥并放行 Alt/Win；`launch_targets_match` 对白名单 URI 大小写敏感；设置页非法外部 URI 显示警告徽标；极矮屏列表避让搜索图标、顶部 / 厚底部任务栏夹紧字母轨与 slot centers、极矮弹出层隐藏底栏并保证裁剪区不越界；`logger::redact_path_with` 脱敏用户根目录与盘符相对路径；设置窗 `WM_MOUSELEAVE` / `WM_KILLFOCUS` 对称清理 `pressed_id` / `dragging_scrollbar`。
- 持续保持运行时非测试生产文件除明确豁免的 `src/core/qyin_glass.rs` 外均 `<= 500` 行、纯 LF，零新增依赖与 `src/core/` 零 `unsafe` / `windows::`。

---

## 三、线程模型与通信契约（零死锁、零主线程阻塞）

整个进程以 **3 条清晰职责的常驻线程**为主（C1 另允许对可能阻塞的跨进程壁纸抓帧派生短命有界辅助线程 `ew-wp-capture`，上限 400ms、退出可取消），通过 `std::sync::mpsc::Sender<AppEvent>` + `PostMessageW(hwnd, WM_APP_WAKE, 0, 0)` 单向通知主 UI 线程，绝不使用复杂异步运行时（不需要 Tokio！）：

| 线程 | 职责 | COM 模式 | 生命周期 |
| :--- | :--- | :--- | :--- |
| **1. 主 UI 线程** | Win32 `GetMessageW` 消息循环、Direct2D/DirectComposition 绘制、指针命中、托盘菜单 | `COINIT_APARTMENTTHREADED`（STA） | 进程全程 |
| **2. 边缘监控线程**（`edge_watcher`） | 33ms 轮询 `GetCursorPos` / 按键 / 全屏状态 / 桌面露出态 / 每 2 秒检查 `config.toml` mtime | 无需 COM | 进程全程 |
| **3. 后台扫描 STA 线程**（`scanner_worker`） | 按需执行全量应用扫描、UWP 枚举、`IShellItemImageFactory` 图标提取与归一化、目录文件读取、壁纸亮度采样 | `COINIT_APARTMENTTHREADED`（STA） | 常驻等待任务队列 |

### 跨线程事件契约（`src/core/model.rs`）

```rust
pub enum AppEvent {
    // 来自 edge_watcher
    EdgeHoverTriggered { monitor_index: usize, cursor_y_px: i32 },
    AutoHideTriggered,
    OutsideClickTriggered,
    DesktopAmbientChanged { exposed: bool, monitor_index: usize },
    ConfigFileChanged,

    // 来自 scanner_worker
    SnapshotReady(LauncherSnapshot),
    FolderItemsReady { folder_id: String, items: Vec<FolderItem> },
    WallpaperToneReady { is_light: bool },
}

pub enum WorkerTask {
    ScanApps(AppConfig),
    ReadFolder { folder_id: String, path: String, max_items: usize },
    SampleWallpaperTone,
    Shutdown,
}
```

> **C1 退出与壁纸取消契约**：`WorkerTask::Shutdown` 入队即置位 `WorkerSync.shutdown: AtomicBool`；`ScanApps` / `ReadFolder` / `SampleWallpaper` 接收取消标志并协作式提前返回。`SampleWallpaperTone` 对动态壁纸宿主以 `SendMessageTimeoutW(WM_NULL, SMTO_ABORTIFHUNG | SMTO_BLOCK, 120ms)` 探活，`PrintWindow` 抓帧隔离在短命线程并受 `400ms` 上限、`20ms` 取消片与单次在途熔断保护，超时回退 DWM 或系统主题。

> **为什么不用 Tokio？** EdgeWave 没有任何网络请求，全是本地文件、Win32 消息和 GPU 绘制。砍掉 Tokio 后，编译速度大幅提升，二进制再小 ~1 MB，且完全避免 Tokio 多线程工作池与 Windows STA COM 冲突的深坑。

---

## 四、核心数据结构与布局命中契约（`src/core/`）

### 4.1 `core/model.rs`

```rust
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AppKind {
    Shortcut,
    Exe,
    Uwp,
}

#[derive(Debug, Clone)]
pub struct AppEntry {
    pub id: String,               // target 的 FNV-1a 64 位十六进制哈希
    pub name: String,             // 本地化中文名或用户覆写名
    pub kind: AppKind,
    pub target: String,           // .lnk 路径 / .exe 路径 / AUMID
    pub letter: String,           // "A".."Z" 或 "#"
    pub pinyin_full: String,      // 小写全拼/英文，供排序与过滤
    pub pinyin_initials: String,  // 小写首字母串，如 "wx"
    pub icon_path: Option<String>,// 归一化后的 64x64 PNG 缓存绝对路径
    pub is_favorite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderKind {
    Directory,
    AppGroup,
}

#[derive(Debug, Clone)]
pub struct FolderSpec {
    pub id: String,
    pub name: String,
    pub kind: FolderKind,
    pub path: Option<String>,
    pub app_names: Vec<String>,
    pub max_items: usize,
}

#[derive(Debug, Clone)]
pub struct FolderItem {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub modified_ts: i64,
    pub icon_path: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct LauncherSnapshot {
    pub favorites: Vec<AppEntry>,
    pub folders: Vec<FolderSpec>,
    pub groups: BTreeMap<String, Vec<AppEntry>>, // Key: "A".."Z", "#"
    pub total_apps: usize,
}
```

### 4.2 `core/layout.rs` — 纯数学布局与命中测试契约

`LayoutFrame` 仅依赖面板尺寸 `(width_dip, height_dip)`、镜像方向 `side`、当前数据与波浪偏移，**完全不依赖 Direct2D**，可被渲染器直接消费并被单元测试验证：

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitTarget {
    None,
    RailSlot(usize),            // 0 = ★, 1..=26 = A..Z, 27 = #
    AppRow(String),             // AppEntry.id
    FolderRow(String),          // FolderSpec.id
    PopoverOpenDirButton,       // 弹出文件夹顶部“打开文件夹”
    PopoverFileRow(usize),      // 弹出文件夹内第 N 项
    ContextMenuItem(usize),     // 右键菜单第 N 项
    SearchButton,               // M6 顶部极简搜索图标
}
```

- **窗口逻辑宽度约定**：
  - 常规展开（无弹出文件夹）：`360.0` DIP（其中 `0..44` 字母轨、`56..312` 内容列、`312..360` 羽化尾迹）。
  - 文件夹展开态：`620.0` DIP（在 `320..572` 渲染 `252px` 宽的弹出文件夹玻璃卡片）。
  - `edge_watcher` 判定“鼠标是否留在有效交互区”时，以真实物理坐标（逻辑宽度 × `dpi / 96.0` + `12px` 容差）为准。

---

## 五、完整 `config.toml` Schema（`%APPDATA%\EdgeWave\config.toml`）

首次启动自动创建并写入带中文注释的默认文件；任何缺失字段通过 `#[serde(default)]` 自动补全。

```toml
config_version = 1              # 配置文件结构版本
onboarding_completed = false    # 首次运行欢迎引导是否已完成（旧配置缺省视为 true）
diagnostic_logging = false      # 诊断日志开关（默认脱敏；也可设 EDGEWAVE_DIAGNOSTIC=1）

[edge]
side = "left"                   # "left" | "right"
primary_monitor_only = false    # false = 全部外边缘；true = 仅主显示器
trigger_width_px = 2            # 贴边触发区物理宽度 (px)
vertical_range = [0.16, 0.84]   # 触发区垂直覆盖比例 [上界, 下界]（预设：常规 16%–84% / 仅中部防误触 28%–72%；自定义保留不覆写）
release_guard_ms = 350          # 鼠标拖放松手短缓冲 (ms，0 关闭，上限 2000)
switch_to_running = false       # 点击无参普通桌面应用时优先切回已运行窗口（默认关闭；Shift 强制新开）
hover_delay_ms = 100            # 停靠多久后展开 (ms)
auto_hide_delay_ms = 250        # 离开交互区多久后收起 (ms)
cooldown_after_launch_ms = 400  # 启动后防重触发冷却 (ms)
ignore_fullscreen = true        # 全屏游戏/视频自动屏蔽
fullscreen_blacklist = []       # 免打扰名单（额外静默进程名）
hotkey = "Alt+Z"                # 全局搜索热键
hotkey_enabled = false          # 是否启用全局搜索热键（默认关闭）

[appearance]
theme = "auto"                  # "auto" | "dark" | "light"
language = "auto"               # "auto" | "zh-CN" | "en-US"
scrim_max_opacity = 0.56        # 贴边最深处羽化幕透明度 (0.2 ~ 0.8)
normalize_icons = true          # 图标视觉归一化
icon_style = "liquid_glass"     # "liquid_glass" | "squircle" | "original"
glass_density = "crystal"       # "crystal" | "balanced" | "minimal"（minimal 不做折射抓屏）
glass_reflection = "soft"       # "soft" | "crystal" | "subtle"
# reduce_motion = true          # 缺省 = 跟随系统；可显式 true / false
desktop_ambient = false         # 壁纸欣赏模式
ambient_clock_format = "auto"   # 空桌面时钟制式："auto"（跟随系统）| "24h" | "12h"
ambient_clock_only = false      # 空桌面纯时钟档：true 只显示时钟与日期，隐藏常用应用列表
follow_wallpaper_accent = false # 跟随壁纸主题色（默认关闭）
live_backdrop_refresh = false   # 动态壁纸实时跟随（默认关闭）
live_backdrop_interval_ms = 850 # 实时跟随节拍 (ms)，有效范围 250~5000；0 回退 850
rail_scrub_bubble = false       # 滑动字母显示气泡（默认关闭；托盘「外观与玻璃」可开关）
auto_power_saver = true         # 电池/节能自动省电（默认开启；绝不改写上方 glass_density 保存值）
wave_max_offset_px = 6.0        # 波浪最大水平弹出距离 (DIP)
wave_sigma_px = 46.0            # 波浪高斯扩散半宽 (DIP)
folder_hover_delay_ms = 150     # 悬停文件夹展开延迟 (ms)
exit_lock_ms = 180              # 斜向移出安全通道锁定时长 (ms)

[favorites]
apps = []

# [[custom_apps]]
# name = "示例工具"
# path = "D:\\Tools\\demo.exe"

[[folders]]
name = "下载"
kind = "directory"              # "directory" 真实目录 | "app_group" 虚拟应用分组
path = "%USERPROFILE%\\Downloads"
max_items = 15                  # 历史默认 15（或 0）运行时自动放宽至 80；硬上限 200
sort_by = ""                    # ""（默认按修改时间）| "modified" | "name"

[[folders]]
name = "文档"
kind = "directory"
path = "%USERPROFILE%\\Documents"
max_items = 15

[[folders]]
name = "图片"
kind = "directory"
path = "%USERPROFILE%\\Pictures"
max_items = 15

# C3：虚拟应用分组示例（无 path，按 app_names 引用已扫描应用）
# [[folders]]
# name = "工作"
# kind = "app_group"
# app_names = ["Visual Studio Code", "Windows Terminal"]
# max_items = 15
# sort_by = ""

[filters]
source = "desktop"              # "desktop" | "apps" / "all"（兼容旧值）
include_uwp = true              # 应用模式下是否扫描 UWP
exclude_keywords = ["Uninstall", "卸载", "Help", "帮助", "README", "说明", "Release Notes", "Documentation", "文档", "Repair", "修复"]
hidden_apps = []

[overrides]
# "NetEase Cloud Music" = { display_name = "网易云音乐", letter = "W" }
# "NetEase Cloud Music" = { aliases = ["网易云", "wangyiyun", "wyy"] }
# "NetEase Cloud Music" = { custom_icon = "D:\\\\Icons\\\\netease.png" }
```

### 5.1 `v1.2.0` Schema 口径补充

- **`appearance.live_backdrop_interval_ms`**：默认 `850`；`0` 回退 `850`，其余夹紧至 `250..=5000`（`config/ops.rs::normalize_live_backdrop_interval_ms`）。仅当显式 `live_backdrop_refresh = true` 且玻璃密度非 `minimal` 时生效；托盘「外观与玻璃 ▸ 动态壁纸玻璃刷新」提供关闭 / 省电 1.5s / 标准 0.85s（默认）/ 流畅 0.5s 的**四选一互斥单选**。`live_backdrop_refresh` 默认仍为 `false`；`minimal` 档永不抓取折射背景，且永不触发折射着色器的 `D3DCompile`。
- **`[[folders]] max_items` 有效默认 80**：`core/folder_reader.rs::effective_popover_max_items` 对历史默认 `0` / `15` 返回 `POPOVER_SCROLL_READ_CAP = 80`，其它显式值夹紧至 `1..=POPOVER_HARD_READ_CAP(200)`。`StaWorker` 只预解码前 `POPOVER_PREDECODE_LIMIT = 20` 项图标；读取上限 80/200 不等于全部预解码。弹出层按 `PopoverLayout.list_clip_rect` / `scroll_offset` / `max_scroll` 裁切、命中并滚动。
- **`app_group` 虚拟分组闭环**：`[[folders]]` 中 `kind = "app_group"`、无 `path`，`app_names` 保存应用显示名；解析时按名称忽略大小写匹配已扫描快照并去重，再按 `effective_popover_max_items(max_items)` 截断。`AppConfig::add_app_group(name, initial_app)` 新建（空名或与已有虚拟分组重名返回 `None`），`toggle_app_in_group_by_id` 加入/移出，`remove_app_from_group_by_id` 移出，`rename_folder_by_id` 对虚拟分组重名拒绝。增删改只原位写回配置并局部更新布局，不触发全盘重扫。右键菜单最多展示 6 个分组；虚拟分组内隐藏「移至回收站」，仅提供「从当前分组移除」。

### 5.2 `v1.2.1` Schema 口径补充

- **`appearance.rail_scrub_bubble`**：默认 `false`（**默认关闭**）；`config/ops.rs::toggle_rail_scrub_bubble` 原地取反并返回新值，托盘「外观与玻璃 ▸ 滑动字母显示气泡」为可勾选项。该开关仅控制字母轨滑选时是否显示当前字母气泡（`core/micro_ui.rs::RailBubbleState`），不影响波浪聚焦本身；关闭时不激活、不占动画帧、不进入绘制与窗口区域（`SetWindowRgn`）。
- **分组快速勾选组建模式（Group Picker）**：不引入新的配置键。模式由 `TopBarMode::EditAppGroup { group_id, group_name, initial_count }` 承载，进入路径为「新建分组成功 → 自动进入」与「弹出层右上角『管理』/ 分组右键『管理成员...』」；`initial_count` 用于退出时判断成员数是否变化，变化时才输出汇总 Toast（「已更新分组（N 项）」，英文按 1 / N 区分单复数）。组内成员顺序稳定，勾选与取消均为原位轻量保存，不触发全盘重扫。
- **`>6 app_group` 的菜单裁剪口径**：分组总数超过 6 时**不**由上游提前截断分组列表；右键菜单优先展示当前已加入的分组，并严格保留各分组的原始下标 `orig_idx`，确保「加入 / 移出」作用于正确分组。

### 5.3 `v1.3.0` Schema 口径补充与配置备份事务契约

- **`edge.release_guard_ms`**：默认 `350`；`0` 关闭松手短缓冲，其余夹紧至 `1..=2000`（`config/schema.rs::normalize_release_guard_ms`）。配合托盘「贴边唤出」的 `edge.vertical_range` 预设（常规 `[0.16, 0.84]` / 仅中部防误触 `[0.28, 0.72]`；自定义区间原样保留不覆写）共同降低误触。
- **`appearance.ambient_clock_format`**：默认 `"auto"`（跟随系统），可选 `"24h"` / `"12h"`；非法值告警仅含键名与回退值并 fail-closed 回退 `"auto"`。仅在 `appearance.desktop_ambient = true` 的空桌面欣赏态生效，托盘二级子菜单单选切换。
- **`appearance.ambient_clock_only`**：默认 `false`；开启后空桌面欣赏态只显示时钟与日期，隐藏分割线与常用应用列表。
- **`appearance.auto_power_saver`**：默认 `true`，托盘「系统与维护」可切换。`platform/power.rs` 仅调用本地只读 `GetSystemPowerStatus`：电池供电时动态壁纸刷新与取色轮询放慢至 `1.5s`；Windows 节能模式开启时运行态临时降级为 `minimal` 纯色并暂停动态刷新与动效，退出节能或插电自动恢复，运行态降级**绝不改写**用户保存的 `glass_density` 等外观配置。
- **`overrides.<name>.aliases`**：可选字符串数组（`core/config/aliases.rs`），命中中英文、全拼与首字母搜索；复用顶部原生单行输入框与 IME 编辑，空数组表示清除别名。
- **`overrides.<name>.custom_icon`**：可选字符串路径（`core/config/icon_overrides.rs`），支持 `.png` / `.ico` / `.exe`，按当前图标风格归一化；非法或缺失时回退原图标或字母兜底，单项缓存失效延后执行以避免闪烁。

**`ConfigBackupEnvelope` 与留底事务契约（`core/config_backup.rs`）**：

```toml
backup_format_version = 1       # 当前备份文件格式版本（CURRENT_BACKUP_FORMAT_VERSION）
exported_app_version = "1.3.0"  # 导出时的 EdgeWave 版本
exported_at_unix = 0            # 导出时间（Unix 秒）

[config]
# 完整 AppConfig（等价于 config.toml 内容），严格不包含 RecentLaunches 启动历史
```

- 导出为版本化 `.toml`，默认**不含个人最近启动记录 `recent_launches`**；格式版本或配置版本非法/超限时拒绝导入并给出可读错误；未知配置键仅记录键名并在导入前预览提示与忽略。
- 导入前给出数量差异与失效路径预览；导入前自动留底至 `%APPDATA%\EdgeWave\backups\`，采用原子写入 + 写后校验 + 失败自动回滚，并支持随时「恢复导入前备份」。
- 「检查并修复失效路径…」跳过 UWP `shell:AppsFolder\...` 与虚拟分组，绝不静默删除配置项，支持逐项重定位自定义应用、真实目录与自定义图标路径。

### 5.4 `v1.4.0` Schema 口径补充：`edge.switch_to_running` 与切窗安全边界

- **`edge.switch_to_running`**：可选布尔值，默认 `false`（关闭）；`core/config/validate.rs` 的键名白名单接纳该键，旧配置缺省自动补 `false`，序列化往返保持原值。可在原生设置面板第 2 页（内容与习惯，`SettingsHitId::SwitchToRunningToggle`）一键开关；该开关只修改草稿并随「保存」写盘，不触发重新扫描。
- **切窗语义与适用边界**：开启后，左键点击（或 `Enter` 启动）无参普通桌面 `.exe` 或无参 `.lnk` 程序时，先解析快捷方式得到真实 `.exe`（`platform::app_scanner::resolve_shortcut_target`）并规范化完整路径，再按系统 Z 序从前到后查找首个匹配该完整路径的正常窗口；命中后从最小化还原（`IsIconic` → `SW_RESTORE`）并 `BringWindowToTop` / `SetForegroundWindow` 切回前台。仅匹配完整 exe 路径，绝不按同名不同目录匹配；跳过隐藏窗、仅工具窗（`WS_EX_TOOLWINDOW` 且无 `WS_EX_APPWINDOW`）、`WS_EX_NOACTIVATE` / `WS_EX_TRANSPARENT` 窗、DWM cloaked（非当前虚拟桌面）窗、空标题窗、非最小化且小于 `40px` 的窗口，以及 `Progman` / `WorkerW` / 任务栏 / 输入切换 / `Windows.UI.Core.CoreWindow` / EdgeWave 自身 `EdgeWaveOverlayWindow`、`EdgeWaveSettingsWindow` 等忽略类。UWP（`shell:`）、目录、`.url`、普通文档、带启动参数的 `.lnk`、管理员运行（`as_admin`）与自身进程一律不参与切回。
- **强制新开与安全回退**：`Shift + 左键`、`Shift + Enter` 以及右键「打开新实例 / Open New Instance」在开启该选项时强制新开新实例，不进入切窗路径；未命中窗口、UIPI 拒绝前台激活或受限时安全返回 `false`，回退原启动器正常 `ShellExecuteW` 拉起，不杀进程、不重启宿主、不注入、不常驻线程/定时器。
- **`config/validate.rs` 拆分**：`v1.4.0`（G1）将 `core/config/schema.rs` 中的配置键白名单校验与无效字段值告警移至 `config/validate.rs`，`schema.rs` 保留结构与默认值、归一化逻辑；纯拆分零行为变化，`edge.switch_to_running` 已纳入白名单校验。
