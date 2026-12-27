use super::common::{push_app_group_items, push_fav_move_items, push_icon_items, item};
use crate::core::custom_target::{classify_custom_target, CustomTargetKind};
use crate::core::i18n::{self, UiLang};
use crate::core::context_menu::{ContextMenuAction, ContextMenuItem, ContextMenuTarget};

pub(super) fn build_app_items(target: &ContextMenuTarget, lang: UiLang) -> Vec<ContextMenuItem> {
    let t = i18n::texts(lang);
    match target {
        ContextMenuTarget::App {
            is_favorite,
            can_move_fav_up,
            can_move_fav_down,
            can_move_fav_top,
            can_move_fav_bottom,
            is_custom,
            is_uwp,
            can_run_as_admin,
            show_open_new_instance,
            has_custom_icon,
            has_working_dir,
            app_groups,
            target: raw_target,
            ..
        } => {
            if matches!(
                classify_custom_target(raw_target),
                Ok(CustomTargetKind::AllowedUri(_))
            ) {
                let mut out = vec![item(t.menu_open, ContextMenuAction::Open, false, false, false)];
                push_fav_move_items(
                    &mut out,
                    *is_favorite,
                    *can_move_fav_up,
                    *can_move_fav_down,
                    *can_move_fav_top,
                    *can_move_fav_bottom,
                    lang,
                );
                push_app_group_items(&mut out, app_groups, lang);
                out.push(item(
                    t.menu_edit_search_aliases,
                    ContextMenuAction::EditAppAliases,
                    false,
                    false,
                    false,
                ));
                out.push(item(
                    t.menu_edit_custom_link,
                    ContextMenuAction::EditCustomLink,
                    false,
                    false,
                    false,
                ));
                push_icon_items(&mut out, *has_custom_icon, lang);
                out.push(item(
                    t.menu_copy_link,
                    ContextMenuAction::CopyPath,
                    true,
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
                }
                return out;
            }
            if *is_uwp {
                let mut out = vec![item(t.menu_open, ContextMenuAction::Open, false, false, false)];
                push_fav_move_items(
                    &mut out,
                    *is_favorite,
                    *can_move_fav_up,
                    *can_move_fav_down,
                    *can_move_fav_top,
                    *can_move_fav_bottom,
                    lang,
                );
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
            push_fav_move_items(
                &mut out,
                *is_favorite,
                *can_move_fav_up,
                *can_move_fav_down,
                *can_move_fav_top,
                *can_move_fav_bottom,
                lang,
            );
            push_app_group_items(&mut out, app_groups, lang);
            out.push(item(
                t.menu_edit_search_aliases,
                ContextMenuAction::EditAppAliases,
                false,
                false,
                false,
            ));
            if *is_custom {
                out.push(item(t.menu_edit_custom_args, ContextMenuAction::EditCustomArgs, false, false, false));
                out.push(item(t.menu_set_working_dir, ContextMenuAction::SetCustomWorkingDir, false, false, false));
                if *has_working_dir {
                    out.push(item(t.menu_clear_working_dir, ContextMenuAction::ClearCustomWorkingDir, false, false, false));
                }
            }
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
                    t.menu_properties,
                    ContextMenuAction::Properties,
                    true,
                    false,
                    false,
                ));
                out.push(item(
                    t.menu_remove_custom,
                    ContextMenuAction::RemoveCustom,
                    false,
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
            out.push(item(
                t.menu_more_system_options,
                ContextMenuAction::MoreSystemOptions,
                true,
                false,
                true,
            ));
            out
        }
        _ => unreachable!(),
    }
}
