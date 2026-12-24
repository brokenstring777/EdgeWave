//! 主宿主层对原生设置面板的开关生命周期与 F2 副作用薄路由。
//!
//! 本阶段 F2 完整打通开窗/置前/安全关窗释放；预览/保存与外部宿主动作留待 F3 接入实现。

use super::{WindowHost, WM_APP_WAKE};
use crate::core::config_backup::{self, MissingPathKind};
use crate::core::logger;
use crate::core::settings_ui::{SettingsEffect, SettingsExternalState};
use crate::platform::{autostart, monitor};
use crate::render::settings_window::SettingsWindow;
use std::collections::BTreeSet;

impl WindowHost {
    fn collect_settings_external_state(&self) -> SettingsExternalState {
        let missing = config_backup::find_missing_paths(&self.app.config);
        let missing_custom_paths: BTreeSet<String> = missing
            .iter()
            .filter_map(|item| match &item.kind {
                MissingPathKind::CustomApp { .. } => {
                    Some(item.raw_path.trim().to_ascii_lowercase())
                }
                MissingPathKind::DirectoryFolder { .. } | MissingPathKind::CustomIcon { .. } => {
                    None
                }
            })
            .collect();
        SettingsExternalState {
            autostart_enabled: autostart::is_enabled(),
            has_pre_import_backup: config_backup::latest_pre_import_backup(
                &config_backup::pre_import_backup_dir(),
            )
            .is_some(),
            hotkey_label: self.app.config.hotkey_display_label(),
            hotkey_conflict: self.hotkey_conflict,
            missing_path_count: missing.len(),
            missing_custom_paths,
            system_lang: self.app.system_lang,
        }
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

    pub(super) fn open_settings_window(&mut self) {
        if let Some(win) = self.settings_window.as_mut() {
            if win.is_open() {
                win.focus();
                return;
            }
            // 若句柄已被外部销毁，先清理旧封装再按需新建。
            self.settings_window = None;
        }
        let external = self.collect_settings_external_state();
        let is_light = self.settings_is_light();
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
                SettingsEffect::CloseWindow => {
                    self.settings_window = None;
                    logger::info("设置面板已关闭并释放图形资源");
                }
                SettingsEffect::PreviewConfig(_) => {
                    logger::info("设置面板动作已接收（待 F3 接入）: 预览外观配置");
                }
                SettingsEffect::RevertPreview(_) => {
                    logger::info("设置面板动作已接收（待 F3 接入）: 撤销临时预览并恢复基线");
                }
                SettingsEffect::CommitConfig(_) => {
                    logger::info("设置面板动作已接收（待 F3 接入）: 保存并应用配置");
                }
                SettingsEffect::RequestHotkeyRecorder => {
                    logger::info("设置面板动作已接收（待 F3 接入）: 打开全局热键录制");
                }
                SettingsEffect::RequestAddCustomShortcut => {
                    logger::info("设置面板动作已接收（待 F3 接入）: 添加自定义快捷方式");
                }
                SettingsEffect::RequestEditAliases(app_name) => {
                    let shown = logger::redact_path(&app_name);
                    logger::info(&format!(
                        "设置面板动作已接收（待 F3 接入）: 编辑搜索别名 ({shown})"
                    ));
                }
                SettingsEffect::RequestCheckMissingPaths => {
                    logger::info("设置面板动作已接收（待 F3 接入）: 检查并修复失效路径");
                }
                SettingsEffect::RequestExportBackup => {
                    logger::info("设置面板动作已接收（待 F3 接入）: 导出配置备份");
                }
                SettingsEffect::RequestImportBackup => {
                    logger::info("设置面板动作已接收（待 F3 接入）: 导入配置备份");
                }
                SettingsEffect::RequestRestorePreImportBackup => {
                    logger::info("设置面板动作已接收（待 F3 接入）: 恢复导入前备份");
                }
                SettingsEffect::RequestToggleAutostart(enable) => {
                    logger::info(&format!(
                        "设置面板动作已接收（待 F3 接入）: 切换开机自启 ({enable})"
                    ));
                }
            }
        }
    }
}
