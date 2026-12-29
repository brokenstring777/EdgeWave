use super::common::item;
use crate::core::i18n::{self, UiLang};
use crate::core::context_menu::{ContextMenuAction, ContextMenuItem, ContextMenuTarget};
use crate::core::model::FolderSort;

pub(super) fn build_popover_file_items(target: &ContextMenuTarget, lang: UiLang) -> Vec<ContextMenuItem> {
    let t = i18n::texts(lang);
    match target {
        ContextMenuTarget::PopoverFile {
            path,
            is_dir,
            is_favorite,
            parent_app_group_id,
            can_run_as_admin,
            show_open_new_instance,
            ..
        } => {
            let is_virtual_group_file = parent_app_group_id.is_some() && !*is_dir;
            let is_uri = is_virtual_group_file
                && matches!(
                    crate::core::custom_target::classify_custom_target(path),
                    Ok(crate::core::custom_target::CustomTargetKind::AllowedUri(_))
                );
            let is_uwp = is_virtual_group_file
                && path.trim().to_ascii_lowercase().starts_with("shell:appsfolder\\");
            let non_fs = is_uri || is_uwp;
            let mut out = vec![item(t.menu_open, ContextMenuAction::Open, false, false, false)];
            if *show_open_new_instance {
                out.push(item(
                    t.menu_open_new_instance,
                    ContextMenuAction::OpenNewInstance,
                    false,
                    false,
                    false,
                ));
            }
            if *can_run_as_admin {
                out.push(item(
                    t.menu_run_as_admin,
                    ContextMenuAction::RunAsAdmin,
                    false,
                    false,
                    false,
                ));
            }
            if *is_dir {
                out.push(item(
                    t.menu_pin_folder,
                    ContextMenuAction::PinSubfolder,
                    true,
                    false,
                    false,
                ));
                out.push(item(t.menu_open_in_terminal, ContextMenuAction::OpenInTerminal, false, false, false));
            } else {
                out.push(item(
                    if *is_favorite {
                        t.menu_remove_favorite
                    } else {
                        t.menu_pin_favorite
                    },
                    ContextMenuAction::ToggleFavorite,
                    true,
                    false,
                    false,
                ));
            }
            if parent_app_group_id.is_some() {
                out.push(item(
                    t.menu_remove_from_current_group,
                    ContextMenuAction::RemoveFromCurrentGroup,
                    false,
                    true,
                    false,
                ));
            }
            if !non_fs {
                out.push(item(
                    t.menu_reveal_in_explorer,
                    ContextMenuAction::RevealInExplorer,
                    false,
                    false,
                    false,
                ));
            }
            if !non_fs && parent_app_group_id.is_none() {
                out.push(item(
                    if *is_dir {
                        t.menu_copy_folder
                    } else {
                        t.menu_copy_file
                    },
                    ContextMenuAction::CopyFile,
                    false,
                    false,
                    false,
                ));
            }
            out.push(item(
                if is_uri {
                    t.menu_copy_link
                } else if is_uwp {
                    t.menu_copy_app_path
                } else {
                    t.menu_copy_path
                },
                ContextMenuAction::CopyPath,
                false,
                false,
                false,
            ));
            if !non_fs {
                out.push(item(t.menu_properties, ContextMenuAction::Properties, true, false, false));
            }
            if !non_fs && parent_app_group_id.is_none() {
                out.push(item(
                    t.menu_move_to_recycle,
                    ContextMenuAction::MoveToRecycleBin,
                    false,
                    true,
                    false,
                ));
            }
            if !non_fs {
                out.push(item(
                    t.menu_more_system_options,
                    ContextMenuAction::MoreSystemOptions,
                    true,
                    false,
                    true,
                ));
            }
            out
        }
        _ => unreachable!(),
    }
}

