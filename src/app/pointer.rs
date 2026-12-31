use super::{AppState, ClickOutcome, TopBarMode};
use crate::core::layout::HitTarget;
use crate::core::wave_physics::RAIL_COUNT;

impl AppState {
    /// 鼠标按下：接入青音 2.0 按压与连续拖动物理（保留中途再接手的速度）。
    pub fn on_pointer_down(&mut self, x: f32, y: f32) -> bool {
        self.cursor_dip = Some((x, y));
        self.suppress_next_left_click = false;
        if self.context_menu.is_some() {
            return false;
        }
        if let Some(ob) = &self.onboarding_layout {
            if ob.card_rect.contains(x, y) {
                self.clear_press_and_drag();
                return false;
            }
        }
        let hit = self.hit_test_ignoring_closing_popover(x, y);
        if matches!(
            hit,
            HitTarget::None
                | HitTarget::SearchButton
                | HitTarget::PinButton
                | HitTarget::TopBarField | HitTarget::PopoverFilterField
                | HitTarget::TopBarAction
                | HitTarget::EmptySwitchAppsMode
        ) {
            self.clear_press_and_drag();
            return false;
        }

        let reduced = self.glass_style.reduce_motion;
        self.keyboard_focus = None;
        self.begin_press_and_drag(&hit, x, y);

        if let HitTarget::RailSlot(slot) = hit {
            self.rail_tab_motion.begin(reduced);
            if self.wave.slot_has_items(slot) {
                self.rail_tab_motion
                    .set_position_target(slot as f64, 1.0, reduced);
            }
            return true;
        }

        let rect = self.target_rect(&hit);
        if let Some(m) = self.motion_for_target_mut(&hit) {
            m.begin(reduced);
            if let Some(r) = rect {
                let lx = ((x - (r.x + r.w * 0.5)) / (r.w * 0.5).max(1.0)).clamp(-1.0, 1.0);
                let ly = ((y - (r.y + r.h * 0.5)) / (r.h * 0.5).max(1.0)).clamp(-1.0, 1.0);
                m.hover_light(lx, ly, reduced);
            }
        }
        true
    }

    /// 捕获丢失、失焦或系统取消时安全回弹所有按压弹簧，绝不误发点击。
    pub fn on_pointer_cancel(&mut self) -> bool {
        let canceled_drag = self.clear_drag_state();
        let Some(target) = self.pressed_target.take() else {
            return canceled_drag;
        };
        self.press_origin_dip = None;
        self.press_dragged_out = false;
        let style = self.glass_style;
        let active_slot = self.active_slot;
        if matches!(target, HitTarget::RailSlot(_)) {
            self.rail_tab_motion
                .set_position_target(active_slot as f64, 1.0, style.reduce_motion);
            self.rail_tab_motion.end(false, true, style);
            return true;
        }
        if let Some(m) = self.motion_for_target_mut(&target) {
            m.end(false, true, style);
        }
        true
    }

