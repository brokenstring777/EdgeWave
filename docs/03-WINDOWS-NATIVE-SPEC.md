# 03 — Windows 原生渲染与底层实现规格（含 12 大避坑表）

> 本文档为 `src/render/` 与 `src/platform/` 的权威工程蓝图，覆盖 **DirectComposition + Direct2D 1.1 + DirectWrite** 透明渲染管线与 Win32/COM 系统集成细节，并在文末提供 **DeepSeek 12 大高频报错与画质坑纠偏清单**。

---

## 一、DirectComposition + Direct2D 1.1 无框透明渲染管线（`src/render/dcomp_device.rs`）

这是让 EdgeWave 实现 **“像素级羽化渐变、0 矩形边框感、120fps 丝滑波浪”** 的核心底座。Release 单 `.exe` 权威实测约 **2.36 MiB**（`v1.2.1` 正式包 `2,477,056` 字节）；常驻内存按 `v1.2.1` 实测口径记录：隐藏冷启动静置工作集约 **61.74 MiB**、私有约 **59.16 MiB**；早期 `~15 MB` 内存目标未达成，详见 README「实测性能」。严格按以下 7 步初始化：

### 1.1 进程 DPI 与窗口创建（`src/main.rs` & `src/render/window.rs`）
1. `main()` **第一行**调用：
   ```rust
   unsafe { let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
   ```
2. 注册窗口类（`RegisterClassExW`），`hbrBackground` 设为 `HBRUSH(null_mut())`（禁用 GDI 背景擦除，杜绝闪烁）。
3. 调用 `CreateWindowExW`：
   - **扩展样式 `dwExStyle`**：`WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE`
   - **样式 `dwStyle`**：`WS_POPUP`
   - ⚠️ **严禁同时使用 `WS_EX_LAYERED` 与 `WS_EX_NOREDIRECTIONBITMAP`**！
   - 初始不可见（不带 `WS_VISIBLE`），启动即处于隐身待机态。

### 1.2 D3D11 + Direct2D 1.1 + DirectComposition 设备链
1. **D3D11 设备**：调用 `D3D11CreateDevice`（先尝试 `D3D_DRIVER_TYPE_HARDWARE`，失败自动降级 `D3D_DRIVER_TYPE_WARP`），Flags 必须包含 **`D3D11_CREATE_DEVICE_BGRA_SUPPORT`**。
2. **DXGI 设备与工厂**：`d3d_device.cast::<IDXGIDevice>()` → `GetAdapter()` → `GetParent::<IDXGIFactory2>()`。
3. **Direct2D 1.1 工厂与上下文**：
   - `D2D1CreateFactory::<ID2D1Factory1>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)`
   - `d2d_factory.CreateDevice(&dxgi_device)` → `ID2D1Device`
   - `d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)` → `ID2D1DeviceContext`
   - 立刻配置：`d2d_ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE)`（透明表面严禁 ClearType！）。
4. **DXGI Composition SwapChain**：调用 `dxgi_factory.CreateSwapChainForComposition(&dxgi_device, &desc, None)`：
   ```rust
   let desc = DXGI_SWAP_CHAIN_DESC1 {
       Width: width_px.max(1),
       Height: height_px.max(1),
       Format: DXGI_FORMAT_B8G8R8A8_UNORM,
       Stereo: BOOL(0),
       SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
       BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
       BufferCount: 2,
       Scaling: DXGI_SCALING_STRETCH,
       SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
       AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
       Flags: 0,
   };
   ```
5. **绑定 DirectComposition 视觉树**：
   - `DCompositionCreateDevice::<_, IDCompositionDevice>(&dxgi_device)`
   - `dcomp.CreateTargetForHwnd(hwnd, true)` → `target`
   - `dcomp.CreateVisual()` → `visual`
   - `visual.SetContent(&swap_chain)` → `target.SetRoot(&visual)` → `dcomp.Commit()`
6. **绑定 BackBuffer 到 D2D1 Target**：
   - `swap_chain.GetBuffer::<IDXGISurface>(0)`
   - 用 `D2D1_BITMAP_PROPERTIES1`（`Format: DXGI_FORMAT_B8G8R8A8_UNORM`, `AlphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED`, `bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW`, `dpiX: dpi_f32, dpiY: dpi_f32`）调用 `d2d_ctx.CreateBitmapFromDxgiSurface`
   - `d2d_ctx.SetTarget(&target_bitmap)`，并同步 `d2d_ctx.SetDpi(dpi_f32, dpi_f32)`（此后所有绘制坐标均直接使用清晰的逻辑 DIP！）。
