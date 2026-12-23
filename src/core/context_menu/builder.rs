use super::{
    AppGroupMenuEntry, ContextMenuAction, ContextMenuItem, ContextMenuTarget,
    MAX_CONTEXT_APP_GROUPS,
};
use crate::core::i18n::{self, UiLang};
use crate::core::model::FolderSort;

fn item(
    label: &str,
    action: ContextMenuAction,
    separator_before: bool,
    destructive: bool,
    has_chevron: bool,
) -> ContextMenuItem {
    ContextMenuItem {
        label: label.to_string(),
        action,
        separator_before,
        destructive,
        has_chevron,
    }
}

fn push_app_group_items(
    out: &mut Vec<ContextMenuItem>,
    app_groups: &[AppGroupMenuEntry],
    lang: UiLang,
) {
    let t = i18n::texts(lang);
    let mut first = true;
    let selected: Vec<(usize, &AppGroupMenuEntry)> =
        if app_groups.len() <= MAX_CONTEXT_APP_GROUPS {
            app_groups.iter().enumerate().collect()
        } else {
            // 超过上限时优先保留已加入分组，其余按原配置顺序补齐，并严格携带原始下标。
            app_groups
                .iter()
                .enumerate()
                .filter(|(_, grp)| grp.contains_app)
                .chain(
                    app_groups
                        .iter()
                        .enumerate()
                        .filter(|(_, grp)| !grp.contains_app),
                )
                .take(MAX_CONTEXT_APP_GROUPS)
                .collect()
        };
    for (orig_idx, grp) in selected {
        let label = if grp.contains_app {
            lang.menu_remove_from_group(&grp.name)
        } else {
            lang.menu_add_to_group(&grp.name)
        };
        out.push(item(
            &label,
            ContextMenuAction::ToggleAppGroup(orig_idx),
            first,
            false,
            false,
        ));
        first = false;
    }
    out.push(item(
        t.menu_create_app_group_with,
        ContextMenuAction::CreateAppGroup,
        first,
        false,
        false,
    ));
}

fn push_icon_items(out: &mut Vec<ContextMenuItem>, has_custom_icon: bool, lang: UiLang) {
    let t = i18n::texts(lang);
    out.push(item(
        t.menu_choose_custom_icon,
        ContextMenuAction::ChooseCustomIcon,
        false,
        false,
        false,
    ));
    let (label, action) = if has_custom_icon {
        (t.menu_restore_default_icon, ContextMenuAction::RestoreDefaultIcon)
    } else {
        (t.menu_reextract_icon, ContextMenuAction::ReextractIcon)
    };
    out.push(item(label, action, false, false, false));
}

