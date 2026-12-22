use crate::core::i18n::{self, UiLang};
use crate::core::model::{FolderSort, RectF};

pub const MENU_WIDTH_DIP: f32 = 212.0;
pub const MENU_PADDING_DIP: f32 = 6.0;
pub const MENU_ITEM_HEIGHT_DIP: f32 = 32.0;
pub const MENU_SEPARATOR_HEIGHT_DIP: f32 = 9.0;
pub const MAX_CONTEXT_APP_GROUPS: usize = 6;
const CANVAS_MARGIN_DIP: f32 = 8.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppGroupMenuEntry {
    pub id: String,
    pub name: String,
    pub contains_app: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextMenuTarget {
    App {
        name: String,
        target: String,
        is_favorite: bool,
        can_move_fav_up: bool,
        can_move_fav_down: bool,
        is_custom: bool,
        is_uwp: bool,
        can_run_as_admin: bool,
        app_groups: Vec<AppGroupMenuEntry>,
    },
    PopoverFile {
        name: String,
        path: String,
        is_dir: bool,
        is_favorite: bool,
        parent_app_group_id: Option<String>,
    },
    Folder {
        id: String,
        name: String,
        path: Option<String>,
        sort_by: FolderSort,
        can_move_up: bool,
        can_move_down: bool,
    },
    Blank,
}

impl ContextMenuTarget {
    pub fn file_path(&self) -> Option<&str> {
        match self {
            Self::App { target, .. } => Some(target.as_str()),
            Self::PopoverFile { path, .. } => Some(path.as_str()),
            Self::Folder { path, .. } => path.as_deref(),
            Self::Blank => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMenuAction {
    Open,
    RunAsAdmin,
    ToggleFavorite,
    MoveFavoriteUp,
    MoveFavoriteDown,
    MoveFavoriteToTop,
    MoveFavoriteToBottom,
    ToggleAppGroup(usize),
    CreateAppGroup,
    RemoveFromCurrentGroup,
    PinSubfolder,
    HideApp,
    RemoveCustom,
    RevealInExplorer,
    OpenFolder,
    AddFolder,
    RenameFolder,
    ToggleFolderSort,
    RemoveFolder,
    MoveFolderUp,
    MoveFolderDown,
    MoveFolderToTop,
    MoveFolderToBottom,
    CopyPath,
    Properties,
    MoveToRecycleBin,
    MoreSystemOptions,
    AddShortcutToFavorites,
    AddShortcutToPanel,
    Rescan,
    OpenDesktopDir,
    HidePanel,
}

#[derive(Debug, Clone)]
pub struct ContextMenuItem {
    pub label: String,
    pub action: ContextMenuAction,
    pub separator_before: bool,
    pub destructive: bool,
    pub has_chevron: bool,
}

#[derive(Debug, Clone)]
pub struct ContextMenuState {
    pub target: ContextMenuTarget,
    pub items: Vec<ContextMenuItem>,
    pub panel_rect: RectF,
    pub item_rects: Vec<RectF>,
    pub separator_ys: Vec<f32>,
    pub hovered_index: Option<usize>,
}

impl ContextMenuState {
    pub fn open(
        target: ContextMenuTarget,
        anchor_x: f32,
        anchor_y: f32,
        canvas_w: f32,
        canvas_h: f32,
        lang: UiLang,
    ) -> Self {
        let items = build_items(&target, lang);
        let menu_w = MENU_WIDTH_DIP.min((canvas_w - CANVAS_MARGIN_DIP * 2.0).max(120.0));
        let sep_count = items.iter().filter(|i| i.separator_before).count();
        let menu_h = MENU_PADDING_DIP * 2.0
            + (items.len() as f32) * MENU_ITEM_HEIGHT_DIP
            + (sep_count as f32) * MENU_SEPARATOR_HEIGHT_DIP;

        let max_x = (canvas_w - menu_w - CANVAS_MARGIN_DIP).max(CANVAS_MARGIN_DIP);
        let max_y = (canvas_h - menu_h - CANVAS_MARGIN_DIP).max(CANVAS_MARGIN_DIP);

        let raw_x = if anchor_x + menu_w + CANVAS_MARGIN_DIP <= canvas_w {
            anchor_x
        } else {
            anchor_x - menu_w
        };
        let raw_y = if anchor_y + menu_h + CANVAS_MARGIN_DIP <= canvas_h {
            anchor_y
        } else {
            anchor_y - menu_h
        };
        let x = raw_x.clamp(CANVAS_MARGIN_DIP, max_x);
        let y = raw_y.clamp(CANVAS_MARGIN_DIP, max_y);

        let panel_rect = RectF {
            x,
            y,
            w: menu_w,
            h: menu_h,
        };

        let mut cursor_y = y + MENU_PADDING_DIP;
        let mut item_rects = Vec::with_capacity(items.len());
        let mut separator_ys = Vec::with_capacity(sep_count);

        for item in &items {
            if item.separator_before {
                separator_ys.push(cursor_y + MENU_SEPARATOR_HEIGHT_DIP * 0.5);
                cursor_y += MENU_SEPARATOR_HEIGHT_DIP;
            }
            item_rects.push(RectF {
                x: x + MENU_PADDING_DIP,
                y: cursor_y,
                w: menu_w - MENU_PADDING_DIP * 2.0,
                h: MENU_ITEM_HEIGHT_DIP,
            });
            cursor_y += MENU_ITEM_HEIGHT_DIP;
        }

        Self {
            target,
            items,
            panel_rect,
            item_rects,
            separator_ys,
            hovered_index: None,
        }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        self.panel_rect.contains(x, y)
    }

    pub fn hit_test_index(&self, x: f32, y: f32) -> Option<usize> {
        if !self.panel_rect.contains(x, y) {
            return None;
        }
        self.item_rects.iter().position(|r| r.contains(x, y))
    }

    pub fn update_hover(&mut self, x: f32, y: f32) -> bool {
        let next = self.hit_test_index(x, y);
        if next != self.hovered_index {
            self.hovered_index = next;
            return true;
        }
        false
    }
}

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
    for (idx, grp) in app_groups.iter().take(MAX_CONTEXT_APP_GROUPS).enumerate() {
        let label = if grp.contains_app {
            lang.menu_remove_from_group(&grp.name)
        } else {
            lang.menu_add_to_group(&grp.name)
        };
        out.push(item(
            &label,
            ContextMenuAction::ToggleAppGroup(idx),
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

fn build_items(target: &ContextMenuTarget, lang: UiLang) -> Vec<ContextMenuItem> {
    let t = i18n::texts(lang);
    match target {
        ContextMenuTarget::App {
            is_favorite,
            can_move_fav_up,
            can_move_fav_down,
            is_custom,
            is_uwp,
            can_run_as_admin,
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
            }
            out.push(item(
                t.menu_rename_folder,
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
                t.menu_remove_folder,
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
        ContextMenuTarget::Blank => vec![
            item(
                t.menu_add_shortcut_favorites,
                ContextMenuAction::AddShortcutToFavorites,
                false,
                false,
                false,
            ),
            item(
                t.menu_add_shortcut_panel,
                ContextMenuAction::AddShortcutToPanel,
                false,
                false,
                false,
            ),
            item(
                t.menu_add_folder,
                ContextMenuAction::AddFolder,
                false,
                false,
                false,
            ),
            item(
                t.menu_create_app_group,
                ContextMenuAction::CreateAppGroup,
                false,
                false,
                false,
            ),
            item(
                t.menu_refresh_desktop,
                ContextMenuAction::Rescan,
                true,
                false,
                false,
            ),
            item(
                t.menu_open_desktop,
                ContextMenuAction::OpenDesktopDir,
                false,
                false,
                false,
            ),
            item(
                t.menu_collapse_panel,
                ContextMenuAction::HidePanel,
                true,
                false,
                false,
            ),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_clamps_inside_narrow_canvas_bounds() {
        let target = ContextMenuTarget::App {
            name: "微信".to_string(),
            target: r"C:\Users\Public\Desktop\微信.lnk".to_string(),
            is_favorite: true,
            can_move_fav_up: false,
            can_move_fav_down: true,
            is_custom: false,
            is_uwp: false,
            can_run_as_admin: true,
            app_groups: Vec::new(),
        };
        let m = ContextMenuState::open(target, 340.0, 780.0, 360.0, 800.0, UiLang::ZhCn);
        assert!(m.panel_rect.x >= CANVAS_MARGIN_DIP);
        assert!(m.panel_rect.y >= CANVAS_MARGIN_DIP);
        assert!(m.panel_rect.x + m.panel_rect.w <= 360.0 - CANVAS_MARGIN_DIP + 0.5);
        assert!(m.panel_rect.y + m.panel_rect.h <= 800.0 - CANVAS_MARGIN_DIP + 0.5);
        assert_eq!(
            m.items.last().map(|i| i.action),
            Some(ContextMenuAction::MoreSystemOptions)
        );
        assert!(m
            .items
            .iter()
            .any(|i| i.action == ContextMenuAction::MoveFavoriteDown));
        assert!(!m
            .items
            .iter()
            .any(|i| i.action == ContextMenuAction::MoveFavoriteUp));
        assert!(m
            .items
            .iter()
            .any(|i| i.action == ContextMenuAction::HideApp
                && i.label == "从 EdgeWave 隐藏"
                && !i.destructive));
        assert!(!m
            .items
            .iter()
            .any(|i| i.action == ContextMenuAction::MoveToRecycleBin));
    }

    #[test]
    fn custom_app_does_not_offer_recycle_bin_deletion() {
        let target = ContextMenuTarget::App {
            name: "便携工具".to_string(),
            target: r"D:\Tools\app.exe".to_string(),
            is_favorite: false,
            can_move_fav_up: false,
            can_move_fav_down: false,
            is_custom: true,
            is_uwp: false,
            can_run_as_admin: true,
            app_groups: Vec::new(),
        };
        let m = ContextMenuState::open(target, 100.0, 200.0, 360.0, 800.0, UiLang::ZhCn);
        assert!(m
            .items
            .iter()
            .any(|i| i.action == ContextMenuAction::RemoveCustom));
        assert!(!m
            .items
            .iter()
            .any(|i| matches!(
                i.action,
                ContextMenuAction::MoveToRecycleBin | ContextMenuAction::HideApp
            )));
    }

    #[test]
    fn uwp_menu_omits_filesystem_only_actions() {
        let target = ContextMenuTarget::App {
            name: "计算器".to_string(),
            target: r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".to_string(),
            is_favorite: false,
            can_move_fav_up: false,
            can_move_fav_down: false,
            is_custom: false,
            is_uwp: true,
            can_run_as_admin: false,
            app_groups: Vec::new(),
        };
        let m = ContextMenuState::open(target, 100.0, 200.0, 360.0, 800.0, UiLang::ZhCn);
        assert!(!m
            .items
            .iter()
            .any(|i| matches!(
                i.action,
                ContextMenuAction::RevealInExplorer
                    | ContextMenuAction::Properties
                    | ContextMenuAction::MoveToRecycleBin
            )));
        assert!(m.items.iter().any(|i| i.action == ContextMenuAction::Open));
        assert!(m
            .items
            .iter()
            .any(|i| i.action == ContextMenuAction::ToggleFavorite));
        assert!(m
            .items
            .iter()
            .any(|i| i.action == ContextMenuAction::HideApp));
    }

    #[test]
    fn folder_menu_exposes_custom_management_and_safe_remove() {
        let target = ContextMenuTarget::Folder {
            id: "f1".to_string(),
            name: "下载".to_string(),
            path: Some(r"C:\Users\Test\Downloads".to_string()),
            sort_by: FolderSort::Modified,
            can_move_up: false,
            can_move_down: true,
        };
        let m = ContextMenuState::open(target, 120.0, 300.0, 360.0, 800.0, UiLang::ZhCn);
        assert!(m.items.iter().any(|i| i.action == ContextMenuAction::RenameFolder));
        assert!(m
            .items
            .iter()
            .any(|i| i.action == ContextMenuAction::ToggleFolderSort && i.label == "按名称排序"));
        assert!(m.items.iter().any(|i| i.action == ContextMenuAction::AddFolder));
        assert!(m.items.iter().any(|i| i.action == ContextMenuAction::RemoveFolder));
        assert!(m.items.iter().any(|i| i.action == ContextMenuAction::MoveFolderDown));
        assert!(!m.items.iter().any(|i| i.action == ContextMenuAction::MoveFolderUp));
        assert!(!m
            .items
            .iter()
            .any(|i| i.action == ContextMenuAction::MoveToRecycleBin));

        let by_name = ContextMenuTarget::Folder {
            id: "f1".to_string(),
            name: "下载".to_string(),
            path: Some(r"C:\Users\Test\Downloads".to_string()),
            sort_by: FolderSort::Name,
            can_move_up: true,
            can_move_down: false,
        };
        let m2 = ContextMenuState::open(by_name, 120.0, 300.0, 360.0, 800.0, UiLang::ZhCn);
        assert!(m2
            .items
            .iter()
            .any(|i| i.action == ContextMenuAction::ToggleFolderSort
                && i.label == "按修改时间排序"));

        // 虚拟分组（无 path）仍可重命名，但不显示排序切换
        let virtual_grp = ContextMenuTarget::Folder {
            id: "g1".to_string(),
            name: "常用".to_string(),
            path: None,
            sort_by: FolderSort::Modified,
            can_move_up: false,
            can_move_down: false,
        };
        let m3 = ContextMenuState::open(virtual_grp, 120.0, 300.0, 360.0, 800.0, UiLang::ZhCn);
        assert!(m3.items.iter().any(|i| i.action == ContextMenuAction::RenameFolder));
        assert!(!m3
            .items
            .iter()
            .any(|i| i.action == ContextMenuAction::ToggleFolderSort));
    }

    #[test]
    fn hit_test_matches_exact_menu_row() {
        let m = ContextMenuState::open(
            ContextMenuTarget::Blank,
            40.0,
            100.0,
            360.0,
            800.0,
            UiLang::ZhCn,
        );
        let r0 = m.item_rects[0];
        assert_eq!(m.hit_test_index(r0.x + 12.0, r0.y + 10.0), Some(0));
        assert_eq!(m.hit_test_index(0.0, 0.0), None);
    }

    #[test]
    fn english_app_menu_uses_localized_labels() {
        let target = ContextMenuTarget::App {
            name: "微信".to_string(),
            target: r"C:\Users\Public\Desktop\微信.lnk".to_string(),
            is_favorite: true,
            can_move_fav_up: true,
            can_move_fav_down: true,
            is_custom: false,
            is_uwp: false,
            can_run_as_admin: true,
            app_groups: vec![
                AppGroupMenuEntry {
                    id: "g1".to_string(),
                    name: "Work".to_string(),
                    contains_app: false,
                },
                AppGroupMenuEntry {
                    id: "g2".to_string(),
                    name: "Chat".to_string(),
                    contains_app: true,
                },
            ],
        };
        let en = ContextMenuState::open(target.clone(), 100.0, 200.0, 360.0, 800.0, UiLang::EnUs);
        assert_eq!(en.items[0].label, "Open");
        let expected = [
            (ContextMenuAction::RunAsAdmin, "Run as administrator"),
            (ContextMenuAction::ToggleFavorite, "Remove from ★ Favorites"),
            (ContextMenuAction::MoveFavoriteUp, "Move favorite up"),
            (ContextMenuAction::MoveFavoriteToTop, "Move favorite to top"),
            (ContextMenuAction::MoveFavoriteDown, "Move favorite down"),
            (ContextMenuAction::MoveFavoriteToBottom, "Move favorite to bottom"),
            (ContextMenuAction::ToggleAppGroup(0), "Add to: Work"),
            (ContextMenuAction::ToggleAppGroup(1), "Remove: Chat"),
            (ContextMenuAction::CreateAppGroup, "New group with app..."),
            (ContextMenuAction::RevealInExplorer, "Open file location"),
            (ContextMenuAction::CopyPath, "Copy path"),
            (ContextMenuAction::Properties, "Properties"),
            (ContextMenuAction::HideApp, "Hide from EdgeWave"),
            (ContextMenuAction::MoreSystemOptions, "More system options"),
        ];
        for (action, label) in expected {
            assert!(
                en.items.iter().any(|i| i.action == action && i.label == label),
                "missing English label {label}"
            );
        }
        let zh = ContextMenuState::open(target, 100.0, 200.0, 360.0, 800.0, UiLang::ZhCn);
        assert!(zh
            .items
            .iter()
            .any(|i| i.action == ContextMenuAction::HideApp && i.label == "从 EdgeWave 隐藏"));
    }

    #[test]
    fn english_all_menu_variants_fit_without_cjk_or_overflow() {
        let targets = vec![
            ContextMenuTarget::App {
                name: "微信".to_string(),
                target: r"C:\Users\Public\Desktop\微信.lnk".to_string(),
                is_favorite: false,
                can_move_fav_up: false,
                can_move_fav_down: false,
                is_custom: false,
                is_uwp: false,
                can_run_as_admin: true,
                app_groups: vec![AppGroupMenuEntry {
                    id: "g1".to_string(),
                    name: "VeryLongProductivityGroup".to_string(),
                    contains_app: false,
                }],
            },
            ContextMenuTarget::App {
                name: "计算器".to_string(),
                target: r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".to_string(),
                is_favorite: true,
                can_move_fav_up: true,
                can_move_fav_down: true,
                is_custom: true,
                is_uwp: true,
                can_run_as_admin: false,
                app_groups: vec![AppGroupMenuEntry {
                    id: "g2".to_string(),
                    name: "Utilities".to_string(),
                    contains_app: true,
                }],
            },
            ContextMenuTarget::PopoverFile {
                name: "子目录".to_string(),
                path: r"C:\Users\Test\Downloads\子目录".to_string(),
                is_dir: true,
                is_favorite: false,
                parent_app_group_id: None,
            },
            ContextMenuTarget::PopoverFile {
                name: "报告.docx".to_string(),
                path: r"C:\Users\Test\Downloads\报告.docx".to_string(),
                is_dir: false,
                is_favorite: true,
                parent_app_group_id: Some("g1".to_string()),
            },
            ContextMenuTarget::Folder {
                id: "f1".to_string(),
                name: "Downloads".to_string(),
                path: Some(r"C:\Users\Test\Downloads".to_string()),
                sort_by: FolderSort::Modified,
                can_move_up: true,
                can_move_down: true,
            },
            ContextMenuTarget::Blank,
        ];
        for target in targets {
            let m = ContextMenuState::open(target, 100.0, 200.0, 360.0, 800.0, UiLang::EnUs);
            assert!((m.panel_rect.w - MENU_WIDTH_DIP).abs() < 0.01);
            for item in &m.items {
                assert!(
                    !item
                        .label
                        .chars()
                        .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
                    "unexpected CJK in English label: {}",
                    item.label
                );
                assert!(
                    item.label.chars().count() <= 24,
                    "English label too long for compact menu: {} ({} chars)",
                    item.label,
                    item.label.chars().count()
                );
            }
        }
    }
}
