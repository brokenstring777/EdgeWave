use crate::core::i18n::UiLang;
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
        show_open_new_instance: bool,
        has_custom_icon: bool,
        has_working_dir: bool,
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
    Blank {
        is_desktop_only: bool,
        panel_pinned: bool,
    },
}

impl ContextMenuTarget {
    pub fn file_path(&self) -> Option<&str> {
        match self {
            Self::App { target, .. } => Some(target.as_str()),
            Self::PopoverFile { path, .. } => Some(path.as_str()),
            Self::Folder { path, .. } => path.as_deref(),
            Self::Blank { .. } => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMenuAction {
    Open,
    OpenNewInstance,
    RunAsAdmin,
    ToggleFavorite,
    MoveFavoriteUp,
    MoveFavoriteDown,
    MoveFavoriteToTop,
    MoveFavoriteToBottom,
    ToggleAppGroup(usize),
    CreateAppGroup,
    LaunchAppGroup,
    ManageGroupMembers,
    RemoveFromCurrentGroup,
    PinSubfolder,
    HideApp,
    RemoveCustom,
    RevealInExplorer,
    OpenFolder,
    OpenInTerminal,
    AddFolder,
    RenameFolder,
    ToggleFolderSort,
    RemoveFolder,
    MoveFolderUp,
    MoveFolderDown,
    MoveFolderToTop,
    MoveFolderToBottom,
    CopyPath,
    CopyFile,
    EditAppAliases,
    EditCustomArgs,
    EditCustomLink,
    SetCustomWorkingDir,
    ClearCustomWorkingDir,
    ChooseCustomIcon,
    RestoreDefaultIcon,
    ReextractIcon,
    Properties,
    MoveToRecycleBin,
    MoreSystemOptions,
    AddShortcutToFavorites,
    AddShortcutToPanel,
    Rescan,
    OpenDesktopDir,
    ShowShortcutHelp,
    TogglePinPanel,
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
    pub app_id: Option<String>,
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
            app_id: None,
            items,
            panel_rect,
            item_rects,
            separator_ys,
            hovered_index: None,
        }
    }

    pub fn with_app_id(mut self, app_id: Option<String>) -> Self {
        self.app_id = app_id;
        self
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

mod builder;
use self::builder::build_items;

#[cfg(test)]
mod tests;
