//! 系统托盘右键菜单动作分发（从 `tray_hotkey.rs` 拆出，保持各模块低于 500 行软上限）。

use super::WindowHost;
use crate::core::config::{self, SourcePreset};
use crate::core::edge_guard::TempPauseClickIntent;
use crate::core::logger;
use crate::platform::tray::TrayAction;
use crate::platform::{autostart, launcher, monitor};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_NULL};

impl WindowHost {
    pub(super) fn dispatch_tray_action(
        &mut self,
        act: TrayAction,
        paused: bool,
        auto_on: bool,
        fg_exe: Option<&str>,
        hidden_apps: &[String],
        temp_pause_intent: TempPauseClickIntent,
    ) {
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
            TrayAction::ToggleTemporaryPause => {
                if self.watcher.apply_temporary_pause_click(temp_pause_intent) {
                    self.hide_panel(0);
                    logger::info("托盘开启 30 分钟临时暂停（仅本次运行生效，不改写配置）");
                } else {
                    logger::info("托盘取消 30 分钟临时暂停，恢复边缘唤醒");
                }
            }
            TrayAction::ToggleIgnoreFullscreen => {
                let mut cfg = self.saved_config_for_mutation();
                let enabled = cfg.toggle_ignore_fullscreen();
                if self.apply_saved_config(cfg, "全屏免打扰开关") {
                    logger::info(&format!("托盘切换全屏免打扰: enabled={enabled}"));
                }
            }
            TrayAction::ToggleHotkey => {
                let mut cfg = self.saved_config_for_mutation();
                let enabled = cfg.toggle_hotkey_enabled();
                if self.apply_saved_config(cfg, "热键开关") {
                    self.sync_global_hotkey();
                    self.sync_settings_external_only();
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
                    let mut cfg = self.saved_config_for_mutation();
                    cfg.set_theme(theme);
                    if self.apply_saved_config(cfg, "主题模式") {
                        let next_pal = self.resolve_palette();
                        self.transition_palette_to(next_pal, true);
                        self.request_wallpaper_sample();
                        self.update_wallpaper_poll_timer();
                        logger::info(&format!("托盘切换主题模式: {theme}"));
                    }
                }
            }
            TrayAction::SetGlassDensity(density) => {
                if self.app.config.resolved_glass_density() != density {
                    let mut cfg = self.saved_config_for_mutation();
                    cfg.set_glass_density(density);
                    if self.apply_saved_config(cfg, "视觉密度档位") {
                        self.update_live_backdrop_timer();
                        // 用运行态有效档位判断（节能态强制 minimal），避免误入可见刷新分支。
                        if self.app.effective_glass_density().allows_backdrop_capture() {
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
            }
            TrayAction::SetGlassReflection(next) => {
                if self.app.config.resolved_glass_reflection() != next {
                    let mut cfg = self.saved_config_for_mutation();
                    cfg.set_glass_reflection(next);
                    if self.apply_saved_config(cfg, "液态玻璃反光档位") {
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
            }
            TrayAction::SetSide(side) => {
                if self.app.side != side {
                    let mut cfg = self.saved_config_for_mutation();
                    cfg.edge.side = side.as_config_str().to_string();
                    if self.apply_saved_config(cfg, "屏幕侧边设置") {
                        if let Some(glass) = &mut self.glass {
                            glass.clear_backdrop();
                        }
                        self.reset_wallpaper_theme_transient();
                        self.request_wallpaper_sample();
                        if self.app.is_visible() {
                            self.sync_panel_geometry(false, None);
                            if self.app.effective_glass_density().allows_backdrop_capture() {
                                self.refresh_backdrop_if_visible();
                            } else {
                                self.dirty = true;
                                self.request_frame();
                            }
                        }
                        logger::info(&format!("托盘切换屏幕侧边: {}", side.as_config_str()));
                    }
                }
            }
            TrayAction::SetPrimaryMonitorOnly(v) => self.set_primary_monitor_only(v),
            TrayAction::SetSensitivityPreset(p) => self.set_sensitivity_preset(p),
            TrayAction::SetTriggerZonePreset(p) => self.set_trigger_zone_preset(p),
            TrayAction::ToggleForegroundBlacklist => self.toggle_foreground_blacklist(fg_exe),
            TrayAction::RemoveBlacklistItem(i) => self.remove_blacklist_item(i),
            TrayAction::ClearBlacklist => self.clear_blacklist(),
            TrayAction::SetLanguage(pref) => {
                if self.app.config.appearance.language != pref.as_config_str() {
                    let mut cfg = self.saved_config_for_mutation();
                    cfg.set_language(pref);
                    if self.apply_saved_config(cfg, "界面语言") {
                        self.tray.update_tooltip(self.app.ui_lang);
                        if self.app.is_ambient {
                            let (t_str, d_str) = self.current_ambient_clock_text();
                            self.app.update_ambient_clock(t_str, d_str);
                        }
                        self.dirty = true;
                        self.request_frame();
                        logger::info(&format!("托盘切换界面语言: {}", pref.as_config_str()));
                    }
                }
            }
            TrayAction::ToggleDesktopAmbient => {
                let mut cfg = self.saved_config_for_mutation();
                let enabled = cfg.toggle_desktop_ambient();
                if self.apply_saved_config(cfg, "壁纸欣赏模式开关") {
                    if !enabled && self.app.is_ambient {
                        self.hide_ambient();
                    }
                    logger::info(&format!("托盘切换壁纸欣赏模式: enabled={enabled}"));
                }
            }
            TrayAction::ToggleAmbientClockOnly => {
                let mut cfg = self.saved_config_for_mutation();
                cfg.appearance.ambient_clock_only = !cfg.appearance.ambient_clock_only;
                let enabled = cfg.appearance.ambient_clock_only;
                if self.apply_saved_config(cfg, "空桌面纯时钟档") {
                    self.refresh_ambient_clock_if_active();
                    logger::info(&format!("托盘切换空桌面纯时钟档: enabled={enabled}"));
                }
            }
            TrayAction::SetAmbientClockFormat(format) => {
                let raw = format.as_config_str();
                if self.app.config.appearance.ambient_clock_format != raw {
                    let mut cfg = self.saved_config_for_mutation();
                    cfg.appearance.ambient_clock_format = raw.to_string();
                    if self.apply_saved_config(cfg, "空桌面时钟制式") {
                        self.refresh_ambient_clock_if_active();
                        logger::info(&format!("托盘切换空桌面时钟制式: format={raw}"));
                    }
                }
            }
            TrayAction::ToggleWallpaperAccent => {
                let mut cfg = self.saved_config_for_mutation();
                let enabled = cfg.toggle_wallpaper_accent();
                if self.apply_saved_config(cfg, "跟随壁纸主题色开关") {
                    let next_pal = self.resolve_palette();
                    self.transition_palette_to(next_pal, true);
                    if enabled {
                        self.request_wallpaper_sample();
                    }
                    self.update_wallpaper_poll_timer();
                    logger::info(&format!("托盘切换跟随壁纸主题色: enabled={enabled}"));
                }
            }
            TrayAction::SetLiveBackdropMode(mode) => {
                let mut cfg = self.saved_config_for_mutation();
                if cfg.set_live_backdrop_mode(mode) && self.apply_saved_config(cfg, "动态壁纸玻璃刷新") {
                    self.update_live_backdrop_timer();
                    if mode.is_some()
                        && self.app.is_visible()
                        && self.app.effective_glass_density().allows_backdrop_capture()
                        && self.ensure_glass_ready()
                    {
                        let _ = self.refresh_backdrop_if_visible_ex(true, true, false);
                    }
                    logger::info(&format!(
                        "托盘切换动态壁纸玻璃刷新: mode={mode:?}, interval_ms={}",
                        self.app.config.resolved_live_backdrop_interval_ms()
                    ));
                }
            }
            TrayAction::ToggleLiquidGlassIcons => {
                let mut cfg = self.saved_config_for_mutation();
                let enabled = cfg.toggle_liquid_glass_icons();
                let icon_style = cfg.appearance.icon_style.clone();
                if self.persist_and_rescan(cfg) {
                    logger::info(&format!(
                        "托盘切换图标液态玻璃底座: enabled={enabled}, icon_style={icon_style}"
                    ));
                }
            }
            TrayAction::ToggleRailScrubBubble => {
                let mut cfg = self.saved_config_for_mutation();
                let enabled = cfg.toggle_rail_scrub_bubble();
                if self.apply_saved_config(cfg, "字母轨悬浮气泡") {
                    if !enabled {
                        self.app.rail_bubble.reset();
                    }
                    if self.app.is_visible() {
                        self.sync_panel_geometry(false, None);
                        self.dirty = true;
                        self.request_frame();
                    }
                    logger::info(&format!("托盘切换字母轨悬浮气泡: enabled={enabled}"));
                }
            }
            TrayAction::ToggleAutoPowerSaver => {
                let mut cfg = self.saved_config_for_mutation();
                // 与「空桌面纯时钟档」一致，直接就地翻转唯一字段，不额外扩张配置操作层。
                cfg.appearance.auto_power_saver = !cfg.appearance.auto_power_saver;
                let enabled = cfg.appearance.auto_power_saver;
                if self.apply_saved_config(cfg, "电池与节能自动省电") {
                    logger::info(&format!("托盘切换电池与节能自动省电: enabled={enabled}"));
                }
            }
            TrayAction::SetDesktopMode => {
                let mut cfg = self.saved_config_for_mutation();
                cfg.set_source_preset(SourcePreset::Desktop);
                if self.persist_and_rescan(cfg) {
                    logger::info("托盘切换应用来源预设: desktop (桌面模式)");
                }
            }
            TrayAction::SetAppsMode => self.switch_to_apps_mode(),
            TrayAction::ToggleUwp => {
                let mut cfg = self.saved_config_for_mutation();
                let enabled = cfg.toggle_uwp_source();
                let source = cfg.filters.source.clone();
                if self.persist_and_rescan(cfg) {
                    logger::info(&format!(
                        "托盘切换微软商店应用 (UWP): enabled={enabled}, source={source}"
                    ));
                }
            }
            TrayAction::Rescan => {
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
                self.enqueue_scan_apps(cfg);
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
            TrayAction::ExportConfigBackup => self.export_config_backup(),
            TrayAction::ImportConfigBackup => self.import_config_backup(),
            TrayAction::RestorePreImportBackup => self.restore_pre_import_backup(),
            TrayAction::CheckMissingPaths => {
                let _ = self.check_and_relocate_missing_paths();
            }
            TrayAction::UnhideApp(idx) => {
                if let Some(name) = hidden_apps.get(idx) {
                    let mut cfg = self.saved_config_for_mutation();
                    if cfg.unhide_app(name) && self.persist_and_rescan(cfg) {
                        logger::info(&format!("托盘恢复已隐藏应用: {name}"));
                    }
                }
            }
            TrayAction::UnhideAllApps => {
                let mut cfg = self.saved_config_for_mutation();
                let count = cfg.clear_hidden_apps();
                if count > 0 && self.persist_and_rescan(cfg) {
                    logger::info(&format!("托盘全部恢复已隐藏应用: {count} 项"));
                }
            }
            TrayAction::RemoveCustomApp(idx) => {
                let mut cfg = self.saved_config_for_mutation();
                if let Some(name) = cfg.remove_custom_app_at(idx) {
                    if self.persist_and_rescan(cfg) {
                        let shown = logger::redact_path(&name);
                        logger::info(&format!("托盘移除自定义快捷方式: {shown}"));
                    }
                }
            }
            TrayAction::ToggleAutostart => {
                let enable = !auto_on;
                if let Err(err) = autostart::set_enabled(enable) {
                    let action_label = if enable { "开启" } else { "关闭" };
                    logger::error(&format!("{action_label}「开机自动启动」失败: {err}"));
                    let message = self.app.ui_lang.autostart_failed(enable, &err);
                    self.notify_warning(&message);
                }
                self.sync_settings_external_only();
            }
            TrayAction::OpenSettings => self.open_settings_window(),
            TrayAction::CheckUpdates => {
                self.open_settings_page(crate::core::settings_ui::state::SettingsPage::AppearanceBackup);
                self.start_update_check(true);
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
