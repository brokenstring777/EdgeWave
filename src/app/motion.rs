//! 应用层 M9 动效协调：惯性阻尼平滑滚动与弹出层进出动画状态流转。

use super::AppState;
use crate::core::drag_reorder::{DragSession, DragZone};
use crate::core::layout::HitTarget;
use crate::core::power_mode::RuntimePowerTier;

pub const DRAG_AUTOSCROLL_EDGE_DIP: f32 = 34.0;
pub const DRAG_AUTOSCROLL_MAX_SPEED: f32 = 420.0;

/// 根据指针纵坐标与列表裁剪视口边界计算拖拽边缘自动滚动速度（DIP/s，向上为负，向下为正）。
pub fn drag_autoscroll_velocity_dip_per_sec(
    cursor_y: f32,
    clip_top: f32,
    clip_bottom: f32,
    scroll: f32,
    max_scroll: f32,
) -> f32 {
    if max_scroll <= 0.5 || clip_bottom - clip_top <= 8.0 {
        return 0.0;
    }
    if cursor_y < clip_top + DRAG_AUTOSCROLL_EDGE_DIP && scroll > 0.5 {
        let depth = (clip_top + DRAG_AUTOSCROLL_EDGE_DIP - cursor_y)
            .clamp(0.0, DRAG_AUTOSCROLL_EDGE_DIP);
        -(depth / DRAG_AUTOSCROLL_EDGE_DIP) * DRAG_AUTOSCROLL_MAX_SPEED
    } else if cursor_y > clip_bottom - DRAG_AUTOSCROLL_EDGE_DIP && scroll < max_scroll - 0.5 {
        let depth = (cursor_y - (clip_bottom - DRAG_AUTOSCROLL_EDGE_DIP))
            .clamp(0.0, DRAG_AUTOSCROLL_EDGE_DIP);
        (depth / DRAG_AUTOSCROLL_EDGE_DIP) * DRAG_AUTOSCROLL_MAX_SPEED
    } else {
        0.0
    }
}

impl AppState {
    /// 立即将主列表滚动位置与阻尼目标同步吸附到 `offset`。
    pub fn snap_main_scroll(&mut self, offset: f32) {
        self.list_scroll.snap_to(offset, self.layout.max_scroll);
        self.scroll_offset = self.list_scroll.value();
    }

    /// 立即将弹出层滚动位置与阻尼目标同步吸附到 `offset`。
    pub fn snap_popover_scroll(&mut self, offset: f32) {
        let max_scroll = self.layout.popover.as_ref().map_or(0.0, |p| p.max_scroll);
        self.popover_scroll.snap_to(offset, max_scroll);
        self.popover_scroll_offset = self.popover_scroll.value();
    }

    pub(super) fn reset_smooth_motion(&mut self) {
        self.list_scroll.snap_to(0.0, 0.0);
        self.scroll_offset = 0.0;
        self.popover_scroll.snap_to(0.0, 0.0);
        self.popover_scroll_offset = 0.0;
        self.popover_anim.reset_hidden();
        self.popover_geometry_sync_requested = false;
        self.motion_render_pending = false;
    }

    /// 命中测试：若弹出层正处于退场关闭动画中，屏蔽弹出层内部点击/悬停目标防止误触。
    pub(super) fn hit_test_ignoring_closing_popover(&self, x: f32, y: f32) -> HitTarget {
        let hit = self.layout.hit_test(x, y);
        if self.popover_anim.is_closing()
            && matches!(
                hit,
                HitTarget::PopoverBackButton
                    | HitTarget::PopoverFilterButton
                    | HitTarget::PopoverFilterField
                    | HitTarget::PopoverFilterClear
                    | HitTarget::PopoverSortToggleButton
                    | HitTarget::PopoverOpenDirButton
                    | HitTarget::PopoverLaunchGroupButton
                    | HitTarget::PopoverManageGroupButton
                    | HitTarget::PopoverFileRow(_)
            )
        {
            HitTarget::None
        } else {
            hit
        }
    }

    /// 滚轮平滑滚动统一入口（供 `pointer.rs::on_wheel` 委托）：
    /// 右键菜单打开时优先滚动菜单并吞掉滚轮（不穿透背后列表/弹出层）；弹出层正在退场时不命中弹出层。
    pub fn smooth_wheel(&mut self, delta_lines: f32) -> bool {
        if let Some(menu) = &mut self.context_menu {
            if menu.max_scroll > 0.0 {
                menu.scroll_by(-delta_lines * crate::core::context_menu::MENU_ITEM_HEIGHT_DIP);
                if let Some((cx, cy)) = self.cursor_dip {
                    if menu.contains(cx, cy) {
                        menu.update_hover(cx, cy);
                    }
                }
                return true;
            }
            return false;
        }
        let reduced = self.glass_style.reduce_motion;
        if !self.popover_anim.is_closing() {
            if let (Some((cx, cy)), Some(pop)) = (self.cursor_dip, self.layout.popover.as_ref()) {
                if pop.panel_rect.contains(cx, cy) {
                    let max_scroll = pop.max_scroll;
                    let step_dip = pop.row_height_dip.max(1.0);
                    if max_scroll <= 0.0 {
                        return false;
                    }
                    if self.popover_scroll.add_delta(
                        -delta_lines * step_dip,
                        max_scroll,
                        reduced,
                    ) {
                        self.popover_scroll_offset = self.popover_scroll.value();
                        self.rebuild_layout();
                        self.sync_drag_indicator();
                        if !self.drag.is_active() {
                            self.hover = self.hit_test_ignoring_closing_popover(cx, cy);
                        }
                        return true;
                    }
                    return false;
                }
            }
        }
        if self.layout.max_scroll <= 0.0 {
            return false;
        }
        let step_dip = self.layout.row_height_dip.max(1.0);
        if self
            .list_scroll
            .add_delta(-delta_lines * step_dip, self.layout.max_scroll, reduced)
        {
            self.scroll_offset = self.list_scroll.value();
            self.rebuild_layout();
            self.sync_drag_indicator();
            self.note_main_list_scroll_activity();
            return true;
        }
        false
    }

