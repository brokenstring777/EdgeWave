use crate::app::{AppState, ClickOutcome};
use crate::core::config::{self, AppConfig, SourcePreset};
use crate::core::context_menu::{ContextMenuAction, ContextMenuTarget};
use crate::core::icon_normalize::IconStyle;
use crate::core::layout::{HitTarget, PanelSide, BASE_PANEL_WIDTH_DIP, POPOVER_PANEL_WIDTH_DIP};
use crate::core::logger;
use crate::core::model::{AppEvent, WorkerTask};
use crate::core::search::HotkeySpec;
use crate::platform::app_scanner;
use crate::platform::autostart;
use crate::platform::desktop_watcher::DesktopWatcherHandle;
use crate::platform::edge_watcher::EdgeWatcherHandle;
use crate::platform::launcher;
use crate::platform::monitor::{self, MonitorInfo};
use crate::platform::shell_menu;
use crate::platform::tray::{TrayAction, TrayIcon, TrayMenuState};
use crate::platform::worker::StaWorker;
use crate::render::bitmap_cache::BitmapCache;
use crate::render::dcomp_device::DCompDevice;
use crate::render::glass_renderer::QyinGlassRenderer;
use crate::render::painter::render_launcher_frame;
use crate::render::palette::Palette;
use crate::render::text_cache::TextCache;
use std::cell::{Cell, UnsafeCell};
use std::mem::size_of;
use std::ops::{Deref, DerefMut};
use std::ptr::null_mut;
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{GetLastError, BOOL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, HBRUSH, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, RegisterHotKey, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent,
    UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
    TME_LEAVE, TRACKMOUSEEVENT, VK_BACK, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT,
    VK_LWIN, VK_MENU, VK_RETURN, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos,
    GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowLongPtrW, IsWindow,
    IsWindowVisible, KillTimer, LoadCursorW, LoadImageW, MessageBoxW, PostMessageW,
    PostQuitMessage, RegisterClassExW, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, SystemParametersInfoW, TranslateMessage, CS_HREDRAW, CS_VREDRAW,
    GWLP_USERDATA, GWL_EXSTYLE, HICON, HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, IMAGE_ICON,
    LR_DEFAULTCOLOR, LR_SHARED, MB_ICONWARNING, MB_OK, MB_TOPMOST, MSG, SM_CXICON, SM_CXSMICON,
    SM_CYICON, SM_CYSMICON, SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE,
    SW_SHOW, SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_APP, WM_CAPTURECHANGED,
    WM_CHAR,
    WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_DWMCOLORIZATIONCOLORCHANGED,
    WM_ERASEBKGND, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_NULL, WM_PAINT, WM_RBUTTONUP, WM_SETTINGCHANGE,
    WM_SIZE, WM_SYSCHAR, WM_SYSKEYDOWN, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const TIMER_SMOKE_EXIT: usize = 1;
const TIMER_ANIM: usize = 2;
const TIMER_FOLDER_HOVER: usize = 3;
const TIMER_RECORD_DONE_HIDE: usize = 4;
const TIMER_AMBIENT_CLOCK: usize = 5;
const TIMER_WALLPAPER_POLL: usize = 6;
const PALETTE_TRANSITION_SEC: f32 = 0.30;
const HOTKEY_ID_SEARCH: i32 = 1;
const WM_APP_WAKE: u32 = WM_APP + 1;
const WM_APP_TRAY: u32 = WM_APP + 2;
const WM_APP_SHOW_EXISTING: u32 = WM_APP + 3;
const WM_MOUSELEAVE: u32 = 0x02A3;

struct WindowHost {
    hwnd: HWND,
    app: AppState,
    device: DCompDevice,
    glass: Option<QyinGlassRenderer>,
    text: TextCache,
    bitmaps: BitmapCache,
    palette: Palette,
    palette_from: Palette,
    palette_target: Palette,
    palette_blend_t: f32,
    auto_is_light: Option<bool>,
    wallpaper_accent: Option<[u8; 3]>,
    wallpaper_is_dynamic: bool,
    desktop_exposed: bool,
    ambient_clock_running: bool,
    wallpaper_poll_running: bool,
    tray: TrayIcon,
    monitors: Vec<MonitorInfo>,
    active_monitor: usize,
    anim_running: bool,
    dirty: bool,
    tracking_mouse: bool,
    activatable_mode: bool,
    hotkey_conflict: bool,
    exit_requested: bool,
    prev_foreground_hwnd: HWND,
    pending_high_surrogate: Option<u16>,
    start_instant: Instant,
    last_tick: Instant,
    event_rx: Receiver<AppEvent>,
    worker: StaWorker,
    watcher: EdgeWatcherHandle,
    _desktop_watcher: DesktopWatcherHandle,
}

impl WindowHost {
    fn new(
        hwnd: HWND,
        config: AppConfig,
        monitors: Vec<MonitorInfo>,
        active_monitor: usize,
        width_px: u32,
        height_px: u32,
        dpi: f32,
    ) -> Result<Self, String> {
        let device = DCompDevice::new(hwnd, width_px, height_px, dpi)?;
        let glass = match QyinGlassRenderer::new(device.d3d_device()) {
            Ok(g) => Some(g),
            Err(err) => {
                logger::warn(&format!("青音 D3D11 折射着色器初始化失败，自动降级为分层玻璃: {err}"));
                None
            }
        };
        let text = TextCache::new()?;
        let palette = Palette::from_theme_name(&config.appearance.theme);
        let tray = TrayIcon::new(hwnd, WM_APP_TRAY);
        let (w_dip, h_dip) = device.size_dip();
        let (event_tx, event_rx) = mpsc::channel();
        let hwnd_raw = hwnd.0 as isize;

        let worker = StaWorker::spawn(hwnd_raw, WM_APP_WAKE, event_tx.clone());
        let desktop_watcher = DesktopWatcherHandle::spawn(
            hwnd_raw,
            WM_APP_WAKE,
            event_tx.clone(),
            app_scanner::collect_desktop_dirs(),
        );
        let watcher = EdgeWatcherHandle::spawn(
            hwnd_raw,
            WM_APP_WAKE,
            event_tx,
            config.clone(),
            monitors.clone(),
        );
        let need_wallpaper_sample = config.appearance.theme.eq_ignore_ascii_case("auto")
            || config.appearance.follow_wallpaper_accent;
        let is_right = config.edge.side.eq_ignore_ascii_case("right");
        worker.send(WorkerTask::ScanApps(Box::new(config.clone())));
        if need_wallpaper_sample {
            worker.send(WorkerTask::SampleWallpaper {
                is_right,
                prev_is_light: None,
            });
        }

        let now = Instant::now();
        let mut app = AppState::new(config, w_dip, h_dip);
        app.set_system_reduce_motion(query_system_reduce_motion());
        let mut host = Self {
            hwnd,
            app,
            device,
            glass,
            text,
            bitmaps: BitmapCache::new(),
            palette,
            palette_from: palette,
            palette_target: palette,
            palette_blend_t: 1.0,
            auto_is_light: None,
            wallpaper_accent: None,
            wallpaper_is_dynamic: false,
            desktop_exposed: false,
            ambient_clock_running: false,
            wallpaper_poll_running: false,
            tray,
            monitors,
            active_monitor,
            anim_running: false,
            dirty: false,
            tracking_mouse: false,
            activatable_mode: false,
            hotkey_conflict: false,
            exit_requested: false,
            prev_foreground_hwnd: HWND::default(),
            pending_high_surrogate: None,
            start_instant: now,
            last_tick: now,
            event_rx,
            worker,
            watcher,
            _desktop_watcher: desktop_watcher,
        };
        host.sync_global_hotkey();
        Ok(host)
    }

    fn resolve_palette(&self) -> Palette {
        let theme = self.app.config.appearance.theme.trim();
        let is_light = if theme.eq_ignore_ascii_case("light") {
            true
        } else if theme.eq_ignore_ascii_case("dark") {
            false
        } else {
            self.auto_is_light == Some(true)
        };
        let base = if is_light {
            Palette::light()
        } else {
            Palette::dark()
        };
        if self.app.config.appearance.follow_wallpaper_accent {
            if let Some(rgb) = self.wallpaper_accent {
                return base.with_wallpaper_accent(rgb, is_light);
            }
        }
        base
    }

    fn transition_palette_to(&mut self, target: Palette, animate: bool) {
        self.palette_target = target;
        if animate && self.app.is_visible() {
            self.palette_from = self.palette;
            self.palette_blend_t = 0.0;
            self.dirty = true;
            self.request_frame();
        } else {
            self.palette_from = target;
            self.palette = target;
            self.palette_blend_t = 1.0;
        }
    }

    fn request_wallpaper_sample(&self) {
        if self.app.config.appearance.theme.eq_ignore_ascii_case("auto")
            || self.app.config.appearance.follow_wallpaper_accent
        {
            self.worker.send(WorkerTask::SampleWallpaper {
                is_right: self.app.side == PanelSide::Right,
                prev_is_light: self.auto_is_light,
            });
        }
    }

    fn update_wallpaper_poll_timer(&mut self) {
        let should_poll = self.app.is_visible()
            && self.wallpaper_is_dynamic
            && (self.app.config.appearance.theme.eq_ignore_ascii_case("auto")
                || self.app.config.appearance.follow_wallpaper_accent);
        if should_poll && !self.wallpaper_poll_running {
            // SAFETY: 仅在展开或壁纸欣赏态且存在动态壁纸时低频（2s）刷新动态取色，隐藏后即停。
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_WALLPAPER_POLL, 2000, None);
            }
            self.wallpaper_poll_running = true;
        } else if !should_poll && self.wallpaper_poll_running {
            // SAFETY: 停用低频动态壁纸取色定时器。
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_WALLPAPER_POLL);
            }
            self.wallpaper_poll_running = false;
        }
    }

    fn start_ambient_clock_timer(&mut self) {
        if !self.ambient_clock_running {
            // SAFETY: 仅壁纸欣赏态下每秒校验本地时间，仅分钟跳变时触发重绘。
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_AMBIENT_CLOCK, 1000, None);
            }
            self.ambient_clock_running = true;
        }
    }

    fn stop_ambient_clock_timer(&mut self) {
        if self.ambient_clock_running {
            // SAFETY: 离开壁纸欣赏态后立即停用时钟定时器。
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_AMBIENT_CLOCK);
            }
            self.ambient_clock_running = false;
        }
    }

    fn capture_backdrop_if_hidden(&mut self) {
        if !self
            .app
            .config
            .resolved_glass_density()
            .allows_backdrop_capture()
        {
            if let Some(glass) = &mut self.glass {
                glass.clear_backdrop();
            }
            return;
        }
        // SAFETY: 仅在主窗口尚未显示（SW_HIDE 态）时抓取背后真实桌面/应用画面，彻底杜绝自捕获递归。
        let already_visible = unsafe { IsWindowVisible(self.hwnd).as_bool() };
        if already_visible && self.glass.as_ref().is_some_and(QyinGlassRenderer::has_backdrop) {
            return;
        }
        let mon = self.current_monitor();
        let dpi = mon.dpi.max(96.0);
        let strip_w_px = (POPOVER_PANEL_WIDTH_DIP * (dpi / 96.0))
            .round()
            .clamp(1.0, mon.width_px() as f32) as u32;
        let strip_h_px = mon.height_px() as u32;
        let anchor_right = self.app.side == PanelSide::Right;
        let strip_x = if anchor_right {
            (mon.right - strip_w_px as i32).max(mon.left)
        } else {
            mon.left
        };
        if let Some(glass) = &mut self.glass {
            glass.capture_screen_backdrop(
                &self.device,
                strip_x,
                mon.top,
                strip_w_px,
                strip_h_px,
                dpi,
                anchor_right,
            );
        }
    }

    fn show_ambient_on_primary(&mut self) {
        if self.app.is_expanded || !self.app.config.appearance.desktop_ambient {
            return;
        }
        self.cancel_record_done_timer();
        self.set_window_activatable(false);
        self.active_monitor = monitor::primary_index(&self.monitors);
        self.capture_backdrop_if_hidden();
        let (t_str, d_str) = format_local_clock_date();
        self.app.enter_ambient(t_str, d_str);
        self.sync_panel_geometry(false, None);
        self.render();
        // SAFETY: 壁纸欣赏模式以非置顶无焦点方式安静贴附在桌面壁纸之上。
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        self.sync_panel_geometry(true, None);
        self.start_ambient_clock_timer();
        self.request_wallpaper_sample();
        self.update_wallpaper_poll_timer();
        self.request_frame();
    }

    fn hide_ambient(&mut self) {
        if !self.app.is_ambient {
            return;
        }
        self.stop_anim_timer();
        self.stop_ambient_clock_timer();
        self.dirty = false;
        self.tracking_mouse = false;
        self.app.on_hide();
        self.update_wallpaper_poll_timer();
        // SAFETY: 退出壁纸欣赏态立刻 SW_HIDE 休眠。
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        // 隐藏后立即释放抓屏纹理；下次展示时 capture_backdrop_if_hidden 会按档位重新抓取。
        if let Some(glass) = &mut self.glass {
            glass.clear_backdrop();
        }
    }

    fn now_ms(&self) -> u64 {
        self.start_instant.elapsed().as_millis() as u64
    }

    fn current_monitor(&self) -> MonitorInfo {
        let idx = if self.active_monitor < self.monitors.len() {
            self.active_monitor
        } else {
            monitor::primary_index(&self.monitors)
        };
        self.monitors[idx]
    }

    fn sync_panel_geometry(&mut self, force_show: bool, wait_for_entry: Option<bool>) {
        let mon = self.current_monitor();
        let dpi = mon.dpi.max(96.0);
        let target_w_dip = self.app.desired_panel_width_dip();
        let width_px = (target_w_dip * (dpi / 96.0)).round().max(1.0) as i32;
        let height_px = mon.height_px();
        let pos_x = anchor_x(mon, self.app.side, width_px);

        // SAFETY: 使用 SWP_NOACTIVATE 调整位置与宽/高；完整面板用 HWND_TOPMOST，壁纸欣赏态用 HWND_NOTOPMOST。
        let z_insert = if self.app.is_ambient && !self.app.is_expanded {
            HWND_NOTOPMOST
        } else {
            HWND_TOPMOST
        };
        unsafe {
            let flags = if force_show {
                SWP_NOACTIVATE | SWP_SHOWWINDOW
            } else {
                SWP_NOACTIVATE
            };
            let _ = SetWindowPos(self.hwnd, z_insert, pos_x, mon.top, width_px, height_px, flags);
        }

        if let Err(err) = self.device.resize(width_px as u32, height_px as u32, dpi) {
            logger::error(&format!("安全 Resize 失败: {err}"));
        }
        let (wd, hd) = self.device.size_dip();
        self.app.on_resize(wd, hd);

        if self.app.is_expanded {
            let rect_px = (pos_x, mon.top, pos_x + width_px, mon.top + height_px);
            self.watcher
                .update_expanded(true, rect_px, 0, wait_for_entry);
        }
    }

    fn set_window_activatable(&mut self, activatable: bool) {
        if self.activatable_mode == activatable {
            return;
        }
        // SAFETY: 按需在搜索/改键录制态临时移除 WS_EX_NOACTIVATE 以接收键盘与中文输入法，隐藏后立即恢复零抢焦点。
        unsafe {
            let cur = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let next = if activatable {
                cur & !(WS_EX_NOACTIVATE.0 as isize)
            } else {
                cur | (WS_EX_NOACTIVATE.0 as isize)
            };
            let _ = SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, next);
        }
        self.activatable_mode = activatable;
    }

    fn hotkey_modifiers(spec: &HotkeySpec) -> HOT_KEY_MODIFIERS {
        let mut mods = MOD_NOREPEAT;
        if spec.ctrl {
            mods |= MOD_CONTROL;
        }
        if spec.alt {
            mods |= MOD_ALT;
        }
        if spec.shift {
            mods |= MOD_SHIFT;
        }
        if spec.win {
            mods |= MOD_WIN;
        }
        mods
    }

    fn sync_global_hotkey(&mut self) {
        // SAFETY: 先注销旧热键，再按最新配置注册；冲突时记录状态与日志供托盘反馈。
        unsafe {
            let _ = UnregisterHotKey(self.hwnd, HOTKEY_ID_SEARCH);
            if let Some(spec) = self.app.config.effective_hotkey() {
                let mods = Self::hotkey_modifiers(&spec);
                match RegisterHotKey(self.hwnd, HOTKEY_ID_SEARCH, mods, spec.vk) {
                    Ok(()) => {
                        self.hotkey_conflict = false;
                        logger::info(&format!("已注册全局搜索热键: {}", spec.display_label()));
                    }
                    Err(err) => {
                        self.hotkey_conflict = true;
                        logger::warn(&format!(
                            "注册全局搜索热键 {} 失败（可能被其他程序占用）: {err}",
                            spec.display_label()
                        ));
                    }
                }
            } else {
                self.hotkey_conflict = false;
                logger::info("全局搜索热键当前为关闭状态");
            }
        }
    }

    fn show_onboarding_on_start(&mut self) {
        let primary = monitor::primary_index(&self.monitors);
        self.app.show_onboarding();
        self.show_panel_on_monitor(primary, true);
    }

    fn complete_onboarding(&mut self) {
        if !self.app.dismiss_onboarding() {
            return;
        }
        let mut cfg = self.app.config.clone();
        cfg.onboarding_completed = true;
        if let Err(err) = config::save_config(&cfg) {
            logger::error(&format!("保存欢迎引导状态失败: {err}"));
        }
        self.app.config.onboarding_completed = true;
        logger::info("用户已完成首次运行欢迎引导");
    }

    fn notify_warning(&self, message: &str) {
        let body = HSTRING::from(message);
        self.watcher.set_pause_auto_hide(true);
        // SAFETY: 仅在用户主动操作失败或热键冲突时弹出系统提示框。
        unsafe {
            let _ = MessageBoxW(
                self.hwnd,
                &body,
                w!("EdgeWave"),
                MB_OK | MB_ICONWARNING | MB_TOPMOST,
            );
        }
        self.watcher.set_pause_auto_hide(false);
    }

    fn try_apply_recorded_hotkey(&mut self, spec: &HotkeySpec) -> bool {
        // SAFETY: 尝试注册新热键；若冲突则立即恢复旧热键，保证体验不中断。
        let ok = unsafe {
            let _ = UnregisterHotKey(self.hwnd, HOTKEY_ID_SEARCH);
            RegisterHotKey(self.hwnd, HOTKEY_ID_SEARCH, Self::hotkey_modifiers(spec), spec.vk)
                .is_ok()
        };
        if ok {
            let mut cfg = self.app.config.clone();
            cfg.set_hotkey(spec);
            if let Err(err) = config::save_config(&cfg) {
                logger::error(&format!("保存热键配置失败: {err}"));
            }
            self.app.apply_config(cfg.clone());
            self.hotkey_conflict = false;
            self.watcher
                .update_config_and_monitors(cfg, self.monitors.clone());
            logger::info(&format!("用户更换全局搜索热键成功: {}", spec.display_label()));
            true
        } else {
            self.sync_global_hotkey();
            false
        }
    }

    fn monitor_under_cursor(&self) -> usize {
        let mut pt = POINT::default();
        // SAFETY: 获取当前光标所在屏幕坐标以决定热键展开的显示器。
        let ok = unsafe { GetCursorPos(&mut pt).is_ok() };
        if ok {
            if let Some(idx) = self.monitors.iter().position(|m| {
                pt.x >= m.left && pt.x < m.right && pt.y >= m.top && pt.y < m.bottom
            }) {
                return idx;
            }
        }
        monitor::primary_index(&self.monitors)
    }

    fn show_panel_on_monitor(&mut self, monitor_idx: usize, wait_for_entry: bool) {
        self.stop_ambient_clock_timer();
        self.cancel_record_done_timer();
        self.set_window_activatable(false);
        self.prev_foreground_hwnd = HWND::default();
        self.active_monitor = if monitor_idx < self.monitors.len() {
            monitor_idx
        } else {
            monitor::primary_index(&self.monitors)
        };
        self.capture_backdrop_if_hidden();
        self.app.on_show();
        self.watcher.set_pause_leave_timer(false);
        self.sync_panel_geometry(false, Some(wait_for_entry));
        self.render();

        // SAFETY: SW_SHOWNOACTIVATE 展开面板且不抢占前台键盘焦点。
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        self.sync_panel_geometry(true, Some(wait_for_entry));
        if self.wallpaper_is_dynamic {
            self.request_wallpaper_sample();
        }
        self.update_wallpaper_poll_timer();
        self.request_frame();
    }

    fn show_panel_interactive(&mut self, monitor_idx: usize, for_hotkey_record: bool) {
        self.stop_ambient_clock_timer();
        self.cancel_record_done_timer();
        // SAFETY: 记录原前台窗口，Esc 收起时精准归还焦点。
        let fg = unsafe { GetForegroundWindow() };
        if fg != self.hwnd && !fg.0.is_null() {
            self.prev_foreground_hwnd = fg;
        }
        self.active_monitor = if monitor_idx < self.monitors.len() {
            monitor_idx
        } else {
            monitor::primary_index(&self.monitors)
        };
        self.capture_backdrop_if_hidden();
        self.app.on_show();
        if for_hotkey_record {
            self.app.enter_hotkey_recording();
        } else {
            self.app.enter_search_mode();
        }
        self.set_window_activatable(true);
        self.watcher.set_pause_leave_timer(true);
        self.sync_panel_geometry(false, Some(true));
        self.render();

        // SAFETY: 仅热键搜索或改键录制时激活窗口以接收按键与中文输入法。
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(self.hwnd);
        }
        self.sync_panel_geometry(true, Some(true));
        self.update_wallpaper_poll_timer();
        self.request_frame();
    }

    fn hide_panel(&mut self, cooldown_ms: u64) {
        self.hide_panel_ex(cooldown_ms, false);
    }

    fn hide_panel_ex(&mut self, cooldown_ms: u64, restore_focus: bool) {
        if !self.app.is_visible() {
            return;
        }
        let was_expanded = self.app.is_expanded;
        self.stop_anim_timer();
        self.stop_ambient_clock_timer();
        self.cancel_folder_hover_timer();
        self.cancel_record_done_timer();
        self.dirty = false;
        self.tracking_mouse = false;
        self.pending_high_surrogate = None;
        let prev_fg = self.prev_foreground_hwnd;
        self.prev_foreground_hwnd = HWND::default();
        let was_activatable = self.activatable_mode;
        self.app.on_hide();
        self.update_wallpaper_poll_timer();
        // SAFETY: 收起态立即 SW_HIDE 休眠并恢复无焦点标志；若按 Esc 退出则归还焦点给原前台窗口。
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        // 收起隐藏后立即释放抓屏纹理；若下方随即进入壁纸欣赏态，会再由展开前抓取重新生成。
        if let Some(glass) = &mut self.glass {
            glass.clear_backdrop();
        }
        self.set_window_activatable(false);
        if restore_focus && was_activatable && !prev_fg.0.is_null() {
            // SAFETY: 仅在目标窗口句柄仍有效时归还前台焦点。
            unsafe {
                if IsWindow(prev_fg).as_bool() {
                    let _ = SetForegroundWindow(prev_fg);
                }
            }
        }
        if was_expanded {
            self.watcher
                .update_expanded(false, (0, 0, 0, 0), cooldown_ms, Some(false));
        }
        // 若用户开启了壁纸欣赏模式且当前仍停留在纯桌面（非启动应用跳转场景），安静切回壁纸欣赏态
        if cooldown_ms == 0
            && self.app.config.appearance.desktop_ambient
            && self.desktop_exposed
            && !self.watcher.is_paused()
        {
            self.show_ambient_on_primary();
        }
    }

    fn cancel_record_done_timer(&self) {
        // SAFETY: 取消改键成功后的短延迟自动收起定时器。
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_RECORD_DONE_HIDE);
        }
    }

    fn persist_and_rescan(&mut self, cfg: AppConfig) {
        if let Err(err) = config::save_config(&cfg) {
            logger::error(&format!("保存 config.toml 失败: {err}"));
        }
        logger::set_diagnostic_enabled(cfg.diagnostic_logging);
        self.app.apply_config(cfg.clone());
        let target_pal = self.resolve_palette();
        self.transition_palette_to(target_pal, true);
        self.sync_global_hotkey();
        self.request_wallpaper_sample();
        self.watcher.set_pause_leave_timer(false);
        self.watcher
            .update_config_and_monitors(cfg.clone(), self.monitors.clone());
        self.worker.send(WorkerTask::ScanApps(Box::new(cfg)));
    }

    fn pick_and_add_shortcut(&mut self, pin_to_favorites: bool) {
        self.watcher.set_pause_auto_hide(true);
        let picked = shell_menu::pick_shortcut_file(self.hwnd);
        self.watcher.set_pause_auto_hide(false);

        if let Some((name, path)) = picked {
            let mut cfg = self.app.config.clone();
            cfg.add_custom_app(name.clone(), path.clone(), pin_to_favorites);
            logger::info(&format!(
                "用户手动添加快捷方式: {} -> {} (置顶★={})",
                name,
                logger::redact_path(&path),
                pin_to_favorites
            ));
            self.persist_and_rescan(cfg);
            if !self.app.is_expanded {
                let primary = monitor::primary_index(&self.monitors);
                self.show_panel_on_monitor(primary, true);
            }
        }
    }

    fn pick_and_add_folder(&mut self) {
        self.watcher.set_pause_auto_hide(true);
        let picked = shell_menu::pick_folder(self.hwnd);
        self.watcher.set_pause_auto_hide(false);

        if let Some((name, path)) = picked {
            let mut cfg = self.app.config.clone();
            if cfg.add_custom_folder(name.clone(), path.clone()) {
                logger::info(&format!(
                    "用户添加常用文件夹: {name} -> {}",
                    logger::redact_path(&path)
                ));
                self.persist_and_rescan(cfg);
            } else {
                logger::info(&format!(
                    "常用文件夹已存在，跳过重复添加: {}",
                    logger::redact_path(&path)
                ));
            }
            if !self.app.is_expanded {
                let primary = monitor::primary_index(&self.monitors);
                self.show_panel_on_monitor(primary, true);
            }
        }
    }

    fn handle_right_click(&mut self, x: f32, y: f32) {
        if !self.app.is_expanded {
            return;
        }
        self.cancel_folder_hover_timer();
        if self.app.open_context_menu_at(x, y) {
            self.watcher.set_pause_leave_timer(true);
            self.dirty = true;
            self.request_frame();
        }
    }

    fn execute_context_menu_action(
        &mut self,
        target: ContextMenuTarget,
        action: ContextMenuAction,
    ) {
        self.watcher.set_pause_leave_timer(false);
        let cooldown = self.app.config.edge.cooldown_after_launch_ms;

        match action {
            ContextMenuAction::Open => {
                if let Some(path) = target.file_path() {
                    let _ = launcher::launch_path(path, false);
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::RunAsAdmin => {
                if let Some(path) = target.file_path() {
                    let _ = launcher::launch_path(path, true);
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::OpenFolder => {
                if let Some(path) = target.file_path() {
                    let _ = launcher::open_folder(path);
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::RevealInExplorer => {
                if let Some(path) = target.file_path() {
                    let _ = launcher::reveal_in_explorer(path);
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::CopyPath => {
                if let Some(path) = target.file_path() {
                    if let Err(err) = launcher::copy_to_clipboard(self.hwnd, path) {
                        logger::warn(&err);
                    } else {
                        logger::info(&format!(
                            "已复制路径到剪贴板: {}",
                            logger::redact_path(path)
                        ));
                    }
                }
                self.dirty = true;
                self.request_frame();
            }
            ContextMenuAction::ToggleFavorite => match target {
                ContextMenuTarget::App { name, .. } => {
                    let mut cfg = self.app.config.clone();
                    let pinned = cfg.toggle_favorite(&name);
                    logger::info(&format!("切换 ★ 常用: {name} -> {pinned}"));
                    self.persist_and_rescan(cfg);
                }
                ContextMenuTarget::PopoverFile {
                    name,
                    path,
                    is_favorite,
                    ..
                } => {
                    let mut cfg = self.app.config.clone();
                    if is_favorite {
                        cfg.toggle_favorite(&name);
                    } else {
                        cfg.add_custom_app(name, path, true);
                    }
                    self.persist_and_rescan(cfg);
                }
                _ => {}
            },
            ContextMenuAction::MoveFavoriteUp => {
                if let ContextMenuTarget::App { name, .. } = target {
                    let mut cfg = self.app.config.clone();
                    if cfg.move_favorite_up(&name) {
                        logger::info(&format!("上移 ★ 常用顺序: {name}"));
                        self.persist_and_rescan(cfg);
                    }
                }
            }
            ContextMenuAction::MoveFavoriteDown => {
                if let ContextMenuTarget::App { name, .. } = target {
                    let mut cfg = self.app.config.clone();
                    if cfg.move_favorite_down(&name) {
                        logger::info(&format!("下移 ★ 常用顺序: {name}"));
                        self.persist_and_rescan(cfg);
                    }
                }
            }
            ContextMenuAction::PinSubfolder => {
                if let ContextMenuTarget::PopoverFile { name, path, .. } = target {
                    let mut cfg = self.app.config.clone();
                    if cfg.add_custom_folder(name.clone(), path.clone()) {
                        logger::info(&format!(
                            "已将子目录固定为常用文件夹: {name} -> {}",
                            logger::redact_path(&path)
                        ));
                        self.persist_and_rescan(cfg);
                    } else {
                        self.dirty = true;
                        self.request_frame();
                    }
                }
            }
            ContextMenuAction::AddFolder => self.pick_and_add_folder(),
            ContextMenuAction::RemoveFolder => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    let mut cfg = self.app.config.clone();
                    if cfg.remove_folder_by_id(&id) {
                        logger::info(&format!("已从 ★ 移除常用文件夹 (id={id})"));
                        self.persist_and_rescan(cfg);
                    }
                }
            }
            ContextMenuAction::MoveFolderUp => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    let mut cfg = self.app.config.clone();
                    if cfg.move_folder_by_id(&id, -1) {
                        self.persist_and_rescan(cfg);
                    }
                }
            }
            ContextMenuAction::MoveFolderDown => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    let mut cfg = self.app.config.clone();
                    if cfg.move_folder_by_id(&id, 1) {
                        self.persist_and_rescan(cfg);
                    }
                }
            }
            ContextMenuAction::HideApp => {
                if let ContextMenuTarget::App { name, .. } = target {
                    let mut cfg = self.app.config.clone();
                    if cfg.hide_app(&name) {
                        logger::info(&format!("已从 EdgeWave 隐藏应用: {name}"));
                        self.persist_and_rescan(cfg);
                    }
                }
            }
            ContextMenuAction::RemoveCustom => {
                if let ContextMenuTarget::App { name, target, .. } = target {
                    let mut cfg = self.app.config.clone();
                    if cfg.remove_custom_app(&target, &name) {
                        logger::info(&format!("移除自定义快捷方式: {name}"));
                        self.persist_and_rescan(cfg);
                    }
                }
            }
            ContextMenuAction::Properties => {
                if let Some(path) = target.file_path() {
                    self.watcher.set_pause_auto_hide(true);
                    let _ = launcher::open_properties(self.hwnd, path);
                    self.watcher.set_pause_auto_hide(false);
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::MoveToRecycleBin => {
                if let Some(path) = target.file_path() {
                    let path_owned = path.to_string();
                    self.watcher.set_pause_auto_hide(true);
                    let deleted = launcher::move_to_recycle_bin(self.hwnd, &path_owned);
                    self.watcher.set_pause_auto_hide(false);
                    if deleted {
                        if let Some(fid) = self.app.open_folder_id.clone() {
                            self.open_folder_popover(&fid);
                        }
                        let cfg = self.app.config.clone();
                        self.worker.send(WorkerTask::ScanApps(Box::new(cfg)));
                    } else {
                        self.dirty = true;
                        self.request_frame();
                    }
                }
            }
            ContextMenuAction::MoreSystemOptions => {
                self.render();
                if let Some(path) = target.file_path() {
                    self.watcher.set_pause_auto_hide(true);
                    let invoked = shell_menu::show_native_shell_menu(self.hwnd, path);
                    self.watcher.set_pause_auto_hide(false);
                    if invoked {
                        if let Some(fid) = self.app.open_folder_id.clone() {
                            self.open_folder_popover(&fid);
                        }
                        let cfg = self.app.config.clone();
                        self.worker.send(WorkerTask::ScanApps(Box::new(cfg)));
                    }
                }
                self.dirty = true;
                self.request_frame();
            }
            ContextMenuAction::AddShortcutToFavorites => self.pick_and_add_shortcut(true),
            ContextMenuAction::AddShortcutToPanel => self.pick_and_add_shortcut(false),
            ContextMenuAction::Rescan => {
                let cfg = match config::try_load() {
                    Ok(loaded) => {
                        logger::set_diagnostic_enabled(loaded.diagnostic_logging);
                        loaded
                    }
                    Err(err) => {
                        logger::warn(&format!("刷新时读取配置失败，保留当前内存配置: {err}"));
                        self.app.config.clone()
                    }
                };
                self.worker.send(WorkerTask::ScanApps(Box::new(cfg)));
                self.request_wallpaper_sample();
                self.dirty = true;
                self.request_frame();
            }
            ContextMenuAction::OpenDesktopDir => {
                if let Some(dir) = app_scanner::user_desktop_dir() {
                    let _ = launcher::open_folder(&dir.to_string_lossy());
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::HidePanel => self.hide_panel(0),
        }
    }

    fn open_folder_popover(&mut self, folder_id: &str) {
        self.cancel_folder_hover_timer();
        if let Some(task) = self.app.open_folder(folder_id) {
            self.worker.send(task);
        }
        self.sync_panel_geometry(false, None);
        self.dirty = true;
        self.request_frame();
    }

    fn arm_folder_hover_timer(&self) {
        let delay = self.app.config.appearance.folder_hover_delay_ms.clamp(50, 1000) as u32;
        // SAFETY: 悬停文件夹延迟定时器。
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_FOLDER_HOVER, delay, None);
        }
    }

    fn cancel_folder_hover_timer(&self) {
        // SAFETY: 取消悬停文件夹延迟定时器。
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_FOLDER_HOVER);
        }
    }

    fn drain_events(&mut self) {
        while let Ok(ev) = self.event_rx.try_recv() {
            match ev {
                AppEvent::EdgeHoverTriggered { monitor_index, .. } => {
                    if !self.app.is_expanded {
                        self.show_panel_on_monitor(monitor_index, false);
                    }
                }
                AppEvent::AutoHideTriggered | AppEvent::OutsideClickTriggered => {
                    self.hide_panel(0);
                }
                AppEvent::ConfigFileChanged => {
                    logger::info("检测到 config.toml 变化，执行热重载");
                    let new_cfg = match config::try_load() {
                        Ok(cfg) => cfg,
                        Err(err) => {
                            logger::error(&format!(
                                "热重载 config.toml 失败，保留当前内存中的有效配置继续运行: {err}"
                            ));
                            continue;
                        }
                    };
                    logger::set_diagnostic_enabled(new_cfg.diagnostic_logging);
                    let prev_side = self.app.side;
                    let new_side = PanelSide::from_config(&new_cfg.edge.side);
                    let should_clear_backdrop = !new_cfg
                        .resolved_glass_density()
                        .allows_backdrop_capture()
                        || prev_side != new_side;
                    let ambient_on = new_cfg.appearance.desktop_ambient;
                    self.app.apply_config(new_cfg.clone());
                    if should_clear_backdrop {
                        if let Some(glass) = &mut self.glass {
                            glass.clear_backdrop();
                        }
                    }
                    let target_pal = self.resolve_palette();
                    self.transition_palette_to(target_pal, true);
                    self.sync_global_hotkey();
                    self.request_wallpaper_sample();
                    self.watcher.set_pause_leave_timer(false);
                    self.watcher
                        .update_config_and_monitors(new_cfg.clone(), self.monitors.clone());
                    self.worker.send(WorkerTask::ScanApps(Box::new(new_cfg)));
                    if !ambient_on && self.app.is_ambient {
                        self.hide_ambient();
                    }
                    if self.app.is_expanded
                        && !self.app.is_search_active()
                        && !self.app.is_recording_hotkey()
                    {
                        self.show_panel_on_monitor(self.active_monitor, false);
                    }
                }
                AppEvent::DesktopChanged => {
                    logger::info("检测到桌面目录变化，后台自动同步图标");
                    if self.app.config.should_scan_desktop() {
                        let cfg = self.app.config.clone();
                        self.worker.send(WorkerTask::ScanApps(Box::new(cfg)));
                    }
                    if let Some(fid) = self.app.open_folder_id.clone() {
                        self.open_folder_popover(&fid);
                    }
                }
                AppEvent::WallpaperChanged => {
                    logger::info("检测到壁纸文件更新（幻灯片/换图），重新采样主题色与明暗");
                    self.request_wallpaper_sample();
                }
                AppEvent::DesktopAmbientChanged(exposed) => {
                    self.desktop_exposed = exposed;
                    if exposed {
                        if !self.app.is_expanded && self.app.config.appearance.desktop_ambient {
                            self.show_ambient_on_primary();
                        }
                    } else if self.app.is_ambient {
                        self.hide_ambient();
                    }
                }
                AppEvent::SnapshotReady(mut snap) => {
                    let predecoded = std::mem::take(&mut snap.predecoded_icons);
                    self.bitmaps.upload_predecoded(self.device.context(), &predecoded);
                    self.app.on_snapshot(snap);
                    if self.app.is_visible() {
                        self.sync_panel_geometry(false, None);
                        self.dirty = true;
                        self.request_frame();
                    }
                }
                AppEvent::FolderItemsReady {
                    folder_id,
                    items,
                    predecoded_icons,
                } => {
                    self.bitmaps
                        .upload_predecoded(self.device.context(), &predecoded_icons);
                    if self.app.on_folder_items_ready(&folder_id, items) && self.app.is_expanded {
                        self.dirty = true;
                        self.request_frame();
                    }
                }
                AppEvent::WallpaperThemeReady {
                    is_light,
                    luminance,
                    accent_rgb,
                    is_dynamic,
                    source,
                } => {
                    let prev_light = self.auto_is_light;
                    let prev_accent = self.wallpaper_accent;
                    self.auto_is_light = Some(is_light);
                    self.wallpaper_accent = accent_rgb;
                    self.wallpaper_is_dynamic = is_dynamic;
                    self.update_wallpaper_poll_timer();

                    let changed = prev_light != self.auto_is_light || prev_accent != self.wallpaper_accent;
                    if changed || prev_light.is_none() {
                        let mode_label = if is_light { "浅色(light)" } else { "深色(dark)" };
                        let accent_desc = accent_rgb
                            .map(|[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}"))
                            .unwrap_or_else(|| "默认".to_string());
                        let source_shown = logger::redact_path(&source);
                        match luminance {
                            Some(l) => logger::info(&format!(
                                "壁纸自适应主题: {mode_label}, 主题色={accent_desc} (触发侧亮度={l:.3}, 动态={is_dynamic}, 来源={source_shown})"
                            )),
                            None => logger::info(&format!(
                                "壁纸自适应主题: {mode_label}, 主题色={accent_desc} (系统/DWM回退, 动态={is_dynamic}, 来源={source_shown})"
                            )),
                        }
                    }

                    if changed {
                        let next_pal = self.resolve_palette();
                        self.transition_palette_to(next_pal, true);
                    }
                }
            }
        }
    }

    fn handle_tray_message(&mut self, mouse_msg: u32) {
        match mouse_msg {
            WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                if self.app.is_expanded {
                    self.hide_panel(0);
                } else {
                    let primary = monitor::primary_index(&self.monitors);
                    self.show_panel_on_monitor(primary, true);
                }
            }
            WM_RBUTTONUP => {
                let paused = self.watcher.is_paused();
                let hotkey_label = self.app.config.hotkey_display_label();
                let auto_on = autostart::is_enabled();
                let hidden_apps = self.app.config.hidden_apps().to_vec();
                let custom_menu_items: Vec<(String, bool)> = self
                    .app
                    .config
                    .custom_apps
                    .iter()
                    .map(|c| {
                        let expanded = config::expand_env_vars(&c.path);
                        let is_missing = !expanded
                            .to_ascii_lowercase()
                            .starts_with("shell:appsfolder\\")
                            && !std::path::Path::new(&expanded).exists();
                        let display = config::custom_app_display_name(c);
                        (display, is_missing)
                    })
                    .collect();
                let state = TrayMenuState {
                    paused,
                    ignore_fullscreen: self.app.config.edge.ignore_fullscreen,
                    hotkey_enabled: self.app.config.is_hotkey_enabled(),
                    hotkey_conflict: self.hotkey_conflict,
                    hotkey_label: &hotkey_label,
                    theme_mode: &self.app.config.appearance.theme,
                    glass_density: self.app.config.resolved_glass_density(),
                    glass_reflection: self.app.config.resolved_glass_reflection(),
                    desktop_ambient: self.app.config.appearance.desktop_ambient,
                    wallpaper_accent: self.app.config.appearance.follow_wallpaper_accent,
                    liquid_glass_icons: self.app.config.resolved_icon_style()
                        == IconStyle::LiquidGlass,
                    source_preset: self.app.config.source_preset(),
                    uwp_enabled: self.app.config.should_scan_uwp(),
                    panel_side: self.app.side,
                    autostart_enabled: auto_on,
                    hidden_apps: &hidden_apps,
                    custom_apps: &custom_menu_items,
                };
                self.watcher.set_pause_auto_hide(true);
                let action = self.tray.show_context_menu(&state);
                self.watcher.set_pause_auto_hide(false);

                if let Some(act) = action {
                    match act {
                        TrayAction::ShowPanel => {
                            let primary = monitor::primary_index(&self.monitors);
                            self.show_panel_on_monitor(primary, true);
                        }
                        TrayAction::TogglePause => {
                            let next = !paused;
                            self.watcher.set_paused(next);
                            if next {
                                self.hide_panel(0);
                            }
                            logger::info(&format!("托盘切换暂停边缘唤醒: {next}"));
                        }
                        TrayAction::ToggleIgnoreFullscreen => {
                            let mut cfg = self.app.config.clone();
                            let enabled = cfg.toggle_ignore_fullscreen();
                            if let Err(err) = config::save_config(&cfg) {
                                logger::error(&format!("保存全屏免打扰开关失败: {err}"));
                            }
                            self.app.apply_config(cfg.clone());
                            self.watcher
                                .update_config_and_monitors(cfg, self.monitors.clone());
                            logger::info(&format!("托盘切换全屏免打扰: enabled={enabled}"));
                        }
                        TrayAction::ToggleHotkey => {
                            let mut cfg = self.app.config.clone();
                            let enabled = cfg.toggle_hotkey_enabled();
                            if let Err(err) = config::save_config(&cfg) {
                                logger::error(&format!("保存热键开关失败: {err}"));
                            }
                            self.app.apply_config(cfg.clone());
                            self.watcher
                                .update_config_and_monitors(cfg, self.monitors.clone());
                            self.sync_global_hotkey();
                            let label = self.app.config.hotkey_display_label();
                            logger::info(&format!(
                                "托盘切换全局搜索热键: enabled={enabled}, conflict={}, hotkey={label}",
                                self.hotkey_conflict
                            ));
                            if enabled && self.hotkey_conflict {
                                self.notify_warning(&format!(
                                    "全局搜索热键 {label} 注册失败（可能被其他程序占用）。\n\n请右键系统托盘图标，点击「更改搜索热键...」更换其他组合键。"
                                ));
                            }
                        }
                        TrayAction::ChangeHotkey => {
                            let primary = monitor::primary_index(&self.monitors);
                            self.show_panel_interactive(primary, true);
                        }
                        TrayAction::AddShortcutToFavorites => self.pick_and_add_shortcut(true),
                        TrayAction::AddShortcutToPanel => self.pick_and_add_shortcut(false),
                        TrayAction::AddFolder => self.pick_and_add_folder(),
                        TrayAction::SetTheme(theme) => {
                            let cur = match self
                                .app
                                .config
                                .appearance
                                .theme
                                .trim()
                                .to_ascii_lowercase()
                                .as_str()
                            {
                                "light" => "light",
                                "dark" => "dark",
                                _ => "auto",
                            };
                            if cur != theme {
                                let mut cfg = self.app.config.clone();
                                cfg.set_theme(theme);
                                if let Err(err) = config::save_config(&cfg) {
                                    logger::error(&format!("保存主题模式失败: {err}"));
                                }
                                self.app.apply_config(cfg.clone());
                                self.watcher
                                    .update_config_and_monitors(cfg, self.monitors.clone());
                                let next_pal = self.resolve_palette();
                                self.transition_palette_to(next_pal, true);
                                self.request_wallpaper_sample();
                                self.update_wallpaper_poll_timer();
                                logger::info(&format!("托盘切换主题模式: {theme}"));
                            }
                        }
                        TrayAction::SetGlassDensity(density) => {
                            if self.app.config.resolved_glass_density() != density {
                                let mut cfg = self.app.config.clone();
                                cfg.set_glass_density(density);
                                if let Err(err) = config::save_config(&cfg) {
                                    logger::error(&format!("保存视觉密度档位失败: {err}"));
                                }
                                self.app.apply_config(cfg.clone());
                                self.watcher
                                    .update_config_and_monitors(cfg, self.monitors.clone());
                                if !density.allows_backdrop_capture() {
                                    if let Some(glass) = &mut self.glass {
                                        glass.clear_backdrop();
                                    }
                                }
                                if self.app.is_visible() {
                                    self.dirty = true;
                                    self.request_frame();
                                }
                                logger::info(&format!(
                                    "托盘切换视觉密度档位: {} ({})",
                                    density.display_label(),
                                    density.as_config_str()
                                ));
                            }
                        }
                        TrayAction::SetGlassReflection(next) => {
                            if self.app.config.resolved_glass_reflection() != next {
                                let mut cfg = self.app.config.clone();
                                cfg.set_glass_reflection(next);
                                if let Err(err) = config::save_config(&cfg) {
                                    logger::error(&format!("保存液态玻璃反光档位失败: {err}"));
                                }
                                self.app.apply_config(cfg.clone());
                                self.watcher
                                    .update_config_and_monitors(cfg, self.monitors.clone());
                                if self.app.is_visible() {
                                    self.dirty = true;
                                    self.request_frame();
                                }
                                logger::info(&format!(
                                    "托盘切换青音液态玻璃反光档位: {} ({})",
                                    next.display_label(),
                                    next.as_config_str()
                                ));
                            }
                        }
                        TrayAction::SetSide(side) => {
                            if self.app.side != side {
                                let mut cfg = self.app.config.clone();
                                cfg.edge.side = side.as_config_str().to_string();
                                if let Err(err) = config::save_config(&cfg) {
                                    logger::error(&format!("保存屏幕侧边设置失败: {err}"));
                                }
                                self.app.apply_config(cfg.clone());
                                self.watcher
                                    .update_config_and_monitors(cfg, self.monitors.clone());
                                if let Some(glass) = &mut self.glass {
                                    glass.clear_backdrop();
                                }
                                self.request_wallpaper_sample();
                                if self.app.is_visible() {
                                    self.sync_panel_geometry(false, None);
                                    self.dirty = true;
                                    self.request_frame();
                                }
                                logger::info(&format!(
                                    "托盘切换屏幕侧边: {}",
                                    side.as_config_str()
                                ));
                            }
                        }
                        TrayAction::ToggleDesktopAmbient => {
                            let mut cfg = self.app.config.clone();
                            let enabled = cfg.toggle_desktop_ambient();
                            if let Err(err) = config::save_config(&cfg) {
                                logger::error(&format!("保存壁纸欣赏模式开关失败: {err}"));
                            }
                            self.app.apply_config(cfg.clone());
                            self.watcher
                                .update_config_and_monitors(cfg, self.monitors.clone());
                            if !enabled && self.app.is_ambient {
                                self.hide_ambient();
                            }
                            logger::info(&format!("托盘切换壁纸欣赏模式: enabled={enabled}"));
                        }
                        TrayAction::ToggleWallpaperAccent => {
                            let mut cfg = self.app.config.clone();
                            let enabled = cfg.toggle_wallpaper_accent();
                            if let Err(err) = config::save_config(&cfg) {
                                logger::error(&format!("保存跟随壁纸主题色开关失败: {err}"));
                            }
                            self.app.apply_config(cfg.clone());
                            self.watcher
                                .update_config_and_monitors(cfg, self.monitors.clone());
                            let next_pal = self.resolve_palette();
                            self.transition_palette_to(next_pal, true);
                            if enabled {
                                self.request_wallpaper_sample();
                            }
                            self.update_wallpaper_poll_timer();
                            logger::info(&format!("托盘切换跟随壁纸主题色: enabled={enabled}"));
                        }
                        TrayAction::ToggleLiquidGlassIcons => {
                            let mut cfg = self.app.config.clone();
                            let enabled = cfg.toggle_liquid_glass_icons();
                            logger::info(&format!(
                                "托盘切换图标液态玻璃底座: enabled={enabled}, icon_style={}",
                                cfg.appearance.icon_style
                            ));
                            self.persist_and_rescan(cfg);
                        }
                        TrayAction::SetDesktopMode => {
                            let mut cfg = self.app.config.clone();
                            cfg.set_source_preset(SourcePreset::Desktop);
                            logger::info("托盘切换应用来源预设: desktop (桌面模式)");
                            self.persist_and_rescan(cfg);
                        }
                        TrayAction::SetAppsMode => {
                            let mut cfg = self.app.config.clone();
                            cfg.set_source_preset(SourcePreset::Apps);
                            logger::info("托盘切换应用来源预设: apps (应用模式)");
                            self.persist_and_rescan(cfg);
                        }
                        TrayAction::ToggleUwp => {
                            let mut cfg = self.app.config.clone();
                            let enabled = cfg.toggle_uwp_source();
                            logger::info(&format!(
                                "托盘切换微软商店应用 (UWP): enabled={enabled}, source={}",
                                cfg.filters.source
                            ));
                            self.persist_and_rescan(cfg);
                        }
                        TrayAction::Rescan => {
                            let cfg = match config::try_load() {
                                Ok(loaded) => {
                                    logger::set_diagnostic_enabled(loaded.diagnostic_logging);
                                    loaded
                                }
                                Err(err) => {
                                    logger::warn(&format!(
                                        "刷新时读取配置失败，保留当前内存配置: {err}"
                                    ));
                                    self.app.config.clone()
                                }
                            };
                            self.worker.send(WorkerTask::ScanApps(Box::new(cfg)));
                            self.request_wallpaper_sample();
                        }
                        TrayAction::OpenConfig => {
                            let p = config::config_path();
                            let _ = launcher::launch_path(&p.to_string_lossy(), false);
                        }
                        TrayAction::OpenLogsDir => {
                            let log_path = logger::default_log_path();
                            if let Some(dir) = log_path.parent() {
                                let dir_str = dir.to_string_lossy();
                                let shown = logger::redact_path(&dir_str);
                                if let Err(err) = std::fs::create_dir_all(dir) {
                                    logger::warn(&format!("创建日志目录失败 ({shown}): {err}"));
                                }
                                if let Err(err) = launcher::open_folder(&dir_str) {
                                    logger::warn(&format!("打开日志目录失败 ({shown}): {err}"));
                                }
                            }
                        }
                        TrayAction::UnhideApp(idx) => {
                            if let Some(name) = hidden_apps.get(idx) {
                                let mut cfg = self.app.config.clone();
                                if cfg.unhide_app(name) {
                                    logger::info(&format!("托盘恢复已隐藏应用: {name}"));
                                    self.persist_and_rescan(cfg);
                                }
                            }
                        }
                        TrayAction::UnhideAllApps => {
                            let mut cfg = self.app.config.clone();
                            let count = cfg.clear_hidden_apps();
                            if count > 0 {
                                logger::info(&format!("托盘全部恢复已隐藏应用: {count} 项"));
                                self.persist_and_rescan(cfg);
                            }
                        }
                        TrayAction::RemoveCustomApp(idx) => {
                            let mut cfg = self.app.config.clone();
                            if let Some(name) = cfg.remove_custom_app_at(idx) {
                                let shown = logger::redact_path(&name);
                                logger::info(&format!("托盘移除自定义快捷方式: {shown}"));
                                self.persist_and_rescan(cfg);
                            }
                        }
                        TrayAction::ToggleAutostart => {
                            let enable = !auto_on;
                            if let Err(err) = autostart::set_enabled(enable) {
                                let action_label = if enable { "开启" } else { "关闭" };
                                logger::error(&format!(
                                    "{action_label}「登录 Windows 后自动启动」失败: {err}"
                                ));
                                let body = HSTRING::from(format!(
                                    "无法{action_label}「登录 Windows 后自动启动」：\n\n{err}"
                                ));
                                self.watcher.set_pause_auto_hide(true);
                                // SAFETY: 仅在用户主动切换自启失败时弹出系统提示框反馈错误。
                                unsafe {
                                    let _ = MessageBoxW(
                                        self.hwnd,
                                        &body,
                                        w!("EdgeWave"),
                                        MB_OK | MB_ICONWARNING | MB_TOPMOST,
                                    );
                                }
                                self.watcher.set_pause_auto_hide(false);
                            }
                        }
                        TrayAction::Exit => {
                            // 不在持 &mut WindowHost 借用期间同步调 DestroyWindow，交由 WM_APP_TRAY 后的 slot.request_exit() 触发。
                            self.exit_requested = true;
                            // SAFETY: 异步投递空消息确保消息循环立即醒来执行销毁流程。
                            unsafe {
                                let _ = PostMessageW(self.hwnd, WM_NULL, WPARAM(0), LPARAM(0));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn refresh_monitors(&mut self) {
        self.monitors = monitor::enumerate_monitors();
        self.active_monitor = monitor::primary_index(&self.monitors);
        self.watcher
            .update_config_and_monitors(self.app.config.clone(), self.monitors.clone());
        logger::info(&format!("显示器列表已刷新: {} 块屏", self.monitors.len()));
    }

    fn request_frame(&mut self) {
        if !self.app.is_visible() {
            return;
        }
        if !self.anim_running {
            self.last_tick = Instant::now();
            // SAFETY: 展开或壁纸欣赏态有动画待渲染时启动 8ms 合帧定时器，静止后立即停帧。
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_ANIM, 8, None);
            }
            self.anim_running = true;
        }
    }

    fn stop_anim_timer(&mut self) {
        if self.anim_running {
            // SAFETY: 停止动画定时器，静息期 0% CPU/GPU。
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_ANIM);
            }
            self.anim_running = false;
        }
    }

    fn render(&mut self) {
        let res = render_launcher_frame(
            &self.device,
            self.glass.as_ref(),
            &self.app,
            self.palette,
            &self.text,
            &mut self.bitmaps,
        )
        .and_then(|_| self.device.present());

        if let Err(err) = res {
            if DCompDevice::is_device_lost(&err) {
                self.bitmaps.clear();
                if let Some(g) = &mut self.glass {
                    g.clear_backdrop();
                }
                if let Err(e) = self.device.recreate() {
                    logger::error(&format!("设备重建失败: {e}"));
                    return;
                }
                self.glass = QyinGlassRenderer::new(self.device.d3d_device()).ok();
                let _ = render_launcher_frame(
                    &self.device,
                    self.glass.as_ref(),
                    &self.app,
                    self.palette,
                    &self.text,
                    &mut self.bitmaps,
                )
                .and_then(|_| self.device.present());
            } else {
                logger::error(&format!("Direct2D/D3D11 渲染失败: {err}"));
            }
        }
    }

    fn on_anim_tick(&mut self) {
        if !self.app.is_visible() {
            self.stop_anim_timer();
            return;
        }
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f32().clamp(0.001, 0.05);
        self.last_tick = now;

        let mut palette_animating = false;
        if self.palette_blend_t < 1.0 {
            self.palette_blend_t = (self.palette_blend_t + dt / PALETTE_TRANSITION_SEC).min(1.0);
            let eased = 1.0 - (1.0 - self.palette_blend_t).powi(3);
            self.palette = Palette::lerp(self.palette_from, self.palette_target, eased);
            palette_animating = self.palette_blend_t < 1.0;
            self.dirty = true;
        }

        let needs_more = self.app.tick(dt) || palette_animating;
        let was_dirty = self.dirty;
        self.dirty = false;
        if needs_more || was_dirty {
            self.render();
        }
        if !needs_more && !self.dirty {
            self.stop_anim_timer();
        }
    }

    fn cursor_dip(&self, lparam: LPARAM) -> (f32, f32) {
        let scale = self.device.dpi() / 96.0;
        let x = ((lparam.0 & 0xFFFF) as i16) as f32 / scale;
        let y = (((lparam.0 >> 16) & 0xFFFF) as i16) as f32 / scale;
        (x, y)
    }

    fn ensure_mouse_track(&mut self) {
        if !self.tracking_mouse {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: 注册 WM_MOUSELEAVE 以在滑出窗口时平滑回弹波浪。
            unsafe {
                if TrackMouseEvent(&mut tme).is_ok() {
                    self.tracking_mouse = true;
                }
            }
        }
    }
}

fn query_system_reduce_motion() -> bool {
    let mut anim_enabled = BOOL(1);
    // SAFETY: SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION) 查询 Windows 减少动态效果开关。
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut anim_enabled as *mut BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
    };
    ok && !anim_enabled.as_bool()
}

fn format_local_clock_date() -> (String, String) {
    // SAFETY: GetLocalTime 是只读系统本地时间查询，零外部依赖。
    let st = unsafe { GetLocalTime() };
    let weekday = match st.wDayOfWeek {
        0 => "星期日",
        1 => "星期一",
        2 => "星期二",
        3 => "星期三",
        4 => "星期四",
        5 => "星期五",
        _ => "星期六",
    };
    let time_str = format!("{:02}:{:02}", st.wHour, st.wMinute);
    let date_str = format!("{}月{}日  {}", st.wMonth, st.wDay, weekday);
    (time_str, date_str)
}

fn anchor_x(mon: MonitorInfo, side: PanelSide, width_px: i32) -> i32 {
    match side {
        PanelSide::Left => mon.left,
        PanelSide::Right => (mon.right - width_px).max(mon.left),
    }
}

pub fn run_app(config: AppConfig, smoke_ms: Option<u32>, show_on_start: bool) -> Result<(), String> {
    // SAFETY: 主 UI 线程创建无焦点置顶 DirectComposition 窗口与系统托盘并运行消息循环。
    unsafe {
        let hinstance =
            GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW 失败: {e}"))?;
        let class_name = w!("EdgeWaveOverlayWindow");
        if smoke_ms.is_none() {
            if let Ok(existing) = FindWindowW(class_name, w!("EdgeWave")) {
                if !existing.0.is_null() {
                    let _ = PostMessageW(existing, WM_APP_SHOW_EXISTING, WPARAM(0), LPARAM(0));
                    logger::info("检测到已有 EdgeWave 实例，已唤醒现有面板并退出重复进程");
                    return Ok(());
                }
            }
        }
        let cursor = LoadCursorW(None, IDC_ARROW).ok().unwrap_or_default();
        let icon_flags = LR_DEFAULTCOLOR | LR_SHARED;
        let icon_lg = LoadImageW(
            hinstance,
            PCWSTR(std::ptr::without_provenance::<u16>(1)),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXICON).max(32),
            GetSystemMetrics(SM_CYICON).max(32),
            icon_flags,
        )
        .ok()
        .map(|h| HICON(h.0))
        .unwrap_or_default();
        let icon_sm = LoadImageW(
            hinstance,
            PCWSTR(std::ptr::without_provenance::<u16>(1)),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON).max(16),
            GetSystemMetrics(SM_CYSMICON).max(16),
            icon_flags,
        )
        .ok()
        .map(|h| HICON(h.0))
        .unwrap_or_default();

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            hIcon: icon_lg,
            hIconSm: icon_sm,
            hCursor: cursor,
            hbrBackground: HBRUSH(null_mut()),
            lpszClassName: class_name,
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            return Err("RegisterClassExW 注册窗口类失败".to_string());
        }

        let monitors = monitor::enumerate_monitors();
        let primary_idx = monitor::primary_index(&monitors);
        let mon = monitors[primary_idx];
        let side = PanelSide::from_config(&config.edge.side);

        let ex_style =
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;

        let width_px = (BASE_PANEL_WIDTH_DIP * (mon.dpi / 96.0)).round().max(1.0) as u32;
        let height_px = mon.height_px() as u32;
        let pos_x = anchor_x(mon, side, width_px as i32);

        let hwnd = CreateWindowExW(
            ex_style,
            class_name,
            w!("EdgeWave"),
            WS_POPUP,
            pos_x,
            mon.top,
            width_px as i32,
            height_px as i32,
            None,
            None,
            hinstance,
            None,
        )
        .map_err(|e| format!("CreateWindowExW 失败: {e}"))?;

        let dpi = (GetDpiForWindow(hwnd) as f32).max(mon.dpi);
        let mut host = WindowHost::new(
            hwnd,
            config,
            monitors,
            primary_idx,
            width_px,
            height_px,
            dpi,
        )?;

        if show_on_start {
            host.show_panel_on_monitor(primary_idx, true);
        } else if smoke_ms.is_none() && !host.app.config.onboarding_completed {
            host.show_onboarding_on_start();
        }

        let slot_ptr = Box::into_raw(Box::new(HostSlot::new(host)));
        let host_drop_guard = DeferredHostDrop {
            hwnd,
            ptr: slot_ptr,
        };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, slot_ptr as isize);

        let rx_found = launcher::detect_rust_explorer().is_some();
        logger::info(&format!(
            "V1.0 运行态就绪: {}x{} px @ {:.0} DPI, side={:?}, 桌面实时同步+热键拼音搜索+壁纸欣赏+主题色联动已就绪, rust-explorer联动={}",
            width_px, height_px, dpi, side, rx_found
        ));

        if let Some(ms) = smoke_ms {
            let _ = SetTimer(hwnd, TIMER_SMOKE_EXIT, ms, None);
        }

        let mut msg = MSG::default();
        let mut loop_err: Option<String> = None;
        loop {
            match classify_get_message_result(GetMessageW(&mut msg, None, 0, 0).0) {
                GetMessageOutcome::Quit => break,
                GetMessageOutcome::Error => {
                    let err = GetLastError();
                    let detail = format!("GetMessageW 返回错误 -1 (Win32 error={})", err.0);
                    logger::error(&detail);
                    loop_err = Some(detail);
                    break;
                }
                GetMessageOutcome::Message => {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                    if (*slot_ptr).take_exit_requested() && IsWindow(hwnd).as_bool() {
                        let _ = DestroyWindow(hwnd);
                    }
                }
            }
        }

        // 消息循环完全退出后再统一 drop 宿主，确保任何 wnd_proc 栈帧存续期间都不会释放宿主。
        drop(host_drop_guard);
        if let Some(err) = loop_err {
            return Err(err);
        }
        Ok(())
    }
}