    /// 处理指针移动；返回 `(changed, should_arm_folder_timer)`。
    pub fn on_pointer_move(&mut self, x: f32, y: f32, now_ms: u64) -> (bool, bool) {
        let prev_cursor = self.cursor_dip;
        self.cursor_dip = Some((x, y));
        let cursor_moved = prev_cursor
            .map(|(px, py)| (x - px).hypot(y - py) >= 1.5)
            .unwrap_or(true);

        if let Some(res) = self.update_drag_on_move(x, y) {
            return res;
        }

        // 按住拖动中的青音 2.0 连续跟随与非线性微拖
        if let Some(pressed) = self.pressed_target.clone() {
            let style = self.glass_style;
            if matches!(pressed, HitTarget::RailSlot(_)) {
                let centers = self.layout.rail_slot_centers;
                let allow_switch = self.wave.on_rail_pointer(x, y, now_ms, &centers);
                let slot = self.layout.rail_slot_for_y(y);
                let target_slot = if allow_switch { self.continuous_rail_slot_for_y(y) } else { self.active_slot as f64 };
                self.rail_tab_motion
                    .set_position_target(target_slot, 1.0, style.reduce_motion);
                if allow_switch && self.wave.slot_has_items(slot) && slot != self.active_slot {
                    self.active_slot = slot;
                    self.snap_main_scroll(0.0);
                    self.cancel_list_scroll_cue();
                    if slot != 0 {
                        self.close_folder();
                    }
                    self.entrance.restart_list();
                }
                self.hover = HitTarget::RailSlot(slot);
                self.rebuild_layout();
                return (true, false);
            }

            if let (Some(r), Some((ox, oy))) = (self.target_rect(&pressed), self.press_origin_dip) {
                let rx = f64::from(x - ox) / f64::from(r.w.max(32.0));
                let ry = f64::from(y - oy) / f64::from(r.h.max(24.0));
                let far_out = x < r.x - 32.0
                    || x > r.x + r.w + 32.0
                    || y < r.y - 26.0
                    || y > r.y + r.h + 26.0;
                self.press_dragged_out = far_out;
                if let Some(m) = self.motion_for_target_mut(&pressed) {
                    if far_out {
                        m.drag(0.0, 0.0, style);
                    } else {
                        m.drag(rx, ry, style);
                    }
                }
                return (true, false);
            }
        }

        if self.is_ambient && !self.is_expanded {
            let new_hover = self.layout.hit_test(x, y);
            let hover_changed = new_hover != self.hover;
            self.hover = new_hover.clone();
            self.update_hover_light(&new_hover, x, y);
            let reactive = cursor_moved && !matches!(self.hover, HitTarget::None);
            return (hover_changed || reactive, false);
        }

        if let Some(menu) = &mut self.context_menu {
            let hover_changed = menu.update_hover(x, y);
            let near_menu = cursor_moved && menu.contains(x, y);
            return (hover_changed || near_menu, false);
        }

        if let Some(ob) = &self.onboarding_layout {
            let over_btn = ob.button_rect.contains(x, y);
            let btn_changed = over_btn != self.onboarding_btn_hovered;
            self.onboarding_btn_hovered = over_btn;
            if ob.card_rect.contains(x, y) {
                if self.wave.is_scrubbing {
                    self.wave.on_leave_rail();
                    self.rebuild_layout();
                    return (true, false);
                }
                self.pending_hover_folder = None;
                return (btn_changed, false);
            }
            if btn_changed {
                return (true, false);
            }
        }

        let mut changed = false;
        let mut arm_folder_timer = false;

        if self.layout.is_in_rail_band(x, y) {
            let centers = self.layout.rail_slot_centers;
            let allow_switch = self.wave.on_rail_pointer(x, y, now_ms, &centers);
            let slot = self.layout.rail_slot_for_y(y);

            let mut need_layout = false;
            if allow_switch && slot != self.active_slot && self.wave.slot_has_items(slot) {
                self.active_slot = slot;
                self.rail_tab_motion.set_position_target(
                    slot as f64,
                    1.0,
                    self.glass_style.reduce_motion,
                );
                self.snap_main_scroll(0.0);
                self.cancel_list_scroll_cue();
                if slot != 0 {
                    self.close_folder();
                }
                self.entrance.restart_list();
                need_layout = true;
            }
            self.pending_hover_folder = None;
            self.suppressed_hover_folder = None;
            if self.hover != HitTarget::RailSlot(slot) {
                self.hover = HitTarget::RailSlot(slot);
                need_layout = true;
            }
            if need_layout {
                self.rebuild_layout();
            }
            changed = true;
        } else {
            let mut need_layout = false;
            if self.wave.is_scrubbing {
                self.wave.on_leave_rail();
                changed = true;
                need_layout = true;
            }
            let new_hover = self.hit_test_ignoring_closing_popover(x, y);
            match &new_hover {
                HitTarget::FolderRow(fid) => {
                    if self.suppressed_hover_folder.as_deref() == Some(fid.as_str()) {
                        self.pending_hover_folder = None;
                    } else if (self.open_folder_id.as_deref() != Some(fid.as_str())
                        || self.popover_anim.is_closing())
                        && self.pending_hover_folder.as_deref() != Some(fid.as_str())
                    {
                        self.pending_hover_folder = Some(fid.clone());
                        arm_folder_timer = true;
                    }
                }
                _ => {
                    self.pending_hover_folder = None;
                    self.suppressed_hover_folder = None;
                }
            }
            self.update_hover_light(&new_hover, x, y);
            if new_hover != self.hover {
                self.hover = new_hover;
                changed = true;
            } else if cursor_moved && self.has_reactive_glass_under(x, y) {
                changed = true;
            }
            if need_layout {
                self.rebuild_layout();
            }
        }

        (changed, arm_folder_timer)
    }

    fn continuous_rail_slot_for_y(&self, y: f32) -> f64 {
        let y0 = self.layout.rail_slot_centers[0];
        let y_last = self.layout.rail_slot_centers[RAIL_COUNT - 1];
        let span = (y_last - y0).max(1.0);
        (f64::from(y - y0) / f64::from(span) * ((RAIL_COUNT - 1) as f64))
            .clamp(0.0, (RAIL_COUNT - 1) as f64)
    }

