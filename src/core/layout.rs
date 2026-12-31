use crate::core::config::ListDensity;
use crate::core::model::RectF;
use crate::core::wave_physics::RAIL_COUNT;

mod ambient;
mod hit;
mod insets;
mod music;
mod popover;

pub use self::ambient::{AmbientLayout, OnboardingLayout};
pub use self::music::MusicStripLayout;
#[allow(unused_imports)]
pub use self::popover::{PopoverInput, PopoverLayout, PopoverRowLayout};
use self::popover::build_popover;

pub const BASE_PANEL_WIDTH_DIP: f32 = 360.0;
pub const POPOVER_PANEL_WIDTH_DIP: f32 = 620.0;
pub const RAIL_WIDTH_DIP: f32 = 44.0;
pub const RAIL_LIST_GAP_DIP: f32 = 14.0;
pub const LIST_WIDTH_DIP: f32 = 256.0;
pub const ROW_TEXT_RIGHT_PAD_DIP: f32 = 18.0;
#[allow(dead_code)]
pub const ROW_HEIGHT_DIP: f32 = 42.0;
#[allow(dead_code)]
pub const ICON_SIZE_DIP: f32 = 26.0;
pub const RAIL_MAX_WAVE_OFFSET_DIP: f32 = 6.0;
pub const RAIL_TAB_WIDTH_DIP: f32 = 34.0;
pub const SEARCH_ICON_SIZE_DIP: f32 = 30.0;
pub const FOLDER_SECTION_GAP_DIP: f32 = 14.0;
pub const GROUP_HEADER_HEIGHT_DIP: f32 = 26.0;

pub const POPOVER_WIDTH_DIP: f32 = 252.0;
pub const POPOVER_GAP_DIP: f32 = 16.0;
pub const POPOVER_HEADER_H_DIP: f32 = 40.0;
#[allow(dead_code)]
pub const POPOVER_ROW_H_DIP: f32 = 36.0;
#[allow(dead_code)]
pub const POPOVER_ICON_SIZE_DIP: f32 = 22.0;
pub const TOP_BAR_HEIGHT_DIP: f32 = 40.0;
pub const TOP_BAR_GAP_DIP: f32 = 10.0;
pub const TOP_BAR_ACTION_WIDTH_DIP: f32 = 44.0;

