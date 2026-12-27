use crate::core::i18n::UiLang;
use crate::core::model::{FolderSort, RectF};

pub const MENU_WIDTH_DIP: f32 = 212.0;
pub const MENU_PADDING_DIP: f32 = 6.0;
pub const MENU_ITEM_HEIGHT_DIP: f32 = 32.0;
pub const MENU_SEPARATOR_HEIGHT_DIP: f32 = 9.0;
pub const MAX_CONTEXT_APP_GROUPS: usize = 6;
pub const CANVAS_MARGIN_DIP: f32 = 8.0;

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
        can_move_fav_top: bool,
        can_move_fav_bottom: bool,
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
        can_run_as_admin: bool,
        show_open_new_instance: bool,
    },
    Folder {
        id: String,
        name: String,
        path: Option<String>,
        sort_by: FolderSort,
        can_move_up: bool,
        can_move_down: bool,
        can_move_top: bool,
        can_move_bottom: bool,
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
    AddCustomLink,
    OpenSettings,
    OpenSettingsContent,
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
    pub viewport_rect: RectF,
    pub item_rects: Vec<RectF>,
    pub separator_ys: Vec<f32>,
    pub hovered_index: Option<usize>,
    pub scroll_offset: f32,
    pub max_scroll: f32,
}

impl ContextMenuState {
    /// 兼容既有纯逻辑单测的默认入口（无任务栏工作区缩进）；生产路径走 `open_in_work_area`。
    #[allow(dead_code)]
    pub fn open(
        target: ContextMenuTarget,
        anchor_x: f32,
        anchor_y: f32,
        canvas_w: f32,
        canvas_h: f32,
        lang: UiLang,
    ) -> Self {
        Self::open_in_work_area(
            target, anchor_x, anchor_y, canvas_w, canvas_h, 0.0, 0.0, lang,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn open_in_work_area(
        target: ContextMenuTarget,
        anchor_x: f32,
        anchor_y: f32,
        canvas_w: f32,
        canvas_h: f32,
        work_top: f32,
        work_bottom: f32,
        lang: UiLang,
    ) -> Self {
        let items = build_items(&target, lang);
        let menu_w = MENU_WIDTH_DIP.min((canvas_w - CANVAS_MARGIN_DIP * 2.0).max(120.0));
        let sep_count = items.iter().filter(|i| i.separator_before).count();
        let content_height = MENU_PADDING_DIP * 2.0
            + (items.len() as f32) * MENU_ITEM_HEIGHT_DIP
            + (sep_count as f32) * MENU_SEPARATOR_HEIGHT_DIP;

        let min_y = work_top + CANVAS_MARGIN_DIP;
        let safe_bottom = (canvas_h - work_bottom - CANVAS_MARGIN_DIP)
            .max(min_y + MENU_ITEM_HEIGHT_DIP + MENU_PADDING_DIP * 2.0);
        let avail_h = (safe_bottom - min_y).max(MENU_ITEM_HEIGHT_DIP + MENU_PADDING_DIP * 2.0);
        let menu_h = content_height.min(avail_h);
        let max_x = (canvas_w - menu_w - CANVAS_MARGIN_DIP).max(CANVAS_MARGIN_DIP);
        let max_y = (safe_bottom - menu_h).max(min_y);

        let raw_x = if anchor_x + menu_w + CANVAS_MARGIN_DIP <= canvas_w {
            anchor_x
        } else {
            anchor_x - menu_w
        };
        let raw_y = if anchor_y + menu_h <= safe_bottom {
            anchor_y
        } else {
            anchor_y - menu_h
        };
        let x = raw_x.clamp(CANVAS_MARGIN_DIP, max_x);
        let y = raw_y.clamp(min_y, max_y);

        let panel_rect = RectF {
            x,
            y,
            w: menu_w,
            h: menu_h,
        };
        let viewport_rect = RectF {
            x: x + MENU_PADDING_DIP,
            y: y + MENU_PADDING_DIP,
            w: (menu_w - MENU_PADDING_DIP * 2.0).max(0.0),
            h: (menu_h - MENU_PADDING_DIP * 2.0).max(0.0),
        };
        let max_scroll = (content_height - menu_h).max(0.0);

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
            viewport_rect,
            item_rects,
            separator_ys,
            hovered_index: None,
            scroll_offset: 0.0,
            max_scroll,
        }
    }

    pub fn with_app_id(mut self, app_id: Option<String>) -> Self {
        self.app_id = app_id;
        self
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        self.panel_rect.contains(x, y)
    }

    pub fn item_visual_rect(&self, idx: usize) -> Option<RectF> {
        self.item_rects.get(idx).map(|r| RectF {
            y: r.y - self.scroll_offset,
            ..*r
        })
    }

    pub fn separator_visual_y(&self, sep_y: f32) -> f32 {
        sep_y - self.scroll_offset
    }

    pub fn hit_test_index(&self, x: f32, y: f32) -> Option<usize> {
        if !self.viewport_rect.contains(x, y) {
            return None;
        }
        (0..self.items.len()).find(|&idx| {
            self.item_visual_rect(idx).is_some_and(|r| r.contains(x, y))
        })
    }

    pub fn scroll_by(&mut self, delta_dip: f32) -> bool {
        let next = (self.scroll_offset + delta_dip).clamp(0.0, self.max_scroll);
        if (next - self.scroll_offset).abs() > 1e-4 {
            self.scroll_offset = next;
            return true;
        }
        false
    }

    pub fn ensure_index_visible(&mut self, idx: usize) -> bool {
        let Some(r) = self.item_visual_rect(idx) else {
            return false;
        };
        let top = self.viewport_rect.y;
        let bottom = top + self.viewport_rect.h;
        let delta = if r.y < top {
            r.y - top
        } else if r.y + r.h > bottom {
            (r.y + r.h) - bottom
        } else {
            0.0
        };
        if delta == 0.0 {
            return false;
        }
        self.scroll_by(delta)
    }

    pub fn move_selection(&mut self, delta: i32) -> bool {
        let len = self.items.len();
        if len == 0 {
            return false;
        }
        let next = match self.hovered_index {
            Some(cur) => ((cur as isize + delta as isize).rem_euclid(len as isize)) as usize,
            None => {
                if delta < 0 {
                    len - 1
                } else {
                    0
                }
            }
        };
        let changed = self.hovered_index != Some(next);
        self.hovered_index = Some(next);
        let scrolled = self.ensure_index_visible(next);
        changed || scrolled
    }

    pub fn select_edge(&mut self, to_end: bool) -> bool {
        let len = self.items.len();
        if len == 0 {
            return false;
        }
        let next = if to_end { len - 1 } else { 0 };
        let changed = self.hovered_index != Some(next);
        self.hovered_index = Some(next);
        let scrolled = self.ensure_index_visible(next);
        changed || scrolled
    }

    pub fn scrollbar_thumb_rect(&self) -> Option<RectF> {
        if self.max_scroll <= 0.0 || self.viewport_rect.h <= 0.0 {
            return None;
        }
        let track_h = self.viewport_rect.h;
        let total_inner_h = (track_h + self.max_scroll).max(1.0);
        let thumb_h = (track_h * track_h / total_inner_h).max(24.0).min(track_h);
        let ratio = (self.scroll_offset / self.max_scroll).clamp(0.0, 1.0);
        Some(RectF {
            x: self.viewport_rect.x + self.viewport_rect.w - 4.0,
            y: self.viewport_rect.y + (track_h - thumb_h) * ratio,
            w: 3.0,
            h: thumb_h,
        })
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
#[cfg(test)]
mod scroll_tests;
