use super::AppState;
use crate::core::layout::effective_rail_list_gap_dip;
use crate::core::micro_ui::{
    compute_list_scroll_cue_rect, compute_rail_bubble_rect_with_gap, rail_bubble_label,
    RAIL_BUBBLE_MIN_ALPHA,
};
use crate::core::model::RectF;
use crate::core::wave_physics::RAIL_COUNT;

impl AppState {
    /// 统一获取当前配置与侧边对应的轨-列表有效间距（单一真相源）。
    pub fn effective_rail_list_gap_dip(&self) -> f32 {
        effective_rail_list_gap_dip(self.side, self.config.appearance.rail_scrub_bubble)
    }

    pub(super) fn tick_micro_ui(&mut self, dt_sec: f32) -> bool {
        let reduced = self.glass_style.reduce_motion;
        let bubble_animating = if !self.config.appearance.rail_scrub_bubble {
            if self.rail_bubble.alpha() > 0.0 || self.rail_bubble.display_y().is_some() {
                self.rail_bubble.reset();
                self.rail_bubble_render_pending = true;
            }
            false
        } else {
            let slot = self.active_slot.min(RAIL_COUNT - 1);
            let bubble_active = self.is_expanded
                && !self.is_ambient
                && self.context_menu.is_none()
                && self.wave.is_scrubbing;
            let bubble_out = self.rail_bubble.tick_at(
                dt_sec,
                bubble_active,
                rail_bubble_label(slot),
                Some(self.layout.rail_slot_centers[slot]),
                reduced,
            );
            if bubble_out.changed {
                self.rail_bubble_render_pending = true;
            }
            bubble_out.animating
        };

        if !self.is_expanded
            || self.is_ambient
            || self.layout.ambient.is_some()
            || self.layout.max_scroll <= 0.5
        {
            self.cancel_list_scroll_cue();
        }
        let cue_out = self.list_scroll_cue.tick(dt_sec, reduced);
        if cue_out.entered_hold {
            self.list_scroll_cue_arm_requested = true;
            self.list_scroll_cue_cancel_requested = false;
        }
        if cue_out.dismissed {
            self.list_scroll_cue_arm_requested = false;
            self.list_scroll_cue_cancel_requested = true;
        }
        bubble_animating || cue_out.animating
    }

    pub(super) fn reset_micro_ui_on_show(&mut self) {
        self.rail_bubble.reset();
        self.rail_bubble_render_pending = false;
        self.list_scroll_cue.cancel();
        self.list_scroll_cue_arm_requested = false;
        self.list_scroll_cue_cancel_requested = false;
    }

    pub(super) fn reset_micro_ui_on_hide(&mut self) {
        self.rail_bubble.reset();
        self.rail_bubble_render_pending = false;
        self.cancel_list_scroll_cue();
    }

    /// 仅在主列表真实发生滚动且 `max_scroll > 0.5` 时激活/续期指示条。
    pub fn note_main_list_scroll_activity(&mut self) {
        if !self.is_expanded || self.is_ambient || self.layout.max_scroll <= 0.5 {
            self.cancel_list_scroll_cue();
            return;
        }
        let reduced = self.glass_style.reduce_motion;
        if self
            .list_scroll_cue
            .note_scroll(self.layout.max_scroll, reduced)
        {
            self.list_scroll_cue_arm_requested = true;
            self.list_scroll_cue_cancel_requested = false;
        }
    }

    pub fn cancel_list_scroll_cue(&mut self) {
        let had_pending = !self.list_scroll_cue.is_hidden() || self.list_scroll_cue_arm_requested;
        self.list_scroll_cue.cancel();
        if had_pending {
            self.list_scroll_cue_arm_requested = false;
            self.list_scroll_cue_cancel_requested = true;
        }
    }

    /// 2000ms 保持定时器到期；`true` 需要动画帧淡出，`false` 已直接隐藏。
    pub fn begin_list_scroll_cue_fade_out(&mut self) -> bool {
        let reduced = self.glass_style.reduce_motion;
        if self.list_scroll_cue.begin_fade_out(reduced) {
            return true;
        }
        self.list_scroll_cue.cancel();
        self.list_scroll_cue_arm_requested = false;
        self.list_scroll_cue_cancel_requested = false;
        false
    }

    pub fn take_rail_bubble_render_pending(&mut self) -> bool {
        std::mem::take(&mut self.rail_bubble_render_pending)
    }

    pub fn take_list_scroll_cue_arm_request(&mut self) -> bool {
        std::mem::take(&mut self.list_scroll_cue_arm_requested)
    }

    pub fn take_list_scroll_cue_cancel_request(&mut self) -> bool {
        std::mem::take(&mut self.list_scroll_cue_cancel_requested)
    }

    pub fn rail_bubble_alpha(&self) -> f32 {
        if !self.config.appearance.rail_scrub_bubble || !self.is_expanded || self.is_ambient {
            return 0.0;
        }
        self.rail_bubble.alpha()
    }

    pub fn rail_bubble_rect(&self) -> Option<RectF> {
        if self.rail_bubble_alpha() <= RAIL_BUBBLE_MIN_ALPHA {
            return None;
        }
        let slot = self.active_slot.min(RAIL_COUNT - 1);
        let center_y = self
            .rail_bubble
            .display_y()
            .unwrap_or(self.layout.rail_slot_centers[slot]);
        Some(compute_rail_bubble_rect_with_gap(
            self.layout.rail_rect,
            center_y,
            self.wave.offsets[slot],
            self.side,
            self.width_dip,
            self.height_dip,
            self.effective_rail_list_gap_dip(),
        ))
    }

    pub fn list_scroll_cue_alpha(&self) -> f32 {
        if !self.is_expanded
            || self.is_ambient
            || self.layout.ambient.is_some()
            || self.layout.max_scroll <= 0.5
        {
            return 0.0;
        }
        self.list_scroll_cue
            .alpha(self.glass_style.reduce_motion)
    }

    pub fn list_scroll_cue_rect(&self) -> Option<RectF> {
        if self.list_scroll_cue_alpha() <= RAIL_BUBBLE_MIN_ALPHA {
            return None;
        }
        compute_list_scroll_cue_rect(
            self.layout.list_clip_rect,
            self.side,
            self.scroll_offset,
            self.layout.max_scroll,
        )
    }

    pub(super) fn sync_list_scroll_cue_after_layout(&mut self) {
        if !self.is_expanded
            || self.is_ambient
            || self.layout.ambient.is_some()
            || self.layout.max_scroll <= 0.5
        {
            self.cancel_list_scroll_cue();
        }
    }
}

#[cfg(test)]
mod tests;