/// 统一计算字母轨与主列表间距（单一真相源），供布局、引导卡、Toast 与悬浮气泡共用。
pub fn effective_rail_list_gap_dip(side: PanelSide, rail_scrub_bubble: bool) -> f32 {
    if !rail_scrub_bubble {
        RAIL_LIST_GAP_DIP
    } else {
        match side {
            PanelSide::Right => 38.0,
            PanelSide::Left => 38.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelSide {
    Left,
    Right,
}

impl PanelSide {
    pub fn from_config(side: &str) -> Self {
        if side.eq_ignore_ascii_case("right") {
            Self::Right
        } else {
            Self::Left
        }
    }

    pub fn as_config_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    pub fn dir(self) -> f32 {
        match self {
            Self::Left => 1.0,
            Self::Right => -1.0,
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitTarget {
    None,
    RailSlot(usize),
    AppRow(String),
    FolderRow(String),
    PopoverBackButton,
    PopoverFilterButton,
    PopoverFilterField,
    PopoverFilterClear,
    PopoverSortToggleButton,
    PopoverOpenDirButton,
    PopoverLaunchGroupButton,
    PopoverManageGroupButton,
    PopoverFileRow(usize),
    ContextMenuItem(usize),
    SearchButton,
    PinButton,
    MusicStrip,
    MusicPrev,
    MusicPlayPause,
    MusicNext,
    TopBarField,
    TopBarAction,
    EmptySwitchAppsMode,
    AmbientClockArea,
    OnboardingDismiss,
}

/// 将字母轨水平凸出量严格收敛在玻璃轨安全宽度内，避免侵入应用列表区。
pub fn clamp_rail_wave_offset(offset: f32) -> f32 {
    offset.clamp(-RAIL_MAX_WAVE_OFFSET_DIP, RAIL_MAX_WAVE_OFFSET_DIP)
}

/// 计算青音字母轨滑块矩形：水平中心与当前激活字母的实际波浪偏移严格同步。
pub fn rail_tab_rect(
    rail_rect: RectF,
    tab_center_y: f32,
    slot_height: f32,
    active_wave_offset: f32,
) -> RectF {
    let rail_cx = rail_rect.x + rail_rect.w * 0.5 + clamp_rail_wave_offset(active_wave_offset);
    let tab_h = (slot_height + 6.0).clamp(24.0, 34.0);
    RectF {
        x: rail_cx - RAIL_TAB_WIDTH_DIP * 0.5,
        y: tab_center_y - tab_h * 0.5,
        w: RAIL_TAB_WIDTH_DIP,
        h: tab_h,
    }
}

#[derive(Debug, Clone)]
pub struct RowLayout {
    pub id: String,
    pub rect: RectF,
    pub icon_rect: RectF,
    pub text_rect: RectF,
    pub is_folder: bool,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct LayoutFrame {
    pub side: PanelSide,
    pub width_dip: f32,
    pub height_dip: f32,
    pub row_height_dip: f32,
    pub icon_size_dip: f32,
    pub rail_rect: RectF,
    pub list_x: f32,
    pub rail_slot_centers: [f32; RAIL_COUNT],
    pub rail_slot_height: f32,
    pub list_clip_rect: RectF,
    pub top_bar_rect: Option<RectF>,
    pub top_bar_action_rect: Option<RectF>,
    pub search_icon_rect: Option<RectF>,
    pub pin_icon_rect: Option<RectF>,
    pub music_strip_rect: Option<RectF>,
    pub music_strip: Option<MusicStripLayout>,
    pub empty_state_rect: Option<RectF>,
    pub empty_switch_apps_btn: Option<RectF>,
    pub header_rect: Option<RectF>,
    pub divider_y: Option<f32>,
    pub rows: Vec<RowLayout>,
    pub max_scroll: f32,
    pub active_slot: usize,
    pub popover: Option<PopoverLayout>,
    pub ambient: Option<AmbientLayout>,
}

impl LayoutFrame {
    #[allow(clippy::too_many_arguments)]
    pub fn compute(
        width_dip: f32, height_dip: f32, side: PanelSide, active_slot: usize,
        is_scrubbing: bool, wave_offset_active: f32, app_ids: &[String], folder_ids: &[String],
        scroll_offset: f32, popover_input: Option<PopoverInput<'_>>, top_bar_active: bool, pin_list_to_top: bool,
    ) -> Self {
        Self::compute_with_gap(
            width_dip, height_dip, side, active_slot, is_scrubbing, wave_offset_active,
            app_ids, folder_ids, scroll_offset, popover_input, top_bar_active, pin_list_to_top,
            RAIL_LIST_GAP_DIP,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn compute_with_gap(
        width_dip: f32, height_dip: f32, side: PanelSide, active_slot: usize,
        is_scrubbing: bool, wave_offset_active: f32, app_ids: &[String], folder_ids: &[String],
        scroll_offset: f32, popover_input: Option<PopoverInput<'_>>, top_bar_active: bool,
        pin_list_to_top: bool, rail_list_gap_dip: f32,
    ) -> Self {
        Self::compute_with_density(
            width_dip, height_dip, side, active_slot, is_scrubbing, wave_offset_active,
            app_ids, folder_ids, scroll_offset, popover_input, top_bar_active, pin_list_to_top,
            rail_list_gap_dip, ListDensity::Cozy,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn compute_with_density(
        width_dip: f32, height_dip: f32, side: PanelSide, active_slot: usize,
        _is_scrubbing: bool, _wave_offset_active: f32, app_ids: &[String], folder_ids: &[String],
        scroll_offset: f32, popover_input: Option<PopoverInput<'_>>, top_bar_active: bool,
        pin_list_to_top: bool, rail_list_gap_dip: f32, density: ListDensity,
    ) -> Self {
        let row_h = density.row_height_dip();
        let icon_size = density.icon_size_dip();
        let rail_x = match side {
            PanelSide::Left => 0.0,
            PanelSide::Right => (width_dip - RAIL_WIDTH_DIP).max(0.0),
        };
        let rail_top = height_dip * 0.14;
        let rail_bottom = height_dip * 0.86;
        let rail_h = (rail_bottom - rail_top).max(RAIL_COUNT as f32 * 10.0);
        let slot_h = rail_h / (RAIL_COUNT as f32);

        let mut rail_slot_centers = [0.0f32; RAIL_COUNT];
        for (i, center) in rail_slot_centers.iter_mut().enumerate() {
            *center = rail_top + (i as f32 + 0.5) * slot_h;
        }
        let rail_rect = RectF {
            x: rail_x,
            y: rail_top - slot_h * 0.5,
            w: RAIL_WIDTH_DIP,
            h: rail_h + slot_h,
        };

        let list_x = match side {
            PanelSide::Left => RAIL_WIDTH_DIP + rail_list_gap_dip,
            PanelSide::Right => (rail_x - rail_list_gap_dip - LIST_WIDTH_DIP).max(0.0),
        };
        let top_safe = height_dip * 0.12;
        let bottom_safe = height_dip * 0.88;
        let top_bar_rect = top_bar_active.then_some(RectF {
            x: list_x,
            y: top_safe,
            w: LIST_WIDTH_DIP,
            h: TOP_BAR_HEIGHT_DIP,
        });
        let top_bar_action_rect = top_bar_rect.map(|bar| RectF {
            x: bar.x + bar.w - TOP_BAR_ACTION_WIDTH_DIP,
            y: bar.y,
            w: TOP_BAR_ACTION_WIDTH_DIP,
            h: bar.h,
        });
        let search_icon_rect = (!top_bar_active && !pin_list_to_top).then_some({
            let sx = match side {
                PanelSide::Left => list_x + LIST_WIDTH_DIP - SEARCH_ICON_SIZE_DIP - 4.0,
                PanelSide::Right => list_x + 4.0,
            };
            RectF {
                x: sx,
                y: (top_safe - SEARCH_ICON_SIZE_DIP - 10.0).max(16.0),
                w: SEARCH_ICON_SIZE_DIP,
                h: SEARCH_ICON_SIZE_DIP,
            }
        });
        let pin_icon_rect = search_icon_rect.map(|search| {
            let px = match side {
                PanelSide::Left => search.x - SEARCH_ICON_SIZE_DIP - 6.0,
                PanelSide::Right => search.x + SEARCH_ICON_SIZE_DIP + 6.0,
            };
            RectF {
                x: px,
                y: search.y,
                w: SEARCH_ICON_SIZE_DIP,
                h: SEARCH_ICON_SIZE_DIP,
            }
        });
        let list_top_safe = if top_bar_active {
            top_safe + TOP_BAR_HEIGHT_DIP + TOP_BAR_GAP_DIP
        } else if let Some(icon) = search_icon_rect {
            top_safe.max(icon.y + icon.h + 8.0)
        } else {
            top_safe
        };
        let safe_h = (bottom_safe - list_top_safe).max(row_h * 2.0);
        let list_clip_rect = RectF {
            x: list_x - 16.0,
            y: list_top_safe - 4.0,
            w: LIST_WIDTH_DIP + 32.0,
            h: safe_h + 8.0,
        };

        let show_folders = (pin_list_to_top || active_slot == 0) && !folder_ids.is_empty();
        let show_header = !pin_list_to_top && (active_slot > 0 || !app_ids.is_empty());
        let header_h = if show_header {
            GROUP_HEADER_HEIGHT_DIP
        } else {
            0.0
        };
        let apps_h = app_ids.len() as f32 * row_h;
        let gap_h = if show_folders && !app_ids.is_empty() {
            FOLDER_SECTION_GAP_DIP
        } else {
            0.0
        };
        let folders_h = if show_folders {
            folder_ids.len() as f32 * row_h
        } else {
            0.0
        };
        let content_h = header_h + apps_h + gap_h + folders_h;
        let max_scroll = (content_h - safe_h).max(0.0);
        let clamped_scroll = scroll_offset.clamp(0.0, max_scroll);

        let anchor_y = if active_slot == 0 {
            height_dip * 0.5
        } else {
            rail_slot_centers[active_slot.min(RAIL_COUNT - 1)]
        };
        let y_start = if pin_list_to_top || content_h >= safe_h {
            list_top_safe - clamped_scroll
        } else {
            (anchor_y - content_h * 0.5)
                .clamp(list_top_safe, (bottom_safe - content_h).max(list_top_safe))
        };

        let mut cursor_y = y_start;
        let header_rect = if show_header {
            let r = RectF {
                x: list_x + 8.0,
                y: cursor_y,
                w: LIST_WIDTH_DIP - 16.0,
                h: GROUP_HEADER_HEIGHT_DIP,
            };
            cursor_y += GROUP_HEADER_HEIGHT_DIP;
            Some(r)
        } else {
            None
        };

        let mut rows = Vec::with_capacity(app_ids.len() + if show_folders { folder_ids.len() } else { 0 });
        for id in app_ids {
            rows.push(build_row(id.clone(), list_x, cursor_y, row_h, icon_size, false));
            cursor_y += row_h;
        }

        let divider_y = if show_folders && !app_ids.is_empty() {
            let dy = cursor_y + FOLDER_SECTION_GAP_DIP * 0.5;
            cursor_y += FOLDER_SECTION_GAP_DIP;
            Some(dy)
        } else {
            None
        };

        if show_folders {
            for id in folder_ids {
                rows.push(build_row(id.clone(), list_x, cursor_y, row_h, icon_size, true));
                cursor_y += row_h;
            }
        }

        let popover = popover_input.map(|pi| {
            let folder_anchor_y = rows
                .iter()
                .find(|r| r.is_folder && r.id == pi.folder_id)
                .map(|r| r.rect.y + r.rect.h * 0.5)
                .unwrap_or(height_dip * 0.5);
            build_popover(width_dip, height_dip, side, list_x, folder_anchor_y, pi, density)
        });

        Self {
            side,
            width_dip,
            height_dip,
            row_height_dip: row_h,
            icon_size_dip: icon_size,
            rail_rect,
            list_x,
            rail_slot_centers,
            rail_slot_height: slot_h,
            list_clip_rect,
            top_bar_rect,
            top_bar_action_rect,
            search_icon_rect,
            pin_icon_rect,
            music_strip_rect: None,
            music_strip: None,
            empty_state_rect: None,
            empty_switch_apps_btn: None,
            header_rect,
            divider_y,
            rows,
            max_scroll,
            active_slot,
            popover,
            ambient: None,
        }
    }
}

pub(super) fn build_row(
    id: String,
    list_x: f32,
    y: f32,
    row_h: f32,
    icon_size: f32,
    is_folder: bool,
) -> RowLayout {
    let rect = RectF {
        x: list_x,
        y,
        w: LIST_WIDTH_DIP,
        h: row_h,
    };
    let icon_y = y + (row_h - icon_size) * 0.5;
    let icon_rect = RectF {
        x: list_x + 8.0,
        y: icon_y,
        w: icon_size,
        h: icon_size,
    };
    let text_rect = RectF {
        x: icon_rect.x + icon_rect.w + 12.0,
        y,
        w: LIST_WIDTH_DIP - (8.0 + icon_size + 12.0 + ROW_TEXT_RIGHT_PAD_DIP),
        h: row_h,
    };
    RowLayout {
        id,
        rect,
        icon_rect,
        text_rect,
        is_folder,
    }
}

#[cfg(test)]
mod tests;
