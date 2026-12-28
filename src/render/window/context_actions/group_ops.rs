use crate::core::folder_reader;
use crate::core::i18n;
use crate::core::logger;
use crate::core::model::FolderKind;
use crate::render::window::WindowHost;

impl WindowHost {
    pub(in crate::render::window) fn commit_folder_rename(&mut self) {
        let Some((fid, new_name)) = self.app.take_rename_submission() else {
            return;
        };
        let mut cfg = self.saved_config_for_mutation();
        if let Some(new_id) = cfg.rename_folder_by_id(&fid, &new_name) {
            let is_group = self
                .app
                .snapshot
                .folders
                .iter()
                .any(|f| f.id == fid && f.kind == FolderKind::AppGroup);
            let kind = if is_group { "应用分组" } else { "常用文件夹" };
            // 轻量原位保存：不调用会关闭弹出层/全量重扫的 persist_and_rescan。
            if self.finish_inline_config_save(
                cfg,
                if is_group { "分组重命名" } else { "文件夹重命名" },
            ) {
                logger::info(&format!("重命名{kind} (id={fid} -> {new_id}): {new_name}"));
                let new_name_ref = new_name.clone();
                if let Some(spec) = self.app.snapshot.folders.iter_mut().find(|f| f.id == fid) {
                    spec.id = new_id.clone();
                    spec.name = new_name;
                }
                if self.app.open_folder_id.as_deref() == Some(fid.as_str()) {
                    self.app.open_folder_id = Some(new_id);
                    if !is_group {
                        self.app.popover_nav.rename_root(&new_name_ref);
                    }
                }
                self.app.rebuild_layout();
                let t = i18n::texts(self.app.ui_lang);
                self.show_toast(if is_group {
                    t.toast_group_renamed
                } else {
                    t.toast_folder_renamed
                });
            }
        } else {
            self.show_toast(i18n::texts(self.app.ui_lang).toast_group_exists);
        }
        self.exit_interactive_focus(true);
        self.dirty = true;
        self.request_frame();
    }

    pub(super) fn toggle_app_group_membership(&mut self, group_id: &str, app_name: &str) {
        let mut cfg = self.saved_config_for_mutation();
        let Some(added) = cfg.toggle_app_in_group_by_id(group_id, app_name) else {
            return;
        };
        if !self.finish_inline_config_save(cfg, "更新应用分组") {
            return;
        }
        logger::info(&format!(
            "更新虚拟应用分组成员 (id={group_id}): {app_name} -> added={added}"
        ));
        if let Some(spec) = self
            .app
            .snapshot
            .folders
            .iter_mut()
            .find(|f| f.id == group_id && f.kind == FolderKind::AppGroup)
        {
            if added {
                spec.app_names.push(app_name.to_string());
            } else {
                spec.app_names
                    .retain(|n| !n.trim().eq_ignore_ascii_case(app_name.trim()));
            }
        }
        self.refresh_open_app_group_popover(group_id);
        let t = i18n::texts(self.app.ui_lang);
        self.show_toast(if added {
            t.toast_added_to_group
        } else {
            t.toast_removed_from_group
        });
    }

    pub(super) fn remove_from_current_group(&mut self, group_id: &str, app_name: &str) {
        let mut cfg = self.saved_config_for_mutation();
        if !cfg.remove_app_from_group_by_id(group_id, app_name) {
            return;
        }
        if !self.finish_inline_config_save(cfg, "移出应用分组") {
            return;
        }
        logger::info(&format!(
            "从当前虚拟应用分组移除成员 (id={group_id}): {app_name}"
        ));
        if let Some(spec) = self
            .app
            .snapshot
            .folders
            .iter_mut()
            .find(|f| f.id == group_id && f.kind == FolderKind::AppGroup)
        {
            spec.app_names
                .retain(|n| !n.trim().eq_ignore_ascii_case(app_name.trim()));
        }
        self.refresh_open_app_group_popover(group_id);
        self.show_toast(i18n::texts(self.app.ui_lang).toast_removed_from_group);
    }

    fn refresh_open_app_group_popover(&mut self, group_id: &str) {
        if self.app.open_folder_id.as_deref() != Some(group_id) {
            return;
        }
        if let Some(spec) = self.app.open_folder_spec().cloned() {
            self.app.popover_items =
                folder_reader::resolve_app_group_items(&spec, &self.app.snapshot);
            self.app.rebuild_layout();
        }
    }
}
