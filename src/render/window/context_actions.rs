//! 面板自绘右键菜单动作分发，以及文件夹重命名 / 应用分组（`app_group`）原位轻量管理。

use super::WindowHost;
use crate::core::config;
use crate::core::context_menu::{ContextMenuAction, ContextMenuTarget};
use crate::core::folder_reader;
use crate::core::i18n;
use crate::core::logger;
use crate::core::model::{FolderKind, FolderSort, WorkerTask};
use crate::platform::{app_scanner, launcher, shell_menu};

impl WindowHost {
    pub(super) fn execute_context_menu_action(
        &mut self,
        target: ContextMenuTarget,
        action: ContextMenuAction,
    ) {
        self.watcher
            .set_pause_leave_timer(self.app.needs_interactive_top_bar());
        let cooldown = self.app.config.edge.cooldown_after_launch_ms;

        match action {
            ContextMenuAction::Open => {
                if let Some(path) = target.file_path() {
                    self.launch_and_record(path, false);
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::OpenNewInstance => {
                if let Some(path) = target.file_path() {
                    self.launch_and_record_ex(path, false, true);
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::RunAsAdmin => {
                if let Some(path) = target.file_path() {
                    self.launch_and_record(path, true);
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::OpenFolder => {
                if let Some(path) = target.file_path() {
                    let _ = launcher::open_folder(path);
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::RevealInExplorer => {
                if let Some(path) = target.file_path() {
                    let _ = launcher::reveal_in_explorer(path);
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::CopyPath => {
                if let Some(path) = target.file_path() {
                    if let Err(err) = launcher::copy_to_clipboard(self.hwnd, path) {
                        logger::warn(&err);
                    } else {
                        logger::info(&format!(
                            "已复制路径到剪贴板: {}",
                            logger::redact_path(path)
                        ));
                        self.show_toast(i18n::texts(self.app.ui_lang).toast_path_copied);
                    }
                }
                self.dirty = true;
                self.request_frame();
            }
            ContextMenuAction::ToggleFavorite => match target {
                ContextMenuTarget::App { name, .. } => {
                    let mut cfg = self.saved_config_for_mutation();
                    let pinned = cfg.toggle_favorite(&name);
                    logger::info(&format!("切换 ★ 常用: {name} -> {pinned}"));
                    self.persist_and_rescan(cfg);
                    let t = i18n::texts(self.app.ui_lang);
                    self.show_toast(if pinned {
                        t.toast_pinned_favorite
                    } else {
                        t.toast_unpinned_favorite
                    });
                }
                ContextMenuTarget::PopoverFile {
                    name,
                    path,
                    is_favorite,
                    ..
                } => {
                    let mut cfg = self.saved_config_for_mutation();
                    if is_favorite {
                        cfg.toggle_favorite(&name);
                    } else {
                        cfg.add_custom_app(name, path, true);
                    }
                    self.persist_and_rescan(cfg);
                    let t = i18n::texts(self.app.ui_lang);
                    self.show_toast(if is_favorite {
                        t.toast_unpinned_favorite
                    } else {
                        t.toast_pinned_favorite
                    });
                }
                _ => {}
            },
            ContextMenuAction::MoveFavoriteUp => {
                if let ContextMenuTarget::App { name, .. } = target {
                    let mut cfg = self.saved_config_for_mutation();
                    if cfg.move_favorite_up(&name) {
                        logger::info(&format!("上移 ★ 常用顺序: {name}"));
                        self.persist_and_rescan(cfg);
                    }
                }
            }
            ContextMenuAction::MoveFavoriteDown => {
                if let ContextMenuTarget::App { name, .. } = target {
                    let mut cfg = self.saved_config_for_mutation();
                    if cfg.move_favorite_down(&name) {
                        logger::info(&format!("下移 ★ 常用顺序: {name}"));
                        self.persist_and_rescan(cfg);
                    }
                }
            }
            ContextMenuAction::MoveFavoriteToTop => {
                if let ContextMenuTarget::App { name, .. } = target {
                    let mut cfg = self.saved_config_for_mutation();
                    if cfg.move_favorite_to_top(&name) {
                        logger::info(&format!("置顶 ★ 常用顺序: {name}"));
                        self.persist_and_rescan(cfg);
                        self.show_toast(i18n::texts(self.app.ui_lang).toast_moved_to_top);
                    }
                }
            }
            ContextMenuAction::MoveFavoriteToBottom => {
                if let ContextMenuTarget::App { name, .. } = target {
                    let mut cfg = self.saved_config_for_mutation();
                    if cfg.move_favorite_to_bottom(&name) {
                        logger::info(&format!("置底 ★ 常用顺序: {name}"));
                        self.persist_and_rescan(cfg);
                        self.show_toast(i18n::texts(self.app.ui_lang).toast_moved_to_bottom);
                    }
                }
            }
            ContextMenuAction::ToggleAppGroup(idx) => {
                if let ContextMenuTarget::App {
                    name, app_groups, ..
                } = target
                {
                    if let Some(grp) = app_groups.get(idx) {
                        self.toggle_app_group_membership(&grp.id, &name);
                    }
                }
            }
            ContextMenuAction::CreateAppGroup => {
                let initial_app = match target {
                    ContextMenuTarget::App { name, .. } => Some(name),
                    _ => None,
                };
                self.app.enter_create_app_group(initial_app);
                self.enter_interactive_focus();
                self.dirty = false;
                self.render();
                self.request_frame();
            }
            ContextMenuAction::ManageGroupMembers => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    self.open_app_group_manage(&id);
                }
            }
            ContextMenuAction::RemoveFromCurrentGroup => {
                if let ContextMenuTarget::PopoverFile {
                    name,
                    parent_app_group_id: Some(group_id),
                    ..
                } = target
                {
                    self.remove_from_current_group(&group_id, &name);
                }
            }
            ContextMenuAction::PinSubfolder => {
                if let ContextMenuTarget::PopoverFile { name, path, .. } = target {
                    let mut cfg = self.saved_config_for_mutation();
                    if cfg.add_custom_folder(name.clone(), path.clone()) {
                        logger::info(&format!(
                            "已将子目录固定为常用文件夹: {name} -> {}",
                            logger::redact_path(&path)
                        ));
                        self.persist_and_rescan(cfg);
                        self.show_toast(i18n::texts(self.app.ui_lang).toast_folder_pinned);
                    } else {
                        self.dirty = true;
                        self.request_frame();
                    }
                }
            }
            ContextMenuAction::AddFolder => self.pick_and_add_folder(),
            ContextMenuAction::RenameFolder => {
                if let ContextMenuTarget::Folder { id, name, .. } = target {
                    self.app.enter_folder_rename(id, name);
                    self.enter_interactive_focus();
                    self.dirty = false;
                    self.render();
                    self.request_frame();
                }
            }
            ContextMenuAction::EditAppAliases => {
                if let ContextMenuTarget::App { name, .. } = target {
                    self.open_alias_editor_for(&name);
                }
            }
            ContextMenuAction::ChooseCustomIcon => {
                if let ContextMenuTarget::App { name, target, .. } = target {
                    self.choose_custom_icon_for_app(&name, &target);
                }
            }
            ContextMenuAction::RestoreDefaultIcon => {
                if let ContextMenuTarget::App { name, target, .. } = target {
                    self.restore_default_icon_for_app(&name, &target);
                }
            }
            ContextMenuAction::ReextractIcon => {
                if let ContextMenuTarget::App { name, target, .. } = target {
                    self.reextract_icon_for_app(&name, &target);
                }
            }
            ContextMenuAction::ToggleFolderSort => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    let was_open = self.app.open_folder_id.as_deref() == Some(id.as_str());
                    let mut cfg = self.saved_config_for_mutation();
                    if let Some(next_sort) = cfg.toggle_folder_sort_by_id(&id) {
                        logger::info(&format!("切换常用文件夹排序 (id={id}) -> {next_sort:?}"));
                        self.persist_and_rescan(cfg);
                        if was_open {
                            if let Some(spec) =
                                self.app.snapshot.folders.iter_mut().find(|f| f.id == id)
                            {
                                spec.sort_by = next_sort;
                            }
                            self.open_folder_popover(&id);
                        }
                        let t = i18n::texts(self.app.ui_lang);
                        self.show_toast(match next_sort {
                            FolderSort::Name => t.toast_sorted_by_name,
                            FolderSort::Modified => t.toast_sorted_by_modified,
                        });
                    }
                }
            }
            ContextMenuAction::RemoveFolder => {
                if let ContextMenuTarget::Folder { id, path, .. } = target {
                    let is_group = path.is_none();
                    let mut cfg = self.saved_config_for_mutation();
                    if cfg.remove_folder_by_id(&id) {
                        let kind = if is_group { "应用分组" } else { "常用文件夹" };
                        logger::info(&format!("已从 ★ 移除{kind} (id={id})"));
                        self.persist_and_rescan(cfg);
                        let t = i18n::texts(self.app.ui_lang);
                        self.show_toast(if is_group {
                            t.toast_group_removed
                        } else {
                            t.toast_folder_removed
                        });
                    }
                }
            }
            ContextMenuAction::MoveFolderUp => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    let mut cfg = self.saved_config_for_mutation();
                    if cfg.move_folder_by_id(&id, -1) {
                        self.persist_and_rescan(cfg);
                    }
                }
            }
            ContextMenuAction::MoveFolderDown => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    let mut cfg = self.saved_config_for_mutation();
                    if cfg.move_folder_by_id(&id, 1) {
                        self.persist_and_rescan(cfg);
                    }
                }
            }
            ContextMenuAction::MoveFolderToTop => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    let mut cfg = self.saved_config_for_mutation();
                    if cfg.move_folder_to_top_by_id(&id) {
                        logger::info(&format!("置顶常用文件夹 (id={id})"));
                        self.persist_and_rescan(cfg);
                        self.show_toast(i18n::texts(self.app.ui_lang).toast_moved_to_top);
                    }
                }
            }
            ContextMenuAction::MoveFolderToBottom => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    let mut cfg = self.saved_config_for_mutation();
                    if cfg.move_folder_to_bottom_by_id(&id) {
                        logger::info(&format!("置底常用文件夹 (id={id})"));
                        self.persist_and_rescan(cfg);
                        self.show_toast(i18n::texts(self.app.ui_lang).toast_moved_to_bottom);
                    }
                }
            }
            ContextMenuAction::HideApp => {
                if let ContextMenuTarget::App { name, .. } = target {
                    let mut cfg = self.saved_config_for_mutation();
                    if cfg.hide_app(&name) {
                        logger::info(&format!("已从 EdgeWave 隐藏应用: {name}"));
                        self.persist_and_rescan(cfg);
                        self.show_toast(i18n::texts(self.app.ui_lang).toast_app_hidden);
                    }
                }
            }
            ContextMenuAction::RemoveCustom => {
                if let ContextMenuTarget::App { name, target, .. } = target {
                    let mut cfg = self.saved_config_for_mutation();
                    if cfg.remove_custom_app(&target, &name) {
                        logger::info(&format!("移除自定义快捷方式: {name}"));
                        self.persist_and_rescan(cfg);
                        self.show_toast(i18n::texts(self.app.ui_lang).toast_custom_removed);
                    }
                }
            }
            ContextMenuAction::Properties => {
                if let Some(path) = target.file_path() {
                    self.watcher.set_pause_auto_hide(true);
                    let _ = launcher::open_properties(self.hwnd, path);
                    self.watcher.set_pause_auto_hide(false);
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::MoveToRecycleBin => {
                if let Some(path) = target.file_path() {
                    let path_owned = path.to_string();
                    self.watcher.set_pause_auto_hide(true);
                    let deleted = launcher::move_to_recycle_bin(self.hwnd, &path_owned);
                    self.watcher.set_pause_auto_hide(false);
                    if deleted {
                        if let Some(fid) = self.app.open_folder_id.clone() {
                            self.open_folder_popover(&fid);
                        }
                        let cfg = self.app.config.clone();
                        self.worker.send(WorkerTask::ScanApps(Box::new(cfg)));
                    } else {
                        self.dirty = true;
                        self.request_frame();
                    }
                }
            }
            ContextMenuAction::MoreSystemOptions => {
                self.render();
                if let Some(path) = target.file_path() {
                    self.watcher.set_pause_auto_hide(true);
                    let invoked = shell_menu::show_native_shell_menu(self.hwnd, path);
                    self.watcher.set_pause_auto_hide(false);
                    if invoked {
                        if let Some(fid) = self.app.open_folder_id.clone() {
                            self.open_folder_popover(&fid);
                        }
                        let cfg = self.app.config.clone();
                        self.worker.send(WorkerTask::ScanApps(Box::new(cfg)));
                    }
                }
                self.dirty = true;
                self.request_frame();
            }
            ContextMenuAction::AddShortcutToFavorites => self.pick_and_add_shortcut(true),
            ContextMenuAction::AddShortcutToPanel => self.pick_and_add_shortcut(false),
            ContextMenuAction::Rescan => {
                let cfg = match config::try_load() {
                    Ok(loaded) => {
                        logger::set_diagnostic_enabled(loaded.diagnostic_logging);
                        loaded
                    }
                    Err(err) => {
                        logger::warn(&format!("刷新时读取配置失败，保留当前内存配置: {err}"));
                        self.app.config.clone()
                    }
                };
                self.worker.send(WorkerTask::ScanApps(Box::new(cfg)));
                self.request_wallpaper_sample();
                self.show_toast(i18n::texts(self.app.ui_lang).toast_refreshing);
                self.dirty = true;
                self.request_frame();
            }
            ContextMenuAction::OpenDesktopDir => {
                if let Some(dir) = app_scanner::user_desktop_dir() {
                    let _ = launcher::open_folder(&dir.to_string_lossy());
                    self.hide_panel(cooldown);
                }
            }
            ContextMenuAction::HidePanel => self.hide_panel(0),
        }
    }

