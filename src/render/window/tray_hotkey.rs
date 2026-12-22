use super::{WindowHost, HOTKEY_ID_SEARCH};
use crate::core::config::{self, SourcePreset};
use crate::core::icon_normalize::IconStyle;
use crate::core::logger;
use crate::core::model::WorkerTask;
use crate::core::search::HotkeySpec;
use crate::platform::{autostart, fullscreen, launcher, monitor};
use crate::platform::tray::{TrayAction, TrayMenuState};
use std::time::Duration;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{LPARAM, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, MessageBoxW, PostMessageW, MB_ICONWARNING, MB_OK, MB_TOPMOST,
    WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONDOWN, WM_RBUTTONUP,
};

impl WindowHost {
    pub(super) fn save_config_noted(&self, cfg: &config::AppConfig, label: &str) {
        match config::save_config(cfg) {
            Ok(()) => self.watcher.note_config_saved(),
            Err(err) => logger::error(&format!("保存{label}失败: {err}")),
        }
    }

    pub(super) fn apply_saved_config(&mut self, cfg: config::AppConfig, label: &str) {
        self.save_config_noted(&cfg, label);
        self.app.apply_config(cfg.clone());
        self.watcher
            .update_config_and_monitors(cfg, self.monitors.clone());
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
            let mut cfg = self.app.config.clone();
            cfg.set_hotkey(spec);
            self.apply_saved_config(cfg, "热键配置");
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
                let paused = self.watcher.is_paused();
                let hotkey_label = self.app.config.hotkey_display_label();
                let auto_on = autostart::is_enabled();
                let hidden_apps = self.app.config.hidden_apps().to_vec();
                let fg_exe = fullscreen::query_foreground_app_exe(self.hwnd.0 as isize)
                    .or_else(|| self.watcher.last_foreground_exe())
                    .or_else(|| fullscreen::query_topmost_normal_app_exe(self.hwnd.0 as isize));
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
                    live_backdrop_refresh: self.app.config.appearance.live_backdrop_refresh,
                    liquid_glass_icons: self.app.config.resolved_icon_style()
                        == IconStyle::LiquidGlass,
                    source_preset: self.app.config.source_preset(),
                    uwp_enabled: self.app.config.should_scan_uwp(),
                    panel_side: self.app.side,
                    primary_monitor_only: self.app.config.edge.primary_monitor_only,
                    sensitivity_preset: self.app.config.sensitivity_preset(),
                    foreground_app_exe: fg_exe.as_deref(),
                    fullscreen_blacklist: &self.app.config.edge.fullscreen_blacklist,
                    language_pref: self.app.config.resolved_language_pref(),
                    ui_lang: self.app.ui_lang,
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
                            self.apply_saved_config(cfg, "全屏免打扰开关");
                            logger::info(&format!("托盘切换全屏免打扰: enabled={enabled}"));
                        }
                        TrayAction::ToggleHotkey => {
                            let mut cfg = self.app.config.clone();
                            let enabled = cfg.toggle_hotkey_enabled();
                            self.apply_saved_config(cfg, "热键开关");
                            self.sync_global_hotkey();
                            let label = self.app.config.hotkey_display_label();
                            logger::info(&format!(
                                "托盘切换全局搜索热键: enabled={enabled}, conflict={}, hotkey={label}",
                                self.hotkey_conflict
                            ));
                            if enabled && self.hotkey_conflict {
                                let message = self.app.ui_lang.hotkey_register_failed(&label);
                                self.notify_warning(&message);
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
                                self.apply_saved_config(cfg, "主题模式");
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
                                self.apply_saved_config(cfg, "视觉密度档位");
                                self.update_live_backdrop_timer();
                                if density.allows_backdrop_capture() {
                                    if self.app.is_visible() {
                                        self.refresh_backdrop_if_visible();
                                    }
                                } else {
                                    if let Some(glass) = &mut self.glass {
                                        glass.clear_backdrop();
                                    }
                                    if self.app.is_visible() {
                                        self.dirty = true;
                                        self.request_frame();
                                    }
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
                                self.apply_saved_config(cfg, "液态玻璃反光档位");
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
                                self.apply_saved_config(cfg, "屏幕侧边设置");
                                if let Some(glass) = &mut self.glass {
                                    glass.clear_backdrop();
                                }
                                self.request_wallpaper_sample();
                                if self.app.is_visible() {
                                    self.sync_panel_geometry(false, None);
                                    if self.app.config.resolved_glass_density().allows_backdrop_capture() {
                                        self.refresh_backdrop_if_visible();
                                    } else {
                                        self.dirty = true;
                                        self.request_frame();
                                    }
                                }
                                logger::info(&format!(
                                    "托盘切换屏幕侧边: {}",
                                    side.as_config_str()
                                ));
                            }
                        }
                        TrayAction::SetPrimaryMonitorOnly(v) => self.set_primary_monitor_only(v),
                        TrayAction::SetSensitivityPreset(p) => self.set_sensitivity_preset(p),
                        TrayAction::ToggleForegroundBlacklist => {
                            self.toggle_foreground_blacklist(fg_exe.as_deref());
                        }
                        TrayAction::RemoveBlacklistItem(i) => self.remove_blacklist_item(i),
                        TrayAction::ClearBlacklist => self.clear_blacklist(),
                        TrayAction::SetLanguage(pref) => {
                            if self.app.config.appearance.language != pref.as_config_str() {
                                let mut cfg = self.app.config.clone();
                                cfg.set_language(pref);
                                self.apply_saved_config(cfg, "界面语言");
                                self.tray.update_tooltip(self.app.ui_lang);
                                if self.app.is_ambient {
                                    let (t_str, d_str) =
                                        super::format_local_clock_date(self.app.ui_lang);
                                    self.app.update_ambient_clock(t_str, d_str);
                                }
                                self.dirty = true;
                                self.request_frame();
                                logger::info(&format!(
                                    "托盘切换界面语言: {}",
                                    pref.as_config_str()
                                ));
                            }
                        }
                        TrayAction::ToggleDesktopAmbient => {
                            let mut cfg = self.app.config.clone();
                            let enabled = cfg.toggle_desktop_ambient();
                            self.apply_saved_config(cfg, "壁纸欣赏模式开关");
                            if !enabled && self.app.is_ambient {
                                self.hide_ambient();
                            }
                            logger::info(&format!("托盘切换壁纸欣赏模式: enabled={enabled}"));
                        }
                        TrayAction::ToggleWallpaperAccent => {
                            let mut cfg = self.app.config.clone();
                            let enabled = cfg.toggle_wallpaper_accent();
                            self.apply_saved_config(cfg, "跟随壁纸主题色开关");
                            let next_pal = self.resolve_palette();
                            self.transition_palette_to(next_pal, true);
                            if enabled {
                                self.request_wallpaper_sample();
                            }
                            self.update_wallpaper_poll_timer();
                            logger::info(&format!("托盘切换跟随壁纸主题色: enabled={enabled}"));
                        }
                        TrayAction::ToggleLiveBackdrop => {
                            let mut cfg = self.app.config.clone();
                            let enabled = cfg.toggle_live_backdrop_refresh();
                            self.apply_saved_config(cfg, "动态壁纸实时跟随开关");
                            self.update_live_backdrop_timer();
                            if enabled && self.app.is_visible() && self.app.config.resolved_glass_density().allows_backdrop_capture() {
                                let _ = self.refresh_backdrop_if_visible_ex(true, true);
                            }
                            logger::info(&format!("托盘切换动态壁纸实时跟随: enabled={enabled}"));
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
                                let message = self.app.ui_lang.autostart_failed(enable, &err);
                                self.notify_warning(&message);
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
}