pub(super) fn build_folder_items(target: &ContextMenuTarget, lang: UiLang) -> Vec<ContextMenuItem> {
    let t = i18n::texts(lang);
    match target {
        ContextMenuTarget::Folder {
            path,
            sort_by,
            can_move_up,
            can_move_down,
            can_move_top,
            can_move_bottom,
            ..
        } => {
            let mut out = Vec::new();
            if path.is_some() {
                out.push(item(
                    t.open_folder,
                    ContextMenuAction::OpenFolder,
                    false,
                    false,
                    false,
                ));
                out.push(item(t.menu_open_in_terminal, ContextMenuAction::OpenInTerminal, false, false, false));
                let sort_label = match sort_by {
                    FolderSort::Modified => t.menu_sort_by_name,
                    FolderSort::Name => t.menu_sort_by_modified,
                };
                out.push(item(
                    sort_label,
                    ContextMenuAction::ToggleFolderSort,
                    false,
                    false,
                    false,
                ));
            } else {
                out.push(item(
                    t.menu_launch_app_group,
                    ContextMenuAction::LaunchAppGroup,
                    false,
                    false,
                    false,
                ));
                out.push(item(
                    t.menu_manage_group_members,
                    ContextMenuAction::ManageGroupMembers,
                    false,
                    false,
                    false,
                ));
            }
            out.push(item(
                if path.is_some() {
                    t.menu_rename_folder
                } else {
                    t.menu_rename_group
                },
                ContextMenuAction::RenameFolder,
                path.is_some(),
                false,
                false,
            ));
            out.push(item(
                t.menu_add_folder,
                ContextMenuAction::AddFolder,
                false,
                false,
                false,
            ));
            out.push(item(
                t.menu_create_app_group,
                ContextMenuAction::CreateAppGroup,
                false,
                false,
                false,
            ));
            if *can_move_up {
                out.push(item(
                    t.menu_move_up,
                    ContextMenuAction::MoveFolderUp,
                    false,
                    false,
                    false,
                ));
            }
            if *can_move_top {
                out.push(item(
                    t.menu_move_to_top,
                    ContextMenuAction::MoveFolderToTop,
                    false,
                    false,
                    false,
                ));
            }
            if *can_move_down {
                out.push(item(
                    t.menu_move_down,
                    ContextMenuAction::MoveFolderDown,
                    false,
                    false,
                    false,
                ));
            }
            if *can_move_bottom {
                out.push(item(
                    t.menu_move_to_bottom,
                    ContextMenuAction::MoveFolderToBottom,
                    false,
                    false,
                    false,
                ));
            }
            out.push(item(
                if path.is_some() {
                    t.menu_remove_folder
                } else {
                    t.menu_remove_group
                },
                ContextMenuAction::RemoveFolder,
                true,
                true,
                false,
            ));
            if path.is_some() {
                out.push(item(t.menu_copy_path, ContextMenuAction::CopyPath, true, false, false));
                out.push(item(t.menu_properties, ContextMenuAction::Properties, false, false, false));
                out.push(item(
                    t.menu_more_system_options,
                    ContextMenuAction::MoreSystemOptions,
                    true,
                    false,
                    true,
                ));
            }
            out
        }
        _ => unreachable!(),
    }
}

pub(super) fn build_blank_items(target: &ContextMenuTarget, lang: UiLang) -> Vec<ContextMenuItem> {
    let t = i18n::texts(lang);
    match target {
        ContextMenuTarget::Blank {
            is_desktop_only,
            panel_pinned,
        } => vec![
            item(
                if *panel_pinned {
                    t.menu_unpin_panel
                } else {
                    t.menu_pin_panel
                },
                ContextMenuAction::TogglePinPanel,
                false,
                false,
                false,
            ),
            item(t.menu_add_shortcut_favorites, ContextMenuAction::AddShortcutToFavorites, true, false, false),
            item(t.menu_add_shortcut_panel, ContextMenuAction::AddShortcutToPanel, false, false, false),
            item(t.menu_add_link, ContextMenuAction::AddCustomLink, false, false, false),
            item(t.menu_add_folder, ContextMenuAction::AddFolder, false, false, false),
            item(t.menu_create_app_group, ContextMenuAction::CreateAppGroup, false, false, false),
            item(
                if *is_desktop_only { t.menu_refresh_desktop } else { t.menu_refresh_apps },
                ContextMenuAction::Rescan,
                true,
                false,
                false,
            ),
            item(t.menu_open_desktop, ContextMenuAction::OpenDesktopDir, false, false, false),
            item(t.menu_shortcut_help, ContextMenuAction::ShowShortcutHelp, false, false, false),
            item(t.tray_settings, ContextMenuAction::OpenSettings, false, false, false),
            item(t.menu_collapse_panel, ContextMenuAction::HidePanel, true, false, false),
        ],
        _ => unreachable!(),
    }
}
