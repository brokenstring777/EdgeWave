//! 主宿主层对原生设置面板的生命周期、预览/撤销/保存与 8 项外部动作闭环。

use super::{WindowHost, WM_APP_WAKE};
use crate::core::config::{self, AppConfig};
use crate::core::config_backup::{self, MissingPathKind};
use crate::core::i18n::UiLang;
use crate::core::logger;
use crate::core::model::WorkerTask;
use crate::core::settings_ui::{
    config_eq, needs_app_rescan, SettingsEffect, SettingsExternalState,
};
use crate::core::theme_luminance::DynamicPollHealth;
use crate::platform::{autostart, launcher, monitor};
use crate::render::settings_window::SettingsWindow;
use std::collections::BTreeSet;

impl WindowHost {
    fn collect_settings_external_state(&self) -> SettingsExternalState {
        let live_cfg = self
            .settings_preview_baseline
            .as_ref()
            .unwrap_or(&self.app.config);
        let missing = config_backup::find_missing_paths(live_cfg);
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
        }
    }

    pub(super) fn saved_config_for_mutation(&self) -> AppConfig {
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
            self.auto_is_light == Some(true)
        }
    }

    fn settings_accent_rgb(&self) -> Option<[u8; 3]> {
        if self.app.config.appearance.follow_wallpaper_accent {
            self.wallpaper_accent
        } else {
            None
        }
    }

    pub(super) fn sync_settings_external_only(&mut self) {
        if self.settings_window.is_none() {
            return;
        }
        let external = self.collect_settings_external_state();
        if let Some(win) = self.settings_window.as_mut() {
            win.update_external(external);
        }
    }

    pub(super) fn sync_settings_from_live_config(&mut self) {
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

    pub(super) fn sync_settings_theme_from_host(&mut self) {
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
    pub(super) fn revert_settings_preview_on_destroy(&mut self) {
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
    pub(super) fn finish_inline_config_save(&mut self, cfg: AppConfig, label: &str) {
        self.save_config_noted(&cfg, label);
        if self.settings_preview_baseline.take().is_some() {
            self.apply_runtime_config_in_memory(cfg, false, false);
        } else {
            self.app.config = cfg.clone();
            self.watcher
                .update_config_and_monitors(cfg, self.monitors.clone());
        }
        self.sync_settings_from_live_config();
    }

    pub(super) fn apply_runtime_config_in_memory(
        &mut self,
        cfg: AppConfig,
        rescan_if_needed: bool,
        show_for_preview: bool,
    ) {
        let prev_cfg = self.app.config.clone();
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

        self.app.apply_config(cfg.clone());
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
            self.theme_stabilizer.reset_transient();
            self.dynamic_poll_health = DynamicPollHealth::Normal;
            self.last_live_theme_sample = None;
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

        if show_for_preview && !self.app.is_expanded && !ambient_moved {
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
            self.worker.send(WorkerTask::ScanApps(Box::new(cfg)));
        }
    }

    fn preview_settings_config(&mut self, preview_cfg: AppConfig) {
        self.settings_preview_baseline
            .get_or_insert_with(|| self.app.config.clone());
        self.apply_runtime_config_in_memory(preview_cfg, true, true);
        self.sync_settings_theme_from_host();
        logger::info("已应用设置面板临时预览（未写入 config.toml）");
    }

    fn revert_settings_preview(&mut self, expected_baseline: Option<&AppConfig>) {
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

    fn commit_settings_config(&mut self, next_cfg: AppConfig) {
        let prev_real_cfg = self.saved_config_for_mutation();
        let prev_lang = prev_real_cfg
            .resolved_language_pref()
            .resolve(self.app.system_lang);
        if let Err(err) = config::save_config(&next_cfg) {
            logger::error(&format!("设置面板保存 config.toml 失败: {err}"));
            let msg = match self.app.ui_lang {
                UiLang::ZhCn => format!("保存配置失败：{err}"),
                UiLang::EnUs => format!("Failed to save config: {err}"),
            };
            self.notify_warning(&msg);
            return;
        }
        self.settings_preview_baseline = None;
        self.watcher.note_config_saved();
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

    pub(super) fn open_settings_window(&mut self) {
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

    pub(super) fn handle_settings_effects(&mut self, effects: Vec<SettingsEffect>) {
        for effect in effects {
            match effect {
                SettingsEffect::PreviewConfig(cfg) => self.preview_settings_config(*cfg),
                SettingsEffect::RevertPreview(expected) => {
                    self.revert_settings_preview(Some(&expected));
                }
                SettingsEffect::CommitConfig(cfg) => self.commit_settings_config(*cfg),
                SettingsEffect::CloseWindow => {
                    self.revert_settings_preview(None);
                    self.settings_window = None;
                    logger::info("设置面板已关闭并释放图形资源");
                }
                SettingsEffect::RequestToggleAutostart(enable) => {
                    if let Err(err) = autostart::set_enabled(enable) {
                        let action_label = if enable { "开启" } else { "关闭" };
                        logger::error(&format!("{action_label}「开机自动启动」失败: {err}"));
                        let message = self.app.ui_lang.autostart_failed(enable, &err);
                        self.notify_warning(&message);
                    }
                    // 开机自启不改写 config.toml，仅刷新外部只读状态并保留用户未保存草稿。
                    self.sync_settings_external_only();
                }
                SettingsEffect::RequestHotkeyRecorder => {
                    let mon_idx = self.monitor_under_cursor();
                    self.show_panel_interactive(mon_idx, true);
                }
                SettingsEffect::RequestAddCustomShortcut => {
                    self.pick_and_add_shortcut(false);
                    if let Some(win) = &self.settings_window {
                        win.focus();
                    }
                }
                SettingsEffect::RequestEditCustomArgs(idx) => {
                    if !self.app.is_expanded {
                        let mon_idx = self.monitor_under_cursor();
                        self.show_panel_on_monitor(mon_idx, true);
                    }
                    self.open_custom_args_editor_by_index(idx);
                }
                SettingsEffect::RequestPickCustomWorkingDir(idx) => {
                    self.pick_custom_working_dir_by_index(idx);
                    if let Some(win) = &self.settings_window {
                        win.focus();
                    }
                }
                SettingsEffect::RequestAddFolder => {
                    self.pick_and_add_folder();
                    if let Some(win) = &self.settings_window {
                        win.focus();
                    }
                }
                SettingsEffect::RequestEditAliases(app_name) => {
                    if !self.app.is_expanded {
                        let mon_idx = self.monitor_under_cursor();
                        self.show_panel_on_monitor(mon_idx, true);
                    }
                    self.open_alias_editor_for(&app_name);
                }
                SettingsEffect::RequestCheckMissingPaths => {
                    let fixed = self.check_and_relocate_missing_paths();
                    if !fixed {
                        self.sync_settings_external_only();
                    }
                    if let Some(win) = &self.settings_window {
                        win.focus();
                    }
                }
                SettingsEffect::RequestClearRecentLaunches => {
                    match self.app.recent_launches.clear_and_remove_file() {
                        Ok(()) => {
                            logger::info("已清空最近启动排序记录并删除本地哈希文件");
                            if self.app.is_expanded && !self.app.is_ambient {
                                let toast = match self.app.ui_lang {
                                    UiLang::ZhCn => "已清空最近启动记录",
                                    UiLang::EnUs => "Recent launch history cleared",
                                };
                                self.show_toast(toast);
                            }
                        }
                        Err(err) => {
                            logger::error(&format!("清空最近启动记录失败: {err}"));
                            let msg = match self.app.ui_lang {
                                UiLang::ZhCn => format!("清空最近启动记录失败：{err}"),
                                UiLang::EnUs => {
                                    format!("Failed to clear recent launch history: {err}")
                                }
                            };
                            self.notify_warning(&msg);
                        }
                    }
                    if self.app.is_search_active() {
                        self.app.refresh_search_results();
                        self.app.rebuild_layout();
                        self.dirty = true;
                        self.request_frame();
                    }
                    self.sync_settings_external_only();
                }
                SettingsEffect::RequestExportBackup => self.export_config_backup(),
                SettingsEffect::RequestImportBackup => {
                    self.import_config_backup();
                    if let Some(win) = &self.settings_window {
                        win.focus();
                    }
                }
                SettingsEffect::RequestRestorePreImportBackup => {
                    self.restore_pre_import_backup();
                    if let Some(win) = &self.settings_window {
                        win.focus();
                    }
                }
                SettingsEffect::RequestOpenDataDir => {
                    self.open_local_dir_from_settings(crate::core::paths::data_dir(), "数据目录");
                }
                SettingsEffect::RequestOpenLogsDir => {
                    self.open_local_dir_from_settings(crate::core::paths::logs_dir(), "日志目录");
                }
            }
        }
    }

    fn open_local_dir_from_settings(&self, dir: std::path::PathBuf, label: &str) {
        let dir_str = dir.to_string_lossy();
        let shown = logger::redact_path(&dir_str);
        if let Err(err) = std::fs::create_dir_all(&dir)
            .map_err(|e| e.to_string())
            .and_then(|()| launcher::open_folder(&dir_str))
        {
            logger::error(&format!("设置面板打开{label}失败 ({shown}): {err}"));
            let msg = match self.app.ui_lang {
                UiLang::ZhCn => format!("打开{label}失败：{err}"),
                UiLang::EnUs => format!("Failed to open folder: {err}"),
            };
            self.notify_warning(&msg);
        }
    }
}
