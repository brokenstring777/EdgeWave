use crate::core::model::RectF;

pub const MENU_WIDTH_DIP: f32 = 212.0;
pub const MENU_PADDING_DIP: f32 = 6.0;
pub const MENU_ITEM_HEIGHT_DIP: f32 = 32.0;
pub const MENU_SEPARATOR_HEIGHT_DIP: f32 = 9.0;
const CANVAS_MARGIN_DIP: f32 = 8.0;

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
    },
    PopoverFile {
        name: String,
        path: String,
        is_dir: bool,
        is_favorite: bool,
    },
    Folder {
        id: String,
        path: Option<String>,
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
    PinSubfolder,
    HideApp,
    RemoveCustom,
    RevealInExplorer,
    OpenFolder,
    AddFolder,
    RemoveFolder,
    MoveFolderUp,
    MoveFolderDown,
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
    ) -> Self {
        let items = build_items(&target);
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

fn build_items(target: &ContextMenuTarget) -> Vec<ContextMenuItem> {
    match target {
        ContextMenuTarget::App {
            is_favorite,
            can_move_fav_up,
            can_move_fav_down,
            is_custom,
            is_uwp,
            can_run_as_admin,
            ..
        } => {
            if *is_uwp {
                let mut out = vec![
                    item("打开", ContextMenuAction::Open, false, false, false),
                    item(
                        if *is_favorite {
                            "从 ★ 常用移除"
                        } else {
                            "固定到 ★ 常用"
                        },
                        ContextMenuAction::ToggleFavorite,
                        true,
                        false,
                        false,
                    ),
                ];
                if *is_favorite && *can_move_fav_up {
                    out.push(item(
                        "上移常用",
                        ContextMenuAction::MoveFavoriteUp,
                        false,
                        false,
                        false,
                    ));
                }
                if *is_favorite && *can_move_fav_down {
                    out.push(item(
                        "下移常用",
                        ContextMenuAction::MoveFavoriteDown,
                        false,
                        false,
                        false,
                    ));
                }
                out.push(item("复制应用路径", ContextMenuAction::CopyPath, false, false, false));
                if *is_custom {
                    out.push(item(
                        "从面板移除此快捷方式",
                        ContextMenuAction::RemoveCustom,
                        true,
                        true,
                        false,
                    ));
                } else {
                    out.push(item(
                        "从 EdgeWave 隐藏",
                        ContextMenuAction::HideApp,
                        true,
                        false,
                        false,
                    ));
                }
                return out;
            }

            let mut out = vec![item("打开", ContextMenuAction::Open, false, false, false)];
            if *can_run_as_admin {
                out.push(item(
                    "以管理员身份运行",
                    ContextMenuAction::RunAsAdmin,
                    false,
                    false,
                    false,
                ));
            }
            out.push(item(
                if *is_favorite {
                    "从 ★ 常用移除"
                } else {
                    "固定到 ★ 常用"
                },
                ContextMenuAction::ToggleFavorite,
                true,
                false,
                false,
            ));
            if *is_favorite && *can_move_fav_up {
                out.push(item(
                    "上移常用",
                    ContextMenuAction::MoveFavoriteUp,
                    false,
                    false,
                    false,
                ));
            }
            if *is_favorite && *can_move_fav_down {
                out.push(item(
                    "下移常用",
                    ContextMenuAction::MoveFavoriteDown,
                    false,
                    false,
                    false,
                ));
            }
            out.push(item(
                "打开文件所在位置",
                ContextMenuAction::RevealInExplorer,
                false,
                false,
                false,
            ));
            out.push(item(
                "复制路径",
                ContextMenuAction::CopyPath,
                false,
                false,
                false,
            ));
            if *is_custom {
                out.push(item(
                    "从面板移除此快捷方式",
                    ContextMenuAction::RemoveCustom,
                    true,
                    true,
                    false,
                ));
            } else {
                out.push(item(
                    "属性",
                    ContextMenuAction::Properties,
                    true,
                    false,
                    false,
                ));
                out.push(item(
                    "从 EdgeWave 隐藏",
                    ContextMenuAction::HideApp,
                    false,
                    false,
                    false,
                ));
            }
            if *is_custom {
                out.push(item(
                    "属性",
                    ContextMenuAction::Properties,
                    false,
                    false,
                    false,
                ));
            }
            out.push(item(
                "更多系统选项",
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
            ..
        } => {
            let mut out = vec![item("打开", ContextMenuAction::Open, false, false, false)];
            if *is_dir {
                out.push(item(
                    "固定为常用文件夹",
                    ContextMenuAction::PinSubfolder,
                    true,
                    false,
                    false,
                ));
            } else {
                out.push(item(
                    if *is_favorite {
                        "从 ★ 常用移除"
                    } else {
                        "固定到 ★ 常用"
                    },
                    ContextMenuAction::ToggleFavorite,
                    true,
                    false,
                    false,
                ));
            }
            out.push(item(
                "打开文件所在位置",
                ContextMenuAction::RevealInExplorer,
                false,
                false,
                false,
            ));
            out.push(item("复制路径", ContextMenuAction::CopyPath, false, false, false));
            out.push(item("属性", ContextMenuAction::Properties, true, false, false));
            out.push(item(
                "移至回收站",
                ContextMenuAction::MoveToRecycleBin,
                false,
                true,
                false,
            ));
            out.push(item(
                "更多系统选项",
                ContextMenuAction::MoreSystemOptions,
                true,
                false,
                true,
            ));
            out
        }
        ContextMenuTarget::Folder {
            path,
            can_move_up,
            can_move_down,
            ..
        } => {
            let mut out = Vec::new();
            if path.is_some() {
                out.push(item(
                    "打开文件夹",
                    ContextMenuAction::OpenFolder,
                    false,
                    false,
                    false,
                ));
            }
            out.push(item(
                "添加常用文件夹...",
                ContextMenuAction::AddFolder,
                path.is_some(),
                false,
                false,
            ));
            if *can_move_up {
                out.push(item(
                    "上移一位",
                    ContextMenuAction::MoveFolderUp,
                    false,
                    false,
                    false,
                ));
            }
            if *can_move_down {
                out.push(item(
                    "下移一位",
                    ContextMenuAction::MoveFolderDown,
                    false,
                    false,
                    false,
                ));
            }
            out.push(item(
                "从 ★ 移除此文件夹",
                ContextMenuAction::RemoveFolder,
                true,
                true,
                false,
            ));
            if path.is_some() {
                out.push(item("复制路径", ContextMenuAction::CopyPath, true, false, false));
                out.push(item("属性", ContextMenuAction::Properties, false, false, false));
                out.push(item(
                    "更多系统选项",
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
                "添加快捷方式到 ★ 常用...",
                ContextMenuAction::AddShortcutToFavorites,
                false,
                false,
                false,
            ),
            item(
                "添加快捷方式到面板...",
                ContextMenuAction::AddShortcutToPanel,
                false,
                false,
                false,
            ),
            item(
                "添加常用文件夹...",
                ContextMenuAction::AddFolder,
                false,
                false,
                false,
            ),
            item(
                "刷新桌面图标",
                ContextMenuAction::Rescan,
                true,
                false,
                false,
            ),
            item(
                "打开桌面文件夹",
                ContextMenuAction::OpenDesktopDir,
                false,
                false,
                false,
            ),
            item(
                "收起面板",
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
        };
        let m = ContextMenuState::open(target, 340.0, 780.0, 360.0, 800.0);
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
        };
        let m = ContextMenuState::open(target, 100.0, 200.0, 360.0, 800.0);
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
        };
        let m = ContextMenuState::open(target, 100.0, 200.0, 360.0, 800.0);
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
            path: Some(r"C:\Users\Test\Downloads".to_string()),
            can_move_up: false,
            can_move_down: true,
        };
        let m = ContextMenuState::open(target, 120.0, 300.0, 360.0, 800.0);
        assert!(m.items.iter().any(|i| i.action == ContextMenuAction::AddFolder));
        assert!(m.items.iter().any(|i| i.action == ContextMenuAction::RemoveFolder));
        assert!(m.items.iter().any(|i| i.action == ContextMenuAction::MoveFolderDown));
        assert!(!m.items.iter().any(|i| i.action == ContextMenuAction::MoveFolderUp));
        assert!(!m
            .items
            .iter()
            .any(|i| i.action == ContextMenuAction::MoveToRecycleBin));
    }

    #[test]
    fn hit_test_matches_exact_menu_row() {
        let m = ContextMenuState::open(ContextMenuTarget::Blank, 40.0, 100.0, 360.0, 800.0);
        let r0 = m.item_rects[0];
        assert_eq!(m.hit_test_index(r0.x + 12.0, r0.y + 10.0), Some(0));
        assert_eq!(m.hit_test_index(0.0, 0.0), None);
    }
}
