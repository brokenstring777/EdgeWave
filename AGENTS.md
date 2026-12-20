# EdgeWave — DeepSeek / AI 开发全局准则（AGENTS.md）

> **致 DeepSeek 与任何参与本项目开发的 AI 编程助手**：  
> **EdgeWave** 是一个 **100% 纯 Rust 原生（Direct2D 1.1 + DirectWrite + DirectComposition）** 构建的 Windows 11 无框羽化边缘波浪启动器——单 `.exe`、零 WebView2、零 Electron、兼容 WinRust、极致展示桌面壁纸与美学细节。  
> 开始任何编码任务前，**必须先阅读本文件与当前里程碑对应的规格文档**，严格遵守以下架构边界与红线。

---

## 一、角色分工与文档导航

本项目采用 **“架构师把关（Gemini）+ 主力执行（DeepSeek）”** 的双模型协作模式：
- **所有架构边界、视觉模型、数据结构、Win32/D2D 管线规范已由架构师锁定在以下文档中**；DeepSeek 负责按规格高精度实现代码、补全单元测试与修复编译报错。
- **未经明确指令，禁止擅自更换技术栈、引入 GUI 框架（如 Tauri / egui / iced / GPUI / Slint）或擅自修改模块分层。**

| 文档 | 权威范围 | 何时必读 |
| :--- | :--- | :--- |
| `docs/01-PRD-AND-UX.md` | 无框羽化美学、去盒化视觉规范、状态机、高斯波浪公式、斜向移出锁定、图标归一化、桌面欣赏态、合规红线 | 编写布局、动效、绘制、交互前 |
| `docs/02-ARCHITECTURE-AND-CONTRACTS.md` | 纯 Rust 极简依赖清单、分层目录、`core/` 纯逻辑模型、线程与消息通道契约、`config.toml` Schema | 新建模块、调整数据结构或配置前 |
| `docs/03-WINDOWS-NATIVE-SPEC.md` | DirectComposition + Direct2D 1.1 + DirectWrite 渲染管线、DPI、Grayscale 抗锯齿、SwapChain 安全 Resize、COM STA 扫描与图标缓存、12 大避坑表 | 编写或调试 `src/platform/` 与 `src/render/` 时 |

---

## 二、不可违背的 10 条工程红线

1. **100% 纯 Rust 原生，零前端/WebView 依赖**：严禁引入 Node.js、Tauri、WebView2、Electron 或任何第三方重型 GUI 框架。全部图形渲染统一走 `windows` crate 的 **Direct3D11 + DXGI + DirectComposition + Direct2D 1.1 + DirectWrite**。
2. **绝不触碰系统外壳**：不修改 `HKLM`、不替换 `explorer.exe`、不与 WinRust 争抢任务栏。窗口必须设置 `WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE`（绝不混用 `WS_EX_LAYERED`）。
3. **严禁使用全局低级鼠标钩子（`WH_MOUSE_LL`）**：边缘唤醒、自动收起与外部点击检测统一由 `platform/edge_watcher.rs` 的 30Hz `GetCursorPos` 轮询线程通过 `PostMessageW` 驱动，保证零杀软误报、零鼠标卡顿。
4. **纯逻辑与 `unsafe` 彻底物理隔离**：
   - `src/core/` 目录下**禁止出现任何 `unsafe` 代码或 `windows` crate 导入**！波浪物理、斜向移出锁、布局坐标与命中测试、拼音分组、图标视觉归一化、配置读写全部位于 `core/`，必须可脱离 Windows GUI 直接通过 `cargo test` 完整测试。
   - 全部 `unsafe` Win32/COM/D2D 调用严格收口在 `src/platform/` 与 `src/render/` 内。
5. **按需渲染，静默 0% CPU/GPU**：面板收起态（`Collapsed`）必须 `SW_HIDE` 且停止渲染定时器；展开态仅在波浪/入场动画未收敛时以帧循环驱动，所有弹簧/阻尼进入误差阈值（`0.05px`）后**立刻停帧休眠**，禁止后台空转 `Present`。
6. **GDI / COM / DXGI 资源零泄漏与安全 Resize**：
   - `IShellItemImageFactory::GetImage` 返回的 `HBITMAP` 必须立即用 RAII `HBitmapGuard` 包装并在 `Drop` 时 `DeleteObject`。
   - 调用 `IDXGISwapChain::ResizeBuffers` 前**必须**先 `d2d_ctx.SetTarget(None)` 并释放旧目标 `ID2D1Bitmap1`。
   - 后台扫描与图标提取必须运行在独立 **STA COM 线程**（`COINIT_APARTMENTTHREADED`），禁止阻塞主 UI 渲染线程。
7. **透明合成画质铁律**：
   - 启动入口 `main()` 第一行必须启用 `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`。
   - 透明 DirectComposition 表面文字抗锯齿**必须**使用 `D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE`（严禁 ClearType 防止彩边）。
   - 上传 PNG 图标至 `ID2D1Bitmap` 前**必须**完成 Premultiplied Alpha 预乘且通道顺序为 BGRA。
8. **中文优先与合规原创**：界面文案、右键菜单、托盘菜单全部使用简体中文；软件索引兼容英文首字母与汉字拼音首字母。对外名称统一为 **EdgeWave**，严禁在代码、注释、文案或资源中出现任何抄袭/冒用其他启动器商标或复用第三方素材的行为。
9. **失败优雅降级，绝不静默崩溃**：单个 `.lnk` 损坏、某个图标提取失败、配置目录缺失、甚至显卡重置（`D2DERR_RECREATE_TARGET`）都必须安全跳过或自动重建，并记录日志到 `%LOCALAPPDATA%\EdgeWave\logs\edgewave.log`，绝不允许 `unwrap()` 击穿主循环。
10. **严格按里程碑单步推进**：一次只做一个里程碑（M0 → M6），禁止偷跑后续功能。每完成一个里程碑，必须通过 `cargo test` 与 `cargo check`，再提交给架构师（Gemini）Code Review 放行。

---

## 三、代码体量与风格约束

- **单文件上限 350 行**（超过即拆分，保持上下文短小清晰、便于 Review 和返工）。
- **控制依赖数量**：`Cargo.toml` 保持极致精简（核心仅 `windows`、`serde`、`toml`、`pinyin`、`png`），未经架构师批准不得私自新增 crate。
- **不猜 API 签名**：写 `windows` crate 调用时若不确定 0.58.x 具体参数类型（如 `Option` / `PCWSTR` / `BOOL`），以本地 `cargo check` 编译器反馈为准小步验证，禁止盲写大段未编译代码。

---

## 四、双模型协作标准循环

1. **派工（DeepSeek）**：按本地里程碑规格与当前阶段需求派发任务给 DeepSeek（编码用 **DeepSeek-V3**，解疑难 Win32/D2D 报错用 **DeepSeek-R1**）。
2. **自检**：本地运行 `cargo test`、`cargo check` 与 `cargo run` 验证基本运行效果。
3. **审查（Gemini 架构师）**：告诉架构师“Mx 写完了，帮我 Review”，架构师直接读取本地代码审计 `unsafe`、资源泄漏、渲染画质与交互手感，必要时产出最小返工指令交回 DeepSeek 修改。
4. **锁版**：验收通过后 `git commit`，新开会话推进下一个里程碑。
