use super::{WindowHost, TIMER_FOLDER_HOVER, TIMER_LIST_SCROLL_CUE, TIMER_TOAST_DISMISS};
use crate::core::config::{AppConfig, SensitivityPreset, SourcePreset, TriggerZonePreset};
use crate::core::context_menu::ContextMenuTarget;
use crate::core::i18n;
use crate::core::logger;
use crate::core::micro_ui::LIST_SCROLL_CUE_HOLD_MS;
use crate::core::model::{fnv1a64_hex, WorkerTask};
use crate::core::toast::{TOAST_HEIGHT_DIP, TOAST_HOLD_MS};
use crate::core::window_switch::should_try_switch_to_running;
use crate::core::workspace_launch::WorkspaceStepOutcome;
use crate::platform::{launcher, monitor, shell_menu, window_switch};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

impl WindowHost {
    pub(super) fn sync_running_apps_snapshot(&mut self) {
        if !self.app.config.edge.switch_to_running {
            self.app.clear_running_exe_keys();
            self.app.window_cycle.clear();
        } else if self.app.is_expanded {
            let keys = window_switch::collect_running_exe_keys(&[self.hwnd]);
            self.app.set_running_exe_keys(keys);
        } else {
            self.app.clear_running_exe_keys();
        }
    }

    pub(super) fn launch_and_record_ex(
        &mut self,
        target: &str,
        as_admin: bool,
        force_new_instance: bool,
    ) {
        self.launch_app_and_record(target, None, as_admin, force_new_instance);
    }

    pub(super) fn launch_app_and_record(
        &mut self,
        target: &str,
        app_id: Option<&str>,
        as_admin: bool,
        force_new_instance: bool,
    ) {
        let _ = self.launch_app_and_record_outcome(target, app_id, as_admin, force_new_instance);
    }

    pub(super) fn launch_app_and_record_outcome(
        &mut self,
        target: &str,
        app_id: Option<&str>,
        as_admin: bool,
        force_new_instance: bool,
    ) -> WorkspaceStepOutcome {
        let is_uwp = target.trim().to_ascii_lowercase().starts_with("shell:");
        let is_dir = !is_uwp && std::path::Path::new(target).is_dir();
        let resolved_id = app_id
            .map(str::to_string)
            .unwrap_or_else(|| fnv1a64_hex(target));
        let custom_opts = self
            .app
            .snapshot
            .custom_launch_options
            .get(&resolved_id)
            .cloned();
        let custom_args = custom_opts.as_ref().and_then(|o| o.args.as_deref());
        let custom_working_dir = custom_opts.as_ref().and_then(|o| o.working_dir.as_deref());
        let effective_admin = as_admin || custom_opts.as_ref().is_some_and(|o| o.run_as_admin);
        let cached_exe = self
            .app
            .snapshot
            .switch_exe_keys
            .get(&resolved_id)
            .map(String::as_str);
        let active_fg = (self.activatable_mode && !self.prev_foreground_hwnd.0.is_null())
            .then_some(self.prev_foreground_hwnd);
        let switched = should_try_switch_to_running(
            self.app.config.edge.switch_to_running,
            effective_admin,
            force_new_instance,
            is_uwp,
            is_dir,
            target,
            custom_args,
        ) && window_switch::try_switch_to_running_window(
            target,
            cached_exe,
            &[self.hwnd],
            active_fg,
            &mut self.app.window_cycle,
        );

        let outcome = if switched {
            WorkspaceStepOutcome::Switched
        } else if launcher::launch_path_with_options(
            target,
            custom_args,
            custom_working_dir,
            effective_admin,
        )
        .is_ok()
        {
            WorkspaceStepOutcome::Launched
        } else {
            WorkspaceStepOutcome::Failed
        };

        if outcome != WorkspaceStepOutcome::Failed {
            let now_ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            self.app.record_launch(target, now_ts);
            self.app.recent_launches.save();
        }
        outcome
    }

