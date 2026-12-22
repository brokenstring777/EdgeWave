# 02 — 纯 Rust 原生架构、模块边界与数据契约

> 本文档锁定 **100% 纯 Rust（无 Node / 无 WebView / 无第三方 GUI 框架）** 的极简架构、目录结构、线程通信模型与配置 Schema。DeepSeek 在编写任何文件前必须核对本契约。

---

## 一、极简依赖锁定（`Cargo.toml`）

整套工程直接依赖 **5 个 crate**（`serde`、`toml`、`pinyin`、`png`、`windows`；`Cargo.lock` 锁定图中含传递、平台与构建依赖共 45 个第三方包，见 `THIRD-PARTY-NOTICES.txt`），编译快、零前端构建链。Release 单 `.exe` 实测约 **2.25 MiB**（`v1.1.1` 正式包 `2,361,856` 字节）；静默内存原定目标约 **10–20 MB 未达成**——`v1.1.1` 实测隐藏冷启动静置工作集约 **61.70 MiB**（私有约 **59.86 MiB**），12.002 s CPU 时间增量实测读数 `0.000 ms`（单核/整机读数 `0.000%`，低于本机 15.625 ms 记账粒度 1 tick，理论上限单核 `<0.130%`，不等同于绝对 0% CPU），以 README「实测性能」为准：

```toml
[package]
name = "edgewave"
version = "1.1.1"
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
├── README.md                        # 中文公开说明
├── README.en.md                     # 英文公开说明
├── LICENSE                          # MIT 许可证
├── THIRD-PARTY-NOTICES.txt          # 第三方许可声明
├── build.rs                         # 从 Cargo.toml 版本派生并嵌入图标与 Windows 版本资源
├── assets/                          # 图标与由 build.rs 填充的 .rc 模板
├── .github/workflows/               # CI 与仅上传 artifact 的发版构建
│   ├── ci.yml
│   └── release-build.yml
├── scripts/
│   └── build-release.ps1            # 先校验后压缩的本地路径脱敏打包脚本
├── docs/                            # 架构与技术规范文档
│   ├── 01-PRD-AND-UX.md
│   ├── 02-ARCHITECTURE-AND-CONTRACTS.md
│   ├── 03-WINDOWS-NATIVE-SPEC.md
│   └── screenshots/                 # RC1 实机展示图
├── Cargo.toml
└── src/
    ├── main.rs                      # #![windows_subsystem = "windows"]、DPI 初始化、装配启动
    ├── app.rs                       # 主 UI 状态协调器（连接 core、platform、render）
    │
    ├── core/                        # 【纯 Rust，零 unsafe，零 windows 导入，100% cargo test】
    │   ├── mod.rs
    │   ├── model.rs                 # AppEntry / FolderSpec / FolderItem / LauncherSnapshot / Rect
    │   ├── app_dedup.rs             # 桌面、开始菜单、UWP 与自定义项的来源优先级去重
    │   ├── config.rs                # config.toml 读写、环境变量展开、默认配置生成、安全写回
    │   ├── context_menu.rs          # 右键菜单模型、布局、命中测试与动作裁剪
    │   ├── logger.rs                # 轻量线程安全文件日志（%LOCALAPPDATA%\EdgeWave\logs\）
    │   ├── pinyin_index.rs          # 中英文首字母归类、多音字表、A–Z 分组、拼音过滤
    │   ├── icon_normalize.rs        # 图标光学归一化（幽灵Alpha修复、裁边、方底圆角、居中缩放、软影）
    │   ├── folder_reader.rs         # 读取真实目录前 N 个文件（按修改时间倒序，滤系统隐藏项）
    │   ├── qyin_glass.rs            # 青音玻璃 2.0 纯逻辑：密度/反光档位、抓屏开关、动效与弹簧状态
    │   ├── search.rs                # 全局热键解析与拼音/关键词实时搜索
    │   ├── theme_luminance.rs       # 壁纸亮度与主题色采样、迟滞阈值、UWP 过滤
    │   ├── wave_physics.rs          # 高斯波浪状态机、帧率无关指数阻尼、斜向移出安全通道锁
    │   └── layout.rs                # 纯数学布局计算（左右镜像、垂直锚定、命中测试 HitTarget）
    │
    ├── platform/                    # 【Win32 / COM 系统层，隔离 unsafe】
    │   ├── mod.rs
    │   ├── monitor.rs               # EnumDisplayMonitors 多屏物理坐标、DPI 与外边缘拓扑
    │   ├── fullscreen.rs            # SHQueryUserNotificationState + 全屏窗口/黑名单检测 + 桌面露出检测
    │   ├── edge_watcher.rs          # 30 Hz GetCursorPos 后台线程（唤醒/自动收起/外部点击/配置热重载）
    │   ├── desktop_watcher.rs       # 桌面目录变更通知监听，向重置扫描队列投递事件
    │   ├── app_scanner.rs           # 开始菜单 .lnk 扫描（M1）+ shell:AppsFolder UWP 扫描（M5）
    │   ├── icon_cache.rs            # IShellItemImageFactory 图标提取、归一化与 PNG 缓存
    │   ├── worker.rs                # 后台 STA 工作线程、有界合并队列、应用扫描/文件夹/壁纸采样任务
    │   ├── launcher.rs              # ShellExecuteW 启动 / 管理员运行 / 资源管理器定位 / UWP 激活
    │   ├── shell_menu.rs            # IContextMenu 系统右键菜单桥接与命令分发
    │   ├── tray.rs                  # 原生 Shell_NotifyIconW 托盘图标 + 纯中文 TrackPopupMenuEx
    │   ├── wallpaper.rs             # 读取当前壁纸边缘平均亮度（theme = "auto" 自适应明暗）
    │   └── autostart.rs             # HKCU\...\Run 开机自启读写
    │
    └── render/                      # 【GPU 图形渲染层，隔离 D3D11/Direct2D/DirectWrite/DirectComposition】
        ├── mod.rs
        ├── dcomp_device.rs          # D3D11 + DXGI SwapChain + DirectComposition + D2D1 DeviceContext
        ├── glass_renderer.rs        # 青音玻璃 2.0 原生 D3D11/HLSL 真实折射、抓屏纹理生命周期
        ├── text_cache.rs            # DirectWrite Factory + 预创建 TextFormat（zh-cn，Grayscale）
        ├── bitmap_cache.rs          # PNG 解码 -> 预乘 BGRA -> ID2D1Bitmap GPU 缓存（自动重建）
        ├── palette.rs               # 深色/浅色无框羽化色板与阴影颜色定义
        ├── painter.rs               # 无框羽化幕、波浪字母、气泡、列表行、文件夹浮层、右键菜单绘制
        └── window.rs                # Win32 无焦点置顶窗口创建、WndProc 消息分发、按需帧定时器
```

