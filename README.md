# EdgeWave

**简体中文** | [English](./README.en.md)

> **把桌面还给壁纸，把应用放在指尖。**  
> 专为 Windows 11 打造的轻量级纯 Rust 原生边缘启动器——单文件 `.exe`，零 WebView2 / Electron，不替换 `explorer.exe`。

| 蓝夜雨景 · 首页 `★ 常用`、弹出文件夹与极简搜索入口 | 红夜雨景 · 字母轨波浪滑选与青音液态玻璃 2.0 真实折射 |
| :---: | :---: |
| ![EdgeWave 蓝夜雨景：首页常用、弹出文件夹与搜索入口](docs/screenshots/preview-blue.jpg) | ![EdgeWave 红夜雨景：字母轨波浪滑选与青音液态玻璃折射](docs/screenshots/preview-red.jpg) |

---

## 核心特性

- **贴边波浪拼音滑选**：鼠标轻触屏幕左/右边缘即可无框羽化展开，沿 A–Z / `#` / `★` 字母轨滑动时以高斯物理波浪展开软件清单，支持英文首字母与汉字拼音首字母。
- **弹出文件夹**：常用目录（默认下载、文档、图片，自动兼容 OneDrive 重定向）悬停即展开预览，并具备斜向移出防误收锁定。
- **键鼠两栖拼音搜索**：点击展开面板右上角放大镜图标，或启用并按下全局搜索热键（默认 `Alt+Z`，初始关闭避免冲突，可在托盘一键开关/重录）即可进入拼音首字母或关键词实时搜索；支持方向键、回车启动、`Esc` 逐级退出。
- **青音液态玻璃 2.0（原生 D3D11 折射）+ 三档视觉密度**：
  - `crystal`（默认，晶莹玻璃）：原生 D3D11 / HLSL 光学折射与通透高光。
  - `balanced`（轻盈玻璃）：字母轨、搜索胶囊、弹出文件夹与右键菜单保留 D3D11 真实折射；普通应用/文件夹行常态仅保留极弱底座，悬停、按压或聚焦时显现完整折射胶囊。
  - `minimal`（极简羽化，**不抓屏**）：彻底关闭屏幕背景抓取与 D3D11 折射，仅使用羽化幕与轻量 D2D 半透明表面/悬停胶囊。
  - 默认开箱视觉配置：`glass_density = "crystal"`、`glass_reflection = "soft"`（柔和反光）、`follow_wallpaper_accent = false`（均可在托盘「外观与玻璃」子菜单实时切换）。
- **壁纸自适应与壁纸欣赏态**：支持根据壁纸明暗自动切换浅色/深色主题，可选开启「跟随壁纸主题色」（默认关闭，兼容静态/幻灯片/动态壁纸变化）；可选开启「壁纸欣赏模式」，纯桌面露出时以无暗幕极简时钟与 `★ 常用` 呈现。
- **桌面双来源去重与右键管理**：可在「桌面模式」与「应用模式（桌面 + 开始菜单 + 可选 Microsoft Store UWP）」之间切换，自动去重合并同名快捷方式；支持收藏固定与排序、隐藏/恢复、系统右键菜单。
- **原生与轻量**：100% 纯 Rust（Direct3D 11 + DXGI + DirectComposition + Direct2D 1.1 + DirectWrite），`WS_EX_NOREDIRECTIONBITMAP` 透明无框窗口，不使用全局低级鼠标钩子（`WH_MOUSE_LL`），全屏游戏/视频自动免打扰。

---

## 快速开始

