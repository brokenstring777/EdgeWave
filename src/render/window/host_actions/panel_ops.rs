use super::{WindowHost, TIMER_FOLDER_HOVER, TIMER_LIST_SCROLL_CUE, TIMER_TOAST_DISMISS};
use crate::core::config::{SensitivityPreset, SourcePreset, TriggerZonePreset};
use crate::core::i18n;
use crate::core::logger;
use crate::core::micro_ui::LIST_SCROLL_CUE_HOLD_MS;
use crate::core::toast::{TOAST_HEIGHT_DIP, TOAST_HOLD_MS};
use crate::platform::{monitor, shell_menu};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

impl WindowHost {
    pub(in crate::render::window) fn pick_and_add_shortcut(&mut self, pin_to_favorites: bool) {
        self.watcher.set_pause_auto_hide(true);
        let picked = shell_menu::pick_shortcut_file(self.hwnd, self.app.ui_lang);
        self.watcher.set_pause_auto_hide(false);

        if let Some((name, path)) = picked {
            let mut cfg = self.saved_config_for_mutation();
            cfg.add_custom_app(name.clone(), path.clone(), pin_to_favorites);
            if self.persist_and_rescan(cfg) {
                logger::info(&format!(
                    "用户手动添加快捷方式: {} -> {} (置顶★={})",
                    name,
                    logger::redact_path(&path),
                    pin_to_favorites
                ));
            }
            if !self.app.is_expanded {
                let primary = monitor::primary_index(&self.monitors);
                self.show_panel_on_monitor(primary, true);
            }
        }
    }

    pub(in crate::render::window) fn pick_and_add_folder(&mut self) {
        self.watcher.set_pause_auto_hide(true);
        let picked = shell_menu::pick_folder(self.hwnd, self.app.ui_lang);
        self.watcher.set_pause_auto_hide(false);

        if let Some((name, path)) = picked {
            let mut cfg = self.saved_config_for_mutation();
            if cfg.add_custom_folder(name.clone(), path.clone()) {
                if self.persist_and_rescan(cfg) {
                    logger::info(&format!(
                        "用户添加常用文件夹: {name} -> {}",
                        logger::redact_path(&path)
                    ));
                }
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

    pub(in crate::render::window) fn handle_right_click(&mut self, x: f32, y: f32) {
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

    pub(in crate::render::window) fn switch_to_apps_mode(&mut self) {
        let mut cfg = self.saved_config_for_mutation();
        cfg.set_source_preset(SourcePreset::Apps);
        if self.persist_and_rescan(cfg) {
            logger::info("切换应用来源预设: apps (应用模式)");
            self.show_toast(i18n::texts(self.app.ui_lang).toast_switched_apps_mode);
        }
    }

    pub(in crate::render::window) fn show_toast(&mut self, text: &str) {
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

    pub(in crate::render::window) fn arm_toast_dismiss_timer(&self) {
        // SAFETY: Toast 静止保持期一次性定时器，期间主渲染定时器停帧零空转。
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_TOAST_DISMISS, TOAST_HOLD_MS, None);
        }
    }

    pub(in crate::render::window) fn cancel_toast_dismiss_timer(&self) {
        // SAFETY: 取消挂起的 Toast 消失定时器。
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_TOAST_DISMISS);
        }
    }

    pub(in crate::render::window) fn arm_list_scroll_cue_timer(&self) {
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

    pub(in crate::render::window) fn cancel_list_scroll_cue_timer(&self) {
        // SAFETY: 隐藏、切换分组/搜索、进入欣赏态与退出时回收滚动指示条定时器。
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_LIST_SCROLL_CUE);
        }
    }

    pub(in crate::render::window) fn open_folder_popover(&mut self, folder_id: &str) {
        self.cancel_folder_hover_timer();
        let prev_width = self.app.desired_panel_width_dip();
        if let Some(task) = self.app.open_folder(folder_id) {
            self.worker.send(task);
        }
        self.release_interactive_focus_if_idle();
        self.sync_panel_geometry(false, None);
        self.maybe_refresh_backdrop_on_panel_expand(prev_width);
        self.dirty = true;
        self.request_frame();
    }

    pub(in crate::render::window) fn drill_into_popover_dir(&mut self, name: String, path: String) {
        self.cancel_folder_hover_timer();
        if let Some(task) = self.app.drill_into_popover_dir(name, path) {
            self.worker.send(task);
            if self.activatable_mode {
                self.keep_popover_keyboard_focus_and_sync_leave_timer();
            } else {
                self.watcher.set_pause_leave_timer(
                    self.app.needs_interactive_top_bar() || self.app.context_menu.is_some(),
                );
            }
            self.dirty = true;
            self.request_frame();
        }
    }