    pub(super) fn set_panel_pinned(&mut self, pinned: bool, show_toast: bool) {
        self.app.panel_pinned = pinned;
        self.watcher.set_panel_pinned(pinned);
        logger::info(&format!("切换面板钉住状态: panel_pinned={pinned}"));
        if show_toast {
            let t = i18n::texts(self.app.ui_lang);
            self.show_toast(if pinned {
                t.toast_panel_pinned
            } else {
                t.toast_panel_unpinned
            });
        }
        self.dirty = true;
        self.request_frame();
    }

    pub(super) fn hide_panel_if_unpinned(&mut self, cooldown_ms: u64) {
        if self.app.panel_pinned {
            self.dirty = true;
            self.request_frame();
        } else {
            self.hide_panel(cooldown_ms);
        }
    }

    pub(super) fn launch_app_and_hide(
        &mut self,
        target: &str,
        app_id: Option<&str>,
        force_new_instance: bool,
        restore_focus: bool,
    ) {
        self.launch_app_and_record(target, app_id, false, force_new_instance);
        if self.app.panel_pinned {
            self.dirty = true;
            self.request_frame();
            return;
        }
        let cooldown = self.app.config.edge.cooldown_after_launch_ms;
        self.hide_panel_ex(cooldown, restore_focus);
    }

    pub(super) fn launch_context_target(
        &mut self,
        target: &ContextMenuTarget,
        app_id: Option<&str>,
        as_admin: bool,
        force_new_instance: bool,
        cooldown: u64,
    ) {
        let Some(path) = target.file_path() else {
            return;
        };
        let resolved_id = app_id
            .map(str::to_string)
            .or_else(|| self.app.resolve_context_target_app_id(target));
        self.launch_app_and_record(path, resolved_id.as_deref(), as_admin, force_new_instance);
        self.hide_panel_if_unpinned(cooldown);
    }

    pub(super) fn persist_and_rescan(&mut self, cfg: AppConfig) {
        self.save_config_noted(&cfg, "config.toml");
        logger::set_diagnostic_enabled(cfg.diagnostic_logging);
        if self.settings_preview_baseline.take().is_some() {
            self.apply_runtime_config_in_memory(cfg.clone(), false, false);
            self.sync_global_hotkey();
            self.watcher
                .set_pause_leave_timer(self.app.needs_interactive_top_bar());
        } else {
            let prev_side = self.app.side;
            let prev_allows_capture = self.app.effective_glass_density().allows_backdrop_capture();
            self.app.apply_config(cfg.clone());
            self.sync_running_apps_snapshot();
            let next_allows_capture = self.app.effective_glass_density().allows_backdrop_capture();
            let target_pal = self.resolve_palette();
            self.transition_palette_to(target_pal, true);
            self.sync_global_hotkey();
            self.sync_watcher_effective_backdrop();
            self.request_wallpaper_sample();
            self.update_wallpaper_poll_timer();
            self.update_live_backdrop_timer();
            if (!next_allows_capture || self.app.side != prev_side) && self.glass.is_some() {
                if let Some(glass) = &mut self.glass {
                    glass.clear_backdrop();
                }
            }
            if self.app.is_visible()
                && (self.app.side != prev_side || prev_allows_capture != next_allows_capture)
            {
                self.sync_panel_geometry(false, None);
                if next_allows_capture {
                    self.refresh_backdrop_if_visible();
                } else {
                    self.dirty = true;
                    self.request_frame();
                }
            }
            self.watcher
                .set_pause_leave_timer(self.app.needs_interactive_top_bar());
            self.watcher
                .update_config_and_monitors(cfg.clone(), self.monitors.clone());
        }
        self.sync_settings_from_live_config();
        self.worker.send(WorkerTask::ScanApps(Box::new(cfg)));
    }

