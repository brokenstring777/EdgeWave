//! 设置面板生命周期、外部状态采集、预览/撤销/保存与运行时应用。

use crate::core::config::{self, AppConfig};
use crate::core::config_backup::{self, MissingPathKind};
use crate::core::i18n::UiLang;
use crate::core::logger;
use crate::core::settings_ui::{config_eq, needs_app_rescan, SettingsExternalState};
use crate::core::settings_ui::state::SettingsPage;
use crate::platform::{app_scanner, autostart, monitor};
use crate::render::settings_window::SettingsWindow;
use crate::render::window::{WindowHost, WM_APP_WAKE};
use std::collections::BTreeSet;

fn is_ambient_preview_only(prev: &AppConfig, next: &AppConfig) -> bool {
    let (a, b) = (&prev.appearance, &next.appearance);
    let f_eq = |x: f32, y: f32| x == y || (x.is_nan() && y.is_nan());
    f_eq(a.scrim_max_opacity, b.scrim_max_opacity)
        && a.normalize_icons == b.normalize_icons
        && a.icon_style == b.icon_style
        && a.list_density == b.list_density
        && a.glass_reflection == b.glass_reflection
        && a.reduce_motion == b.reduce_motion
        && a.desktop_ambient == b.desktop_ambient
        && a.live_backdrop_refresh == b.live_backdrop_refresh
        && a.live_backdrop_interval_ms == b.live_backdrop_interval_ms
        && a.rail_scrub_bubble == b.rail_scrub_bubble
        && f_eq(a.wave_max_offset_px, b.wave_max_offset_px)
        && f_eq(a.wave_sigma_px, b.wave_sigma_px)
}

impl WindowHost {
    fn collect_settings_external_state(&self) -> SettingsExternalState {
        let live_cfg = self
            .settings_preview_baseline
            .as_ref()
            .unwrap_or(&self.app.config);
        let missing = config_backup::find_missing_paths_with_folder_resolver(
            live_cfg,
            |p| p.exists(),
            |p| p.is_dir(),
            app_scanner::resolve_known_folder_placeholder,
        );
        let mut missing_custom_paths = BTreeSet::new();
        let mut missing_folder_paths = BTreeSet::new();
        for item in &missing {
            let key = item.raw_path.trim().to_ascii_lowercase();
            if key.is_empty() {
                continue;
            }
            match &item.kind {
                MissingPathKind::CustomApp { .. } => {
                    missing_custom_paths.insert(key);
                }
                MissingPathKind::DirectoryFolder { .. } => {
                    missing_folder_paths.insert(key);
                }
                MissingPathKind::CustomIcon { .. } => {}
            }
        }
        SettingsExternalState {
            autostart_enabled: autostart::is_enabled(),
            portable_mode: crate::core::paths::is_portable_mode(),
            has_pre_import_backup: config_backup::latest_pre_import_backup(
                &config_backup::pre_import_backup_dir(),
            )
            .is_some(),
            hotkey_label: live_cfg.hotkey_display_label(),
            hotkey_conflict: self.hotkey_conflict,
            missing_path_count: missing.len(),
            recent_launch_count: self.app.recent_launches.len(),
            missing_custom_paths,
            missing_folder_paths,
            system_lang: self.app.system_lang,
            update_status: self.update_status.clone(),
        }
    }

    pub(in crate::render::window) fn saved_config_for_mutation(&self) -> AppConfig {
        self.settings_preview_baseline
            .clone()
            .unwrap_or_else(|| self.app.config.clone())
    }

    fn settings_is_light(&self) -> bool {
        let theme = self.app.config.appearance.theme.trim();
        if theme.eq_ignore_ascii_case("light") {
            true
        } else if theme.eq_ignore_ascii_case("dark") {
            false
        } else {
            self.effective_is_light() == Some(true)
        }
    }

    fn settings_accent_rgb(&self) -> Option<[u8; 3]> {
        if self.app.config.appearance.follow_wallpaper_accent {
            self.effective_accent()
        } else {
            None
        }
    }

