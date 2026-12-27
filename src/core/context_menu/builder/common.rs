use super::super::{AppGroupMenuEntry, ContextMenuAction, ContextMenuItem, MAX_CONTEXT_APP_GROUPS};
use crate::core::i18n::{self, UiLang};

pub(super) fn item(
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

pub(super) fn push_app_group_items(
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
    if app_groups.len() > MAX_CONTEXT_APP_GROUPS {
        out.push(item(
            t.menu_manage_all_groups,
            ContextMenuAction::OpenSettingsContent,
            false,
            false,
            false,
        ));
    }
}

pub(super) fn push_fav_move_items(
    out: &mut Vec<ContextMenuItem>,
    is_favorite: bool,
    can_move_fav_up: bool,
    can_move_fav_down: bool,
    can_move_fav_top: bool,
    can_move_fav_bottom: bool,
    lang: UiLang,
) {
    let t = i18n::texts(lang);
    out.push(item(
        if is_favorite {
            t.menu_remove_favorite
        } else {
            t.menu_pin_favorite
        },
        ContextMenuAction::ToggleFavorite,
        true,
        false,
        false,
    ));
    if is_favorite && can_move_fav_up {
        out.push(item(t.menu_move_fav_up, ContextMenuAction::MoveFavoriteUp, false, false, false));
    }
    if is_favorite && can_move_fav_top {
        out.push(item(t.menu_move_fav_top, ContextMenuAction::MoveFavoriteToTop, false, false, false));
    }
    if is_favorite && can_move_fav_down {
        out.push(item(t.menu_move_fav_down, ContextMenuAction::MoveFavoriteDown, false, false, false));
    }
    if is_favorite && can_move_fav_bottom {
        out.push(item(t.menu_move_fav_bottom, ContextMenuAction::MoveFavoriteToBottom, false, false, false));
    }
}

pub(super) fn push_icon_items(out: &mut Vec<ContextMenuItem>, has_custom_icon: bool, lang: UiLang) {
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