const DEFERRED_WAKE: u8 = 1 << 0;
const DEFERRED_DISPLAY_CHANGE: u8 = 1 << 1;
const DEFERRED_SETTING_CHANGE: u8 = 1 << 2;
const DEFERRED_REPAINT: u8 = 1 << 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GetMessageOutcome {
    Quit,
    Error,
    Message,
}

fn classify_get_message_result(ret: i32) -> GetMessageOutcome {
    match ret {
        0 => GetMessageOutcome::Quit,
        -1 => GetMessageOutcome::Error,
        _ => GetMessageOutcome::Message,
    }
}

/// `GWLP_USERDATA` 指向的单线程宿主槽位。
/// 借用/延后/退出标志放在 `UnsafeCell<T>` 之外，重入时经裸指针读取这些 `Cell` 与外层 `&mut T` 区域完全不相交。
struct HostSlot<T> {
    borrowed: Cell<bool>,
    deferred: Cell<u8>,
    exit_requested: Cell<bool>,
    host: UnsafeCell<T>,
}

impl<T> HostSlot<T> {
    fn new(host: T) -> Self {
        Self {
            borrowed: Cell::new(false),
            deferred: Cell::new(0),
            exit_requested: Cell::new(false),
            host: UnsafeCell::new(host),
        }
    }

