//! 自定义快捷方式 2.0 编辑闭环（启动参数、工作目录）与真实目录弹出层原地排序切换。

use super::WindowHost;
use crate::core::config;
use crate::core::context_menu::{ContextMenuAction, ContextMenuTarget};
use crate::core::i18n;
use crate::core::logger;
use crate::core::model::{FolderKind, FolderSort};
use crate::platform::shell_menu;

impl WindowHost {
    /// 分发应用右键菜单中的自定义项、别名、图标与隐藏动作（为 `context_actions.rs` 减负）。
    pub(super) fn execute_app_customization_action(
        &mut self,
        target: &ContextMenuTarget,
        action: ContextMenuAction,
        app_id: Option<&str>,
    ) {
        let ContextMenuTarget::App { name, target, .. } = target else {
            return;
        };
        match action {
            ContextMenuAction::EditAppAliases => self.open_alias_editor_for(name),
            ContextMenuAction::EditCustomArgs => {
                self.open_custom_args_editor_for_target(app_id, name, target);
            }
            ContextMenuAction::SetCustomWorkingDir => {
                self.pick_custom_working_dir_for_target(app_id, name, target);
            }
            ContextMenuAction::ClearCustomWorkingDir => {
                self.clear_custom_working_dir_for_target(app_id, name, target);
            }
            ContextMenuAction::ChooseCustomIcon => self.choose_custom_icon_for_app(name, target),
            ContextMenuAction::RestoreDefaultIcon => self.restore_default_icon_for_app(name, target),
            ContextMenuAction::ReextractIcon => self.reextract_icon_for_app(name, target),
            ContextMenuAction::RemoveCustom => {
                self.remove_custom_shortcut_for_target(app_id, name, target);
            }
            ContextMenuAction::HideApp => {
                let mut cfg = self.saved_config_for_mutation();
                if cfg.hide_app(name) {
                    logger::info(&format!("已从 EdgeWave 隐藏应用: {name}"));
                    self.persist_and_rescan(cfg);
                    self.show_toast(i18n::texts(self.app.ui_lang).toast_app_hidden);
                }
            }
            _ => {}
        }
    }

    /// 按 `custom_apps` 索引打开顶部启动参数编辑器（读取已保存配置以保护设置预览基线）。
    pub(super) fn open_custom_args_editor_by_index(&mut self, idx: usize) {
        let saved = self.saved_config_for_mutation();
        let Some(entry) = saved.custom_apps.get(idx) else {
            return;
        };
        if entry.is_uwp_path() {
            return;
        }
        let app_name = config::custom_app_display_name(entry);
        let current_args = entry.trimmed_args().map(str::to_string);
        self.app
            .enter_custom_args_editor(idx, app_name, current_args.as_deref());
        self.enter_interactive_focus();
        self.dirty = false;
        self.render();
        self.request_frame();
    }

    /// 按右键菜单目标定位自定义快捷方式并打开启动参数编辑器。
    pub(super) fn open_custom_args_editor_for_target(
        &mut self,
        app_id: Option<&str>,
        name: &str,
        target: &str,
    ) {
        let saved = self.saved_config_for_mutation();
        let Some(idx) = saved.find_custom_app_index_for_entry(app_id.unwrap_or(""), name, target)
        else {
            return;
        };
        self.open_custom_args_editor_by_index(idx);
    }

    /// 提交自定义快捷方式启动参数（脱敏日志不含参数原文，落盘并重扫，同步设置窗口并退出输入焦点）。
    pub(super) fn commit_custom_args(&mut self) {
        let Some((idx, app_name, raw_args)) = self.app.take_custom_args_submission() else {
            return;
        };
        let cleared = raw_args.trim().is_empty();
        let mut cfg = self.saved_config_for_mutation();
        if cfg.set_custom_app_args_at(idx, &raw_args) {
            logger::info(&format!(
                "更新自定义快捷方式启动参数: {app_name} (index={idx}, cleared={cleared})"
            ));
            self.persist_and_rescan(cfg);
            let t = i18n::texts(self.app.ui_lang);
            self.show_toast(if cleared {
                t.toast_custom_args_cleared
            } else {
                t.toast_custom_args_updated
            });
        }
        self.exit_interactive_focus(true);
        self.dirty = true;
        self.request_frame();
    }

    /// 按 `custom_apps` 索引弹出系统目录选择器设置工作目录。
    pub(super) fn pick_custom_working_dir_by_index(&mut self, idx: usize) {
        let app_name = {
            let saved = self.saved_config_for_mutation();
            let Some(entry) = saved.custom_apps.get(idx) else {
                return;
            };
            if entry.is_uwp_path() {
                return;
            }
            config::custom_app_display_name(entry)
        };
        self.watcher.set_pause_auto_hide(true);
        let picked = shell_menu::pick_folder(self.hwnd, self.app.ui_lang);
        self.watcher.set_pause_auto_hide(false);
        if let Some((_, dir_path)) = picked {
            let mut cfg = self.saved_config_for_mutation();
            if cfg.set_custom_app_working_dir_at(idx, Some(&dir_path)) {
                logger::info(&format!(
                    "更新自定义快捷方式工作目录: {app_name} (index={idx}) -> {}",
                    logger::redact_path(&dir_path)
                ));
                self.persist_and_rescan(cfg);
                self.show_toast(i18n::texts(self.app.ui_lang).toast_working_dir_updated);
            }
        }
        self.dirty = true;
        self.request_frame();
    }

