//! 虚拟应用分组（`app_group`）创建后自动进入及「快速勾选组建模式」的宿主动作封装。

use super::WindowHost;
use crate::core::i18n;
use crate::core::logger;
use crate::core::model::{FolderKind, FolderSort, FolderSpec};

impl WindowHost {
    pub(super) fn commit_create_app_group(&mut self) {
        let Some((group_name, initial_app)) = self.app.take_create_app_group_submission() else {
            return;
        };
        let mut cfg = self.saved_config_for_mutation();
        if let Some(new_id) = cfg.add_app_group(group_name.clone(), initial_app.as_deref()) {
            if !self.finish_inline_config_save(cfg, "新建应用分组") {
                self.exit_interactive_focus(true);
                self.dirty = true;
                self.request_frame();
                return;
            }
            logger::info(&format!(
                "新建虚拟应用分组 (id={new_id}): {group_name}, initial_app={:?}",
                initial_app
            ));
            let mut app_names = Vec::new();
            if let Some(app) = initial_app.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                app_names.push(app.to_string());
            }
            self.app.snapshot.folders.push(FolderSpec {
                id: new_id.clone(),
                name: group_name.clone(),
                kind: FolderKind::AppGroup,
                path: None,
                app_names,
                max_items: 15,
                sort_by: FolderSort::Modified,
            });
            // 新建成功后直接进入该分组的快速勾选模式（保留交互焦点与 IME）。
            let prev_width = self.app.desired_panel_width_dip();
            self.app.enter_group_picker(new_id, group_name);
            self.enter_interactive_focus();
            self.sync_panel_geometry(false, None);
            self.maybe_refresh_backdrop_on_panel_expand(prev_width);
            self.dirty = false;
            self.render();
            self.request_frame();
            return;
        }
        self.show_toast(i18n::texts(self.app.ui_lang).toast_group_exists);
        self.exit_interactive_focus(true);
        self.dirty = true;
        self.request_frame();
    }

    pub(super) fn open_app_group_manage(&mut self, group_id: &str) {
        let Some(spec) = self
            .app
            .snapshot
            .folders
            .iter()
            .find(|f| f.id == group_id && f.kind == FolderKind::AppGroup)
            .cloned()
        else {
            return;
        };
        logger::info(&format!(
            "进入虚拟应用分组快速勾选模式 (id={}): {}",
            spec.id, spec.name
        ));
        let prev_width = self.app.desired_panel_width_dip();
        self.app.enter_group_picker(spec.id, spec.name);
        self.enter_interactive_focus();
        self.sync_panel_geometry(false, None);
        self.maybe_refresh_backdrop_on_panel_expand(prev_width);
        self.dirty = false;
        self.render();
        self.request_frame();
    }

    pub(super) fn toggle_group_picker_app(&mut self, app_name: &str) {
        let Some(group_id) = self.app.active_group_picker_id().map(str::to_string) else {
            return;
        };
        let mut cfg = self.saved_config_for_mutation();
        let Some(added) = cfg.toggle_app_in_group_by_id(&group_id, app_name) else {
            return;
        };
        // 原位轻量保存：不退出勾选模式、不收起面板、不重扫全盘。
        if !self.finish_inline_config_save(cfg, "更新应用分组") {
            return;
        }
        logger::info(&format!(
            "快速勾选更新虚拟分组成员 (id={group_id}): {app_name} -> added={added}"
        ));
        self.app
            .apply_group_member_toggle(&group_id, app_name, added);
        self.dirty = true;
        self.request_frame();
    }

    pub(super) fn exit_group_picker(&mut self, restore_focus: bool) {
        let updated_count = self.app.exit_group_picker();
        self.exit_interactive_focus(restore_focus);
        self.sync_panel_geometry(false, None);
        if let Some(count) = updated_count {
            let msg = self.app.ui_lang.toast_group_updated(count);
            self.show_toast(&msg);
        }
        self.dirty = true;
        self.request_frame();
    }
}