7. **每帧渲染与安全 Resize / 设备丢失恢复**：
   - **渲染**：`BeginDraw()` → `Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }))` → 绘制全部元素 → `EndDraw()` → `swap_chain.Present(1, DXGI_PRESENT(0))`。
   - **Resize（如弹出文件夹 360px ↔ 620px 或切换显示器 DPI）**：
     1. 先 `d2d_ctx.SetTarget(None)`；
     2. **显式 `drop(self.target_bitmap)`** 释放对 BackBuffer 的唯一引用；
     3. 调用 `swap_chain.ResizeBuffers(0, new_w_px, new_h_px, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))`；
     4. 重新从 `GetBuffer(0)` 创建 `target_bitmap` 并 `SetTarget`，同时调整 `SetWindowPos` 物理宽/高。
   - **设备丢失恢复**：若 `EndDraw` 或 `Present` 返回 `D2DERR_RECREATE_TARGET` / `DXGI_ERROR_DEVICE_REMOVED` / `DXGI_ERROR_DEVICE_RESET`，清空 `bitmap_cache` 中的 GPU 位图并重建整个 `DCompDevice`。

### 1.3 按需渲染帧循环（隐藏停帧；边缘监控仍为 30Hz 轮询）
- **Collapsed 态**：`ShowWindow(hwnd, SW_HIDE)`，杀死动画定时器 `KillTimer(hwnd, TIMER_ANIM)`，主线程彻底阻塞在 `GetMessageW`。
- 主线程停帧不等于整进程 0% CPU：独立边缘监控线程仍以约 30 Hz 执行 `GetCursorPos` 轮询（`v1.2.1` 实测隐藏冷启动静置 CPU 时间增量读数 `31.250 ms / 11.998 s`，单核 `0.2605%` / 整机 `0.01628%`；恰为 2 个 15.625 ms 记账 tick，理论上限单核 `<0.130%`，不代表绝对 0% CPU/GPU，见 README「实测性能」）。
- **Expanded 态**：
  - 每次 `WM_MOUSEMOVE`、状态变更或刚显示时，调用 `request_frame()` 启动高频定时器（如 `8ms`，配合 `Present(1, ...)` 自动锁定显示器原生 VSync 60/120/144Hz）。
  - 在每一帧绘制结束后检查 `wave.is_settled() && entrance_anim.is_settled()`：一旦全部收敛，立刻 `KillTimer(hwnd, TIMER_ANIM)` 进入静息等待！

---

## 二、Direct2D 无框美学绘制细节（`src/render/painter.rs` & `bitmap_cache.rs`）

1. **羽化渐隐幕**：用 `ID2D1GradientStopCollection` + `CreateLinearGradientBrush` 横向铺满窗口宽 `0..360` DIP（右侧模式镜像 `width..width-360`），`scrim_alpha` 乘以入场淡入系数 `enter_t`。
2. **PNG 图标上传 GPU（Premultiplied BGRA 铁律）**：
   - `png` crate 解码得到直通 RGBA 字节流。
   - 上传 `d2d_ctx.CreateBitmap` 前逐像素转换：
     ```rust
     let a = rgba[3] as u16;
     let r = (rgba[0] as u16 * a / 255) as u8;
     let g = (rgba[1] as u16 * a / 255) as u8;
     let b = (rgba[2] as u16 * a / 255) as u8;
     // 按 BGRA 写入目标缓冲（匹配 DXGI_FORMAT_B8G8R8A8_UNORM）
     bgra[0] = b; bgra[1] = g; bgra[2] = r; bgra[3] = rgba[3];
     ```
   - 绘制时采用 `D2D1_BITMAP_INTERPOLATION_MODE_LINEAR`（或 `D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC`），64px 缓存在 26 DIP 下极其锐利。
3. **文字弥散投影与超长省略**：
   - `IDWriteTextFormat` 设置 `SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)` 和 `SetTrimming`（字符级 `...` 省略符号，通过 `CreateEllipsisTrimmingSign` 创建）。
   - 绘制文字时先在 `(x, y + 1.0)` 用软影画刷绘一次，再在 `(x, y)` 用前景画刷绘一次。

---

## 三、平台系统层蓝图（`src/platform/`）