1. 从 Release 页面下载 `EdgeWave-v1.0.0-rc.1-windows-x64.zip`，解压至任意固定目录（例如 `D:\Apps\EdgeWave\`）。
2. 核对校验值（可选）：将 `SHA256SUMS.txt` 与压缩包放在同一目录，运行 `certutil -hashfile EdgeWave-v1.0.0-rc.1-windows-x64.zip SHA256` 比对。
3. 双击运行 `EdgeWave.exe`。首次启动会在系统托盘出现蓝色波浪徽章，并在展开面板时显示一次轻量欢迎引导；默认不开启开机自启、不强占全局热键。
4. 如需开机自动启动，右键系统托盘图标勾选「登录 Windows 后自动启动」。

> **系统要求**：Windows 11（x64，推荐开启硬件加速 GPU）。

---

## 鼠标与键盘操作速查

| 操作 | 行为 |
| :--- | :--- |
| 鼠标移至屏幕左/右触发边（默认左侧 2px） | 停靠约 100ms 后平滑展开面板 |
| 沿字母轨上下滑动 | 高斯波浪实时聚焦对应首字母分组与 `★ 常用` |
| 悬停文件夹项 | 约 150ms 后展开弹出文件夹内容 |
| 左键点击应用 / 文件 | 启动目标并自动收起面板 |
| 右键应用 / 文件夹 / 面板空白 | 固定或移出 `★ 常用`、排序、隐藏、更多系统选项 |
| 点击展开面板右上角放大镜图标 / 启用并按下搜索热键（默认 `Alt+Z`） | 进入拼音/关键词实时搜索 |
| `↑` / `↓`、`Enter`、`Esc` | 移动选中项、启动当前项、清空搜索或收起面板 |
| 鼠标移出交互区 | 延迟约 250ms 后自动收起 |

### 系统托盘菜单

右键右下角 EdgeWave 蓝色波浪托盘图标可访问全部设置：

- **快捷控制**：立即展开面板、暂停边缘唤醒、全屏免打扰、启用/更改搜索热键。
- **内容管理**：添加快捷方式到 `★ 常用`、添加到面板、添加常用文件夹、移除自定义快捷方式（存在手动添加项时显示，支持清理已失效项）。
- **应用来源**（二级子菜单）：桌面模式、应用模式、是否包含微软商店应用（UWP）。
- **外观与玻璃**（二级子菜单）：视觉密度（极简羽化 / 轻盈玻璃 / 晶莹玻璃）、反光强度（晶莹 / 柔和 / 微光）、主题模式（跟随壁纸自动 / 浅色 / 深色）、图标液态玻璃底座、跟随壁纸主题色、壁纸欣赏模式。
- **屏幕侧边 / 恢复已隐藏项目**（二级子菜单）：切换左/右侧贴边，逐项或一键恢复隐藏项目。
- **维护与退出**：刷新应用与图标、打开配置文件、打开日志目录、登录 Windows 后自动启动、退出 EdgeWave。

---

## 隐私与数据透明声明

- **100% 本地离线运行**：零遥测、零统计上报、零联网请求。所有配置、图标缓存与日志仅保存在本机。
- **严格区分「屏幕背景折射采样」与「壁纸层取色」**：
  - **屏幕背景折射采样**：仅在 `crystal`（晶莹玻璃）与 `balanced`（轻盈玻璃）档位下，在面板展开前瞬时抓取触发侧边缘窄条带图像，仅在内存中交给 GPU 进行高斯模糊与光学折射合成，**不写入磁盘、不上传、不持久保存**。切至 `minimal`（极简羽化，不抓屏）后**彻底关闭抓屏路径**。
  - **壁纸层取色**：仅在开启「主题：跟随壁纸自动」或「跟随壁纸主题色」时读取桌面壁纸层用于计算明暗与配色，**不抓取前台应用窗口内容**。
- **日志脱敏与轮转**：默认日志保存在 `%LOCALAPPDATA%\EdgeWave\logs\edgewave.log`，默认开启路径脱敏并对单文件做 `1 MiB` 自动轮转；需要排查故障时，可在配置中主动开启 `diagnostic_logging = true`（或环境变量 `EDGEWAVE_DIAGNOSTIC=1`）进入诊断模式。
- **无全局键盘/鼠标钩子**：边缘唤醒采用轻量级 30Hz `GetCursorPos` 轮询，不使用 `WH_MOUSE_LL` 或键盘钩子。

---

## 实测性能

> 以下数据为 `v1.0.0-rc.1` Release 产物的实机隔离采样结果（严禁理解为“绝对 0% CPU”；隐藏态完全停帧休眠、仅维持轻量边缘位置检测与低常驻内存）。

- **测试环境**：Windows 11 家庭版 x64（Build 26300）· 2560×1600 @ 192 DPI（200%）· AMD Ryzen 7 8845H（16 逻辑核心）· D3D11 硬件加速已启用（Radeon 780M / RTX 4070 Laptop GPU，桌面存在动态壁纸实时帧；基准采样时启用了 `glass_density = "crystal"`、`glass_reflection = "crystal"`、`theme = "auto"`、`follow_wallpaper_accent = true`。当前默认开箱配置已定稿为 `glass_density = "crystal"`、`glass_reflection = "soft"`、`follow_wallpaper_accent = false`，均可在托盘「外观与玻璃」子菜单实时切换）

| 指标 | 实测值 | 说明 |
| :--- | :--- | :--- |
| `.exe` 单文件体积 | `1.89 MB`（`1,981,952` 字节） | `opt-level = "s"`, `lto = true`, `strip = true` |
| 发布压缩包 `.zip` 体积 | 约 `0.84 MB` | 含 `EdgeWave.exe`、`README.md`、`LICENSE`、`THIRD-PARTY-NOTICES.txt`；精确字节数与 SHA-256 见 Release 页与 `SHA256SUMS.txt` |
| 展开冒烟工作集内存（`--smoke-ms 4000 --show`） | `90.85 MB`（Private `89.37 MB`） | 全新空配置启动（扫描 18 项桌面图标）并展开面板中段采样 |
| 隐藏静置工作集内存 | `57.04 MB`（Private `61.67 MB`） | 隐藏态停帧休眠，12.0 秒采样前后无增长 |
| 隐藏静置 CPU 时间增量 | `62.5 ms / 12.0 s` | 占单核约 `0.52%`（16 逻辑核心总计约 `0.033%`），仅维持轻量边缘轮询与默认壁纸监听 |
| GDI / USER 句柄数 | `49 / 11`（展开态 USER `15`） | 12.0 秒静置采样增量 `ΔGDI = 0, ΔUSER = 0` |
| `WM_CLOSE` 退出残留 | `64 ms` 干净退出（`ExitCode = 0`） | 无残留新进程，默认日志脱敏检查 `0` 处个人路径泄露 |

---

## 未签名二进制透明说明

`v1.0.0-rc.1` 发行包中的 `EdgeWave.exe` **目前未经代码签名证书（EV/OV Authenticode）签名**，首次运行时 Windows SmartScreen 可能会提示「未知发布者」。

建议做法：
1. 核对 Release 页面与 `dist/SHA256SUMS.txt` 中的 SHA-256 哈希；
2. 若希望完全自行审计与编译，请按下方步骤直接从源码构建。

---

## 从源码构建

### 环境要求

- Windows 10/11（x64）
- Rust 稳定版工具链（`x86_64-pc-windows-gnu` 或 `x86_64-pc-windows-msvc`）
- PowerShell 5.1 或 PowerShell 7+

> `build.rs` 优先调用系统中已有的 `windres` / `x86_64-w64-mingw32-windres` / `llvm-windres`（或 MSVC `rc.exe`）；若环境中未安装资源编译器，会自动回退至内置纯 Rust x86_64 COFF 资源生成器，无需额外依赖即可将 `assets/edgewave.ico` 与版本信息完整嵌入 `.exe`。

### 构建与打包命令

```powershell
# 运行单元测试与静态检查
cargo test
cargo clippy --all-targets -- -D warnings

