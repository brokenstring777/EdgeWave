//! 设置面板发回宿主的一次性外部动作分发。

use crate::core::i18n::UiLang;
use crate::core::logger;
use crate::core::settings_ui::SettingsEffect;
use crate::platform::{autostart, launcher};
use crate::render::window::WindowHost;

impl WindowHost {
    pub(in crate::render::window) fn handle_settings_effects(&mut self, effects: Vec<SettingsEffect>) {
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
                SettingsEffect::RequestAddCustomLink => {
                    self.open_custom_link_editor(None);
                }
                SettingsEffect::RequestEditCustomLink(idx) => {
                    self.open_custom_link_editor(Some(idx));
                }
                SettingsEffect::RequestEditCustomArgs(idx) => {
                    if !self.app.is_expanded || self.pending_hide.is_some() {
                        let _ = self.cancel_pending_hide();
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
                    if !self.app.is_expanded || self.pending_hide.is_some() {
                        let _ = self.cancel_pending_hide();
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
                SettingsEffect::RequestCheckUpdates => self.start_update_check(true),
                SettingsEffect::RequestApplyUpdate => self.start_update_apply(),
                SettingsEffect::RequestRevealUpdateFile => self.reveal_update_zip(),
                SettingsEffect::RequestOpenReleasesPage => self.open_releases_page(),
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