    pub(in crate::render::window) fn navigate_popover_back(&mut self) {
        self.cancel_folder_hover_timer();
        if let Some(task) = self.app.navigate_popover_back() {
            self.worker.send(task);
            if self.activatable_mode {
                self.keep_popover_keyboard_focus_and_sync_leave_timer();
            } else {
                self.watcher.set_pause_leave_timer(
                    self.app.needs_interactive_top_bar() || self.app.context_menu.is_some(),
                );
            }
            self.dirty = true;
            self.request_frame();
        }
    }

    pub(in crate::render::window) fn reload_current_popover(&mut self) {
        self.cancel_folder_hover_timer();
        if let Some(task) = self.app.reload_current_popover() {
            self.worker.send(task);
        }
        self.dirty = true;
        self.request_frame();
    }

    pub(in crate::render::window) fn activate_popover_dir_entry(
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

    pub(in crate::render::window) fn arm_folder_hover_timer(&self) {
        let delay = self.app.config.appearance.folder_hover_delay_ms.clamp(50, 1000) as u32;
        // SAFETY: 悬停文件夹延迟定时器。
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_FOLDER_HOVER, delay, None);
        }
    }

    pub(in crate::render::window) fn cancel_folder_hover_timer(&self) {
        // SAFETY: 取消悬停文件夹延迟定时器。
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_FOLDER_HOVER);
        }
    }

    pub(in crate::render::window) fn set_primary_monitor_only(&mut self, primary_only: bool) {
        if self.app.config.edge.primary_monitor_only != primary_only {
            let mut cfg = self.saved_config_for_mutation();
            cfg.set_primary_monitor_only(primary_only);
            if self.apply_saved_config(cfg, "显示器触发策略") {
                logger::info(&format!(
                    "托盘切换触发显示器策略: primary_monitor_only={primary_only}"
                ));
            }
        }
    }

    pub(in crate::render::window) fn set_sensitivity_preset(&mut self, preset: SensitivityPreset) {
        if self.app.config.sensitivity_preset() != Some(preset) {
            let mut cfg = self.saved_config_for_mutation();
            cfg.set_sensitivity_preset(preset);
            if self.apply_saved_config(cfg, "触发灵敏度预设") {
                logger::info(&format!(
                    "托盘切换触发灵敏度: hover_delay_ms={}",
                    preset.hover_delay_ms()
                ));
            }
        }
    }

    pub(in crate::render::window) fn set_trigger_zone_preset(&mut self, preset: TriggerZonePreset) {
        if self.app.config.trigger_zone_preset() != Some(preset) {
            let mut cfg = self.saved_config_for_mutation();
            cfg.set_trigger_zone_preset(preset);
            if self.apply_saved_config(cfg, "触发区范围预设") {
                logger::info(&format!(
                    "托盘切换触发区范围: vertical_range={:?}",
                    preset.vertical_range()
                ));
            }
        }
    }

    pub(in crate::render::window) fn toggle_foreground_blacklist(&mut self, fg_exe: Option<&str>) {
        let Some(exe) = fg_exe.map(str::trim).filter(|s| !s.is_empty()) else {
            return;
        };
        let mut cfg = self.saved_config_for_mutation();
        if cfg.is_in_fullscreen_blacklist(exe) {
            if cfg.remove_fullscreen_blacklist(exe) && self.apply_saved_config(cfg, "免打扰名单")
            {
                logger::info(&format!("托盘移除免打扰应用: {exe}"));
            }
        } else if cfg.add_fullscreen_blacklist(exe) {
            let auto_enabled = !cfg.edge.ignore_fullscreen;
            if auto_enabled {
                cfg.edge.ignore_fullscreen = true;
            }
            if self.apply_saved_config(cfg, "免打扰名单") {
                logger::info(&format!(
                    "托盘添加免打扰应用: {exe} (auto_enable_quiet={auto_enabled})"
                ));
            }
        }
    }

    pub(in crate::render::window) fn remove_blacklist_item(&mut self, idx: usize) {
        let mut cfg = self.saved_config_for_mutation();
        if let Some(exe) = cfg.remove_fullscreen_blacklist_at(idx) {
            if self.apply_saved_config(cfg, "免打扰名单") {
                logger::info(&format!("托盘移除免打扰应用: {exe}"));
            }
        }
    }

    pub(in crate::render::window) fn clear_blacklist(&mut self) {
        let mut cfg = self.saved_config_for_mutation();
        let count = cfg.clear_fullscreen_blacklist();
        if count > 0 && self.apply_saved_config(cfg, "免打扰名单") {
            logger::info(&format!("托盘清空免打扰名单: {count} 项"));
        }
    }
}