    fn update_hover_light(&mut self, target: &HitTarget, x: f32, y: f32) {
        let reduced = self.glass_style.reduce_motion;
        if let Some(r) = self.target_rect(target) {
            let lx = ((x - (r.x + r.w * 0.5)) / (r.w * 0.5).max(1.0)).clamp(-1.0, 1.0);
            let ly = ((y - (r.y + r.h * 0.5)) / (r.h * 0.5).max(1.0)).clamp(-1.0, 1.0);
            if let Some(m) = self.motion_for_target_mut(target) {
                m.hover_light(lx, ly, reduced);
            }
        }
    }

    fn has_reactive_glass_under(&self, x: f32, y: f32) -> bool {
        if !matches!(self.hover, HitTarget::None | HitTarget::RailSlot(_)) {
            return true;
        }
        if let Some(pop) = &self.layout.popover {
            let r = pop.panel_rect;
            if x >= r.x - 40.0 && x <= r.x + r.w + 40.0 && y >= r.y - 40.0 && y <= r.y + r.h + 40.0 {
                return true;
            }
        }
        false
    }

    pub fn on_pointer_leave(&mut self) -> bool {
        let had_cursor = self.cursor_dip.take().is_some();
        if let Some(menu) = &mut self.context_menu {
            let hovered = menu.hovered_index.take().is_some();
            return hovered || had_cursor;
        }
        let mut changed = had_cursor;
        self.pending_hover_folder = None;
        self.suppressed_hover_folder = None;
        if self.wave.is_scrubbing {
            self.wave.on_leave_rail();
            changed = true;
            self.rebuild_layout();
        }
        if self.hover != HitTarget::None {
            self.hover = HitTarget::None;
            changed = true;
        }
        changed
    }

    pub fn on_wheel(&mut self, delta_lines: f32) -> bool {
        self.smooth_wheel(delta_lines)
    }

    pub fn on_left_click(&mut self, x: f32, y: f32) -> ClickOutcome {
        if let Some(menu) = self.context_menu.take() {
            self.clear_press_and_drag();
            if let Some(idx) = menu.hit_test_index(x, y) {
                let action = menu.items[idx].action;
                return ClickOutcome::ContextMenuExecuted {
                    target: menu.target,
                    action,
                    app_id: menu.app_id,
                };
            }
            if menu.contains(x, y) {
                self.context_menu = Some(menu);
                return ClickOutcome::None;
            }
            return ClickOutcome::ContextMenuDismissed;
        }

        if let Some(ob) = &self.onboarding_layout {
            if ob.button_rect.contains(x, y) {
                return ClickOutcome::DismissOnboarding;
            }
            if ob.card_rect.contains(x, y) {
                return ClickOutcome::None;
            }
        }
        if self.dismiss_shortcut_help() { return ClickOutcome::NeedFrame; }

        if let Some(outcome) = self.finish_drag_on_pointer_up() {
            return outcome;
        }

        let style = self.glass_style;
        let (pressed, dragged_out) = self.take_press_for_click();

        let current_hit = self.hit_test_ignoring_closing_popover(x, y);

        // 连续字母轨松手：吸附到最近有效槽位并保留速度
        if matches!(pressed, Some(HitTarget::RailSlot(_))) {
            let slot = self.layout.rail_slot_for_y(y);
            let switched = self.wave.slot_has_items(slot)
                && (slot != self.active_slot || self.is_search_active() || self.is_editing_app_group());
            if switched {
                if self.is_search_active() || self.is_editing_app_group() {
                    self.top_bar = TopBarMode::Hidden;
                    self.search_editor.clear();
                    self.search_results.clear();
                    self.search_folder_results.clear();
                    self.search_selected = 0;
                }
                self.active_slot = slot;
                self.snap_main_scroll(0.0);
                self.cancel_list_scroll_cue();
                if slot != 0 {
                    self.close_folder();
                }
                self.entrance.restart_list();
            }
            let target_slot = self.active_slot;
            self.rail_tab_motion
                .set_position_target(target_slot as f64, 1.0, style.reduce_motion);
            self.rail_tab_motion.end(true, false, style);
            self.rebuild_layout();
            return ClickOutcome::NeedFrame;
        }

        // 若此前按住了按钮/行但拖出了有效区，取消点击并平滑回弹
        if let Some(ref p_target) = pressed {
            let same_target = !dragged_out && (&current_hit == p_target);
            if let Some(m) = self.motion_for_target_mut(p_target) {
                m.end(same_target, !same_target, style);
            }
            if !same_target {
                return ClickOutcome::NeedFrame;
            }
        }

        if current_hit == HitTarget::TopBarField { return ClickOutcome::FocusTopBar(x); }
        if current_hit == HitTarget::PopoverFilterField { return ClickOutcome::FocusPopoverFilter(x); }
        self.activate_target(current_hit)
    }

