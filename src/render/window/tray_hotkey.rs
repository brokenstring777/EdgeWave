use super::{WindowHost, HOTKEY_ID_SEARCH};
use crate::core::config;
use crate::core::config_backup;
use crate::core::edge_guard::TempPauseClickIntent;
use crate::core::icon_normalize::IconStyle;
use crate::core::logger;
use crate::core::search::HotkeySpec;
use crate::platform::tray::TrayMenuState;
use crate::platform::{autostart, fullscreen, monitor};
use std::time::Duration;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, MessageBoxW, MB_ICONWARNING, MB_OK, MB_TOPMOST, WM_LBUTTONDBLCLK, WM_LBUTTONUP,
    WM_RBUTTONDOWN, WM_RBUTTONUP,
};

impl WindowHost {
    pub(super) fn save_config_noted(&self, cfg: &config::AppConfig, label: &str) -> bool {
        let _save_guard = self.watcher.begin_self_config_save();
        match config::save_config(cfg) {
            Ok(()) => true,
            Err(err) => {
                drop(_save_guard);
                logger::error(&format!("保存{label}失败: {err}"));
                let msg = match self.app.ui_lang {
                    crate::core::i18n::UiLang::ZhCn => format!("保存{label}失败：{err}"),
                    crate::core::i18n::UiLang::EnUs => format!("Failed to save config: {err}"),
                };
                self.notify_warning(&msg);
                false
            }
        }
    }

    pub(super) fn apply_saved_config(&mut self, cfg: config::AppConfig, label: &str) -> bool {
        if !self.save_config_noted(&cfg, label) {
            return false;
        }
        if self.settings_preview_baseline.take().is_some() {
            self.apply_runtime_config_in_memory(cfg, false, false);
        } else {
            let prev_power_tier = self.app.power_tier;
            self.app.apply_config(cfg.clone());
            let next_power_tier = self.app.power_tier;
            if next_power_tier != prev_power_tier {
                self.apply_power_tier_transition(prev_power_tier, next_power_tier);
            }
            self.watcher
                .update_config_and_monitors(cfg, self.monitors.clone());
            // 托盘改玻璃档位等开关后同步边缘监视器的运行态抓屏资格，
            // 避免 minimal <-> crystal 切换后 watcher 停留在旧值。
            self.sync_watcher_effective_backdrop();
        }
        self.sync_settings_from_live_config();
        true
    }

