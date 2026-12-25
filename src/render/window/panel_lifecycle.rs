use super::graphics_init::{clamp_dpi, px_to_dip};
use super::{
    query_system_reduce_motion, resolve_window_anchor_x, WindowHost, PALETTE_TRANSITION_MANUAL_SEC,
    TIMER_RECORD_DONE_HIDE, WM_APP_TRAY, WM_APP_WAKE,
};
use crate::app::AppState;
use crate::core::config::AppConfig;
use crate::core::logger;
use crate::core::model::WorkerTask;
use crate::core::recent_launches::RecentLaunches;
use crate::core::theme_luminance::{DynamicPollHealth, WallpaperThemeStabilizer};
use crate::core::workspace_launch::WorkspaceLaunchQueue;
use crate::platform::app_scanner;
use crate::platform::desktop_watcher::DesktopWatcherHandle;
use crate::platform::edge_watcher::EdgeWatcherHandle;
use crate::platform::monitor::{self, MonitorInfo};
use crate::platform::tray::TrayIcon;
use crate::platform::worker::StaWorker;
use crate::render::bitmap_cache::BitmapCache;
use crate::render::palette::Palette;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::time::Instant;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongPtrW, IsWindow, KillTimer, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOPMOST,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, WS_EX_NOACTIVATE,
};

impl WindowHost {
    pub(super) fn new(
        hwnd: HWND,
        config: AppConfig,
        monitors: Vec<MonitorInfo>,
        active_monitor: usize,
        width_px: u32,
        height_px: u32,
        dpi: f32,
    ) -> Result<Self, String> {
        // M6：隐藏冷启动不创建 DComp/D2D、DirectWrite 与 ScrimOverlay，首次展示时按需初始化。
        let system_lang = crate::platform::detect_system_ui_lang();
        let ui_lang = config.resolved_language_pref().resolve(system_lang);
        let palette = Palette::from_theme_name(&config.appearance.theme);
        let tray = TrayIcon::new(hwnd, WM_APP_TRAY, ui_lang);
        let last_known_dpi = clamp_dpi(dpi);
        let (w_dip, h_dip) = px_to_dip(width_px, height_px, last_known_dpi);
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
            event_tx.clone(),
            config.clone(),
            monitors.clone(),
        );
        let need_wallpaper_sample = config.appearance.theme.eq_ignore_ascii_case("auto")
            || config.appearance.follow_wallpaper_accent;
        let is_right = config.edge.side.eq_ignore_ascii_case("right");
        worker.send(WorkerTask::ScanApps(Box::new(config.clone())));
        if need_wallpaper_sample {
            worker.send(WorkerTask::SampleWallpaper { is_right });
        }