### 3.1 `platform/edge_watcher.rs` — 30Hz 轻量边缘守护线程
每 `33ms` 执行一轮：
1. 读取 `GetCursorPos(&mut pt)` 及鼠标三键状态 `GetAsyncKeyState(VK_LBUTTON | VK_RBUTTON | VK_MBUTTON)`。
2. **每 2 秒顺便检查一次 `config.toml` 的 `mtime`**，若变动则发送 `AppEvent::ConfigFileChanged` 触发热重载（无需 `notify` crate）。
3. **防误触逻辑**：
   - `Collapsed` 态：按下任意鼠标键（拖拽/滚屏/框选）时重置 `hover_start`；未按键且落在某外边缘显示器的 `[trigger_width_px, vertical_range]` 内持续达到 `hover_delay_ms`，且 `fullscreen::is_blocked()` 为 `false` → 发 `EdgeHoverTriggered`。
   - `Expanded` 态：若未暂停自动收起，光标在当前交互矩形（四周宽容外扩 `12px`）外且检测到鼠标按下边沿 → 立刻发 `OutsideClickTriggered`；光标在交互矩形外停留超 `auto_hide_delay_ms` → 发 `AutoHideTriggered`。
   - 所有事件发往 `mpsc::Sender<AppEvent>` 后立刻 `PostMessageW(hwnd, WM_APP_WAKE, WPARAM(0), LPARAM(0))` 唤醒主线程。

### 3.2 `platform/monitor.rs` — 多显示器物理外边缘拓扑
- `EnumDisplayMonitors` + `GetMonitorInfoW` 获取全部 `rcMonitor`；通过 `GetDpiForMonitor`（`MDT_EFFECTIVE_DPI`）获取每块屏独立 DPI。
- 拓扑过滤：对显示器 `A`，若存在另一显示器 `B` 满足 `|B.right - A.left| <= 8` 且 Y 区间重叠，则 `A` 的左边缘为内部拼接边，**不加入左侧可触发列表**；右边缘同理。

### 3.3 `platform/fullscreen.rs` — 全屏静默 + 桌面露出检测
- **全屏静默**：
  1. `SHQueryUserNotificationState` 仅在返回 `QUNS_RUNNING_D3D_FULL_SCREEN` / `QUNS_PRESENTATION_MODE` 时屏蔽；**明确不拦截 `QUNS_BUSY`**（任务栏自动隐藏时 Windows 会对所有普通最大化窗口返回 `QUNS_BUSY`，无边框全屏/视频由下方的 `!has_caption` 精确识别）。
  2. `GetForegroundWindow` 排除桌面壳类名（`Progman`, `WorkerW`, `Shell_TrayWnd`）与本程序自身 `HWND` 后，若其窗口矩形覆盖整个显示器且（无 `WS_CAPTION` 标题栏 或 进程名命中 `fullscreen_blacklist`）→ 屏蔽。
- **桌面露出检测（M6 壁纸欣赏态）**：当前台窗口类名为 `Progman` 或 `WorkerW`，且枚举可见顶层普通窗口无未最小化窗口遮挡触发侧条带时，判定 `desktop_exposed = true`。

### 3.4 `platform/app_scanner.rs` & `icon_cache.rs` — 扫描、归一化与缓存
- **本地化中文名**：通过 `SHCreateItemFromParsingName` → `IShellItem::GetDisplayName(SIGDN_NORMALDISPLAY)` 获取系统展示名（自动解析 `desktop.ini` 中文名，如“文件资源管理器”“记事本”），失败回退文件 stem。
- **UWP 补全（M5）**：`SHGetKnownFolderItem(&FOLDERID_AppsFolder, ...)` 枚举 `IEnumShellItems`，获取 `SIGDN_NORMALDISPLAY` 与 `SIGDN_PARENTRELATIVEPARSING`（AUMID），按标准化名称与 `.lnk` 去重。
- **图标提取 + 归一化流水线（独立 STA 线程）**：
  1. 缓存键 `fnv1a64(target + "|" + mtime + "|norm=" + normalize_icons)` → `%LOCALAPPDATA%\EdgeWave\icon-cache\<hash>.png`。命中直接返回路径！
  2. 未命中：`IShellItemImageFactory::GetImage(SIZE { cx: 64, cy: 64 }, SIIGBF_BIGGERSIZEOK | SIIGBF_ICONONLY)` → 立即装入 `HBitmapGuard`（`Drop` 调 `DeleteObject`）。
  3. `GetDIBits` 提取 32-bit BGRA，转为直通 RGBA 交给纯 Rust **`core/icon_normalize.rs`**（幽灵 Alpha 修复 → 裁透明边 → 方底微圆角 → 居中缩至 `52×52` → 烘焙 2px 软阴影）。
  4. `png` crate 写盘。