    fn is_borrowed(&self) -> bool {
        self.borrowed.get()
    }

    fn mark_deferred(&self, flag: u8) {
        self.deferred.set(self.deferred.get() | flag);
    }

    fn take_deferred(&self) -> u8 {
        self.deferred.replace(0)
    }

    fn request_exit(&self) {
        self.exit_requested.set(true);
    }

    fn take_exit_requested(&self) -> bool {
        self.exit_requested.replace(false)
    }

    /// 必须在造出 `&mut T` 之前通过裸指针检查 `borrowed`，已借用时返回 `None` 杜绝第二个 `&mut`。
    ///
    /// # Safety
    /// `slot` 若非空，必须指向当前 UI 线程上存活的 `HostSlot<T>`（由 `run_app` 持有直至消息循环退出）。
    unsafe fn try_borrow_ptr(slot: *const Self, hwnd: HWND) -> Option<HostBorrowGuard<T>> {
        if slot.is_null() || (*slot).is_borrowed() {
            return None;
        }
        (*slot).borrowed.set(true);
        Some(HostBorrowGuard { slot, hwnd })
    }
}

struct HostBorrowGuard<T> {
    slot: *const HostSlot<T>,
    hwnd: HWND,
}

impl<T> Deref for HostBorrowGuard<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        // SAFETY: 本守卫独占 `borrowed == true` 期间对 `host` 的访问，且 `slot` 存活至消息循环结束。
        unsafe { &*(*self.slot).host.get() }
    }
}

