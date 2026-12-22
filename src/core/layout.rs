use crate::core::model::RectF;
use crate::core::wave_physics::RAIL_COUNT;

pub const BASE_PANEL_WIDTH_DIP: f32 = 360.0;
pub const POPOVER_PANEL_WIDTH_DIP: f32 = 620.0;
pub const RAIL_WIDTH_DIP: f32 = 44.0;
pub const RAIL_LIST_GAP_DIP: f32 = 12.0;
pub const LIST_WIDTH_DIP: f32 = 256.0;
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
pub struct OnboardingLayout {
    pub card_rect: RectF,
    pub title_rect: RectF,
    pub tip_rects: [RectF; 3],
    pub tray_hint_rect: RectF,
    pub button_rect: RectF,
}

impl OnboardingLayout {
    pub fn compute(width_dip: f32, height_dip: f32, side: PanelSide) -> Self {
        let card_w = 276.0_f32.min((width_dip - RAIL_WIDTH_DIP - 18.0).max(200.0));
        let card_h = 224.0;
        let list_x = match side {
            PanelSide::Left => RAIL_WIDTH_DIP + RAIL_LIST_GAP_DIP,
            PanelSide::Right => (width_dip - RAIL_WIDTH_DIP - RAIL_LIST_GAP_DIP - LIST_WIDTH_DIP).max(8.0),
        };
        let raw_x = list_x - 6.0;
        let min_x = match side {
            PanelSide::Left => RAIL_WIDTH_DIP + 6.0,
            PanelSide::Right => 8.0,
        };
        let max_x = match side {
            PanelSide::Left => (width_dip - card_w - 8.0).max(min_x),
            PanelSide::Right => (width_dip - RAIL_WIDTH_DIP - 6.0 - card_w).max(min_x),
        };
        let x = raw_x.clamp(min_x, max_x);
        let y = (height_dip * 0.5 - card_h * 0.5).clamp(24.0, (height_dip - card_h - 24.0).max(24.0));
        let card_rect = RectF {
            x,
            y,
            w: card_w,
            h: card_h,
        };
        let inner_x = x + 18.0;
        let inner_w = (card_w - 36.0).max(120.0);
        let title_rect = RectF {
            x: inner_x,
            y: y + 18.0,
            w: inner_w,
            h: 28.0,
        };
        let tip_rects = [
            RectF {
                x: inner_x,
                y: y + 58.0,
                w: inner_w,
                h: 24.0,
            },
            RectF {
                x: inner_x,
                y: y + 84.0,
                w: inner_w,
                h: 24.0,
            },
            RectF {
                x: inner_x,
                y: y + 110.0,
                w: inner_w,
                h: 24.0,
            },
        ];
        let tray_hint_rect = RectF {
            x: inner_x,
            y: y + 142.0,
            w: inner_w,
            h: 20.0,
        };
        let btn_w = 112.0;
        let btn_h = 34.0;
        let button_rect = RectF {
            x: x + (card_w - btn_w) * 0.5,
            y: y + card_h - btn_h - 18.0,
            w: btn_w,
            h: btn_h,
        };
        Self {
            card_rect,
            title_rect,
            tip_rects,
            tray_hint_rect,
            button_rect,
        }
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

#[derive(Debug, Clone)]
pub struct PopoverRowLayout {
    pub index: usize,
    pub rect: RectF,
    pub icon_rect: RectF,
    pub text_rect: RectF,
}

#[derive(Debug, Clone)]
pub struct PopoverLayout {
    pub panel_rect: RectF,
    pub title_rect: RectF,
    pub open_dir_btn: Option<RectF>,
    pub divider_y: f32,
    pub list_clip_rect: RectF,
    pub scroll_offset: f32,
    pub max_scroll: f32,
    pub rows: Vec<PopoverRowLayout>,
}

#[derive(Debug, Clone)]
pub struct AmbientLayout {
    pub clock_rect: RectF,
    pub date_rect: RectF,
    pub divider_y: f32,
    pub rows: Vec<RowLayout>,
}

#[derive(Debug, Clone, Copy)]
pub struct PopoverInput<'a> {
    pub folder_id: &'a str,
    pub item_count: usize,
    pub has_open_dir: bool,
    pub scroll_offset: f32,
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
        width_dip: f32,
        height_dip: f32,
        side: PanelSide,
        active_slot: usize,
        _is_scrubbing: bool,
        _wave_offset_active: f32,
        app_ids: &[String],
        folder_ids: &[String],
        scroll_offset: f32,
        popover_input: Option<PopoverInput<'_>>,
        top_bar_active: bool,
        pin_list_to_top: bool,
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
            PanelSide::Left => RAIL_WIDTH_DIP + RAIL_LIST_GAP_DIP,
            PanelSide::Right => (rail_x - RAIL_LIST_GAP_DIP - LIST_WIDTH_DIP).max(0.0),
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

        let show_folders = !pin_list_to_top && active_slot == 0 && !folder_ids.is_empty();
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

    /// 壁纸欣赏模式专用极简布局：无字母轨、无暗幕，仅在触发侧安全居中排布细体时钟、日期与置顶常用应用。
    pub fn compute_ambient(
        width_dip: f32,
        height_dip: f32,
        side: PanelSide,
        app_ids: &[String],
    ) -> Self {
        let mut frame = Self::compute(
            width_dip,
            height_dip,
            side,
            0,
            false,
            0.0,
            &[],
            &[],
            0.0,
            None,
            false,
            false,
        );

        let content_x = match side {
            PanelSide::Left => 32.0,
            PanelSide::Right => (width_dip - LIST_WIDTH_DIP - 32.0).max(16.0),
        };
        let visible_count = app_ids.len().min(6);
        let clock_h = 58.0;
        let date_h = 24.0;
        let gap_after_date = 18.0;
        let rows_h = visible_count as f32 * ROW_HEIGHT_DIP;
        let total_h = clock_h + date_h + if visible_count > 0 { gap_after_date + rows_h } else { 0.0 };

        let top_safe = height_dip * 0.14;
        let bot_safe = height_dip * 0.86;
        let start_y = (height_dip * 0.46 - total_h * 0.5)
            .clamp(top_safe, (bot_safe - total_h).max(top_safe));

        let clock_rect = RectF {
            x: content_x + 6.0,
            y: start_y,
            w: LIST_WIDTH_DIP - 12.0,
            h: clock_h,
        };
        let date_rect = RectF {
            x: content_x + 8.0,
            y: start_y + clock_h,
            w: LIST_WIDTH_DIP - 16.0,
            h: date_h,
        };
        let divider_y = start_y + clock_h + date_h + 8.0;
        let mut rows = Vec::with_capacity(visible_count);
        let mut ry = start_y + clock_h + date_h + gap_after_date;
        for id in app_ids.iter().take(visible_count) {
            rows.push(build_row(id.clone(), content_x, ry, false));
            ry += ROW_HEIGHT_DIP;
        }

        frame.ambient = Some(AmbientLayout {
            clock_rect,
            date_rect,
            divider_y,
            rows,
        });
        frame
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

    pub fn rail_slot_for_y(&self, y: f32) -> usize {
        let mut best_idx = 0;
        let mut best_dist = f32::MAX;
        for (i, &cy) in self.rail_slot_centers.iter().enumerate() {
            let d = (cy - y).abs();
            if d < best_dist {
                best_dist = d;
                best_idx = i;
            }
        }
        best_idx
    }

    pub fn is_in_rail_band(&self, x: f32, y: f32) -> bool {
        let pad = 6.0;
        let x_hit = match self.side {
            PanelSide::Left => x >= 0.0 && x <= RAIL_WIDTH_DIP + pad,
            PanelSide::Right => x >= self.rail_rect.x - pad && x <= self.width_dip,
        };
        x_hit && y >= self.rail_rect.y && y <= self.rail_rect.y + self.rail_rect.h
    }

    pub fn hit_test(&self, x: f32, y: f32) -> HitTarget {
        if let Some(amb) = &self.ambient {
            for row in &amb.rows {
                if row.rect.contains(x, y) {
                    return HitTarget::AppRow(row.id.clone());
                }
            }
            return HitTarget::None;
        }

        if let Some(pop) = &self.popover {
            if let Some(btn) = pop.open_dir_btn {
                if btn.contains(x, y) {
                    return HitTarget::PopoverOpenDirButton;
                }
            }
            if pop.list_clip_rect.contains(x, y) {
                for row in &pop.rows {
                    if row.rect.contains(x, y) {
                        return HitTarget::PopoverFileRow(row.index);
                    }
                }
            }
            if pop.panel_rect.contains(x, y) {
                return HitTarget::None;
            }
        }

        if self.is_in_rail_band(x, y) {
            return HitTarget::RailSlot(self.rail_slot_for_y(y));
        }

        if let Some(bar) = self.top_bar_rect {
            if bar.contains(x, y) {
                if let Some(action) = self.top_bar_action_rect {
                    if action.contains(x, y) {
                        return HitTarget::TopBarAction;
                    }
                }
                return HitTarget::TopBarField;
            }
        }

        if let Some(btn) = self.search_icon_rect {
            if btn.contains(x, y) {
                return HitTarget::SearchButton;
            }
        }

        if self.list_clip_rect.contains(x, y) {
            if let Some(btn) = self.empty_switch_apps_btn {
                if btn.contains(x, y) {
                    return HitTarget::EmptySwitchAppsMode;
                }
            }
            for row in &self.rows {
                if row.rect.contains(x, y) {
                    return if row.is_folder {
                        HitTarget::FolderRow(row.id.clone())
                    } else {
                        HitTarget::AppRow(row.id.clone())
                    };
                }
            }
        }

        HitTarget::None
    }
}

fn build_popover(
    width_dip: f32,
    height_dip: f32,
    side: PanelSide,
    list_x: f32,
    anchor_y: f32,
    input: PopoverInput<'_>,
) -> PopoverLayout {
    let pop_x = match side {
        PanelSide::Left => (list_x + LIST_WIDTH_DIP + POPOVER_GAP_DIP)
            .min((width_dip - POPOVER_WIDTH_DIP - 12.0).max(0.0)),
        PanelSide::Right => (list_x - POPOVER_GAP_DIP - POPOVER_WIDTH_DIP).max(12.0),
    };

    let top_min = height_dip * 0.10;
    let bot_max = height_dip * 0.90;
    let max_h = (bot_max - top_min).max(POPOVER_HEADER_H_DIP + POPOVER_ROW_H_DIP * 2.0);
    let max_visible_rows = (((max_h - POPOVER_HEADER_H_DIP - 18.0) / POPOVER_ROW_H_DIP).floor() as usize).max(1);
    let visible_rows = input.item_count.min(max_visible_rows);
    let body_h = if visible_rows == 0 {
        48.0
    } else {
        visible_rows as f32 * POPOVER_ROW_H_DIP
    };
    let panel_h = (POPOVER_HEADER_H_DIP + body_h + 16.0).min(max_h);
    let panel_y = (anchor_y - panel_h * 0.5).clamp(top_min, (bot_max - panel_h).max(top_min));

    let panel_rect = RectF {
        x: pop_x,
        y: panel_y,
        w: POPOVER_WIDTH_DIP,
        h: panel_h,
    };

    let open_dir_btn = input.has_open_dir.then_some(RectF {
        x: pop_x + POPOVER_WIDTH_DIP - 98.0,
        y: panel_y + 8.0,
        w: 88.0,
        h: 24.0,
    });
    let title_w = if input.has_open_dir {
        POPOVER_WIDTH_DIP - 122.0
    } else {
        POPOVER_WIDTH_DIP - 24.0
    };
    let title_rect = RectF {
        x: pop_x + 14.0,
        y: panel_y + 6.0,
        w: title_w.max(60.0),
        h: 28.0,
    };
    let divider_y = panel_y + POPOVER_HEADER_H_DIP;
    let list_top = divider_y + 6.0;
    let list_bottom = (panel_y + panel_h - 8.0).max(list_top + POPOVER_ROW_H_DIP);
    let viewport_h = (list_bottom - list_top).max(POPOVER_ROW_H_DIP);
    let content_h = input.item_count as f32 * POPOVER_ROW_H_DIP;
    let max_scroll = (content_h - viewport_h).max(0.0);
    let scroll_offset = input.scroll_offset.clamp(0.0, max_scroll);
    let list_clip_rect = RectF {
        x: pop_x + 4.0,
        y: divider_y + 4.0,
        w: POPOVER_WIDTH_DIP - 8.0,
        h: (panel_y + panel_h - 6.0 - (divider_y + 4.0)).max(POPOVER_ROW_H_DIP),
    };

    let mut rows = Vec::with_capacity(input.item_count);
    for i in 0..input.item_count {
        let ry = list_top + (i as f32) * POPOVER_ROW_H_DIP - scroll_offset;
        let rect = RectF {
            x: pop_x + 8.0,
            y: ry,
            w: POPOVER_WIDTH_DIP - 16.0,
            h: POPOVER_ROW_H_DIP,
        };
        let icon_y = ry + (POPOVER_ROW_H_DIP - POPOVER_ICON_SIZE_DIP) * 0.5;
        let icon_rect = RectF {
            x: rect.x + 8.0,
            y: icon_y,
            w: POPOVER_ICON_SIZE_DIP,
            h: POPOVER_ICON_SIZE_DIP,
        };
        let text_rect = RectF {
            x: icon_rect.x + icon_rect.w + 10.0,
            y: ry,
            w: rect.w - (8.0 + POPOVER_ICON_SIZE_DIP + 10.0 + 8.0),
            h: POPOVER_ROW_H_DIP,
        };
        rows.push(PopoverRowLayout {
            index: i,
            rect,
            icon_rect,
            text_rect,
        });
    }

    PopoverLayout {
        panel_rect,
        title_rect,
        open_dir_btn,
        divider_y,
        list_clip_rect,
        scroll_offset,
        max_scroll,
        rows,
    }
}

fn build_row(id: String, list_x: f32, y: f32, is_folder: bool) -> RowLayout {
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
        w: LIST_WIDTH_DIP - (8.0 + ICON_SIZE_DIP + 12.0 + 18.0),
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
mod tests {
    use super::*;

    #[test]
    fn left_and_right_layouts_mirror_cleanly() {
        let apps = vec!["a1".to_string(), "a2".to_string()];
        let left = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, false, false);
        let right = LayoutFrame::compute(360.0, 800.0, PanelSide::Right, 0, false, 0.0, &apps, &[], 0.0, None, false, false);

        assert_eq!(left.rail_rect.x, 0.0);
        assert_eq!(right.rail_rect.x, 360.0 - RAIL_WIDTH_DIP);
        assert!(left.rows[0].rect.x > left.rail_rect.x);
        assert!(right.rows[0].rect.x + right.rows[0].rect.w < right.rail_rect.x);
    }

    #[test]
    fn letter_group_anchors_near_active_rail_slot_and_clamps() {
        let apps = vec!["w1".to_string(), "w2".to_string()];
        let frame = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 23, true, 18.0, &apps, &[], 0.0, None, false, false);
        let slot_y = frame.rail_slot_centers[23];
        let list_mid = (frame.rows.first().unwrap().rect.y + frame.rows.last().unwrap().rect.y + ROW_HEIGHT_DIP) * 0.5;
        assert!((list_mid - slot_y).abs() < 60.0);
        assert!(frame.rows.last().unwrap().rect.y + ROW_HEIGHT_DIP <= 800.0 * 0.88 + 1.0);
    }

    #[test]
    fn hit_test_distinguishes_rail_apps_folders_and_popover() {
        let apps = vec!["app1".to_string()];
        let folders = vec!["dir1".to_string()];
        let pop = PopoverInput {
            folder_id: "dir1",
            item_count: 3,
            has_open_dir: true,
            scroll_offset: 0.0,
        };
        let left = LayoutFrame::compute(620.0, 800.0, PanelSide::Left, 0, false, 0.0, &apps, &folders, 0.0, Some(pop), false, false);
        let p = left.popover.as_ref().unwrap();
        assert!(p.panel_rect.x > left.rows[1].rect.x + left.rows[1].rect.w);
        let btn = p.open_dir_btn.unwrap();
        assert_eq!(left.hit_test(btn.x + 10.0, btn.y + 10.0), HitTarget::PopoverOpenDirButton);
        let r0 = p.rows[0].rect;
        assert_eq!(left.hit_test(r0.x + 10.0, r0.y + 10.0), HitTarget::PopoverFileRow(0));

        // 右侧模式弹出层应镜像到主列表左侧
        let right = LayoutFrame::compute(620.0, 800.0, PanelSide::Right, 0, false, 0.0, &apps, &folders, 0.0, Some(pop), false, false);
        let pr = right.popover.as_ref().unwrap();
        assert!(pr.panel_rect.x + pr.panel_rect.w < right.rows[1].rect.x);
    }

    #[test]
    fn popover_open_folder_button_fits_english_label_without_title_overlap() {
        let pop = PopoverInput {
            folder_id: "dir1",
            item_count: 1,
            has_open_dir: true,
            scroll_offset: 0.0,
        };
        let frame = LayoutFrame::compute(620.0, 800.0, PanelSide::Left, 0, false, 0.0, &[], &["dir1".to_string()], 0.0, Some(pop), false, false);
        let p = frame.popover.as_ref().unwrap();
        let btn = p.open_dir_btn.unwrap();
        assert!(btn.w >= 88.0);
        assert!(p.title_rect.x + p.title_rect.w <= btn.x - 8.0);
    }

    #[test]
    fn popover_scroll_keeps_all_items_and_clips_hit_test_to_viewport() {
        let pop_top = PopoverInput {
            folder_id: "dir1",
            item_count: 30,
            has_open_dir: true,
            scroll_offset: 0.0,
        };
        let f_top = LayoutFrame::compute(
            620.0,
            800.0,
            PanelSide::Left,
            0,
            false,
            0.0,
            &[],
            &["dir1".to_string()],
            0.0,
            Some(pop_top),
            false,
            false,
        );
        let p_top = f_top.popover.as_ref().unwrap();
        assert_eq!(p_top.rows.len(), 30);
        assert!(p_top.max_scroll > 0.0);
        let last_offscreen = p_top.rows[29].rect;
        assert_ne!(
            f_top.hit_test(last_offscreen.x + 12.0, last_offscreen.y + 12.0),
            HitTarget::PopoverFileRow(29)
        );

        let pop_bot = PopoverInput {
            folder_id: "dir1",
            item_count: 30,
            has_open_dir: true,
            scroll_offset: p_top.max_scroll + 200.0,
        };
        let f_bot = LayoutFrame::compute(
            620.0,
            800.0,
            PanelSide::Left,
            0,
            false,
            0.0,
            &[],
            &["dir1".to_string()],
            0.0,
            Some(pop_bot),
            false,
            false,
        );
        let p_bot = f_bot.popover.as_ref().unwrap();
        assert!((p_bot.scroll_offset - p_top.max_scroll).abs() < 0.01);
        let r_last = p_bot.rows[29].rect;
        assert_eq!(
            f_bot.hit_test(r_last.x + 12.0, r_last.y + 12.0),
            HitTarget::PopoverFileRow(29)
        );
        // 第 0 行已滚出顶部视口，标题区命中不能误命中第 0 行
        let r0 = p_bot.rows[0].rect;
        assert_ne!(
            f_bot.hit_test(r0.x + 12.0, r0.y + 12.0),
            HitTarget::PopoverFileRow(0)
        );
    }

    #[test]
    fn search_top_bar_pins_results_below_capsule() {
        let apps = vec!["wx".to_string(), "qq".to_string()];
        let frame = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, true, true);
        let bar = frame.top_bar_rect.expect("search bar rect");
        let action = frame.top_bar_action_rect.expect("top bar action rect");
        assert!(frame.rows[0].rect.y >= bar.y + bar.h + TOP_BAR_GAP_DIP - 0.5);
        assert!((action.w - TOP_BAR_ACTION_WIDTH_DIP).abs() < 1e-4);
        assert_eq!(frame.hit_test(bar.x + 10.0, bar.y + 10.0), HitTarget::TopBarField);
        assert_eq!(
            frame.hit_test(bar.x + bar.w * 0.5, bar.y + bar.h * 0.5),
            HitTarget::TopBarField
        );
        assert_eq!(
            frame.hit_test(action.x + 10.0, action.y + 10.0),
            HitTarget::TopBarAction
        );
        assert_ne!(frame.hit_test(bar.x + 10.0, bar.y + 10.0), HitTarget::SearchButton);
        assert_ne!(frame.hit_test(action.x + 10.0, action.y + 10.0), HitTarget::SearchButton);
    }

