use crate::core::config;
use crate::core::context_menu::{ContextMenuAction, ContextMenuTarget};
use crate::core::i18n;
use crate::core::logger;
use crate::core::model::FolderKind;
use crate::core::settings_ui::state::SettingsPage;
use crate::platform::{app_scanner, launcher, shell_menu};
use crate::render::window::WindowHost;

pub(super) fn dispatch_context_menu_action(
    host: &mut WindowHost,
    target: ContextMenuTarget,
    action: ContextMenuAction,
    app_id: Option<&str>,
    cooldown: u64,
) {
    match action {
            ContextMenuAction::Open => {
                host.launch_context_target(&target, app_id, false, false, cooldown);
            }
            ContextMenuAction::OpenNewInstance => {
                host.launch_context_target(&target, app_id, false, true, cooldown);
            }
            ContextMenuAction::RunAsAdmin => {
                host.launch_context_target(&target, app_id, true, false, cooldown);
            }
            ContextMenuAction::OpenFolder => {
                if let Some(path) = target.file_path() {
                    let _ = launcher::open_folder(path);
                    host.hide_panel_if_unpinned(cooldown);
                }
            }
            ContextMenuAction::OpenInTerminal => {
                if let Some(path) = target.file_path() {
                    match launcher::open_in_terminal(path) {
                        Ok(()) => host.hide_panel_if_unpinned(cooldown),
                        Err(err) => {
                            logger::warn(&format!("在终端打开目录失败: {err}"));
                            let msg = match host.app.ui_lang {
                                i18n::UiLang::ZhCn => "无法在终端打开此目录",
                                i18n::UiLang::EnUs => "Could not open folder in terminal",
                            };
                            host.show_toast(msg);
                        }
                    }
                }
            }
            ContextMenuAction::RevealInExplorer => {
                if let Some(path) = target.file_path() {
                    let _ = launcher::reveal_in_explorer(path);
                    host.hide_panel_if_unpinned(cooldown);
                }
            }
            ContextMenuAction::CopyPath => {
                if let Some(path) = target.file_path() {
                    if let Err(err) = launcher::copy_to_clipboard(host.hwnd, path) {
                        logger::warn(&err);
                    } else {
                        logger::info(&format!(
                            "已复制路径到剪贴板: {}",
                            logger::redact_path(path)
                        ));
                        host.show_toast(i18n::texts(host.app.ui_lang).toast_path_copied);
                    }
                }
                host.dirty = true;
                host.request_frame();
            }
            ContextMenuAction::CopyFile => {
                if let ContextMenuTarget::PopoverFile { path, is_dir, .. } = &target {
                    if host
                        .app
                        .open_folder_spec()
                        .is_some_and(|f| f.kind == FolderKind::Directory)
                    {
                        host.copy_file_with_feedback(path, *is_dir);
                    }
                }
            }
            ContextMenuAction::ToggleFavorite => match target {
                ContextMenuTarget::App { name, .. } => {
                    let mut cfg = host.saved_config_for_mutation();
                    let pinned = cfg.toggle_favorite_matching(&name);
                    if host.persist_and_rescan(cfg) {
                        logger::info(&format!("切换 ★ 常用: {name} -> {pinned}"));
                        let t = i18n::texts(host.app.ui_lang);
                        host.show_toast(if pinned {
                            t.toast_pinned_favorite
                        } else {
                            t.toast_unpinned_favorite
                        });
                    }
                }
                ContextMenuTarget::PopoverFile {
                    name,
                    path,
                    is_favorite,
                    parent_app_group_id,
                    ..
                } => {
                    let mut cfg = host.saved_config_for_mutation();
                    if is_favorite || parent_app_group_id.is_some() {
                        cfg.toggle_favorite_matching(&name);
                    } else {
                        cfg.add_custom_app(name, path, true);
                    }
                    if host.persist_and_rescan(cfg) {
                        let t = i18n::texts(host.app.ui_lang);
                        host.show_toast(if is_favorite {
                            t.toast_unpinned_favorite
                        } else {
                            t.toast_pinned_favorite
                        });
                    }
                }
                _ => {}
            },
            ContextMenuAction::MoveFavoriteUp => {
                if let ContextMenuTarget::App { name, .. } = target {
                    let mut cfg = host.saved_config_for_mutation();
                    if cfg.move_favorite_up(&name) && host.persist_and_rescan(cfg) {
                        logger::info(&format!("上移 ★ 常用顺序: {name}"));
                    }
                }
            }
            ContextMenuAction::MoveFavoriteDown => {
                if let ContextMenuTarget::App { name, .. } = target {
                    let mut cfg = host.saved_config_for_mutation();
                    if cfg.move_favorite_down(&name) && host.persist_and_rescan(cfg) {
                        logger::info(&format!("下移 ★ 常用顺序: {name}"));
                    }
                }
            }
            ContextMenuAction::MoveFavoriteToTop => {
                if let ContextMenuTarget::App { name, .. } = target {
                    let mut cfg = host.saved_config_for_mutation();
                    if cfg.move_favorite_to_top(&name) && host.persist_and_rescan(cfg) {
                        logger::info(&format!("置顶 ★ 常用顺序: {name}"));
                        host.show_toast(i18n::texts(host.app.ui_lang).toast_moved_to_top);
                    }
                }
            }
            ContextMenuAction::MoveFavoriteToBottom => {
                if let ContextMenuTarget::App { name, .. } = target {
                    let mut cfg = host.saved_config_for_mutation();
                    if cfg.move_favorite_to_bottom(&name) && host.persist_and_rescan(cfg) {
                        logger::info(&format!("置底 ★ 常用顺序: {name}"));
                        host.show_toast(i18n::texts(host.app.ui_lang).toast_moved_to_bottom);
                    }
                }
            }
            ContextMenuAction::ToggleAppGroup(idx) => {
                if let ContextMenuTarget::App {
                    name, app_groups, ..
                } = target
                {
                    if let Some(grp) = app_groups.get(idx) {
                        host.toggle_app_group_membership(&grp.id, &name);
                    }
                }
            }
            ContextMenuAction::CreateAppGroup => {
                let initial_app = match target {
                    ContextMenuTarget::App { name, .. } => Some(name),
                    _ => None,
                };
                host.app.enter_create_app_group(initial_app);
                host.enter_interactive_focus();
                host.dirty = false;
                host.render();
                host.request_frame();
            }
            ContextMenuAction::LaunchAppGroup => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    host.launch_workspace_from_context_menu(&id);
                }
            }
            ContextMenuAction::ManageGroupMembers => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    host.open_app_group_manage(&id);
                }
            }
            ContextMenuAction::RemoveFromCurrentGroup => {
                if let ContextMenuTarget::PopoverFile {
                    name,
                    parent_app_group_id: Some(group_id),
                    ..
                } = target
                {
                    host.remove_from_current_group(&group_id, &name);
                }
            }
            ContextMenuAction::PinSubfolder => {
                if let ContextMenuTarget::PopoverFile { name, path, .. } = target {
                    let mut cfg = host.saved_config_for_mutation();
                    if cfg.add_custom_folder(name.clone(), path.clone()) {
                        if host.persist_and_rescan(cfg) {
                            logger::info(&format!(
                                "已将子目录固定为常用文件夹: {name} -> {}",
                                logger::redact_path(&path)
                            ));
                            host.show_toast(i18n::texts(host.app.ui_lang).toast_folder_pinned);
                        }
                    } else {
                        host.dirty = true;
                        host.request_frame();
                    }
                }
            }
            ContextMenuAction::AddFolder => host.pick_and_add_folder(),
            ContextMenuAction::RenameFolder => {
                if let ContextMenuTarget::Folder { id, name, .. } = target {
                    host.app.enter_folder_rename(id, name);
                    host.enter_interactive_focus();
                    host.dirty = false;
                    host.render();
                    host.request_frame();
                }
            }
            ContextMenuAction::EditAppAliases
            | ContextMenuAction::EditCustomArgs
            | ContextMenuAction::EditCustomLink
            | ContextMenuAction::SetCustomWorkingDir
            | ContextMenuAction::ClearCustomWorkingDir
            | ContextMenuAction::ChooseCustomIcon
            | ContextMenuAction::RestoreDefaultIcon
            | ContextMenuAction::ReextractIcon
            | ContextMenuAction::RemoveCustom
            | ContextMenuAction::HideApp => {
                host.execute_app_customization_action(&target, action, app_id);
            }
            ContextMenuAction::ToggleFolderSort => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    host.toggle_folder_sort_in_place(&id);
                }
            }
            ContextMenuAction::RemoveFolder => {
                if let ContextMenuTarget::Folder { id, path, .. } = target {
                    let is_group = path.is_none();
                    let mut cfg = host.saved_config_for_mutation();
                    if cfg.remove_folder_by_id(&id) && host.persist_and_rescan(cfg) {
                        let kind = if is_group { "应用分组" } else { "常用文件夹" };
                        logger::info(&format!("已从 ★ 移除{kind} (id={id})"));
                        let t = i18n::texts(host.app.ui_lang);
                        host.show_toast(if is_group {
                            t.toast_group_removed
                        } else {
                            t.toast_folder_removed
                        });
                    }
                }
            }
            ContextMenuAction::MoveFolderUp => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    let mut cfg = host.saved_config_for_mutation();
                    if cfg.move_folder_by_id(&id, -1) {
                        let _ = host.persist_and_rescan(cfg);
                    }
                }
            }
            ContextMenuAction::MoveFolderDown => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    let mut cfg = host.saved_config_for_mutation();
                    if cfg.move_folder_by_id(&id, 1) {
                        let _ = host.persist_and_rescan(cfg);
                    }
                }
            }
            ContextMenuAction::MoveFolderToTop => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    let mut cfg = host.saved_config_for_mutation();
                    if cfg.move_folder_to_top_by_id(&id) && host.persist_and_rescan(cfg) {
                        logger::info(&format!("置顶常用文件夹 (id={id})"));
                        host.show_toast(i18n::texts(host.app.ui_lang).toast_moved_to_top);
                    }
                }
            }
            ContextMenuAction::MoveFolderToBottom => {
                if let ContextMenuTarget::Folder { id, .. } = target {
                    let mut cfg = host.saved_config_for_mutation();
                    if cfg.move_folder_to_bottom_by_id(&id) && host.persist_and_rescan(cfg) {
                        logger::info(&format!("置底常用文件夹 (id={id})"));
                        host.show_toast(i18n::texts(host.app.ui_lang).toast_moved_to_bottom);
                    }
                }
            }
            ContextMenuAction::Properties => {
                if let Some(path) = target.file_path() {
                    host.watcher.set_pause_auto_hide(true);
                    let _ = launcher::open_properties(host.hwnd, path);
                    host.watcher.set_pause_auto_hide(false);
                    host.hide_panel_if_unpinned(cooldown);
                }
            }
            ContextMenuAction::MoveToRecycleBin => {
                if let Some(path) = target.file_path() {
                    let path_owned = path.to_string();
                    host.watcher.set_pause_auto_hide(true);
                    let deleted = launcher::move_to_recycle_bin(host.hwnd, &path_owned);
                    host.watcher.set_pause_auto_hide(false);
                    if deleted {
                        if let Some(fid) = host.app.open_folder_id.clone() {
                            host.open_folder_popover(&fid);
                        }
                        let cfg = host.app.config.clone();
                        host.enqueue_scan_apps(cfg);
                    } else {
                        host.dirty = true;
                        host.request_frame();
                    }
                }
            }
            ContextMenuAction::MoreSystemOptions => {
                host.render();
                if let Some(path) = target.file_path() {
                    host.watcher.set_pause_auto_hide(true);
                    let outcome = shell_menu::show_native_shell_menu(host.hwnd, path);
                    host.watcher.set_pause_auto_hide(false);
                    match outcome {
                        shell_menu::ShellMenuOutcome::Executed => {
                            if let Some(fid) = host.app.open_folder_id.clone() {
                                host.open_folder_popover(&fid);
                            }
                            let cfg = host.app.config.clone();
                            host.enqueue_scan_apps(cfg);
                        }
                        shell_menu::ShellMenuOutcome::Failed => {
                            host.show_toast(i18n::texts(host.app.ui_lang).toast_shell_menu_failed);
                        }
                        shell_menu::ShellMenuOutcome::Cancelled => {}
                    }
                }
                host.dirty = true;
                host.request_frame();
            }
            ContextMenuAction::AddShortcutToFavorites => host.pick_and_add_shortcut(true),
            ContextMenuAction::AddShortcutToPanel => host.pick_and_add_shortcut(false),
            ContextMenuAction::Rescan => {
                let cfg = match config::try_load() {
                    Ok(loaded) => {
                        logger::set_diagnostic_enabled(loaded.diagnostic_logging);
                        loaded
                    }
                    Err(err) => {
                        logger::warn(&format!("刷新时读取配置失败，保留当前内存配置: {err}"));
                        host.app.config.clone()
                    }
                };
                host.enqueue_scan_apps(cfg);
                host.request_wallpaper_sample();
                host.show_toast(i18n::texts(host.app.ui_lang).toast_refreshing);
                host.dirty = true;
                host.request_frame();
            }
            ContextMenuAction::OpenDesktopDir => {
                if let Some(dir) = app_scanner::user_desktop_dir() {
                    let _ = launcher::open_folder(&dir.to_string_lossy());
                    host.hide_panel_if_unpinned(cooldown);
                }
            }
            ContextMenuAction::ShowShortcutHelp => {
                host.open_shortcut_help_overlay();
            }
            ContextMenuAction::TogglePinPanel => {
                host.set_panel_pinned(!host.app.panel_pinned, true);
            }
            ContextMenuAction::HidePanel => {
                if host.app.panel_pinned {
                    host.set_panel_pinned(false, false);
                }
                host.hide_panel(0);
            }
            ContextMenuAction::AddCustomLink => {
                host.open_custom_link_editor(None);
            }
            ContextMenuAction::OpenSettings => {
                host.open_settings_window();
                host.dirty = true;
                host.request_frame();
            }
            ContextMenuAction::OpenSettingsContent => {
                host.open_settings_page(SettingsPage::ContentShortcuts);
                host.dirty = true;
                host.request_frame();
            }
        }
}
