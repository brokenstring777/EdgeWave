//! 应用搜索别名编辑闭环：打开顶部原生输入框、回车提交保存并刷新索引。

use super::WindowHost;
use crate::core::i18n;
use crate::core::logger;

impl WindowHost {
    pub(super) fn open_alias_editor_for(&mut self, app_name: &str) {
        let aliases = self
            .app
            .find_app_by_name(app_name)
            .map(|app| app.aliases.clone())
            .unwrap_or_else(|| self.saved_config_for_mutation().app_aliases(app_name));
        self.app
            .enter_app_alias_editor(app_name.to_string(), &aliases);
        self.enter_interactive_focus();
        self.dirty = false;
        self.render();
        self.request_frame();
    }

    pub(super) fn commit_app_aliases(&mut self) {
        let Some((app_name, aliases)) = self.app.take_alias_submission() else {
            return;
        };
        let cleared = aliases.is_empty();
        let mut cfg = self.saved_config_for_mutation();
        if cleared {
            cfg.clear_app_aliases(&app_name);
        } else {
            cfg.set_app_aliases(&app_name, &aliases);
        }
        if self.persist_and_rescan(cfg) {
            logger::info(&format!(
                "更新应用搜索别名: {app_name} -> {} 条",
                aliases.len()
            ));
            let t = i18n::texts(self.app.ui_lang);
            self.show_toast(if cleared {
                t.toast_aliases_cleared
            } else {
                t.toast_aliases_updated
            });
        }
        self.exit_interactive_focus(true);
        if let Some(win) = self.settings_window.as_ref().filter(|w| w.is_open()) {
            win.focus();
        }
        self.dirty = true;
        self.request_frame();
    }
}
