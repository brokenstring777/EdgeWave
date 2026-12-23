use crate::core::model::RectF;
use crate::core::wave_physics::RAIL_COUNT;

mod ambient;
mod hit;
mod popover;

pub use self::ambient::{AmbientLayout, OnboardingLayout};
#[allow(unused_imports)]
pub use self::popover::{PopoverInput, PopoverLayout, PopoverRowLayout};
use self::popover::build_popover;

pub const BASE_PANEL_WIDTH_DIP: f32 = 360.0;
pub const POPOVER_PANEL_WIDTH_DIP: f32 = 620.0;
pub const RAIL_WIDTH_DIP: f32 = 44.0;
pub const RAIL_LIST_GAP_DIP: f32 = 14.0;
pub const LIST_WIDTH_DIP: f32 = 256.0;
pub const ROW_TEXT_RIGHT_PAD_DIP: f32 = 18.0;
pub const ROW_HEIGHT_DIP: f32 = 42.0;
pub const ICON_SIZE_DIP: f32 = 26.0;
pub const RAIL_MAX_WAVE_OFFSET_DIP: f32 = 6.0;
pub const RAIL_TAB_WIDTH_DIP: f32 = 34.0;
pub const SEARCH_ICON_SIZE_DIP: f32 = 30.0;
pub const FOLDER_SECTION_GAP_DIP: f32 = 14.0;
pub const GROUP_HEADER_HEIGHT_DIP: f32 = 26.0;