    pub(super) fn activate_target(&mut self, target: HitTarget) -> ClickOutcome {
        if let Some(out) = self.handle_popover_filter_target(&target) { return out; }
        if let Some(out) = self.music_click_outcome(&target) { return out; }
        let style = self.glass_style;
        match target {
            HitTarget::RailSlot(slot) => {
                if self.wave.slot_has_items(slot)
                    && (slot != self.active_slot
                        || self.is_search_active()
                        || self.is_editing_app_group())
                {
                    if self.is_search_active() || self.is_editing_app_group() {
                        self.top_bar = TopBarMode::Hidden;
                        self.search_editor.clear();
                        self.search_results.clear();
                        self.search_folder_results.clear();
                        self.search_selected = 0;
                    }
                    self.active_slot = slot;
                    self.rail_tab_motion.set_position_target(
                        slot as f64,
                        1.0,
                        style.reduce_motion,
                    );
                    self.snap_main_scroll(0.0);
                    self.cancel_list_scroll_cue();
                    if slot != 0 {
                        self.close_folder();
                    }
                    self.entrance.restart_list();
                    self.rebuild_layout();
                    return ClickOutcome::NeedFrame;
                }
                ClickOutcome::None
            }
            HitTarget::AppRow(id) => {
                if let Some(app) = self.find_app(&id) {
                    if self.is_editing_app_group() {
                        ClickOutcome::ToggleGroupMember(app.name.clone())
                    } else {
                        ClickOutcome::LaunchApp {
                            app_id: app.id.clone(),
                            target: app.target.clone(),
                        }
                    }
                } else {
                    ClickOutcome::None
                }
            }
            HitTarget::FolderRow(id) => {
                if self.open_folder_id.as_deref() == Some(id.as_str())
                    && !self.popover_anim.is_closing()
                {
                    self.begin_close_folder();
                    self.suppressed_hover_folder = Some(id);
                    return ClickOutcome::NeedFrame;
                }
                self.suppressed_hover_folder = None;
                ClickOutcome::OpenFolder(id)
            }
            HitTarget::PopoverBackButton => {
                if self.popover_anim.is_closing() {
                    ClickOutcome::None
                } else {
                    ClickOutcome::PopoverNavigateBack
                }
            }
            HitTarget::PopoverSortToggleButton => {
                if self.popover_anim.is_closing() { ClickOutcome::None } else { ClickOutcome::TogglePopoverSort }
            }
            HitTarget::PopoverOpenDirButton => {
                if self.popover_anim.is_closing() {
                    return ClickOutcome::None;
                }
                if let Some(path) = self.current_popover_dir_path() {
                    ClickOutcome::LaunchAndHide(path)
                } else {
                    ClickOutcome::None
                }
            }
            HitTarget::PopoverLaunchGroupButton => {
                if self.popover_anim.is_closing() {
                    return ClickOutcome::None;
                }
                self.open_folder_spec()
                    .filter(|f| f.kind == crate::core::model::FolderKind::AppGroup)
                    .map_or(ClickOutcome::None, |spec| {
                        ClickOutcome::LaunchAppGroup(spec.id.clone())
                    })
            }
            HitTarget::PopoverManageGroupButton => {
                if self.popover_anim.is_closing() {
                    return ClickOutcome::None;
                }
                if let Some(spec) = self
                    .open_folder_spec()
                    .filter(|f| f.kind == crate::core::model::FolderKind::AppGroup)
                {
                    ClickOutcome::ManageAppGroup(spec.id.clone())
                } else {
                    ClickOutcome::None
                }
            }
            HitTarget::PopoverFileRow(idx) => self.activate_popover_file_row(idx),
            HitTarget::SearchButton => ClickOutcome::EnterSearch,
            HitTarget::PinButton => ClickOutcome::TogglePinPanel,
            HitTarget::TopBarField => ClickOutcome::FocusTopBar(0.0),
            HitTarget::TopBarAction => ClickOutcome::TopBarAction,
            HitTarget::EmptySwitchAppsMode => ClickOutcome::SwitchToAppsMode,
            HitTarget::AmbientClockArea => ClickOutcome::ExpandFromAmbient,
            HitTarget::None if self.is_editing_app_group() => ClickOutcome::TopBarAction,
            _ => ClickOutcome::None,
        }
    }
}

mod middle_click;

#[cfg(test)]
mod tests;
