//! 单项图标修复的宿主闭环：自选图标、恢复默认图标、重新提取图标与缓存失效。

use super::WindowHost;
use crate::core::config;
use crate::core::i18n;
use crate::core::logger;
use crate::platform::{icon_cache, shell_menu};

impl WindowHost {
    fn invalidate_icon_artifacts(
        &mut self,
        old_icon_path: Option<&str>,
        sources: &[String],
    ) {
        self.bump_scan_generation();
        if let Some(path) = old_icon_path {
            self.pending_bitmap_invalidations.insert(path.to_string());
        }
        for source in sources {
            icon_cache::invalidate_icon_cache_for_source(source);
            for cached in icon_cache::cached_icon_paths_for_source(source) {
                self.pending_bitmap_invalidations.insert(cached);
            }
        }
    }

    pub(super) fn choose_custom_icon_for_app(&mut self, app_name: &str, target: &str) {
        let old_icon_path = self.app.app_icon_path_for(app_name, target);
        let old_custom = self.saved_config_for_mutation().app_custom_icon(app_name);
        self.watcher.set_pause_auto_hide(true);
        let picked = shell_menu::pick_custom_icon_file(self.hwnd, self.app.ui_lang);
        self.watcher.set_pause_auto_hide(false);
        let Some(picked_path) = picked else {
            self.dirty = true;
            self.request_frame();
            return;
        };
        let Some(expanded) = config::validate_custom_icon_path(&picked_path) else {
            logger::warn(&format!(
                "自选图标路径无效，已忽略 (icon={}): 仅支持 .png / .ico / .exe",
                logger::redact_path(&picked_path)
            ));
            return;
        };
        let mut cfg = self.saved_config_for_mutation();
        if !cfg.set_app_custom_icon(app_name, &picked_path) {
            return;
        }
        let mut sources = vec![target.to_string(), expanded.clone()];
        if let Some(old) = old_custom {
            sources.push(config::expand_custom_icon_path(&old));
        }
        self.invalidate_icon_artifacts(old_icon_path.as_deref(), &sources);
        if self.persist_and_rescan(cfg) {
            logger::info(&format!(
                "已设置自选图标: {app_name} -> {}",
                logger::redact_path(&expanded)
            ));
            self.show_toast(i18n::texts(self.app.ui_lang).toast_custom_icon_updated);
        }
        self.dirty = true;
        self.request_frame();
    }

    pub(super) fn restore_default_icon_for_app(&mut self, app_name: &str, target: &str) {
        let old_icon_path = self.app.app_icon_path_for(app_name, target);
        let old_custom = self.saved_config_for_mutation().app_custom_icon(app_name);
        let mut cfg = self.saved_config_for_mutation();
        cfg.clear_app_custom_icon(app_name);
        let mut sources = vec![target.to_string()];
        if let Some(old) = old_custom {
            sources.push(config::expand_custom_icon_path(&old));
        }
        self.invalidate_icon_artifacts(old_icon_path.as_deref(), &sources);
        if self.persist_and_rescan(cfg) {
            logger::info(&format!("已恢复默认图标（清理自选图标与旧缓存）: {app_name}"));
            self.show_toast(i18n::texts(self.app.ui_lang).toast_custom_icon_restored);
        }
        self.dirty = true;
        self.request_frame();
    }

    pub(super) fn reextract_icon_for_app(&mut self, app_name: &str, target: &str) {
        let old_icon_path = self.app.app_icon_path_for(app_name, target);
        let mut sources = vec![target.to_string()];
        if let Some(custom) = self.saved_config_for_mutation().app_custom_icon(app_name) {
            sources.push(config::expand_custom_icon_path(&custom));
        }
        self.invalidate_icon_artifacts(old_icon_path.as_deref(), &sources);
        logger::info(&format!("已清理目标图标单项缓存并触发重新提取: {app_name}"));
        let cfg = self.app.config.clone();
        self.enqueue_scan_apps(cfg);
        self.show_toast(i18n::texts(self.app.ui_lang).toast_icon_reextracted);
        self.dirty = true;
        self.request_frame();
    }
}