    pub(in crate::render::window) fn sync_settings_external_only(&mut self) {
        if self.settings_window.is_none() {
            return;
        }
        let external = self.collect_settings_external_state();
        if let Some(win) = self.settings_window.as_mut() {
            win.update_external(external);
        }
    }

    pub(in crate::render::window) fn sync_settings_from_live_config(&mut self) {
        self.settings_preview_baseline = None;
        if self.settings_window.is_none() {
            return;
        }
        let external = self.collect_settings_external_state();
        let is_light = self.settings_is_light();
        let accent_rgb = self.settings_accent_rgb();
        let live_cfg = self.app.config.clone();
        if let Some(win) = self.settings_window.as_mut() {
            win.sync_from_external_config(live_cfg, external, is_light, accent_rgb);
        }
    }

    pub(in crate::render::window) fn sync_settings_theme_from_host(&mut self) {
        if self.settings_window.is_none() {
            return;
        }
        let is_light = self.settings_is_light();
        let accent_rgb = self.settings_accent_rgb();
        if let Some(win) = self.settings_window.as_mut() {
            win.apply_theme(is_light, accent_rgb);
        }
    }

    /// 主窗口销毁时的兜底预览还原：仅恢复内存与 watcher，不触发重扫、弹窗或写盘。
    pub(in crate::render::window) fn revert_settings_preview_on_destroy(&mut self) {
        if let Some(baseline) = self.settings_preview_baseline.take() {
            self.app.apply_config(baseline.clone());
            self.watcher
                .update_config_and_monitors(baseline, self.monitors.clone());
            self.sync_watcher_effective_backdrop();
            logger::info("主窗口退出时已兜底撤销未提交的设置预览");
        }
    }

    /// 原位轻量保存（重命名/分组/排序/欢迎引导）后的收敛闭环：
    /// 若此前处于设置预览态，则按新落盘配置收敛主面板视觉、定时器与玻璃，并同步清空设置窗预览态与过期草稿。
    pub(in crate::render::window) fn finish_inline_config_save(
        &mut self,
        cfg: AppConfig,
        label: &str,
    ) -> bool {
        if !self.save_config_noted(&cfg, label) {
            return false;
        }
        self.bump_scan_generation();
        if self.settings_preview_baseline.take().is_some() {
            self.apply_runtime_config_in_memory(cfg, false, false);
        } else {
            self.app.config = cfg.clone();
            self.watcher
                .update_config_and_monitors(cfg, self.monitors.clone());
        }
        self.sync_settings_from_live_config();
        true
    }