    /// 按右键菜单目标选择自定义快捷方式工作目录。
    pub(super) fn pick_custom_working_dir_for_target(
        &mut self,
        app_id: Option<&str>,
        name: &str,
        target: &str,
    ) {
        let saved = self.saved_config_for_mutation();
        let Some(idx) = saved.find_custom_app_index_for_entry(app_id.unwrap_or(""), name, target)
        else {
            return;
        };
        self.pick_custom_working_dir_by_index(idx);
    }

    /// 按右键菜单目标清除自定义快捷方式工作目录。
    pub(super) fn clear_custom_working_dir_for_target(
        &mut self,
        app_id: Option<&str>,
        name: &str,
        target: &str,
    ) {
        let mut cfg = self.saved_config_for_mutation();
        let Some(idx) = cfg.find_custom_app_index_for_entry(app_id.unwrap_or(""), name, target)
        else {
            return;
        };
        if cfg.set_custom_app_working_dir_at(idx, None) {
            logger::info(&format!("清除自定义快捷方式工作目录: {name} (index={idx})"));
            self.persist_and_rescan(cfg);
            self.show_toast(i18n::texts(self.app.ui_lang).toast_working_dir_cleared);
        }
        self.dirty = true;
        self.request_frame();
    }

    /// 移除右键目标对应的自定义快捷方式（优先精确按 `app_id` 移除单条 Profile）。
    pub(super) fn remove_custom_shortcut_for_target(
        &mut self,
        app_id: Option<&str>,
        name: &str,
        target: &str,
    ) {
        let mut cfg = self.saved_config_for_mutation();
        let removed = if let Some(idx) =
            cfg.find_custom_app_index_for_entry(app_id.unwrap_or(""), name, target)
        {
            cfg.remove_custom_app_at(idx).is_some()
        } else {
            cfg.remove_custom_app(target, name)
        };
        if removed {
            logger::info(&format!("移除自定义快捷方式: {name}"));
            self.persist_and_rescan(cfg);
            self.show_toast(i18n::texts(self.app.ui_lang).toast_custom_removed);
        }
    }

    /// 原位切换当前打开的真实目录弹出层排序方式，保留子目录导航栈不退回根目录。
    pub(super) fn toggle_active_popover_sort(&mut self) {
        let Some(folder_id) = self.app.open_folder_id.clone() else {
            return;
        };
        if !self
            .app
            .open_folder_spec()
            .is_some_and(|f| f.kind == FolderKind::Directory)
        {
            return;
        }
        self.toggle_folder_sort_in_place(&folder_id);
    }

    /// 原位切换指定真实目录的排序方式并落盘同步：不调用会关闭弹出层的 `apply_config` 路径。
    pub(super) fn toggle_folder_sort_in_place(&mut self, folder_id: &str) {
        let was_open = self.app.open_folder_id.as_deref() == Some(folder_id);
        let saved_nav = self.app.popover_nav.clone();
        let had_preview = self.settings_preview_baseline.is_some();

        let mut cfg = self.saved_config_for_mutation();
        let Some(next_sort) = cfg.toggle_folder_sort_by_id(folder_id) else {
            return;
        };
        logger::info(&format!(
            "切换常用文件夹排序 (id={folder_id}) -> {next_sort:?}"
        ));
        self.finish_inline_config_save(cfg, "目录排序");

        if had_preview && was_open {
            // 若此前处于设置预览态，finish_inline_config_save 收敛时会关闭弹出层，
            // 此处原位恢复 open_folder_id 与导航栈，确保不退回根目录。
            self.app.open_folder_id = Some(folder_id.to_string());
            self.app.popover_nav = saved_nav;
            self.app.popover_anim.interrupt_or_open(true, true);
        }
        if let Some(spec) = self
            .app
            .snapshot
            .folders
            .iter_mut()
            .find(|f| f.id == folder_id)
        {
            spec.sort_by = next_sort;
        }
        if was_open {
            self.app.snap_popover_scroll(0.0);
            self.reload_current_popover();
            if had_preview {
                self.sync_panel_geometry(false, None);
            }
        }
        let t = i18n::texts(self.app.ui_lang);
        self.show_toast(match next_sort {
            FolderSort::Name => t.toast_sorted_by_name,
            FolderSort::Modified => t.toast_sorted_by_modified,
        });
    }
}