    pub(super) fn pick_and_add_shortcut(&mut self, pin_to_favorites: bool) {
        self.watcher.set_pause_auto_hide(true);
        let picked = shell_menu::pick_shortcut_file(self.hwnd, self.app.ui_lang);
        self.watcher.set_pause_auto_hide(false);

        if let Some((name, path)) = picked {
            let mut cfg = self.saved_config_for_mutation();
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

    pub(super) fn pick_and_add_folder(&mut self) {
        self.watcher.set_pause_auto_hide(true);
        let picked = shell_menu::pick_folder(self.hwnd, self.app.ui_lang);
        self.watcher.set_pause_auto_hide(false);

        if let Some((name, path)) = picked {
            let mut cfg = self.saved_config_for_mutation();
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

    pub(super) fn handle_right_click(&mut self, x: f32, y: f32) {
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

    pub(super) fn switch_to_apps_mode(&mut self) {
        let mut cfg = self.saved_config_for_mutation();
        cfg.set_source_preset(SourcePreset::Apps);
        logger::info("切换应用来源预设: apps (应用模式)");
        self.persist_and_rescan(cfg);
        self.show_toast(i18n::texts(self.app.ui_lang).toast_switched_apps_mode);
    }

    pub(super) fn show_toast(&mut self, text: &str) {
        if !self.app.is_expanded || self.app.is_ambient {
            return;
        }
        let Some(tc) = self.text.as_ref() else {
            return;
        };
        let w = tc.measure_text_width(text, &tc.badge, TOAST_HEIGHT_DIP);
        self.cancel_toast_dismiss_timer();
        let entered_hold = self.app.show_toast(text, w);
        if entered_hold {
            self.arm_toast_dismiss_timer();
        }
        self.dirty = true;
        self.request_frame();
    }

    pub(super) fn arm_toast_dismiss_timer(&self) {
        // SAFETY: Toast 静止保持期一次性定时器，期间主渲染定时器停帧零空转。
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_TOAST_DISMISS, TOAST_HOLD_MS, None);
        }
    }

    pub(super) fn cancel_toast_dismiss_timer(&self) {
        // SAFETY: 取消挂起的 Toast 消失定时器。
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_TOAST_DISMISS);
        }
    }

    pub(super) fn arm_list_scroll_cue_timer(&self) {
        // SAFETY: 主列表滚动指示条保持期一次性定时器；重置同 ID 定时器即续期 2000ms。
        unsafe {
            let _ = SetTimer(
                self.hwnd,
                TIMER_LIST_SCROLL_CUE,
                LIST_SCROLL_CUE_HOLD_MS,
                None,
            );
        }
    }

    pub(super) fn cancel_list_scroll_cue_timer(&self) {
        // SAFETY: 隐藏、切换分组/搜索、进入欣赏态与退出时回收滚动指示条定时器。
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_LIST_SCROLL_CUE);
        }
    }

    pub(super) fn open_folder_popover(&mut self, folder_id: &str) {
        self.cancel_folder_hover_timer();
        if let Some(task) = self.app.open_folder(folder_id) {
            self.worker.send(task);
        }
        self.release_interactive_focus_if_idle();
        self.sync_panel_geometry(false, None);
        self.dirty = true;
        self.request_frame();
    }

    pub(super) fn drill_into_popover_dir(&mut self, name: String, path: String) {
        self.cancel_folder_hover_timer();
        if let Some(task) = self.app.drill_into_popover_dir(name, path) {
            self.worker.send(task);
            self.release_interactive_focus_if_idle();
            self.dirty = true;
            self.request_frame();
        }
    }

    pub(super) fn navigate_popover_back(&mut self) {
        self.cancel_folder_hover_timer();
        if let Some(task) = self.app.navigate_popover_back() {
            self.worker.send(task);
            self.release_interactive_focus_if_idle();
            self.dirty = true;
            self.request_frame();
        }
    }

    pub(super) fn reload_current_popover(&mut self) {
        self.cancel_folder_hover_timer();
        if let Some(task) = self.app.reload_current_popover() {
            self.worker.send(task);
        }
        self.dirty = true;
        self.request_frame();
    }

    pub(super) fn activate_popover_dir_entry(
        &mut self,
        name: String,
        path: String,
        open_external: bool,
    ) {
        if open_external {
            self.launch_and_record_ex(&path, false, false);
            let cooldown = self.app.config.edge.cooldown_after_launch_ms;
            self.hide_panel_if_unpinned(cooldown);
        } else {
            self.drill_into_popover_dir(name, path);
        }
    }

    pub(super) fn arm_folder_hover_timer(&self) {
        let delay = self.app.config.appearance.folder_hover_delay_ms.clamp(50, 1000) as u32;
        // SAFETY: 悬停文件夹延迟定时器。
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_FOLDER_HOVER, delay, None);
        }
    }

    pub(super) fn cancel_folder_hover_timer(&self) {
        // SAFETY: 取消悬停文件夹延迟定时器。
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_FOLDER_HOVER);
        }
    }

    pub(super) fn set_primary_monitor_only(&mut self, primary_only: bool) {
        if self.app.config.edge.primary_monitor_only != primary_only {
            let mut cfg = self.saved_config_for_mutation();
            cfg.set_primary_monitor_only(primary_only);
            self.apply_saved_config(cfg, "显示器触发策略");
            logger::info(&format!(
                "托盘切换触发显示器策略: primary_monitor_only={primary_only}"
            ));
        }
    }

    pub(super) fn set_sensitivity_preset(&mut self, preset: SensitivityPreset) {
        if self.app.config.sensitivity_preset() != Some(preset) {
            let mut cfg = self.saved_config_for_mutation();
            cfg.set_sensitivity_preset(preset);
            self.apply_saved_config(cfg, "触发灵敏度预设");
            logger::info(&format!(
                "托盘切换触发灵敏度: hover_delay_ms={}",
                preset.hover_delay_ms()
            ));
        }
    }

    pub(super) fn set_trigger_zone_preset(&mut self, preset: TriggerZonePreset) {
        if self.app.config.trigger_zone_preset() != Some(preset) {
            let mut cfg = self.saved_config_for_mutation();
            cfg.set_trigger_zone_preset(preset);
            self.apply_saved_config(cfg, "触发区范围预设");
            logger::info(&format!(
                "托盘切换触发区范围: vertical_range={:?}",
                preset.vertical_range()
            ));
        }
    }

    pub(super) fn toggle_foreground_blacklist(&mut self, fg_exe: Option<&str>) {
        let Some(exe) = fg_exe.map(str::trim).filter(|s| !s.is_empty()) else {
            return;
        };
        let mut cfg = self.saved_config_for_mutation();
        if cfg.is_in_fullscreen_blacklist(exe) {
            if cfg.remove_fullscreen_blacklist(exe) {
                self.apply_saved_config(cfg, "免打扰名单");
                logger::info(&format!("托盘移除免打扰应用: {exe}"));
            }
        } else if cfg.add_fullscreen_blacklist(exe) {
            let auto_enabled = !cfg.edge.ignore_fullscreen;
            if auto_enabled {
                cfg.edge.ignore_fullscreen = true;
            }
            self.apply_saved_config(cfg, "免打扰名单");
            logger::info(&format!(
                "托盘添加免打扰应用: {exe} (auto_enable_quiet={auto_enabled})"
            ));
        }
    }

    pub(super) fn remove_blacklist_item(&mut self, idx: usize) {
        let mut cfg = self.saved_config_for_mutation();
        if let Some(exe) = cfg.remove_fullscreen_blacklist_at(idx) {
            self.apply_saved_config(cfg, "免打扰名单");
            logger::info(&format!("托盘移除免打扰应用: {exe}"));
        }
    }

    pub(super) fn clear_blacklist(&mut self) {
        let mut cfg = self.saved_config_for_mutation();
        let count = cfg.clear_fullscreen_blacklist();
        if count > 0 {
            self.apply_saved_config(cfg, "免打扰名单");
            logger::info(&format!("托盘清空免打扰名单: {count} 项"));
        }
    }
}