    pub(in crate::render::window) fn apply_runtime_config_in_memory(
        &mut self,
        cfg: AppConfig,
        rescan_if_needed: bool,
        show_for_preview: bool,
    ) {
        let prev_cfg = self.app.config.clone();
        let was_ambient = self.app.is_ambient;
        let prev_side = self.app.side;
        let prev_width_dip = self.app.desired_panel_width_dip();
        let prev_allows_capture = self.app.effective_glass_density().allows_backdrop_capture();
        let prev_power_tier = self.app.power_tier;
        let has_backdrop = self.glass.as_ref().is_some_and(|g| g.has_backdrop());
        let need_rescan = rescan_if_needed && needs_app_rescan(&prev_cfg, &cfg);
        let prev_custom_icons: BTreeSet<String> = if need_rescan {
            config_backup::custom_icon_expanded_paths(&prev_cfg)
                .into_iter()
                .collect()
        } else {
            BTreeSet::new()
        };

        let prev_music_spec =
            prev_cfg.music.enabled && prev_cfg.music.spectrum_enabled;
        let next_music_spec = cfg.music.enabled && cfg.music.spectrum_enabled;
        self.app.apply_config(cfg.clone());
        self.reset_audio_loopback_degraded_if_reenabled(prev_music_spec, next_music_spec);
        self.sync_music_service();
        self.sync_running_apps_snapshot();
        let next_power_tier = self.app.power_tier;
        if next_power_tier != prev_power_tier {
            self.apply_power_tier_transition(prev_power_tier, next_power_tier);
        }
        self.watcher
            .update_config_and_monitors(cfg.clone(), self.monitors.clone());
        self.sync_watcher_effective_backdrop();
        self.sync_drag_auto_hide_lock();

        let next_allows_capture = self.app.effective_glass_density().allows_backdrop_capture();
        let side_changed = self.app.side != prev_side;
        let ambient_pos_changed =
            prev_cfg.resolved_ambient_position() != cfg.resolved_ambient_position();
        if side_changed {
            self.reset_wallpaper_theme_transient();
        }
        if !self.app.config.appearance.rail_scrub_bubble {
            self.app.rail_bubble.reset();
        }
        if !self.app.config.appearance.desktop_ambient && self.app.is_ambient {
            self.hide_ambient();
        } else if self.app.is_ambient {
            self.refresh_ambient_clock_if_active();
        }
        let ambient_moved = self.app.is_ambient && ambient_pos_changed;
        if !next_allows_capture || side_changed || ambient_moved {
            if let Some(glass) = &mut self.glass {
                glass.clear_backdrop();
            }
        }

        let target_pal = self.resolve_palette();
        self.transition_palette_to(target_pal, true);
        self.request_wallpaper_sample();
        self.update_wallpaper_poll_timer();
        self.update_live_backdrop_timer();

        if show_for_preview && self.pending_hide.is_some() {
            let _ = self.cancel_pending_hide();
        }
        let stay_ambient = was_ambient
            && !self.app.is_expanded
            && cfg.appearance.desktop_ambient
            && is_ambient_preview_only(&prev_cfg, &cfg);
        if show_for_preview && !self.app.is_expanded && !stay_ambient && !ambient_moved {
            let mon_idx = self.monitor_under_cursor();
            self.show_panel_on_monitor(mon_idx, true);
        } else if self.app.is_visible() {
            let width_changed = (self.app.desired_panel_width_dip() - prev_width_dip).abs() > 1.0;
            let live_turned_on =
                cfg.appearance.live_backdrop_refresh && !prev_cfg.appearance.live_backdrop_refresh;
            let need_refresh_backdrop = next_allows_capture
                && (side_changed
                    || ambient_moved
                    || !prev_allows_capture
                    || !has_backdrop
                    || live_turned_on);
            if side_changed || width_changed || ambient_moved {
                self.sync_panel_geometry(false, None);
            }
            if need_refresh_backdrop {
                self.refresh_backdrop_if_visible();
            } else {
                self.dirty = true;
                self.request_frame();
            }
        }

        if need_rescan {
            let next_custom_icons: BTreeSet<String> =
                config_backup::custom_icon_expanded_paths(&cfg)
                    .into_iter()
                    .collect();
            let changed_icons: Vec<String> = prev_custom_icons
                .symmetric_difference(&next_custom_icons)
                .cloned()
                .collect();
            if !changed_icons.is_empty() {
                self.queue_icon_cache_invalidations(&changed_icons);
            }
            self.enqueue_scan_apps(cfg);
        }
    }

    pub(super) fn preview_settings_config(&mut self, preview_cfg: AppConfig) {
        self.settings_preview_baseline
            .get_or_insert_with(|| self.app.config.clone());
        self.apply_runtime_config_in_memory(preview_cfg, true, true);
        self.sync_settings_theme_from_host();
        logger::info("已应用设置面板临时预览（未写入 config.toml）");
    }

    pub(super) fn revert_settings_preview(&mut self, expected_baseline: Option<&AppConfig>) {
        let Some(baseline) = self.settings_preview_baseline.take() else {
            return;
        };
        if let Some(expected) = expected_baseline {
            if !config_eq(&baseline, expected) {
                logger::warn("设置面板撤销预览时快照基线与宿主不一致，已以宿主真实基线为准还原");
            }
        }
        self.apply_runtime_config_in_memory(baseline, true, false);
        self.sync_settings_theme_from_host();
        logger::info("已撤销设置面板临时预览并无损还原基线（未写入 config.toml）");
    }

