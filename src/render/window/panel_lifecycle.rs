mod init;

use super::{resolve_window_anchor_x, WindowHost, TIMER_RECORD_DONE_HIDE};
use crate::core::logger;
use crate::platform::monitor::{self, MonitorInfo};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongPtrW, IsWindow, KillTimer, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOPMOST,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, WS_EX_NOACTIVATE,
};

impl WindowHost {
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
        if !self.finish_inline_config_save(cfg, "欢迎引导状态") {
            return;
        }
        logger::info("用户已完成首次运行欢迎引导");
    }

    fn reset_show_timers(&mut self) {
        self.stop_ambient_clock_timer();
        self.cancel_record_done_timer();
        self.cancel_list_scroll_cue_timer();
        self.notify_visible_for_gpu_hibernation();
    }

    pub(super) fn show_panel_on_monitor(&mut self, monitor_idx: usize, wait_for_entry: bool) {
        let prev_monitor = self.active_monitor;
        let prev_visible = self.app.is_visible();
        self.pending_hide = None;
        self.reset_show_timers();
        self.set_window_activatable(false);
        self.prev_foreground_hwnd = HWND::default();
        self.active_monitor = if monitor_idx < self.monitors.len() {
            monitor_idx
        } else {
            monitor::primary_index(&self.monitors)
        };
        let monitor_changed = prev_monitor != self.active_monitor;
        let mon = self.current_monitor();
        self.sync_monitor_work_insets(mon);
        self.snap_palette_for_active_monitor();
        if !self.ensure_graphics_ready() { return; }
        if let Some(scrim) = &mut self.scrim { scrim.hide(); }
        self.prepare_transition_from_ambient();
        if monitor_changed {
            self.invalidate_live_backdrop_requests();
            if let Some(glass) = &mut self.glass {
                glass.clear_backdrop();
            }
        }
        self.capture_backdrop_if_hidden();
        self.app.on_show();
        // 首次展开时按需启动 SMTC 音乐服务（隐藏冷启动不预热 WinRT）；
        // 新启动的工作线程会立即完成首轮全量刷新与封面预解码，避免重复发送 RefreshSessions。
        if !self.ensure_music_service_started() {
            self.refresh_music_sessions();
        }
        self.sync_audio_loopback();
        self.watcher.set_panel_pinned(false);
        self.sync_running_apps_snapshot();
        self.watcher.set_pause_leave_timer(false);
        self.sync_panel_geometry(false, Some(wait_for_entry));
        if (monitor_changed || prev_visible)
            && self.app.effective_glass_density().allows_backdrop_capture()
            && !self.backdrop_matches_current_signature()
        {
            let _ = self.refresh_backdrop_if_visible_ex(true, true, false);
        }
        self.render();
        if !self.has_graphics_ready() || !self.app.is_visible() {
            return;
        }

        // SAFETY: SW_SHOWNOACTIVATE 展开面板且不抢占前台键盘焦点。
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        self.sync_panel_geometry(true, Some(wait_for_entry));
        self.sync_scrim_overlay();
        self.update_live_backdrop_timer();
        let live_dispatched = self.live_backdrop_interval_ms.is_some() && self.on_live_backdrop_tick();
        if !live_dispatched && self.effective_is_dynamic() {
            self.request_wallpaper_sample();
        }
        self.update_wallpaper_poll_timer();
        let energy_toast = self.pending_energy_saver_toast;
        self.flush_pending_energy_saver_toast();
        if !energy_toast { self.flush_pending_workspace_toast(); }
        self.flush_pending_update_toast();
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
        self.pending_high_surrogate = None;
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
        self.pending_high_surrogate = None;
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
            let energy_toast = self.pending_energy_saver_toast;
            self.flush_pending_energy_saver_toast();
            if !energy_toast { self.flush_pending_workspace_toast(); }
            self.flush_pending_update_toast();
            self.request_frame();
            return;
        }

        let prev_monitor = self.active_monitor;
        let prev_visible = self.app.is_visible();
        self.active_monitor = target_monitor;
        let monitor_changed = prev_monitor != self.active_monitor;
        let mon = self.current_monitor();
        self.sync_monitor_work_insets(mon);
        self.snap_palette_for_active_monitor();
        if !self.ensure_graphics_ready() { return; }
        self.remember_foreground_window();
        if let Some(scrim) = &mut self.scrim { scrim.hide(); }
        self.prepare_transition_from_ambient();
        if monitor_changed {
            self.invalidate_live_backdrop_requests();
            if let Some(glass) = &mut self.glass {
                glass.clear_backdrop();
            }
        }
        self.capture_backdrop_if_hidden();
        self.app.on_show();
        // 首次展开时按需启动 SMTC 音乐服务（隐藏冷启动不预热 WinRT）；
        // 新启动的工作线程会立即完成首轮全量刷新与封面预解码，避免重复发送 RefreshSessions。
        if !self.ensure_music_service_started() {
            self.refresh_music_sessions();
        }
        self.sync_audio_loopback();
        self.watcher.set_panel_pinned(false);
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
        if (monitor_changed || prev_visible)
            && self.app.effective_glass_density().allows_backdrop_capture()
            && !self.backdrop_matches_current_signature()
        {
            let _ = self.refresh_backdrop_if_visible_ex(true, true, false);
        }
        self.render();
        if !self.has_graphics_ready() || !self.app.is_visible() {
            return;
        }

        // SAFETY: 仅热键搜索或改键录制时激活窗口以接收按键与中文输入法。
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(self.hwnd);
        }
        self.sync_panel_geometry(true, Some(true));
        self.sync_ime_anchor();
        self.sync_scrim_overlay();
        self.update_live_backdrop_timer();
        let live_dispatched = self.live_backdrop_interval_ms.is_some() && self.on_live_backdrop_tick();
        if !live_dispatched && self.effective_is_dynamic() {
            self.request_wallpaper_sample();
        }
        self.update_wallpaper_poll_timer();
        let energy_toast = self.pending_energy_saver_toast;
        self.flush_pending_energy_saver_toast();
        if !energy_toast { self.flush_pending_workspace_toast(); }
        self.flush_pending_update_toast();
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
            let was_cancelable = p.cancelable_by_pointer_move;
            p.restore_focus |= restore_focus;
            p.cancelable_by_pointer_move &= cancelable_by_pointer_move;
            let now_cancelable = p.cancelable_by_pointer_move;
            let merged_restore = p.restore_focus;
            let exit_focus_now = was_cancelable && !now_cancelable && self.activatable_mode;
            if exit_focus_now {
                p.restore_focus = false;
            }
            if exit_focus_now {
                self.exit_interactive_focus(merged_restore);
            }
            if !self.anim_running {
                if self.has_graphics_ready() {
                    self.request_frame();
                } else if let Some(pending) = self.pending_hide.take() {
                    self.finish_hide_panel_now(pending.cooldown_ms, pending.restore_focus);
                }
            }
            return;
        }
        self.app.close_context_menu();
        let _ = self.cancel_active_drag_and_unlock();
        self.app.pending_hover_folder = None;
        self.cancel_folder_hover_timer();
        self.cancel_record_done_timer();
        let pending_restore = if !cancelable_by_pointer_move && self.activatable_mode {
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
        self.finish_hide_panel_now_internal(cooldown_ms, restore_focus, false);
    }

    pub(super) fn finish_hide_panel_now_internal(
        &mut self,
        cooldown_ms: u64,
        restore_focus: bool,
        suppress_ambient_reopen: bool,
    ) {
        self.pending_hide = None;
        if !self.app.is_visible() {
            return;
        }
        let was_expanded = self.app.is_expanded;
        self.stop_audio_loopback();
        self.stop_anim_timer();
        self.stop_ambient_clock_timer();
        self.cancel_folder_hover_timer();
        self.cancel_record_done_timer();
        self.cancel_wallpaper_backdrop_timer();
        self.cancel_toast_dismiss_timer();
        self.cancel_list_scroll_cue_timer();
        self.dirty = false;
        self.last_scene_refresh_at = None;
        self.last_live_theme_samples.clear();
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
        crate::platform::wallpaper::release_live_strip_cache();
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
        self.snap_palette_transition_to_target();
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
        // 若用户开启了壁纸欣赏模式且当前仍停留在纯桌面（非启动应用跳转与非锁屏挂起场景），安静切回壁纸欣赏态
        let reopen_ambient = !suppress_ambient_reopen
            && cooldown_ms == 0
            && self.app.config.appearance.desktop_ambient
            && self.desktop_exposed
            && !self.watcher.is_paused();
        if reopen_ambient {
            if let Some(dev) = &self.device {
                dev.trim_gpu_memory();
            }
            self.show_ambient_on_primary();
        } else if !suppress_ambient_reopen {
            let lost = self
                .device
                .as_mut()
                .is_some_and(crate::render::dcomp_device::DCompDevice::shrink_for_hidden);
            if lost {
                self.teardown_graphics_pipeline("隐藏缩容设备丢失");
            } else {
                self.notify_hidden_for_gpu_hibernation();
            }
        }
    }

    pub(super) fn cancel_record_done_timer(&self) {
        // SAFETY: 取消改键成功后的短延迟自动收起定时器。
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_RECORD_DONE_HIDE);
        }
    }
}