    /// 平滑追踪主列表滚动目标（`reduce_motion` 时立即吸附），供键盘导航、搜索选行与 Home/End 使用。
    pub fn scroll_main_to_target(&mut self, target: f32) -> bool {
        if self.layout.max_scroll <= 0.0 {
            return false;
        }
        let reduced = self.glass_style.reduce_motion;
        if self
            .list_scroll
            .set_target(target, self.layout.max_scroll, reduced)
        {
            self.scroll_offset = self.list_scroll.value();
            return true;
        }
        false
    }

    /// 平滑追踪弹出层滚动目标（`reduce_motion` 时立即吸附），供弹出层键盘导航使用。
    pub fn scroll_popover_to_target(&mut self, target: f32) -> bool {
        let Some(max_scroll) = self.layout.popover.as_ref().map(|p| p.max_scroll) else {
            return false;
        };
        if max_scroll <= 0.0 {
            return false;
        }
        let reduced = self.glass_style.reduce_motion;
        if self
            .popover_scroll
            .set_target(target, max_scroll, reduced)
        {
            self.popover_scroll_offset = self.popover_scroll.value();
            return true;
        }
        false
    }

    /// 推进主列表滚动、弹出层滚动与弹出层进出动画；返回是否仍需动画帧循环。
    pub(super) fn tick_smooth_motion(&mut self, dt_sec: f32) -> bool {
        let reduced = self.glass_style.reduce_motion
            || self.power_tier == RuntimePowerTier::EnergySaver;
        let mut drag_scrolling = false;

        if let DragSession::Active(active) = self.drag.clone() {
            let (clip, scroll, max_scroll, is_popover) = match active.zone {
                DragZone::Favorites | DragZone::Folders => (
                    self.layout.list_clip_rect,
                    self.list_scroll.value(),
                    self.layout.max_scroll,
                    false,
                ),
                DragZone::AppGroupItems { .. } => match self.layout.popover.as_ref() {
                    Some(pop) => (pop.list_clip_rect, self.popover_scroll.value(), pop.max_scroll, true),
                    None => (self.layout.list_clip_rect, 0.0, 0.0, true),
                },
            };
            let velocity = drag_autoscroll_velocity_dip_per_sec(
                active.cursor_y_dip,
                clip.y,
                clip.y + clip.h,
                scroll,
                max_scroll,
            );
            if velocity.abs() > 0.01 {
                let delta = velocity * dt_sec.clamp(0.0, 0.05);
                let moved = if is_popover {
                    self.popover_scroll.add_delta(delta, max_scroll, true)
                } else {
                    self.list_scroll.add_delta(delta, max_scroll, true)
                };
                if moved {
                    if is_popover {
                        self.popover_scroll_offset = self.popover_scroll.value();
                    } else {
                        self.scroll_offset = self.list_scroll.value();
                    }
                    self.rebuild_layout();
                    self.sync_drag_indicator();
                    self.motion_render_pending = true;
                    drag_scrolling = true;
                }
            }
        }

        let prev_list = self.list_scroll.value();
        let list_moving = self.list_scroll.tick(dt_sec, self.layout.max_scroll, reduced);
        let next_list = self.list_scroll.value();
        let list_changed = (next_list - prev_list).abs() > 1e-4;

        let pop_max = self.layout.popover.as_ref().map_or(0.0, |p| p.max_scroll);
        let prev_pop = self.popover_scroll.value();
        let popover_moving = self.popover_scroll.tick(dt_sec, pop_max, reduced);
        let next_pop = self.popover_scroll.value();
        let popover_changed = (next_pop - prev_pop).abs() > 1e-4;

        if list_changed || popover_changed {
            if list_changed {
                self.scroll_offset = next_list;
            }
            if popover_changed {
                self.popover_scroll_offset = next_pop;
            }
            self.rebuild_layout();
            self.sync_drag_indicator();
            if !self.drag.is_active() && self.context_menu.is_none() {
                if let Some((cx, cy)) = self.cursor_dip {
                    self.hover = self.hit_test_ignoring_closing_popover(cx, cy);
                }
            }
            if list_changed {
                self.note_main_list_scroll_activity();
            }
            self.motion_render_pending = true;
        }

        let was_pop_animating = self.popover_anim.is_animating();
        let pop_out = self.popover_anim.tick(dt_sec, reduced);
        if was_pop_animating {
            self.motion_render_pending = true;
        }
        if pop_out.finished_closing {
            self.close_folder();
            self.popover_geometry_sync_requested = true;
        }

        let prev_music_expand = self.music.expand_progress();
        let music_moving = self.music.tick_expand(dt_sec, reduced);
        if music_moving || (self.music.expand_progress() - prev_music_expand).abs() > 1e-5 {
            self.motion_render_pending = true;
        }

        drag_scrolling || list_moving || popover_moving || pop_out.animating || music_moving
    }

    /// 消费一次“弹出层关闭动画完成、需要缩回窗口宽度”的几何同步请求。
    pub fn take_popover_geometry_sync_request(&mut self) -> bool {
        std::mem::take(&mut self.popover_geometry_sync_requested)
    }

    /// 消费一次“平滑滚动/弹出层动画在收口帧状态已变化、需补画终帧后再停帧”的脏标记。
    pub fn take_motion_render_pending(&mut self) -> bool {
        std::mem::take(&mut self.motion_render_pending)
    }
}

#[cfg(test)]
mod tests;