    pub(super) fn commit_settings_config(&mut self, next_cfg: AppConfig) {
        let prev_real_cfg = self.saved_config_for_mutation();
        let prev_lang = prev_real_cfg
            .resolved_language_pref()
            .resolve(self.app.system_lang);
        let save_guard = self.watcher.begin_self_config_save();
        let save_res = config::save_config(&next_cfg);
        drop(save_guard);
        if let Err(err) = save_res {
            logger::error(&format!("设置面板保存 config.toml 失败: {err}"));
            let msg = match self.app.ui_lang {
                UiLang::ZhCn => format!("保存配置失败：{err}"),
                UiLang::EnUs => format!("Failed to save config: {err}"),
            };
            self.notify_warning(&msg);
            return;
        }
        self.settings_preview_baseline = None;
        logger::set_diagnostic_enabled(next_cfg.diagnostic_logging);

        let need_hotkey_sync = prev_real_cfg.edge.hotkey != next_cfg.edge.hotkey
            || prev_real_cfg.edge.hotkey_enabled != next_cfg.edge.hotkey_enabled;
        let rescan_triggered = needs_app_rescan(&self.app.config, &next_cfg);
        self.apply_runtime_config_in_memory(next_cfg.clone(), true, false);
        if need_hotkey_sync {
            self.sync_global_hotkey();
            if next_cfg.is_hotkey_enabled() && self.hotkey_conflict {
                let label = self.app.config.hotkey_display_label();
                let msg = self.app.ui_lang.hotkey_register_failed(&label);
                self.notify_warning(&msg);
            }
        }
        self.tray.update_tooltip(self.app.ui_lang);

        let next_lang = self.app.ui_lang;
        let is_light = self.settings_is_light();
        let accent_rgb = self.settings_accent_rgb();
        let external = self.collect_settings_external_state();
        if let Some(win) = self.settings_window.as_mut() {
            win.mark_committed();
            win.apply_theme(is_light, accent_rgb);
            win.update_external(external);
            if next_lang != prev_lang {
                win.refresh_lang(next_lang);
            }
        }
        if self.app.is_expanded && !self.app.is_ambient {
            let toast = match next_lang {
                UiLang::ZhCn => "设置已保存并应用",
                UiLang::EnUs => "Settings saved and applied",
            };
            self.show_toast(toast);
        }
        logger::info(&format!(
            "设置面板已保存并应用配置（后台重扫={rescan_triggered}）"
        ));
    }

    pub(in crate::render::window) fn open_settings_window(&mut self) {
        if let Some(win) = self.settings_window.as_mut() {
            if win.is_open() {
                win.focus();
                return;
            }
            // 若句柄已被外部销毁，先清理旧封装并兜底还原残留预览态再按需新建。
            self.revert_settings_preview(None);
            self.settings_window = None;
        }
        let external = self.collect_settings_external_state();
        let is_light = self.settings_is_light();
        let accent_rgb = self.settings_accent_rgb();
        let mon_idx = self.monitor_under_cursor();
        let mon = self
            .monitors
            .get(mon_idx)
            .copied()
            .unwrap_or_else(|| self.monitors[monitor::primary_index(&self.monitors)]);
        match SettingsWindow::open(
            self.hwnd,
            WM_APP_WAKE,
            self.event_tx.clone(),
            self.app.config.clone(),
            external,
            is_light,
            accent_rgb,
            mon,
        ) {
            Ok(win) => {
                self.settings_window = Some(win);
            }
            Err(err) => {
                logger::error(&format!("打开设置面板失败: {err}"));
            }
        }
    }

    /// 打开设置窗并切到指定页：已打开则切页并置前，未打开则创建后切到目标页。
    pub(in crate::render::window) fn open_settings_page(&mut self, page: SettingsPage) {
        self.open_settings_window();
        if let Some(win) = self.settings_window.as_mut() {
            win.select_page(page);
            win.focus();
        }
    }
}