    pub(super) fn commit_folder_rename(&mut self) {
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
            logger::info(&format!("重命名{kind} (id={fid} -> {new_id}): {new_name}"));
            // 轻量原位保存：不调用会关闭弹出层/全量重扫的 persist_and_rescan。
            self.finish_inline_config_save(cfg, if is_group { "分组重命名" } else { "文件夹重命名" });
            if let Some(spec) = self.app.snapshot.folders.iter_mut().find(|f| f.id == fid) {
                spec.id = new_id.clone();
                spec.name = new_name;
            }
            if self.app.open_folder_id.as_deref() == Some(fid.as_str()) {
                self.app.open_folder_id = Some(new_id);
            }
            self.app.rebuild_layout();
            let t = i18n::texts(self.app.ui_lang);
            self.show_toast(if is_group {
                t.toast_group_renamed
            } else {
                t.toast_folder_renamed
            });
        } else {
            self.show_toast(i18n::texts(self.app.ui_lang).toast_group_exists);
        }
        self.exit_interactive_focus(true);
        self.dirty = true;
        self.request_frame();
    }

    fn toggle_app_group_membership(&mut self, group_id: &str, app_name: &str) {
        let mut cfg = self.saved_config_for_mutation();
        let Some(added) = cfg.toggle_app_in_group_by_id(group_id, app_name) else {
            return;
        };
        logger::info(&format!(
            "更新虚拟应用分组成员 (id={group_id}): {app_name} -> added={added}"
        ));
        self.finish_inline_config_save(cfg, "更新应用分组");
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

    fn remove_from_current_group(&mut self, group_id: &str, app_name: &str) {
        let mut cfg = self.saved_config_for_mutation();
        if !cfg.remove_app_from_group_by_id(group_id, app_name) {
            return;
        }
        logger::info(&format!(
            "从当前虚拟应用分组移除成员 (id={group_id}): {app_name}"
        ));
        self.finish_inline_config_save(cfg, "移出应用分组");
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