impl<T> DerefMut for HostBorrowGuard<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        // SAFETY: 本守卫独占 `borrowed == true` 期间对 `host` 的可变访问，重入路径已阻断第二个 `&mut`。
        unsafe { &mut *(*self.slot).host.get() }
    }
}

impl<T> Drop for HostBorrowGuard<T> {
    fn drop(&mut self) {
        // SAFETY: 先归还借用标志，再异步重投递期间延后的唤醒/变更消息，避免事件丢失与忙等。
        unsafe {
            (*self.slot).borrowed.set(false);
            let pending = (*self.slot).take_deferred();
            if pending != 0 && !self.hwnd.0.is_null() && IsWindow(self.hwnd).as_bool() {
                flush_deferred_messages(self.hwnd, pending);
            }
        }
    }
}

struct DeferredHostDrop {
    hwnd: HWND,
    ptr: *mut HostSlot<WindowHost>,
}

impl Drop for DeferredHostDrop {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            // SAFETY: 仅在 run_app 消息循环完全退出后析构；若因 GetMessageW 返回 -1 提前退出，
            // 先摘除 GWLP_USERDATA 并销毁窗口，再释放唯一持有的 Box<HostSlot<WindowHost>>。
            unsafe {
                if IsWindow(self.hwnd).as_bool() {
                    let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                    let _ = DestroyWindow(self.hwnd);
                }
                drop(Box::from_raw(self.ptr));
            }
            self.ptr = null_mut();
        }
    }
}