pub(super) fn build_items(target: &ContextMenuTarget, lang: UiLang) -> Vec<ContextMenuItem> {
    let t = i18n::texts(lang);
    match target {
        ContextMenuTarget::App {
            is_favorite,
            can_move_fav_up,
            can_move_fav_down,
            is_custom,
            is_uwp,
            can_run_as_admin,
            has_custom_icon,
            app_groups,
            ..
        } => {
            if *is_uwp {
                let mut out = vec![
                    item(t.menu_open, ContextMenuAction::Open, false, false, false),
                    item(
                        if *is_favorite {
                            t.menu_remove_favorite
                        } else {
                            t.menu_pin_favorite
                        },
                        ContextMenuAction::ToggleFavorite,
                        true,
                        false,
                        false,
                    ),
                ];
                if *is_favorite && *can_move_fav_up {
                    out.push(item(
                        t.menu_move_fav_up,
                        ContextMenuAction::MoveFavoriteUp,
                        false,
                        false,
                        false,
                    ));
                    out.push(item(
                        t.menu_move_fav_top,
                        ContextMenuAction::MoveFavoriteToTop,
                        false,
                        false,
                        false,
                    ));
                }
                if *is_favorite && *can_move_fav_down {
                    out.push(item(
                        t.menu_move_fav_down,
                        ContextMenuAction::MoveFavoriteDown,
                        false,
                        false,
                        false,
                    ));
                    out.push(item(
                        t.menu_move_fav_bottom,
                        ContextMenuAction::MoveFavoriteToBottom,
                        false,
                        false,
                        false,
                    ));
                }
                push_app_group_items(&mut out, app_groups, lang);
                out.push(item(
                    t.menu_edit_search_aliases,
                    ContextMenuAction::EditAppAliases,
                    false,
                    false,
                    false,
                ));
                push_icon_items(&mut out, *has_custom_icon, lang);
                out.push(item(t.menu_copy_app_path, ContextMenuAction::CopyPath, true, false, false));
                if *is_custom {
                    out.push(item(
                        t.menu_remove_custom,
                        ContextMenuAction::RemoveCustom,
                        true,
                        true,
                        false,
                    ));
                } else {
                    out.push(item(
                        t.menu_hide_app,
                        ContextMenuAction::HideApp,
                        true,
                        false,
                        false,
                    ));
                }
                return out;
            }

            let mut out = vec![item(t.menu_open, ContextMenuAction::Open, false, false, false)];
            if *can_run_as_admin {
                out.push(item(
                    t.menu_run_as_admin,
                    ContextMenuAction::RunAsAdmin,
                    false,
                    false,
                    false,
                ));
            }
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
            if *is_favorite && *can_move_fav_up {
                out.push(item(
                    t.menu_move_fav_up,
                    ContextMenuAction::MoveFavoriteUp,
                    false,
                    false,
                    false,
                ));
                out.push(item(
                    t.menu_move_fav_top,
                    ContextMenuAction::MoveFavoriteToTop,
                    false,
                    false,
                    false,
                ));
            }
            if *is_favorite && *can_move_fav_down {
                out.push(item(
                    t.menu_move_fav_down,
                    ContextMenuAction::MoveFavoriteDown,
                    false,
                    false,
                    false,
                ));
                out.push(item(
                    t.menu_move_fav_bottom,
                    ContextMenuAction::MoveFavoriteToBottom,
                    false,
                    false,
                    false,
                ));
            }
            push_app_group_items(&mut out, app_groups, lang);
            out.push(item(
                t.menu_edit_search_aliases,
                ContextMenuAction::EditAppAliases,
                false,
                false,
                false,
            ));
            push_icon_items(&mut out, *has_custom_icon, lang);
            out.push(item(
                t.menu_reveal_in_explorer,
                ContextMenuAction::RevealInExplorer,
                true,
                false,
                false,
            ));
            out.push(item(
                t.menu_copy_path,
                ContextMenuAction::CopyPath,
                false,
                false,
                false,
            ));
            if *is_custom {
                out.push(item(
                    t.menu_remove_custom,
                    ContextMenuAction::RemoveCustom,
                    true,
                    true,
                    false,
                ));
            } else {
                out.push(item(
                    t.menu_properties,
                    ContextMenuAction::Properties,
                    true,
                    false,
                    false,
                ));
                out.push(item(
                    t.menu_hide_app,
                    ContextMenuAction::HideApp,
                    false,
                    false,
                    false,
                ));
            }
            if *is_custom {
                out.push(item(
                    t.menu_properties,
                    ContextMenuAction::Properties,
                    false,
                    false,
                    false,
                ));
            }
            out.push(item(
                t.menu_more_system_options,
                ContextMenuAction::MoreSystemOptions,
                true,
                false,
                true,
            ));
            out
        }
        ContextMenuTarget::PopoverFile {
            is_dir,
            is_favorite,
            parent_app_group_id,
            ..
        } => {
            let mut out = vec![item(t.menu_open, ContextMenuAction::Open, false, false, false)];
            if *is_dir {
                out.push(item(
                    t.menu_pin_folder,
                    ContextMenuAction::PinSubfolder,
                    true,
                    false,
                    false,
                ));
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
            out.push(item(
                t.menu_reveal_in_explorer,
                ContextMenuAction::RevealInExplorer,
                false,
                false,
                false,
            ));
            out.push(item(t.menu_copy_path, ContextMenuAction::CopyPath, false, false, false));
            out.push(item(t.menu_properties, ContextMenuAction::Properties, true, false, false));
            if parent_app_group_id.is_none() {
                out.push(item(
                    t.menu_move_to_recycle,
                    ContextMenuAction::MoveToRecycleBin,
                    false,
                    true,
                    false,
                ));
            }
            out.push(item(
                t.menu_more_system_options,
                ContextMenuAction::MoreSystemOptions,
                true,
                false,
                true,
            ));
            out
        }
        ContextMenuTarget::Folder {
            path,
            sort_by,
            can_move_up,
            can_move_down,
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
        ContextMenuTarget::Blank { is_desktop_only } => vec![
            item(t.menu_add_shortcut_favorites, ContextMenuAction::AddShortcutToFavorites, false, false, false),
            item(t.menu_add_shortcut_panel, ContextMenuAction::AddShortcutToPanel, false, false, false),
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
            item(t.menu_collapse_panel, ContextMenuAction::HidePanel, true, false, false),
        ],
    }
}
