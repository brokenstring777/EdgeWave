//! 应用层 M9 动效协调：惯性阻尼平滑滚动与弹出层进出动画状态流转。

use super::AppState;
use crate::core::layout::HitTarget;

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
        let reduced = self.glass_style.reduce_motion;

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

        list_moving || popover_moving || pop_out.animating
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
