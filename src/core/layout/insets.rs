use super::{popover, LayoutFrame, RectF, TOP_BAR_GAP_DIP};
use crate::core::wave_physics::RAIL_COUNT;

impl LayoutFrame {
    /// 按显示器上下工作区缩进（如顶部或厚底部任务栏）安全避让放大镜、图钉按钮、顶栏胶囊与列表裁剪区。
    /// 常规底部任务栏下 `top_inset_dip == 0.0` 且 `bottom_safe` 已高于任务栏时保持零改动。
    pub fn clamp_vertical_safe_insets(&mut self, top_inset_dip: f32, bottom_inset_dip: f32) {
        let top = top_inset_dip.max(0.0);
        let bot = bottom_inset_dip.max(0.0);
        if top <= 0.0 && bot <= 0.0 {
            return;
        }
        let rail_top_limit = if top > 0.0 { top + 8.0 } else { self.rail_rect.y };
        let rail_bot_limit = if bot > 0.0 {
            (self.height_dip - bot - 8.0).max(rail_top_limit + 28.0)
        } else {
            self.rail_rect.y + self.rail_rect.h
        };
        let rail_cur_top = self.rail_rect.y;
        let rail_cur_bot = rail_cur_top + self.rail_rect.h;
        if rail_cur_top < rail_top_limit || rail_cur_bot > rail_bot_limit {
            let new_y = rail_cur_top.clamp(
                rail_top_limit,
                (rail_bot_limit - 28.0).max(rail_top_limit),
            );
            let max_h = (rail_bot_limit - new_y).max(28.0);
            let new_h = self.rail_rect.h.min(max_h).max(28.0);
            self.rail_rect.y = new_y;
            self.rail_rect.h = new_h;
            let slot_h = new_h / (RAIL_COUNT as f32 + 1.0);
            self.rail_slot_height = slot_h;
            for (i, center) in self.rail_slot_centers.iter_mut().enumerate() {
                *center = new_y + (i as f32 + 1.0) * slot_h;
            }
        }
        let min_two_rows_h = self.row_height_dip.max(1.0) * 2.0;
        let orig_clip_h = self.list_clip_rect.h;
        if top > 0.0 {
            let min_top_y = top + 8.0;
            if let Some(ref mut icon) = self.search_icon_rect {
                if min_top_y > icon.y {
                    icon.y = min_top_y;
                }
            }
            if let Some(ref mut pin) = self.pin_icon_rect {
                if let Some(icon) = self.search_icon_rect {
                    pin.y = icon.y;
                } else if min_top_y > pin.y {
                    pin.y = min_top_y;
                }
            }
            self.clamp_music_strip_top(top);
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
            let min_list_top = (if let Some(bar) = self.top_bar_rect {
                if top_bar_dy > 0.0 {
                    bar.y + bar.h + TOP_BAR_GAP_DIP
                } else {
                    min_top_y
                }
            } else if let Some(icon) = self.search_icon_rect.or(self.pin_icon_rect) {
                (icon.y + icon.h + 8.0).max(min_top_y)
            } else {
                min_top_y
            })
            .max(self.music_strip_bottom_with_gap());
            let cur_top = self.list_clip_rect.y + 4.0;
            let clip_shift = (min_list_top - cur_top).max(0.0);
            if clip_shift > 0.0 {
                self.list_clip_rect.y += clip_shift;
                self.list_clip_rect.h =
                    (self.list_clip_rect.h - clip_shift).max(min_two_rows_h);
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
                    (max_bot_y - self.list_clip_rect.y + 4.0).max(min_two_rows_h);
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
            let new_safe_h = (self.list_clip_rect.h - 8.0).max(min_two_rows_h);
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