pub const POPOVER_WIDTH_DIP: f32 = 252.0;
pub const POPOVER_GAP_DIP: f32 = 16.0;
pub const POPOVER_HEADER_H_DIP: f32 = 40.0;
pub const POPOVER_ROW_H_DIP: f32 = 36.0;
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
            PanelSide::Right => 16.0,
            PanelSide::Left => 34.0,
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
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitTarget {
    None,
    RailSlot(usize),
    AppRow(String),
    FolderRow(String),
    PopoverOpenDirButton,
    PopoverManageGroupButton,
    PopoverFileRow(usize),
    ContextMenuItem(usize),
    SearchButton,
    TopBarField,
    TopBarAction,
    EmptySwitchAppsMode,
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
    pub rail_rect: RectF,
    pub rail_slot_centers: [f32; RAIL_COUNT],
    pub rail_slot_height: f32,
    pub list_clip_rect: RectF,
    pub top_bar_rect: Option<RectF>,
    pub top_bar_action_rect: Option<RectF>,
    pub search_icon_rect: Option<RectF>,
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
        _is_scrubbing: bool, _wave_offset_active: f32, app_ids: &[String], folder_ids: &[String],
        scroll_offset: f32, popover_input: Option<PopoverInput<'_>>, top_bar_active: bool,
        pin_list_to_top: bool, rail_list_gap_dip: f32,
    ) -> Self {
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
        let list_top_safe = if top_bar_active {
            top_safe + TOP_BAR_HEIGHT_DIP + TOP_BAR_GAP_DIP
        } else {
            top_safe
        };
        let safe_h = (bottom_safe - list_top_safe).max(ROW_HEIGHT_DIP * 2.0);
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
        let apps_h = app_ids.len() as f32 * ROW_HEIGHT_DIP;
        let gap_h = if show_folders && !app_ids.is_empty() {
            FOLDER_SECTION_GAP_DIP
        } else {
            0.0
        };
        let folders_h = if show_folders {
            folder_ids.len() as f32 * ROW_HEIGHT_DIP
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
            rows.push(build_row(id.clone(), list_x, cursor_y, false));
            cursor_y += ROW_HEIGHT_DIP;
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
                rows.push(build_row(id.clone(), list_x, cursor_y, true));
                cursor_y += ROW_HEIGHT_DIP;
            }
        }

        let popover = popover_input.map(|pi| {
            let folder_anchor_y = rows
                .iter()
                .find(|r| r.is_folder && r.id == pi.folder_id)
                .map(|r| r.rect.y + r.rect.h * 0.5)
                .unwrap_or(height_dip * 0.5);
            build_popover(width_dip, height_dip, side, list_x, folder_anchor_y, pi)
        });

        Self {
            side,
            width_dip,
            height_dip,
            rail_rect,
            rail_slot_centers,
            rail_slot_height: slot_h,
            list_clip_rect,
            top_bar_rect,
            top_bar_action_rect,
            search_icon_rect,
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

    /// 按显示器上下工作区缩进（如顶部或厚底部任务栏）安全避让放大镜、顶栏胶囊与列表裁剪区。
    /// 常规底部任务栏下 `top_inset_dip == 0.0` 且 `bottom_safe` 已高于任务栏时保持零改动。
    pub fn clamp_vertical_safe_insets(&mut self, top_inset_dip: f32, bottom_inset_dip: f32) {
        let top = top_inset_dip.max(0.0);
        let bot = bottom_inset_dip.max(0.0);
        if top <= 0.0 && bot <= 0.0 {
            return;
        }
        let orig_clip_h = self.list_clip_rect.h;
        if top > 0.0 {
            let min_top_y = top + 8.0;
            if let Some(ref mut icon) = self.search_icon_rect {
                if min_top_y > icon.y {
                    icon.y = min_top_y;
                }
            }
            let mut top_bar_dy = 0.0f32;
            if let Some(ref mut bar) = self.top_bar_rect {
                if min_top_y > bar.y {
                    top_bar_dy = min_top_y - bar.y;
                    bar.y = min_top_y;
                }
            }
            if top_bar_dy > 0.0 {
                if let Some(ref mut action) = self.top_bar_action_rect {
                    action.y += top_bar_dy;
                }
            }
            let min_list_top = if let Some(bar) = self.top_bar_rect {
                if top_bar_dy > 0.0 {
                    bar.y + bar.h + TOP_BAR_GAP_DIP
                } else {
                    min_top_y
                }
            } else if let Some(icon) = self.search_icon_rect {
                (icon.y + icon.h + 8.0).max(min_top_y)
            } else {
                min_top_y
            };
            let cur_top = self.list_clip_rect.y + 4.0;
            let clip_shift = (min_list_top - cur_top).max(0.0);
            if clip_shift > 0.0 {
                self.list_clip_rect.y += clip_shift;
                self.list_clip_rect.h =
                    (self.list_clip_rect.h - clip_shift).max(ROW_HEIGHT_DIP * 2.0);
            }
            let row_top = self
                .header_rect
                .map(|hr| hr.y)
                .or_else(|| self.rows.first().map(|r| r.rect.y));
            if let Some(rt) = row_top {
                let row_shift = if rt >= cur_top {
                    (min_list_top - rt).max(0.0)
                } else {
                    clip_shift
                };
                if row_shift > 0.0 {
                    if let Some(ref mut hr) = self.header_rect {
                        hr.y += row_shift;
                    }
                    for row in &mut self.rows {
                        row.rect.y += row_shift;
                        row.icon_rect.y += row_shift;
                        row.text_rect.y += row_shift;
                    }
                    if let Some(ref mut dy) = self.divider_y {
                        *dy += row_shift;
                    }
                }
            }
        }
        if bot > 0.0 {
            let max_bot_y = (self.height_dip - bot - 8.0).max(0.0);
            let cur_bot = self.list_clip_rect.y + self.list_clip_rect.h - 4.0;
            if cur_bot > max_bot_y {
                self.list_clip_rect.h =
                    (max_bot_y - self.list_clip_rect.y + 4.0).max(ROW_HEIGHT_DIP * 2.0);
            }
        }
        if self.list_clip_rect.h < orig_clip_h - f32::EPSILON && !self.rows.is_empty() {
            let first_top = self.header_rect.map(|h| h.y).unwrap_or(self.rows[0].rect.y);
            let last_bot = self
                .rows
                .last()
                .map(|r| r.rect.y + r.rect.h)
                .unwrap_or(first_top);
            let content_h = (last_bot - first_top).max(0.0);
            let new_safe_h = (self.list_clip_rect.h - 8.0).max(ROW_HEIGHT_DIP * 2.0);
            self.max_scroll = (content_h - new_safe_h).max(0.0);
        }
        if let Some(ref mut pop) = self.popover {
            popover::clamp_popover_vertical(pop, self.height_dip, top, bot);
        }
    }

    /// 计算空列表提示块与可选「切换为应用模式」胶囊按钮矩形，供绘制、命中与 SetWindowRgn 共用。
    pub fn apply_empty_state(&mut self, can_switch_apps: bool) {
        let block_x = self.list_clip_rect.x + 24.0;
        let max_w = (self.list_clip_rect.x + self.list_clip_rect.w - block_x - 8.0).max(0.0);
        let block_w = 240.0_f32.min(max_w);
        let text_h = 66.0;
        let btn_gap = 12.0;
        let btn_h = 30.0;
        let btn_w = 156.0_f32.min(block_w);
        let total_h = if can_switch_apps {
            text_h + btn_gap + btn_h
        } else {
            text_h
        };
        let min_y = self.list_clip_rect.y + 10.0;
        let max_y = (self.list_clip_rect.y + self.list_clip_rect.h - total_h).max(min_y);
        let base_y = if let Some(first_row) = self.rows.first() {
            (first_row.rect.y - total_h - 12.0).clamp(min_y, max_y)
        } else {
            (self.height_dip * 0.42).clamp(min_y, max_y)
        };
        self.empty_state_rect = Some(RectF {
            x: block_x,
            y: base_y,
            w: block_w,
            h: total_h,
        });
        self.empty_switch_apps_btn = can_switch_apps.then_some(RectF {
            x: block_x,
            y: base_y + text_h + btn_gap,
            w: btn_w,
            h: btn_h,
        });
    }

}

pub(super) fn build_row(id: String, list_x: f32, y: f32, is_folder: bool) -> RowLayout {
    let rect = RectF {
        x: list_x,
        y,
        w: LIST_WIDTH_DIP,
        h: ROW_HEIGHT_DIP,
    };
    let icon_y = y + (ROW_HEIGHT_DIP - ICON_SIZE_DIP) * 0.5;
    let icon_rect = RectF {
        x: list_x + 8.0,
        y: icon_y,
        w: ICON_SIZE_DIP,
        h: ICON_SIZE_DIP,
    };
    let text_rect = RectF {
        x: icon_rect.x + icon_rect.w + 12.0,
        y,
        w: LIST_WIDTH_DIP - (8.0 + ICON_SIZE_DIP + 12.0 + ROW_TEXT_RIGHT_PAD_DIP),
        h: ROW_HEIGHT_DIP,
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