unsafe fn flush_deferred_messages(hwnd: HWND, pending: u8) {
    if (pending & DEFERRED_WAKE) != 0 {
        let _ = PostMessageW(hwnd, WM_APP_WAKE, WPARAM(0), LPARAM(0));
    }
    if (pending & DEFERRED_DISPLAY_CHANGE) != 0 {
        let _ = PostMessageW(hwnd, WM_DISPLAYCHANGE, WPARAM(0), LPARAM(0));
    }
    if (pending & DEFERRED_SETTING_CHANGE) != 0 {
        let _ = PostMessageW(hwnd, WM_SETTINGCHANGE, WPARAM(0), LPARAM(0));
    }
    if (pending & DEFERRED_REPAINT) != 0 {
        let _ = InvalidateRect(hwnd, None, false);
    }
}

unsafe fn host_slot_ptr(hwnd: HWND) -> *const HostSlot<WindowHost> {
    GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const HostSlot<WindowHost>
}

unsafe fn try_borrow_host(hwnd: HWND) -> Option<HostBorrowGuard<WindowHost>> {
    HostSlot::try_borrow_ptr(host_slot_ptr(hwnd), hwnd)
}

unsafe fn handle_reentrant_message(
    hwnd: HWND,
    slot: *const HostSlot<WindowHost>,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_APP_WAKE => {
            (*slot).mark_deferred(DEFERRED_WAKE);
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            (*slot).mark_deferred(DEFERRED_DISPLAY_CHANGE);
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            (*slot).mark_deferred(DEFERRED_SETTING_CHANGE);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            // 重入期间原 lparam 指针在返回后可能失效，延后刷新显示器/DPI 并在下次渲染时对齐。
            (*slot).mark_deferred(DEFERRED_DISPLAY_CHANGE);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_PAINT => {
            // 必须验证更新区域，否则 Windows 会持续重发 WM_PAINT 形成死循环。
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            let _ = EndPaint(hwnd, &ps);
            (*slot).mark_deferred(DEFERRED_REPAINT);
            LRESULT(0)
        }
        WM_CLOSE => {
            (*slot).request_exit();
            let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_SMOKE_EXIT {
                let _ = KillTimer(hwnd, TIMER_SMOKE_EXIT);
                (*slot).request_exit();
                let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            LRESULT(0)
        }
        WM_APP_TRAY
        | WM_APP_SHOW_EXISTING
        | WM_HOTKEY
        | WM_SIZE
        | WM_MOUSEMOVE
        | WM_MOUSELEAVE
        | WM_MOUSEWHEEL
        | WM_LBUTTONDOWN
        | WM_RBUTTONUP
        | WM_CAPTURECHANGED
        | WM_CHAR
        | WM_SYSCHAR
        | WM_SYSKEYDOWN => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_DESTROY => {
            let _ = UnregisterHotKey(hwnd, HOTKEY_ID_SEARCH);
            if let Some(mut host) = try_borrow_host(hwnd) {
                host.stop_anim_timer();
                host.stop_ambient_clock_timer();
                host.cancel_folder_hover_timer();
                host.cancel_record_done_timer();
                if host.wallpaper_poll_running {
                    let _ = KillTimer(hwnd, TIMER_WALLPAPER_POLL);
                    host.wallpaper_poll_running = false;
                }
            }
            PostQuitMessage(0);
            return LRESULT(0);
        }
        WM_NCDESTROY => {
            // 仅摘除 GWLP_USERDATA，绝不在消息处理栈帧中 drop 宿主；统一由 run_app 退出循环后释放。
            let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            return LRESULT(0);
        }
        _ => {}
    }

    let slot = host_slot_ptr(hwnd);
    if slot.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    if (*slot).is_borrowed() {
        return handle_reentrant_message(hwnd, slot, msg, wparam, lparam);
    }

    match msg {
        WM_APP_WAKE => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                host.drain_events();
            }
            LRESULT(0)
        }
        WM_APP_TRAY => {
            let should_exit = if let Some(mut host) = try_borrow_host(hwnd) {
                host.handle_tray_message((lparam.0 & 0xFFFF) as u32);
                std::mem::take(&mut host.exit_requested)
            } else {
                false
            };
            if should_exit {
                (*slot).request_exit();
            }
            LRESULT(0)
        }
        WM_APP_SHOW_EXISTING => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                let primary = monitor::primary_index(&host.monitors);
                host.show_panel_on_monitor(primary, true);
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            if wparam.0 == HOTKEY_ID_SEARCH as usize {
                if let Some(mut host) = try_borrow_host(hwnd) {
                    if host.app.is_expanded && host.app.is_search_active() {
                        host.hide_panel_ex(0, true);
                    } else {
                        let mon_idx = host.monitor_under_cursor();
                        host.show_panel_interactive(mon_idx, false);
                    }
                }
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                host.refresh_monitors();
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                let reduced = query_system_reduce_motion();
                if reduced != host.app.system_reduce_motion {
                    host.app.set_system_reduce_motion(reduced);
                    logger::info(&format!("检测到系统减少动态效果变化: reduce_motion={reduced}"));
                    if host.app.is_visible() {
                        host.dirty = true;
                        host.request_frame();
                    }
                }
                host.request_wallpaper_sample();
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            if let Some(mut host) = try_borrow_host(hwnd) {
                if host.app.is_visible() {
                    host.render();
                }
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SIZE => {
            let (w, h) = ((lparam.0 & 0xFFFF) as u32, ((lparam.0 >> 16) & 0xFFFF) as u32);
            if w > 0 && h > 0 {
                if let Some(mut host) = try_borrow_host(hwnd) {
                    let dpi = (GetDpiForWindow(hwnd) as f32).max(96.0);
                    if let Err(err) = host.device.resize(w, h, dpi) {
                        logger::warn(&format!("WM_SIZE 调整后台缓冲失败 ({w}x{h}): {err}"));
                    } else {
                        let (wd, hd) = host.device.size_dip();
                        host.app.on_resize(wd, hd);
                        if host.app.is_expanded {
                            host.dirty = true;
                            host.request_frame();
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = ((wparam.0 & 0xFFFF) as f32).max(96.0);
            let s = *(lparam.0 as *const RECT);
            if let Some(mut host) = try_borrow_host(hwnd) {
                let nw = (host.app.desired_panel_width_dip() * (new_dpi / 96.0))
                    .round()
                    .max(1.0) as i32;
                let nh = (s.bottom - s.top).max(400);
                let _ = SetWindowPos(hwnd, HWND_TOPMOST, s.left, s.top, nw, nh, SWP_NOACTIVATE);
                if host.device.resize(nw as u32, nh as u32, new_dpi).is_ok() {
                    let (wd, hd) = host.device.size_dip();
                    host.app.on_resize(wd, hd);
                    if host.app.is_expanded {
                        host.dirty = true;
                        host.request_frame();
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                if host.app.is_visible() {
                    host.ensure_mouse_track();
                    let prev_width = host.app.desired_panel_width_dip();
                    let (x, y) = host.cursor_dip(lparam);
                    let now_ms = host.now_ms();
                    let (changed, arm_folder) = host.app.on_pointer_move(x, y, now_ms);
                    if arm_folder {
                        host.arm_folder_hover_timer();
                    } else if host.app.pending_hover_folder.is_none() {
                        host.cancel_folder_hover_timer();
                    }
                    if (host.app.desired_panel_width_dip() - prev_width).abs() > 1.0 {
                        host.sync_panel_geometry(false, None);
                    }
                    if changed {
                        host.dirty = true;
                        host.request_frame();
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                host.tracking_mouse = false;
                host.cancel_folder_hover_timer();
                if host.app.is_visible() && host.app.on_pointer_leave() {
                    host.dirty = true;
                    host.request_frame();
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                if host.app.is_expanded {
                    let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
                    if host.app.on_wheel(delta) {
                        host.dirty = true;
                        host.request_frame();
                    }
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                if host.app.is_visible() {
                    let (x, y) = host.cursor_dip(lparam);
                    if host.app.on_pointer_down(x, y) {
                        let _ = SetCapture(hwnd);
                        host.dirty = true;
                        host.request_frame();
                    }
                }
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                if host.app.on_pointer_cancel() {
                    host.dirty = true;
                    host.request_frame();
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            if let Some(mut host) = try_borrow_host(hwnd) {
                if host.app.is_visible() {
                    let prev_width = host.app.desired_panel_width_dip();
                    let (x, y) = host.cursor_dip(lparam);
                    match host.app.on_left_click(x, y) {
                        ClickOutcome::DismissOnboarding => {
                            host.complete_onboarding();
                            host.dirty = true;
                            host.request_frame();
                        }
                        ClickOutcome::EnterSearch => {
                            if host.app.onboarding_active {
                                host.complete_onboarding();
                            }
                            let mon_idx = host.active_monitor;
                            host.show_panel_interactive(mon_idx, false);
                        }
                        ClickOutcome::LaunchAndHide(target) => {
                            if host.app.onboarding_active {
                                host.complete_onboarding();
                            }
                            let _ = launcher::launch_path(&target, false);
                            let cooldown = host.app.config.edge.cooldown_after_launch_ms;
                            host.hide_panel(cooldown);
                        }
                        ClickOutcome::OpenFolder(fid) => {
                            if host.app.onboarding_active {
                                host.complete_onboarding();
                            }
                            host.open_folder_popover(&fid);
                        }
                        ClickOutcome::ContextMenuExecuted { target, action } => {
                            host.execute_context_menu_action(target, action);
                        }
                        ClickOutcome::ContextMenuDismissed => {
                            host.watcher.set_pause_leave_timer(false);
                            host.dirty = true;
                            host.request_frame();
                        }
                        ClickOutcome::NeedFrame => {
                            if (host.app.desired_panel_width_dip() - prev_width).abs() > 1.0 {
                                host.sync_panel_geometry(false, None);
                            }
                            host.dirty = true;
                            host.request_frame();
                        }
                        ClickOutcome::None => {}
                    }
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                let (x, y) = host.cursor_dip(lparam);
                host.handle_right_click(x, y);
            }
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                let vk = (wparam.0 & 0xFFFF) as u32;
                if host.app.is_recording_hotkey() {
                    if vk == u32::from(VK_ESCAPE.0) {
                        host.hide_panel_ex(0, true);
                        return LRESULT(0);
                    }
                    let ctrl = GetKeyState(i32::from(VK_CONTROL.0)) < 0;
                    let alt = GetKeyState(i32::from(VK_MENU.0)) < 0;
                    let shift = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
                    let win = GetKeyState(i32::from(VK_LWIN.0)) < 0
                        || GetKeyState(i32::from(VK_RWIN.0)) < 0;
                    if let Some(spec) = HotkeySpec::from_key_press(ctrl, alt, shift, win, vk) {
                        if host.try_apply_recorded_hotkey(&spec) {
                            host.app.set_hotkey_record_status(
                                format!("已生效: {}", spec.display_label()),
                                false,
                            );
                            let _ = SetTimer(hwnd, TIMER_RECORD_DONE_HIDE, 750, None);
                        } else {
                            host.app.set_hotkey_record_status(
                                format!("{} 已被占用，请换组合键", spec.display_label()),
                                true,
                            );
                        }
                        host.dirty = true;
                        host.request_frame();
                    }
                    return LRESULT(0);
                }

                if host.app.onboarding_active
                    && (vk == u32::from(VK_ESCAPE.0)
                        || vk == u32::from(VK_RETURN.0)
                        || vk == u32::from(VK_SPACE.0))
                {
                    host.complete_onboarding();
                    host.dirty = true;
                    host.request_frame();
                    return LRESULT(0);
                }

                if vk == u32::from(VK_ESCAPE.0) {
                    if host.app.close_context_menu() {
                        host.watcher.set_pause_leave_timer(false);
                        host.dirty = true;
                        host.request_frame();
                    } else if host.app.open_folder_id.is_some()
                        && matches!(
                            host.app.keyboard_focus,
                            Some(HitTarget::PopoverOpenDirButton | HitTarget::PopoverFileRow(_))
                        )
                    {
                        if let Some(fid) = host.app.open_folder_id.clone() {
                            host.app.close_folder();
                            host.app.keyboard_focus = Some(HitTarget::FolderRow(fid));
                            host.sync_panel_geometry(false, None);
                            host.dirty = true;
                            host.request_frame();
                        }
                    } else {
                        host.hide_panel_ex(0, true);
                    }
                    return LRESULT(0);
                }

                if host.app.is_search_active() {
                    if vk == u32::from(VK_RETURN.0) {
                        if let Some(target) = host.app.selected_search_target() {
                            let _ = launcher::launch_path(&target, false);
                            let cooldown = host.app.config.edge.cooldown_after_launch_ms;
                            host.hide_panel_ex(cooldown, false);
                        }
                        return LRESULT(0);
                    } else if vk == u32::from(VK_UP.0) {
                        if host.app.on_search_move_selection(-1) {
                            host.dirty = true;
                            host.request_frame();
                        }
                        return LRESULT(0);
                    } else if vk == u32::from(VK_DOWN.0) {
                        if host.app.on_search_move_selection(1) {
                            host.dirty = true;
                            host.request_frame();
                        }
                        return LRESULT(0);
                    } else if vk == u32::from(VK_HOME.0) || vk == u32::from(VK_END.0) {
                        if host.app.on_keyboard_home_end(vk == u32::from(VK_END.0)) {
                            host.dirty = true;
                            host.request_frame();
                        }
                        return LRESULT(0);
                    } else if vk == u32::from(VK_BACK.0) {
                        if host.app.on_search_backspace() {
                            host.dirty = true;
                            host.request_frame();
                        }
                        return LRESULT(0);
                    }
                } else if host.app.is_visible() {
                    if vk == u32::from(VK_TAB.0) {
                        let shift = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
                        if host.app.on_keyboard_tab(shift) {
                            host.dirty = true;
                            host.request_frame();
                        }
                        return LRESULT(0);
                    } else if vk == u32::from(VK_UP.0) {
                        if host.app.on_keyboard_move_vertical(-1) {
                            host.dirty = true;
                            host.request_frame();
                        }
                        return LRESULT(0);
                    } else if vk == u32::from(VK_DOWN.0) {
                        if host.app.on_keyboard_move_vertical(1) {
                            host.dirty = true;
                            host.request_frame();
                        }
                        return LRESULT(0);
                    } else if vk == u32::from(VK_HOME.0) || vk == u32::from(VK_END.0) {
                        if host.app.on_keyboard_home_end(vk == u32::from(VK_END.0)) {
                            host.dirty = true;
                            host.request_frame();
                        }
                        return LRESULT(0);
                    } else if vk == u32::from(VK_LEFT.0) || vk == u32::from(VK_RIGHT.0) {
                        let towards_list = (host.app.side == PanelSide::Left && vk == u32::from(VK_RIGHT.0))
                            || (host.app.side == PanelSide::Right && vk == u32::from(VK_LEFT.0));
                        if towards_list {
                            if let Some(HitTarget::FolderRow(fid)) = host.app.keyboard_focus.clone() {
                                host.open_folder_popover(&fid);
                                host.app.keyboard_focus = Some(HitTarget::PopoverOpenDirButton);
                                host.dirty = true;
                                host.request_frame();
                            } else if host.app.on_keyboard_tab(false) {
                                host.dirty = true;
                                host.request_frame();
                            }
                        } else if host.app.on_keyboard_tab(true) {
                            host.dirty = true;
                            host.request_frame();
                        }
                        return LRESULT(0);
                    } else if vk == u32::from(VK_RETURN.0) || vk == u32::from(VK_SPACE.0) {
                        match host.app.on_keyboard_activate() {
                            ClickOutcome::LaunchAndHide(target) => {
                                let _ = launcher::launch_path(&target, false);
                                let cooldown = host.app.config.edge.cooldown_after_launch_ms;
                                host.hide_panel_ex(cooldown, false);
                            }
                            ClickOutcome::OpenFolder(fid) => {
                                host.open_folder_popover(&fid);
                                host.app.keyboard_focus = Some(HitTarget::PopoverOpenDirButton);
                                host.dirty = true;
                                host.request_frame();
                            }
                            ClickOutcome::NeedFrame => {
                                host.dirty = true;
                                host.request_frame();
                            }
                            _ => {}
                        }
                        return LRESULT(0);
                    }
                }
            }
            if msg == WM_SYSKEYDOWN {
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_CHAR | WM_SYSCHAR => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                if host.app.is_recording_hotkey() {
                    return LRESULT(0);
                }
                if msg == WM_CHAR && host.app.is_search_active() {
                    let code = (wparam.0 & 0xFFFF) as u16;
                    let ch_opt = if (0xD800..=0xDBFF).contains(&code) {
                        host.pending_high_surrogate = Some(code);
                        None
                    } else if (0xDC00..=0xDFFF).contains(&code) {
                        host.pending_high_surrogate.take().and_then(|hi| {
                            let cp = 0x10000
                                + (((u32::from(hi) - 0xD800) << 10) | (u32::from(code) - 0xDC00));
                            char::from_u32(cp)
                        })
                    } else {
                        host.pending_high_surrogate = None;
                        char::from_u32(u32::from(code))
                    };
                    if let Some(ch) = ch_opt {
                        if host.app.on_search_char(ch) {
                            host.dirty = true;
                            host.request_frame();
                        }
                    }
                    return LRESULT(0);
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_ANIM {
                if let Some(mut host) = try_borrow_host(hwnd) {
                    host.on_anim_tick();
                }
            } else if wparam.0 == TIMER_FOLDER_HOVER {
                if let Some(mut host) = try_borrow_host(hwnd) {
                    host.cancel_folder_hover_timer();
                    if host.app.context_menu.is_none() {
                        if let Some(fid) = host.app.pending_hover_folder.clone() {
                            host.open_folder_popover(&fid);
                        }
                    }
                }
            } else if wparam.0 == TIMER_RECORD_DONE_HIDE {
                let _ = KillTimer(hwnd, TIMER_RECORD_DONE_HIDE);
                if let Some(mut host) = try_borrow_host(hwnd) {
                    host.hide_panel_ex(0, true);
                }
            } else if wparam.0 == TIMER_AMBIENT_CLOCK {
                if let Some(mut host) = try_borrow_host(hwnd) {
                    if host.app.is_ambient {
                        let (t_str, d_str) = format_local_clock_date();
                        if host.app.update_ambient_clock(t_str, d_str) {
                            host.dirty = true;
                            host.request_frame();
                        }
                    }
                }
            } else if wparam.0 == TIMER_WALLPAPER_POLL {
                if let Some(host) = try_borrow_host(hwnd) {
                    if host.app.is_visible() {
                        host.request_wallpaper_sample();
                    }
                }
            } else if wparam.0 == TIMER_SMOKE_EXIT {
                let _ = KillTimer(hwnd, TIMER_SMOKE_EXIT);
                (*slot).request_exit();
                let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_slot_blocks_reentrant_borrow_and_preserves_deferred_flags() {
        let slot = HostSlot::new(10u32);
        let slot_ptr: *const HostSlot<u32> = &slot;

        // SAFETY: slot 在本测试栈帧内存活，且传入空 HWND 跳过 Win32 PostMessageW。
        unsafe {
            assert!(!slot.is_borrowed());
            let mut guard =
                HostSlot::try_borrow_ptr(slot_ptr, HWND::default()).expect("首次借用应成功");
            assert!(slot.is_borrowed());
            assert!(
                HostSlot::try_borrow_ptr(slot_ptr, HWND::default()).is_none(),
                "重入期间必须拒绝第二次可变借用"
            );

            // 重入期间记录的延后唤醒与退出标志应被保留，且不与外层 &mut 别名冲突
            slot.mark_deferred(DEFERRED_WAKE | DEFERRED_REPAINT);
            slot.request_exit();
            *guard += 5;
            drop(guard);

            assert!(!slot.is_borrowed());
            assert_eq!(
                slot.take_deferred(),
                0,
                "guard 析构应消费并清空 deferred 标志"
            );
            assert!(slot.take_exit_requested());
            assert!(!slot.take_exit_requested());

            let guard2 =
                HostSlot::try_borrow_ptr(slot_ptr, HWND::default()).expect("释放后应可再次借用");
            assert_eq!(*guard2, 15);
        }
    }

    #[test]
    fn host_slot_null_ptr_returns_none() {
        // SAFETY: 空指针分支必须在解引用前返回 None。
        unsafe {
            assert!(HostSlot::<u32>::try_borrow_ptr(std::ptr::null(), HWND::default()).is_none());
        }
    }

    #[test]
    fn get_message_return_code_is_classified_explicitly() {
        assert_eq!(classify_get_message_result(0), GetMessageOutcome::Quit);
        assert_eq!(classify_get_message_result(-1), GetMessageOutcome::Error);
        assert_eq!(classify_get_message_result(1), GetMessageOutcome::Message);
        assert_eq!(classify_get_message_result(42), GetMessageOutcome::Message);
    }
}