# 可复现 Release 打包（自动映射构建路径、生成 zip / SHA256SUMS 并执行 VersionInfo 与零路径泄露扫描）
pwsh -File .\scripts\build-release.ps1
```

产物输出至 `dist/`：
- `dist/EdgeWave-v1.0.0-rc.1-windows-x64.zip`
- `dist/EdgeWave-v1.0.0-rc.1-windows-x64/EdgeWave.exe`
- `dist/SHA256SUMS.txt`

---

## 干净卸载

EdgeWave 不修改 `HKLM` 注册表，不安装系统服务或驱动程序。卸载只需三步：

1. 若曾开启自启，先右键托盘取消勾选「登录 Windows 后自动启动」，并选择「退出 EdgeWave」。
2. 删除 `EdgeWave.exe`（及解压目录）。
3. （可选）删除配置与缓存目录：
   - `%APPDATA%\EdgeWave`（用户配置 `config.toml`）
   - `%LOCALAPPDATA%\EdgeWave`（图标缓存与运行日志）

---

## 致谢与许可证

- 本项目以 **MIT License** 开源，完整条款见 [LICENSE](./LICENSE)。
- 液态玻璃原生光学折射与动效模块（`src/core/qyin_glass.rs`、`src/render/glass_renderer.rs`）移植自 [`Qyin24/qyin-liquid-glass`](https://github.com/Qyin24/qyin-liquid-glass) **v2.0.0（MIT License）** 运行库源码；不含该仓库中任何 GPL-3.0-only v1.0 示例、HTML 预览页或第三方摄影素材。
- 完整第三方依赖与许可声明见 [THIRD-PARTY-NOTICES.txt](./THIRD-PARTY-NOTICES.txt)。
- 架构与技术规范文档归档于 [`docs/`](./docs/)。