### 3.5 `platform/tray.rs` — 纯 Win32 中文托盘
- 使用 `Shell_NotifyIconW(NIM_ADD, &mut nid)` 注册托盘图标（内嵌极简自绘/图标资源），回调消息 `WM_APP_TRAY`。
- 收到 `WM_RBUTTONUP` 时：`SetForegroundWindow(hwnd)` → `CreatePopupMenu()` + `AppendMenuW` 添加全部中文菜单项 → `TrackPopupMenuEx` → `PostMessageW(hwnd, WM_NULL, ...)`（经典 Win32 规范，确保点击外部时菜单可靠关闭！）。

### 3.6 `platform/wallpaper.rs` — 壁纸亮度采样（`theme = "auto"`）
- 通过 `SystemParametersInfoW(SPI_GETDESKWALLPAPER, ...)` 获取壁纸文件路径（支持 `.png` / `.jpg`，或直接用 Windows Imaging / GDI `LoadImageW` / 轻量读取；若为动态壁纸或路径非静态图，则读取 `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\SystemUsesLightTheme` 作为回退）。
- 仅采样触发侧 `0%..25%` 宽度区域的平均相对亮度，输出 `is_light: bool`，避免频繁切换造成闪烁。

---

## 四、DeepSeek 写纯 Rust + Direct2D/Win32 的 12 大高频坑与纠偏表

| # | 常见错法 / 幻觉 | 正确强制做法 |
| :--- | :--- | :--- |
| 1 | `CreateWindowExW` 同时写 `WS_EX_LAYERED \| WS_EX_NOREDIRECTIONBITMAP` | **禁止混用**！DirectComposition 专用 `WS_EX_NOREDIRECTIONBITMAP`，绝不加 `WS_EX_LAYERED` |
| 2 | 忘记在 `main()` 第一行开 Per-Monitor DPI V2，导致 150% 缩放屏糊且坐标错位 | 首行必调 `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)` |
| 3 | Direct2D 透明窗口默认 ClearType 文字抗锯齿，白字周围出现红蓝彩边 | 必须调用 `d2d_ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE)` |
| 4 | PNG 解码后的直通 RGBA 直接喂给 `CreateBitmap` 导致图标发蓝且边缘发黑 | 必须**预乘 Alpha** 且重排为 **BGRA** 字节序以匹配 `DXGI_FORMAT_B8G8R8A8_UNORM` |
| 5 | `ResizeBuffers` 前忘释放旧 `ID2D1Bitmap1` target，报错 `DXGI_ERROR_INVALID_CALL` | 必须先 `SetTarget(None)` 再 `drop(target_bitmap)`，然后才调 `ResizeBuffers` |
| 6 | 展开或后台无动画时用 `loop { render(); Present(1); }` 空转烧显卡 | 严格按需驱动：`Collapsed` 隐藏停帧；展开态动画收敛后立刻 `KillTimer` 休眠 |
| 7 | 在多进程覆盖窗口里指望 `WM_NCHITTEST` 返回 `HTTRANSPARENT` 实现跨进程点透 | `HTTRANSPARENT` 仅同线程生效！本项目通过**动态紧凑窗口宽度 + 收起态 `SW_HIDE`** 规避 |
| 8 | 用 `ShowWindow(hwnd, SW_SHOW)` 展开面板导致正在打字的编辑器失焦 | 鼠标唤醒必须用 `ShowWindow(hwnd, SW_SHOWNOACTIVATE)` + `SetWindowPos(..., SWP_NOACTIVATE)` |
| 9 | 托盘右键 `TrackPopupMenuEx` 前忘调 `SetForegroundWindow` 导致点桌面关不掉菜单 | 标准 Win32 套路：`SetForegroundWindow` → `TrackPopupMenuEx` → `PostMessageW(hwnd, WM_NULL)` |
| 10 | `IShellItemImageFactory` 在未调 `CoInitializeEx(COINIT_APARTMENTTHREADED)` 线程跑返回失败 | 图标提取与扫描必须留在专用 STA 线程内执行 |
| 11 | `GetDIBits` 后忘 `DeleteObject(hbitmap)`，运行几小时后 GDI 句柄耗尽崩溃 | 强制用 `HBitmapGuard` RAII 封装，函数任意路径返回都自动释放 |
| 12 | `Command::new(lnk_path)` 启动 `.lnk` 报错“不是有效的 Win32 应用程序” | 统一通过 `ShellExecuteW(..., w!("open"), path, ...)` 启动 `.lnk`、文件、目录及 UWP |