    pub(super) fn hotkey_modifiers(spec: &HotkeySpec) -> HOT_KEY_MODIFIERS {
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

    pub(super) fn sync_global_hotkey(&mut self) {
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

    pub(super) fn notify_warning(&self, message: &str) {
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

    pub(super) fn try_apply_recorded_hotkey(&mut self, spec: &HotkeySpec) -> bool {
        // SAFETY: 尝试注册新热键；若冲突则立即恢复旧热键，保证体验不中断。
        let ok = unsafe {
            let _ = UnregisterHotKey(self.hwnd, HOTKEY_ID_SEARCH);
            RegisterHotKey(self.hwnd, HOTKEY_ID_SEARCH, Self::hotkey_modifiers(spec), spec.vk)
                .is_ok()
        };
        if ok {
            let mut cfg = self.saved_config_for_mutation();
            cfg.set_hotkey(spec);
            if !self.apply_saved_config(cfg, "热键配置") {
                self.sync_global_hotkey();
                return false;
            }
            self.hotkey_conflict = false;
            logger::info(&format!("用户更换全局搜索热键成功: {}", spec.display_label()));
            true
        } else {
            self.sync_global_hotkey();
            false
        }
    }

    pub(super) fn monitor_under_cursor(&self) -> usize {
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

    pub(super) fn handle_tray_message(&mut self, mouse_msg: u32) {
        match mouse_msg {
            WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                if self.app.is_expanded {
                    self.hide_panel(0);
                } else {
                    let primary = monitor::primary_index(&self.monitors);
                    self.show_panel_on_monitor(primary, true);
                }
            }
            WM_RBUTTONDOWN => {
                self.watcher
                    .extend_outside_click_grace(Duration::from_millis(500));
            }
            WM_RBUTTONUP => {
                let paused = self.watcher.is_manual_paused();
                let temp_pause_remaining_minutes = self.watcher.temp_pause_remaining_minutes();
                let temp_pause_intent =
                    TempPauseClickIntent::from_menu_remaining(temp_pause_remaining_minutes);
                let hotkey_label = self.app.config.hotkey_display_label();
                let auto_on = autostart::is_enabled();
                let hidden_apps = self.app.config.hidden_apps().to_vec();
                let has_pre_import_backup = config_backup::latest_pre_import_backup(
                    &config_backup::pre_import_backup_dir(),
                )
                .is_some();
                let fg_exe = fullscreen::query_foreground_app_exe(self.hwnd.0 as isize)
                    .or_else(|| self.watcher.last_foreground_exe())
                    .or_else(|| fullscreen::query_topmost_normal_app_exe(self.hwnd.0 as isize));
                let custom_menu_items: Vec<(String, bool)> = self
                    .app
                    .config
                    .custom_apps
                    .iter()
                    .map(|c| {
                        let expanded = config::expand_env_vars(
                            crate::core::custom_target::strip_outer_quotes(&c.path),
                        );
                        let is_missing = !c.is_external_uri()
                            && !expanded
                                .to_ascii_lowercase()
                                .starts_with("shell:appsfolder\\")
                            && !std::path::Path::new(&expanded).exists();
                        let display = config::custom_app_display_name(c);
                        (display, is_missing)
                    })
                    .collect();
                let state = TrayMenuState {
                    paused,
                    temp_pause_remaining_minutes,
                    ignore_fullscreen: self.app.config.edge.ignore_fullscreen,
                    hotkey_enabled: self.app.config.is_hotkey_enabled(),
                    hotkey_conflict: self.hotkey_conflict,
                    hotkey_label: &hotkey_label,
                    theme_mode: &self.app.config.appearance.theme,
                    glass_density: self.app.config.resolved_glass_density(),
                    glass_reflection: self.app.config.resolved_glass_reflection(),
                    desktop_ambient: self.app.config.appearance.desktop_ambient,
                    ambient_clock_only: self.app.config.appearance.ambient_clock_only,
                    ambient_clock_format: self.app.config.resolved_ambient_clock_format(),
                    wallpaper_accent: self.app.config.appearance.follow_wallpaper_accent,
                    live_backdrop_refresh: self.app.config.appearance.live_backdrop_refresh,
                    live_backdrop_interval_preset: self
                        .app
                        .config
                        .live_backdrop_interval_preset(),
                    auto_power_saver: self.app.config.appearance.auto_power_saver,
                    liquid_glass_icons: self.app.config.resolved_icon_style()
                        == IconStyle::LiquidGlass,
                    rail_scrub_bubble: self.app.config.appearance.rail_scrub_bubble,
                    source_preset: self.app.config.source_preset(),
                    uwp_enabled: self.app.config.should_scan_uwp(),
                    panel_side: self.app.side,
                    primary_monitor_only: self.app.config.edge.primary_monitor_only,
                    sensitivity_preset: self.app.config.sensitivity_preset(),
                    trigger_zone_preset: self.app.config.trigger_zone_preset(),
                    foreground_app_exe: fg_exe.as_deref(),
                    fullscreen_blacklist: &self.app.config.edge.fullscreen_blacklist,
                    language_pref: self.app.config.resolved_language_pref(),
                    ui_lang: self.app.ui_lang,
                    autostart_enabled: auto_on,
                    has_pre_import_backup,
                    hidden_apps: &hidden_apps,
                    custom_apps: &custom_menu_items,
                };
                self.watcher.set_pause_auto_hide(true);
                let action = self.tray.show_context_menu(&state);
                self.watcher.set_pause_auto_hide(false);

                if let Some(act) = action {
                    self.dispatch_tray_action(
                        act,
                        paused,
                        auto_on,
                        fg_exe.as_deref(),
                        &hidden_apps,
                        temp_pause_intent,
                    );
                }
            }
            _ => {}
        }
    }
}
