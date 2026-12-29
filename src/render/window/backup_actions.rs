//! 宿主层配置备份、导入预览/事务回滚、留底恢复与失效路径重定位闭环。

use super::WindowHost;
use crate::core::config::{self, AppConfig};
use crate::core::config_backup::{
    self, BackupImportPreview, MissingPathItem, MissingPathKind,
};
use crate::core::logger;
use crate::platform::app_scanner;
use crate::platform::backup_dialogs;
use crate::platform::edge_watcher::{EdgeWatcherHandle, WatcherShared};
use crate::platform::icon_cache;
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::System::SystemInformation::GetLocalTime;

/// RAII 守卫：在连续 COM 文件对话框与 `MessageBoxW` 模态交互期间维持 `pause_auto_hide = true`，
/// 并在任意返回路径（含取消、错误与早退）对称恢复进入前的原值，不借用 `&mut WindowHost`。
struct AutoHidePauseGuard {
    shared: Arc<Mutex<WatcherShared>>,
    prev: bool,
}

impl AutoHidePauseGuard {
    fn enter(watcher: &EdgeWatcherHandle) -> Self {
        let shared = Arc::clone(&watcher.shared);
        let prev = shared
            .lock()
            .map(|mut g| {
                let old = g.pause_auto_hide;
                g.pause_auto_hide = true;
                old
            })
            .unwrap_or(false);
        Self { shared, prev }
    }
}

impl Drop for AutoHidePauseGuard {
    fn drop(&mut self) {
        if let Ok(mut g) = self.shared.lock() {
            g.pause_auto_hide = self.prev;
        }
    }
}