    #[test]
    fn apply_empty_state_positions_and_hit_tests() {
        let mut no_rows = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 0, false, 0.0, &[], &[], 0.0, None, false, false);
        no_rows.apply_empty_state(true);
        let block = no_rows.empty_state_rect.expect("empty state rect");
        let btn = no_rows.empty_switch_apps_btn.expect("switch apps button");
        assert!(block.x >= no_rows.list_clip_rect.x);
        assert!(block.x + block.w <= no_rows.list_clip_rect.x + no_rows.list_clip_rect.w);
        assert!(block.y >= no_rows.list_clip_rect.y);
        assert!(block.y + block.h <= no_rows.list_clip_rect.y + no_rows.list_clip_rect.h);
        assert!(btn.y >= block.y + 66.0);
        assert!(btn.y + btn.h <= block.y + block.h + 0.5);
        assert_eq!(no_rows.hit_test(btn.x + 12.0, btn.y + 12.0), HitTarget::EmptySwitchAppsMode);
        assert_eq!(no_rows.hit_test(block.x + 12.0, block.y + 12.0), HitTarget::None);

        let folders = vec!["f1".to_string()];
        let mut with_folder = LayoutFrame::compute(360.0, 800.0, PanelSide::Right, 0, false, 0.0, &[], &folders, 0.0, None, false, false);
        with_folder.apply_empty_state(false);
        let block2 = with_folder.empty_state_rect.expect("empty state rect with folder");
        assert!(with_folder.empty_switch_apps_btn.is_none());
        assert!(block2.y + block2.h <= with_folder.rows[0].rect.y);
        assert_eq!(with_folder.hit_test(block2.x + 12.0, block2.y + 12.0), HitTarget::None);
    }

    #[test]
    fn ambient_layout_places_clock_and_clickable_favorite_rows() {
        let apps = vec!["a1".to_string(), "a2".to_string()];
        let frame = LayoutFrame::compute_ambient(360.0, 800.0, PanelSide::Left, &apps);
        let amb = frame.ambient.as_ref().expect("ambient layout");
        assert_eq!(amb.rows.len(), 2);
        assert!(amb.rows[0].rect.y > amb.date_rect.y + amb.date_rect.h);
        let r0 = amb.rows[0].rect;
        assert_eq!(frame.hit_test(r0.x + 10.0, r0.y + 10.0), HitTarget::AppRow("a1".to_string()));
    }

    #[test]
    fn rail_tab_and_clamped_wave_never_overlap_app_list_or_icons() {
        let apps = vec!["a1".to_string(), "a2".to_string()];
        let left = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 5, true, 18.0, &apps, &[], 0.0, None, false, false);
        let tab_left = rail_tab_rect(left.rail_rect, left.rail_slot_centers[5], left.rail_slot_height, 18.0);
        assert!(tab_left.x + tab_left.w < left.rows[0].rect.x);
        assert!(tab_left.x + tab_left.w < left.rows[0].icon_rect.x);
        assert!((tab_left.x + tab_left.w * 0.5 - (left.rail_rect.x + left.rail_rect.w * 0.5 + RAIL_MAX_WAVE_OFFSET_DIP)).abs() < 0.01);

        let right = LayoutFrame::compute(360.0, 800.0, PanelSide::Right, 5, true, -18.0, &apps, &[], 0.0, None, false, false);
        let tab_right = rail_tab_rect(right.rail_rect, right.rail_slot_centers[5], right.rail_slot_height, -18.0);
        assert!(tab_right.x > right.rows[0].rect.x + right.rows[0].rect.w);
        assert!(tab_right.x > right.rows[0].icon_rect.x + right.rows[0].icon_rect.w);
        assert!((tab_right.x + tab_right.w * 0.5 - (right.rail_rect.x + right.rail_rect.w * 0.5 - RAIL_MAX_WAVE_OFFSET_DIP)).abs() < 0.01);
    }

    #[test]
    fn search_icon_button_appears_only_in_normal_mode() {
        let apps = vec!["a1".to_string()];
        let normal = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, false, false);
        let icon = normal.search_icon_rect.expect("normal mode search icon");
        assert_eq!(normal.hit_test(icon.x + 8.0, icon.y + 8.0), HitTarget::SearchButton);

        let search_mode = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, true, true);
        assert!(search_mode.search_icon_rect.is_none());
    }

    #[test]
    fn onboarding_card_stays_inside_canvas_and_avoids_rail() {
        let left = OnboardingLayout::compute(360.0, 800.0, PanelSide::Left);
        assert!(left.card_rect.x >= RAIL_WIDTH_DIP);
        assert!(left.card_rect.x + left.card_rect.w <= 360.0);

        let right = OnboardingLayout::compute(360.0, 800.0, PanelSide::Right);
        assert!(right.card_rect.x >= 0.0);
        assert!(right.card_rect.x + right.card_rect.w <= 360.0 - RAIL_WIDTH_DIP);
        assert!(left.card_rect.w >= 276.0);
        assert!(left.tip_rects[0].w >= 240.0);
        assert!(left.title_rect.w >= 240.0);
        assert!(left.button_rect.w >= 112.0);
    }

    #[test]
    fn clamp_vertical_safe_insets_avoids_top_and_thick_bottom_taskbar() {
        let apps = vec!["a1".to_string(), "a2".to_string()];

        // 常规底部任务栏：top_inset=0, bot_inset=48 @ 800 DIP 零变化
        let base = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, false, false);
        let mut with_bottom = base.clone();
        with_bottom.clamp_vertical_safe_insets(0.0, 48.0);
        assert_eq!(with_bottom.search_icon_rect, base.search_icon_rect);
        assert_eq!(with_bottom.list_clip_rect, base.list_clip_rect);
        assert_eq!(with_bottom.rows[0].rect, base.rows[0].rect);

        // 顶部任务栏 48 DIP @ 较矮屏：放大镜严格下移至 >= 48.0
        let mut normal_top = LayoutFrame::compute(360.0, 500.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, false, false);
        normal_top.clamp_vertical_safe_insets(48.0, 0.0);
        let icon = normal_top.search_icon_rect.expect("search icon");
        assert!(icon.y >= 48.0);
        assert!(normal_top.list_clip_rect.y + 4.0 >= icon.y + icon.h + 8.0 - 0.1);

        // 顶部任务栏 48 DIP @ 常规 800 DIP：search_icon_rect 与 top_bar_rect 均 >= 48.0
        let mut normal_800 = base;
        normal_800.clamp_vertical_safe_insets(48.0, 0.0);
        assert!(normal_800.search_icon_rect.unwrap().y >= 48.0);

        // 搜索顶栏 + 顶部任务栏超过原 top_safe：顶栏、操作按钮、列表裁剪区与首行同步下移
        let mut search_top = LayoutFrame::compute(360.0, 600.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, true, true);
        let orig_bar_y = search_top.top_bar_rect.unwrap().y;
        search_top.clamp_vertical_safe_insets(96.0, 0.0);
        let bar = search_top.top_bar_rect.unwrap();
        let action = search_top.top_bar_action_rect.unwrap();
        assert!(bar.y > orig_bar_y && bar.y >= 96.0 + 8.0);
        assert!((action.y - bar.y).abs() < 0.01);
        assert!(search_top.list_clip_rect.y + 4.0 >= bar.y + bar.h + TOP_BAR_GAP_DIP - 0.1);
        assert!(search_top.rows[0].rect.y >= bar.y + bar.h + TOP_BAR_GAP_DIP - 0.1);

        // 较矮屏幕 + 厚底部任务栏：list_clip_rect 底部收敛避让任务栏
        let mut thick_bot = LayoutFrame::compute(360.0, 500.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, false, false);
        thick_bot.clamp_vertical_safe_insets(0.0, 96.0);
        assert!(thick_bot.list_clip_rect.y + thick_bot.list_clip_rect.h - 4.0 <= 500.0 - 96.0 - 8.0 + 0.1);
    }

    #[test]
    fn clamp_vertical_safe_insets_preserves_scroll_offset_and_updates_max_scroll() {
        let long_apps: Vec<String> = (0..25).map(|i| format!("app-{i}")).collect();

        // 顶部 48 DIP @ 600 DIP 高度，已向下滚动 84.0 DIP
        let base = LayoutFrame::compute(360.0, 600.0, PanelSide::Left, 0, false, 0.0, &long_apps, &[], 84.0, None, false, false);
        let base_top_offset = (base.list_clip_rect.y + 4.0) - base.header_rect.unwrap().y;
        assert!((base_top_offset - 84.0).abs() < 0.01);

        let mut top_48 = base.clone();
        top_48.clamp_vertical_safe_insets(48.0, 0.0);
        let top_48_offset = (top_48.list_clip_rect.y + 4.0) - top_48.header_rect.unwrap().y;
        assert!((top_48_offset - 84.0).abs() < 0.01);
        assert!(top_48.max_scroll >= base.max_scroll);

        // 顶部 96 DIP：裁剪区与行同步下移，完整保留 84.0 DIP 滚动偏移且 max_scroll 随可视高度缩小而增大
        let mut top_96 = base.clone();
        top_96.clamp_vertical_safe_insets(96.0, 0.0);
        let top_96_offset = (top_96.list_clip_rect.y + 4.0) - top_96.header_rect.unwrap().y;
        assert!((top_96_offset - 84.0).abs() < 0.01);
        assert!(top_96.list_clip_rect.h < base.list_clip_rect.h);
        assert!(top_96.max_scroll > base.max_scroll);

        let expected_content_h = (top_96.rows.last().unwrap().rect.y + top_96.rows.last().unwrap().rect.h)
            - top_96.header_rect.unwrap().y;
        let expected_safe_h = (top_96.list_clip_rect.h - 8.0).max(ROW_HEIGHT_DIP * 2.0);
        assert!((top_96.max_scroll - (expected_content_h - expected_safe_h).max(0.0)).abs() < 0.01);
    }
}