        let now = Instant::now();
        let mut app = AppState::new(config, w_dip, h_dip, system_lang);
        app.recent_launches = RecentLaunches::load_or_default();
        app.set_system_reduce_motion(query_system_reduce_motion());
        // 启动期读取真实电源快照：若系统已在节能模式，立即按运行态降级并武装首次展开轻 Toast。
        let power_snapshot = crate::platform::power::query_system_power();
        let prev_power_tier = app.power_tier;
        app.set_power_snapshot(power_snapshot);
        let next_power_tier = app.power_tier;
        let mut host = Self {
            hwnd,
            app,
            device: None,
            glass: None,
            glass_init_attempted: false,
            scrim: None,
            scrim_init_attempted: false,
            last_known_dpi,
            last_region_rects: Vec::new(),
            last_interactive_rects: Vec::new(),
            last_region_origin: None,
            text: None,
            bitmaps: BitmapCache::new(),
            pending_predecoded_icons: HashMap::new(),
            pending_bitmap_invalidations: HashSet::new(),
            palette,
            palette_from: palette,
            palette_target: palette,
            palette_blend_t: 1.0,
            palette_transition_sec: PALETTE_TRANSITION_MANUAL_SEC,
            theme_stabilizer: WallpaperThemeStabilizer::new(),
            dynamic_poll_health: DynamicPollHealth::Normal,
            last_live_theme_sample: None,
            auto_is_light: None,
            wallpaper_accent: None,
            wallpaper_is_dynamic: false,
            desktop_exposed: false,
            ambient_clock_running: false,
            wallpaper_poll_running: false,
            wallpaper_poll_interval_ms: None,
            live_backdrop_interval_ms: None,
            pending_energy_saver_toast: false,
            tray,
            monitors,
            active_monitor,
            anim_running: false,
            dirty: false,
            tracking_mouse: false,
            activatable_mode: false,
            drag_auto_hide_locked: false,
            suppress_next_rbutton_up: false,
            hotkey_conflict: false,
            exit_requested: false,
            pending_hide: None,
            workspace_launch: WorkspaceLaunchQueue::default(),
            prev_foreground_hwnd: HWND::default(),
            pending_high_surrogate: None,
            start_instant: now,
            last_tick: now,
            event_tx,
            event_rx,
            settings_window: None,
            settings_preview_baseline: None,
            worker,
            watcher,
            _desktop_watcher: desktop_watcher,
        };
        host.sync_global_hotkey();
        host.apply_power_tier_transition(prev_power_tier, next_power_tier);
        Ok(host)
    }

    pub(super) fn now_ms(&self) -> u64 {
        self.start_instant.elapsed().as_millis() as u64
    }

    pub(super) fn current_monitor(&self) -> MonitorInfo {
        let idx = if self.active_monitor < self.monitors.len() {
            self.active_monitor
        } else {
            monitor::primary_index(&self.monitors)
        };
        self.monitors[idx]
    }

    fn sync_monitor_work_insets(&mut self, mon: MonitorInfo) {
        let dpi = mon.dpi.max(96.0);
        let scale = dpi / 96.0;
        let (_, wt, _, wb) = mon.work_rect_local_px();
        let top_dip = (wt.max(0) as f32) / scale;
        let bot_dip = ((mon.height_px() - wb).max(0) as f32) / scale;
        self.app.set_work_insets_dip(top_dip, bot_dip);
    }

    pub(super) fn sync_panel_geometry(&mut self, force_show: bool, wait_for_entry: Option<bool>) {
        let mon = self.current_monitor();
        self.sync_monitor_work_insets(mon);
        let dpi = mon.dpi.max(96.0);
        let target_w_dip = self.app.desired_panel_width_dip();
        let width_px = (target_w_dip * (dpi / 96.0)).round().max(1.0) as i32;
        let height_px = mon.height_px();
        let pos_x = resolve_window_anchor_x(mon, self.app.side, self.app.is_ambient && !self.app.is_expanded, self.app.config.resolved_ambient_position(), width_px);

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

        let (wd, hd) = self.resize_surface_for_geometry(width_px as u32, height_px as u32, dpi);
        self.app.on_resize(wd, hd);

        if self.app.is_expanded {
            let rect_px = (pos_x, mon.top, pos_x + width_px, mon.top + height_px);
            self.watcher
                .update_expanded(true, rect_px, 0, wait_for_entry);
        }
    }

    pub(super) fn set_window_activatable(&mut self, activatable: bool) {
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

    pub(super) fn show_onboarding_on_start(&mut self) {
        let primary = monitor::primary_index(&self.monitors);
        self.app.show_onboarding();
        self.show_panel_on_monitor(primary, true);
    }

    pub(super) fn complete_onboarding(&mut self) {
        if !self.app.dismiss_onboarding() {
            return;
        }
        let mut cfg = self.saved_config_for_mutation();
        cfg.onboarding_completed = true;
        self.finish_inline_config_save(cfg, "欢迎引导状态");
        logger::info("用户已完成首次运行欢迎引导");
    }

    fn reset_show_timers(&mut self) { self.stop_ambient_clock_timer(); self.cancel_record_done_timer(); self.cancel_list_scroll_cue_timer(); }

    pub(super) fn show_panel_on_monitor(&mut self, monitor_idx: usize, wait_for_entry: bool) {
        self.pending_hide = None;
        self.reset_show_timers();
        self.set_window_activatable(false);
        self.prev_foreground_hwnd = HWND::default();
        self.active_monitor = if monitor_idx < self.monitors.len() {
            monitor_idx
        } else {
            monitor::primary_index(&self.monitors)
        };
        let mon = self.current_monitor();
        self.sync_monitor_work_insets(mon);
        if !self.ensure_graphics_ready() { return; }
        if let Some(scrim) = &mut self.scrim { scrim.hide(); }
        self.prepare_transition_from_ambient();
        self.capture_backdrop_if_hidden();
        self.app.on_show();
        self.sync_running_apps_snapshot();
        self.watcher.set_pause_leave_timer(false);
        self.sync_panel_geometry(false, Some(wait_for_entry));
        self.render();

        // SAFETY: SW_SHOWNOACTIVATE 展开面板且不抢占前台键盘焦点。
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        self.sync_panel_geometry(true, Some(wait_for_entry));
        self.sync_scrim_overlay();
        if self.wallpaper_is_dynamic {
            self.request_wallpaper_sample();
        }
        self.update_wallpaper_poll_timer();
        self.update_live_backdrop_timer();
        self.flush_pending_energy_saver_toast();
        self.request_frame();
    }

    pub(super) fn remember_foreground_window(&mut self) {
        // SAFETY: 记录原前台窗口，Esc 收起或退出交互输入态时精准归还焦点。
        let fg = unsafe { GetForegroundWindow() };
        if fg != self.hwnd && !fg.0.is_null() {
            self.prev_foreground_hwnd = fg;
        }
    }

    pub(super) fn restore_previous_foreground(&mut self) {
        let prev_fg = self.prev_foreground_hwnd;
        self.prev_foreground_hwnd = HWND::default();
        if !prev_fg.0.is_null() {
            // SAFETY: 仅在目标窗口句柄仍有效时归还前台焦点。
            unsafe {
                if IsWindow(prev_fg).as_bool() {
                    let _ = SetForegroundWindow(prev_fg);
                }
            }
        }
    }

    pub(super) fn enter_interactive_focus(&mut self) {
        self.remember_foreground_window();
        self.set_window_activatable(true);
        self.watcher.set_pause_leave_timer(true);
        // SAFETY: 仅在搜索、重命名或改键录制态激活窗口以接收键盘输入与中文输入法。
        unsafe {
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(self.hwnd);
        }
        self.sync_ime_anchor();
    }

    pub(super) fn exit_interactive_focus(&mut self, restore_focus: bool) {
        // 先恢复无焦点标志与防收起状态，避免 SetForegroundWindow 触发的 WM_ACTIVATE 重入误判隐藏。
        self.set_window_activatable(false);
        self.watcher
            .set_pause_leave_timer(self.app.context_menu.is_some());
        if restore_focus {
            self.restore_previous_foreground();
        } else {
            self.prev_foreground_hwnd = HWND::default();
        }
    }

    pub(super) fn show_panel_interactive(&mut self, monitor_idx: usize, for_hotkey_record: bool) {
        if self.pending_hide.take().is_some() { self.app.entrance.cancel_exit(); }
        self.reset_show_timers();
        let target_monitor = if monitor_idx < self.monitors.len() {
            monitor_idx
        } else {
            monitor::primary_index(&self.monitors)
        };
        let was_already_expanded = self.app.is_expanded && self.active_monitor == target_monitor;
        if was_already_expanded && !for_hotkey_record {
            if !self.ensure_graphics_ready() { return; }
            self.app.enter_search_mode();
            self.app.search_entered_from_peek = true;
            self.enter_interactive_focus();
            self.sync_panel_geometry(false, Some(true));
            self.dirty = false;
            self.render();
            self.flush_pending_energy_saver_toast();
            self.request_frame();
            return;
        }

        self.active_monitor = target_monitor;
        let mon = self.current_monitor();
        self.sync_monitor_work_insets(mon);
        if !self.ensure_graphics_ready() { return; }
        self.remember_foreground_window();
        if let Some(scrim) = &mut self.scrim { scrim.hide(); }
        self.prepare_transition_from_ambient();
        self.capture_backdrop_if_hidden();
        self.app.on_show();
        self.sync_running_apps_snapshot();
        if for_hotkey_record {
            self.app.enter_hotkey_recording();
        } else {
            self.app.enter_search_mode();
        }
        self.app.search_entered_from_peek = false;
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
        self.sync_ime_anchor();
        self.sync_scrim_overlay();
        self.update_wallpaper_poll_timer();
        self.update_live_backdrop_timer();
        self.flush_pending_energy_saver_toast();
        self.request_frame();
    }

    pub(super) fn hide_panel(&mut self, cooldown_ms: u64) {
        self.hide_panel_ex(cooldown_ms, false);
    }

    pub(super) fn hide_panel_ex(&mut self, cooldown_ms: u64, restore_focus: bool) {
        if cooldown_ms == 0 && self.app.is_expanded && !self.app.glass_style.reduce_motion {
            self.begin_hide_panel(0, restore_focus, false);
        } else {
            self.finish_hide_panel_now(cooldown_ms, restore_focus);
        }
    }

    pub(super) fn begin_hide_panel(&mut self, cooldown_ms: u64, restore_focus: bool, cancelable_by_pointer_move: bool) {
        if !self.app.is_visible() { return; }
        if !self.app.is_expanded || cooldown_ms > 0 || self.app.glass_style.reduce_motion {
            return self.finish_hide_panel_now(cooldown_ms, restore_focus);
        }
        if let Some(p) = &mut self.pending_hide {
            p.restore_focus |= restore_focus;
            p.cancelable_by_pointer_move &= cancelable_by_pointer_move;
            return;
        }
        self.app.close_context_menu();
        let _ = self.cancel_active_drag_and_unlock();
        self.app.pending_hover_folder = None;
        self.cancel_folder_hover_timer();
        self.cancel_record_done_timer();
        let pending_restore = if self.activatable_mode {
            self.exit_interactive_focus(restore_focus);
            false
        } else {
            restore_focus
        };
        self.pending_hide = Some(super::PendingHideState { cooldown_ms, restore_focus: pending_restore, cancelable_by_pointer_move });
        self.app.entrance.start_exit(false);
        self.dirty = true;
        self.request_frame();
    }

    pub(super) fn cancel_pending_hide(&mut self) -> bool {
        if self.pending_hide.take().is_none() { return false; }
        self.app.entrance.cancel_exit();
        self.dirty = true;
        self.request_frame();
        true
    }

    pub(super) fn finish_hide_panel_now(&mut self, cooldown_ms: u64, restore_focus: bool) {
        self.pending_hide = None;
        if !self.app.is_visible() {
            return;
        }
        let was_expanded = self.app.is_expanded;
        self.stop_anim_timer();
        self.stop_ambient_clock_timer();
        self.cancel_folder_hover_timer();
        self.cancel_record_done_timer();
        self.cancel_wallpaper_backdrop_timer();
        self.cancel_toast_dismiss_timer();
        self.cancel_list_scroll_cue_timer();
        self.dirty = false;
        self.last_live_theme_sample = None;
        self.tracking_mouse = false;
        self.pending_high_surrogate = None;
        self.suppress_next_rbutton_up = false;
        self.unlock_drag_auto_hide();
        let was_activatable = self.activatable_mode;
        self.app.on_hide();
        self.app.panel_pinned = false;
        self.watcher.set_panel_pinned(false);
        self.update_wallpaper_poll_timer();
        self.update_live_backdrop_timer();
        if let Some(scrim) = &mut self.scrim {
            scrim.hide_and_release();
        }
        self.last_region_rects.clear();
        self.last_interactive_rects.clear();
        self.last_region_origin = None;
        // SAFETY: 收起态立即 SW_HIDE 休眠并恢复无焦点标志；若按 Esc 退出则归还焦点给原前台窗口。
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        // 收起隐藏后释放抓屏纹理并裁剪非首页图标 GPU 位图。
        if let Some(glass) = &mut self.glass {
            glass.clear_backdrop();
        }
        let home_keys = self.app.home_icon_paths();
        let _ = self.bitmaps.retain_keys(&home_keys);
        self.set_window_activatable(false);
        if restore_focus && was_activatable {
            self.restore_previous_foreground();
        } else {
            self.prev_foreground_hwnd = HWND::default();
        }
        if was_expanded {
            self.watcher
                .update_expanded(false, (0, 0, 0, 0), cooldown_ms, Some(false));
        }
        // 若用户开启了壁纸欣赏模式且当前仍停留在纯桌面（非启动应用跳转场景），安静切回壁纸欣赏态
        let reopen_ambient = cooldown_ms == 0
            && self.app.config.appearance.desktop_ambient
            && self.desktop_exposed
            && !self.watcher.is_paused();
        if reopen_ambient {
            if let Some(dev) = &self.device {
                dev.trim_gpu_memory();
            }
            self.show_ambient_on_primary();
        } else if let Some(dev) = &mut self.device {
            dev.shrink_for_hidden();
        }
    }

    pub(super) fn cancel_record_done_timer(&self) {
        // SAFETY: 取消改键成功后的短延迟自动收起定时器。
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_RECORD_DONE_HIDE);
        }
    }
}