fn unix_timestamp_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn display_file_name(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

impl WindowHost {
    pub(super) fn queue_icon_cache_invalidations(&mut self, sources: &[String]) {
        self.bump_scan_generation();
        let mut seen = HashSet::new();
        for source in sources {
            let trimmed = source.trim();
            if trimmed.is_empty() || !seen.insert(trimmed.to_ascii_lowercase()) {
                continue;
            }
            icon_cache::invalidate_icon_cache_for_source(trimmed);
            for cached in icon_cache::cached_icon_paths_for_source(trimmed) {
                self.pending_bitmap_invalidations.insert(cached.clone());
            }
        }
    }

    /// 配置被导入/恢复/重定位整体替换后，完整同步运行态，防止状态撕裂。
    fn apply_replaced_config(&mut self, cfg: AppConfig, extra_invalidated_sources: &[String]) {
        self.watcher.note_config_saved();
        let mut invalidated_sources = config_backup::custom_icon_expanded_paths(&self.app.config);
        invalidated_sources.extend(config_backup::custom_icon_expanded_paths(&cfg));
        invalidated_sources.extend(extra_invalidated_sources.iter().cloned());
        self.queue_icon_cache_invalidations(&invalidated_sources);

        logger::set_diagnostic_enabled(cfg.diagnostic_logging);

        let prev_side = self.app.side;
        let prev_power_tier = self.app.power_tier;
        self.app.apply_config(cfg.clone());
        if !self.app.needs_interactive_top_bar() && self.activatable_mode {
            self.exit_interactive_focus(false);
        }
        let next_power_tier = self.app.power_tier;
        self.watcher
            .update_config_and_monitors(cfg.clone(), self.monitors.clone());
        self.sync_global_hotkey();

        if next_power_tier != prev_power_tier {
            self.apply_power_tier_transition(prev_power_tier, next_power_tier);
        }
        // 即使电源档位未变，导入也可能改变了玻璃档位（minimal <-> crystal），必须无条件同步。
        self.sync_watcher_effective_backdrop();

        let target_pal = self.resolve_palette();
        self.transition_palette_to(target_pal, true);
        if self.app.side != prev_side {
            self.reset_wallpaper_theme_transient();
        }
        self.request_wallpaper_sample();
        self.update_wallpaper_poll_timer();
        self.update_live_backdrop_timer();
        self.tray.update_tooltip(self.app.ui_lang);

        if !self.app.config.appearance.desktop_ambient && self.app.is_ambient {
            self.hide_ambient();
        } else if self.app.is_ambient {
            self.refresh_ambient_clock_if_active();
        }
        let allows_capture = self.app.effective_glass_density().allows_backdrop_capture();
        // 侧边切换后必须先丢弃旧侧折射图，否则面板移到另一侧仍会折射旧侧桌面画面。
        if !allows_capture || self.app.side != prev_side {
            if let Some(glass) = &mut self.glass {
                glass.clear_backdrop();
            }
        }
        if self.app.is_visible() {
            // 先同步几何（面板已就位于新侧），再按新侧重抓折射背景。
            self.sync_panel_geometry(false, None);
            if allows_capture {
                self.refresh_backdrop_if_visible();
            } else {
                self.dirty = true;
                self.request_frame();
            }
        }

        self.sync_settings_from_live_config();
        self.enqueue_scan_apps(cfg);
    }

    pub(super) fn export_config_backup(&mut self) {
        let _pause = AutoHidePauseGuard::enter(&self.watcher);
        let lang = self.app.ui_lang;
        let title = config_backup::backup_dialog_title(lang);
        // SAFETY: GetLocalTime 为只读系统时间查询。
        let st = unsafe { GetLocalTime() };
        let default_name = config_backup::default_export_filename(st.wYear, st.wMonth, st.wDay);

        let Some(dst) = backup_dialogs::pick_export_backup_file(self.hwnd, &default_name, lang)
        else {
            return;
        };

        let dst_path = Path::new(&dst);
        let shown = logger::redact_path(&dst);
        let stamp = unix_timestamp_secs();
        let saved_cfg = self.saved_config_for_mutation();
        let result = config_backup::serialize_backup(&saved_cfg, env!("CARGO_PKG_VERSION"), stamp)
            .and_then(|body| config_backup::write_backup_file_atomic(dst_path, &body));

        match result {
            Ok(()) => {
                logger::info(&format!("已导出配置备份至 {shown}（不含最近启动历史）"));
                let body = config_backup::format_export_success(lang, &display_file_name(dst_path));
                backup_dialogs::show_info_dialog(self.hwnd, title, &body);
            }
            Err(err) => {
                logger::error(&format!("导出配置备份失败 ({shown}): {err}"));
                let body = config_backup::format_export_failed(lang, &err);
                backup_dialogs::show_warning_dialog(self.hwnd, title, &body);
            }
        }
    }

    pub(super) fn import_config_backup(&mut self) {
        let _pause = AutoHidePauseGuard::enter(&self.watcher);
        let lang = self.app.ui_lang;
        let title = config_backup::backup_dialog_title(lang);

        let Some(src) = backup_dialogs::pick_import_backup_file(self.hwnd, lang) else {
            return;
        };
        let src_shown = logger::redact_path(&src);
        let raw = match fs::read_to_string(&src) {
            Ok(content) => content,
            Err(err) => {
                let err_text = err.to_string();
                logger::warn(&format!("读取待导入配置备份失败 ({src_shown}): {err_text}"));
                let body = config_backup::format_read_backup_failed(lang, &err_text);
                backup_dialogs::show_warning_dialog(self.hwnd, title, &body);
                return;
            }
        };

        let (envelope, unknown_keys) = match config_backup::parse_backup_detailed(&raw) {
            Ok(parsed) => parsed,
            Err(err) => {
                let err_zh = config_backup::format_parse_error(crate::core::i18n::UiLang::ZhCn, &err);
                logger::warn(&format!("拒绝导入无效配置备份 ({src_shown}): {err_zh}"));
                let body = config_backup::format_parse_error(lang, &err);
                backup_dialogs::show_warning_dialog(self.hwnd, title, &body);
                return;
            }
        };

        let base_cfg = self.saved_config_for_mutation();
        let missing_paths = config_backup::find_missing_paths_with_folder_resolver(
            &envelope.config,
            |p| p.exists(),
            |p| p.is_dir(),
            app_scanner::resolve_known_folder_placeholder,
        );
        let preview = BackupImportPreview::build(
            &base_cfg,
            &envelope,
            unknown_keys,
            missing_paths.clone(),
        );
        let preview_body = config_backup::format_import_preview(lang, &preview);
        if !backup_dialogs::confirm_yes_no(self.hwnd, title, &preview_body) {
            logger::info("用户取消了配置备份导入预览");
            return;
        }

        let live_path = config::config_path();
        let backup_dir = config_backup::pre_import_backup_dir();
        let stamp = unix_timestamp_secs();
        let save_guard = self.watcher.begin_self_config_save();
        let receipt = match config_backup::import_config_transactional(
            &live_path,
            &backup_dir,
            &envelope.config,
            stamp,
        ) {
            Ok(r) => {
                drop(save_guard);
                r
            }
            Err(err) => {
                drop(save_guard);
                logger::error(&format!("事务性导入配置备份失败 ({src_shown}): {err}"));
                let body = config_backup::format_import_failed(lang, &err);
                backup_dialogs::show_warning_dialog(self.hwnd, title, &body);
                return;
            }
        };

        if let Some(bak) = &receipt.pre_import_backup {
            logger::info(&format!(
                "已创建导入前留底备份: {}",
                logger::redact_path(&bak.to_string_lossy())
            ));
        }
        if !preview.unknown_config_keys.is_empty() {
            logger::warn(&format!(
                "导入配置备份含未知键（已忽略）: {}",
                preview.unknown_config_keys.join(", ")
            ));
        }

        self.apply_replaced_config(envelope.config, &[]);
        // 导入可能切换了界面语言，紧随其后的结果框与失效路径报告须立即使用新语言。
        let lang = self.app.ui_lang;
        let title = config_backup::backup_dialog_title(lang);
        logger::info(&format!(
            "已事务性导入配置备份: {src_shown}（失效路径 {} 项，未删除任何条目）",
            missing_paths.len()
        ));

        if missing_paths.is_empty() {
            let body = config_backup::format_import_success_no_missing(lang);
            backup_dialogs::show_info_dialog(self.hwnd, title, &body);
            return;
        }

        let report_body = config_backup::format_missing_paths_report(lang, &missing_paths, true);
        if backup_dialogs::confirm_yes_no(self.hwnd, title, &report_body) {
            self.run_relocate_missing_paths_loop(&missing_paths);
        }
    }

    pub(super) fn restore_pre_import_backup(&mut self) {
        let _pause = AutoHidePauseGuard::enter(&self.watcher);
        let lang = self.app.ui_lang;
        let title = config_backup::backup_dialog_title(lang);
        let backup_dir = config_backup::pre_import_backup_dir();

        let Some(backup_file) = config_backup::latest_pre_import_backup(&backup_dir) else {
            let body = config_backup::format_restore_missing(lang);
            backup_dialogs::show_info_dialog(self.hwnd, title, &body);
            return;
        };

        let confirm_body =
            config_backup::format_restore_confirm(lang, &display_file_name(&backup_file));
        if !backup_dialogs::confirm_yes_no(self.hwnd, title, &confirm_body) {
            return;
        }

        let bak_shown = logger::redact_path(&backup_file.to_string_lossy());
        let save_guard = self.watcher.begin_self_config_save();
        let restore_res =
            config_backup::restore_from_pre_import_backup(&config::config_path(), &backup_file);
        drop(save_guard);
        match restore_res {
            Ok(restored_cfg) => {
                self.apply_replaced_config(restored_cfg, &[]);
                // 恢复可能切换了界面语言，结果框须立即使用新语言。
                let lang = self.app.ui_lang;
                let title = config_backup::backup_dialog_title(lang);
                logger::info(&format!("已恢复导入前留底备份: {bak_shown}"));
                let body = config_backup::format_restore_success(lang);
                backup_dialogs::show_info_dialog(self.hwnd, title, &body);
            }
            Err(err) => {
                logger::error(&format!("恢复导入前留底备份失败 ({bak_shown}): {err}"));
                let body = config_backup::format_restore_failed(lang, &err);
                backup_dialogs::show_warning_dialog(self.hwnd, title, &body);
            }
        }
    }

    pub(super) fn check_and_relocate_missing_paths(&mut self) -> bool {
        let _pause = AutoHidePauseGuard::enter(&self.watcher);
        let lang = self.app.ui_lang;
        let title = config_backup::backup_dialog_title(lang);

        let base_cfg = self.saved_config_for_mutation();
        let missing = config_backup::find_missing_paths_with_folder_resolver(
            &base_cfg,
            |p| p.exists(),
            |p| p.is_dir(),
            app_scanner::resolve_known_folder_placeholder,
        );
        if missing.is_empty() {
            let body = config_backup::format_all_paths_valid(lang);
            backup_dialogs::show_info_dialog(self.hwnd, title, &body);
            return false;
        }

        let report_body = config_backup::format_missing_paths_report(lang, &missing, false);
        if backup_dialogs::confirm_yes_no(self.hwnd, title, &report_body) {
            return self.run_relocate_missing_paths_loop(&missing);
        }
        false
    }

    fn run_relocate_missing_paths_loop(&mut self, missing: &[MissingPathItem]) -> bool {
        let lang = self.app.ui_lang;
        let title = config_backup::backup_dialog_title(lang);
        let mut next_cfg = self.saved_config_for_mutation();
        let mut fixed_count = 0usize;
        let mut kept_count = 0usize;
        let mut invalidated_sources = Vec::new();

        for item in missing {
            let picked = match &item.kind {
                MissingPathKind::CustomApp { name, .. } => {
                    let dialog_title = config_backup::relocate_app_dialog_title(lang, name);
                    backup_dialogs::pick_relocate_app_file(self.hwnd, &dialog_title, lang)
                }
                MissingPathKind::DirectoryFolder { name, .. } => {
                    let dialog_title = config_backup::relocate_folder_dialog_title(lang, name);
                    backup_dialogs::pick_relocate_folder(self.hwnd, &dialog_title, lang)
                }
                MissingPathKind::CustomIcon { app_name } => {
                    let dialog_title = config_backup::relocate_icon_dialog_title(lang, app_name);
                    backup_dialogs::pick_relocate_icon_file(self.hwnd, &dialog_title, lang)
                }
            };

            let Some(new_path) = picked else {
                kept_count += 1;
                continue;
            };

            if config_backup::apply_relocated_path(&mut next_cfg, item, &new_path) {
                fixed_count += 1;
                if matches!(
                    item.kind,
                    MissingPathKind::CustomApp { .. } | MissingPathKind::CustomIcon { .. }
                ) {
                    invalidated_sources.push(item.expanded_path.clone());
                    invalidated_sources.push(config::expand_env_vars(&new_path));
                }
            } else {
                kept_count += 1;
                logger::warn(&format!(
                    "重定位路径无效，已保留原条目 ({})",
                    logger::redact_path(&new_path)
                ));
            }
        }

        if fixed_count > 0 {
            let save_guard = self.watcher.begin_self_config_save();
            let save_res = config::save_config(&next_cfg);
            drop(save_guard);
            if let Err(err) = save_res {
                logger::error(&format!("保存重定位后的配置失败: {err}"));
                let body = config_backup::format_relocate_save_failed(lang, &err);
                backup_dialogs::show_warning_dialog(self.hwnd, title, &body);
                return false;
            }
            self.apply_replaced_config(next_cfg, &invalidated_sources);
        }

        logger::info(&format!(
            "失效路径重定位完成: 已修复 {fixed_count} 项，保留未修复 {kept_count} 项"
        ));
        let summary = config_backup::format_relocate_result(lang, fixed_count, kept_count);
        backup_dialogs::show_info_dialog(self.hwnd, title, &summary);
        fixed_count > 0
    }
}