---

## 三、线程模型与通信契约（零死锁、零主线程阻塞）

整个进程严格限制为 **3 条清晰职责的线程**，通过 `std::sync::mpsc::Sender<AppEvent>` + `PostMessageW(hwnd, WM_APP_WAKE, 0, 0)` 单向通知主 UI 线程，绝不使用复杂异步运行时（不需要 Tokio！）：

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
[edge]
side = "left"                   # "left" | "right"
trigger_width_px = 2            # 贴边触发区物理宽度 (px)
vertical_range = [0.16, 0.84]   # 触发区垂直覆盖比例 [上界, 下界]
hover_delay_ms = 100            # 停靠多久后展开 (ms)
auto_hide_delay_ms = 250        # 离开交互区多久后收起 (ms)
cooldown_after_launch_ms = 400  # 启动后防重触发冷却 (ms)
ignore_fullscreen = true        # 全屏游戏/视频自动屏蔽
fullscreen_blacklist = []       # 额外静默进程名，如 ["cs2.exe"]
hotkey = ""                     # 可选热键（M6），如 "Alt+Z"，空字符串为禁用

[appearance]
theme = "auto"                  # "auto" | "dark" | "light"
scrim_max_opacity = 0.56        # 贴边最深处羽化幕透明度 (0.2 ~ 0.8)
normalize_icons = true          # 开启图标视觉归一化（裁边 + 方底微圆角 + 软投影）
desktop_ambient = false         # 壁纸欣赏模式（M6）：桌面全露时左侧无框显示极简时钟与常用
wave_max_offset_px = 18.0       # 波浪最大水平弹出距离 (DIP)
wave_sigma_px = 46.0            # 波浪高斯扩散半宽 (DIP)
folder_hover_delay_ms = 150     # 悬停文件夹展开延迟 (ms)
exit_lock_ms = 180              # 斜向移出安全通道锁定时长 (ms)

[favorites]
apps = [
  "Microsoft Edge",
  "微信",
  "Visual Studio Code",
  "Windows Terminal",
]

# 手动补充的绿色便携软件
# [[custom_apps]]
# name = "示例工具"
# path = "D:\\Tools\\demo.exe"

[[folders]]
name = "桌面"
kind = "directory"
path = "%USERPROFILE%\\Desktop"
max_items = 15

[[folders]]
name = "下载"
kind = "directory"
path = "%USERPROFILE%\\Downloads"
max_items = 15

[filters]
include_uwp = true              # 是否扫描 Microsoft Store / UWP 应用（M5）
exclude_keywords = [
  "Uninstall", "卸载", "Help", "帮助", "README", "说明",
  "Release Notes", "Documentation", "文档", "Repair", "修复"
]
hidden_apps = []                # 右键“隐藏此应用”自动写入此处

[overrides]
# 按原名覆写展示名或分组字母，例：
# "NetEase Cloud Music" = { display_name = "网易云音乐", letter = "W" }
```
