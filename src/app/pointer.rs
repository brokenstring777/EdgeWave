use super::{AppState, ClickOutcome, TopBarMode};
use crate::core::layout::HitTarget;
use crate::core::wave_physics::RAIL_COUNT;

impl AppState {
    /// 鼠标按下：接入青音 2.0 按压与连续拖动物理（保留中途再接手的速度）。
    pub fn on_pointer_down(&mut self, x: f32, y: f32) -> bool {
        self.cursor_dip = Some((x, y));
        if self.context_menu.is_some() {
            return false;
        }
        if let Some(ob) = &self.onboarding_layout {
            if ob.card_rect.contains(x, y) {
                self.pressed_target = None;
                self.press_origin_dip = None;
                self.press_dragged_out = false;
                return false;
            }
        }
        let hit = self.layout.hit_test(x, y);
        if matches!(
            hit,
            HitTarget::None
                | HitTarget::SearchButton
                | HitTarget::TopBarField
                | HitTarget::TopBarAction
                | HitTarget::EmptySwitchAppsMode
        ) {
            self.pressed_target = None;
            self.press_origin_dip = None;
            self.press_dragged_out = false;
            return false;
        }

        let reduced = self.glass_style.reduce_motion;
        self.keyboard_focus = None;
        self.pressed_target = Some(hit.clone());
        self.press_origin_dip = Some((x, y));
        self.press_dragged_out = false;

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
        let Some(target) = self.pressed_target.take() else {
            return false;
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

        // 按住拖动中的青音 2.0 连续跟随与非线性微拖
        if let Some(pressed) = self.pressed_target.clone() {
            let style = self.glass_style;
            if matches!(pressed, HitTarget::RailSlot(_)) {
                let centers = self.layout.rail_slot_centers;
                let _ = self.wave.on_rail_pointer(x, y, now_ms, &centers);
                let slot = self.layout.rail_slot_for_y(y);
                let continuous = self.continuous_rail_slot_for_y(y);
                self.rail_tab_motion
                    .set_position_target(continuous, 1.0, style.reduce_motion);
                if self.wave.slot_has_items(slot) && slot != self.active_slot {
                    self.active_slot = slot;
                    self.scroll_offset = 0.0;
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
                self.scroll_offset = 0.0;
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
            let new_hover = self.layout.hit_test(x, y);
            match &new_hover {
                HitTarget::FolderRow(fid) => {
                    if self.suppressed_hover_folder.as_deref() == Some(fid.as_str()) {
                        self.pending_hover_folder = None;
                    } else if self.open_folder_id.as_deref() != Some(fid.as_str())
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
        if self.context_menu.is_some() {
            return false;
        }
        if let (Some((cx, cy)), Some(pop)) = (self.cursor_dip, self.layout.popover.as_ref()) {
            if pop.panel_rect.contains(cx, cy) {
                if pop.max_scroll <= 0.0 {
                    return false;
                }
                let next =
                    (self.popover_scroll_offset - delta_lines * 42.0).clamp(0.0, pop.max_scroll);
                if (next - self.popover_scroll_offset).abs() > 0.5 {
                    self.popover_scroll_offset = next;
                    self.rebuild_layout();
                    self.hover = self.layout.hit_test(cx, cy);
                    return true;
                }
                return false;
            }
        }
        if self.layout.max_scroll <= 0.0 {
            return false;
        }
        let next = (self.scroll_offset - delta_lines * 42.0).clamp(0.0, self.layout.max_scroll);
        if (next - self.scroll_offset).abs() > 0.5 {
            self.scroll_offset = next;
            self.rebuild_layout();
            self.note_main_list_scroll_activity();
            return true;
        }
        false
    }

    pub fn on_left_click(&mut self, x: f32, y: f32) -> ClickOutcome {
        if let Some(menu) = self.context_menu.take() {
            self.pressed_target = None;
            self.press_origin_dip = None;
            self.press_dragged_out = false;
            if let Some(idx) = menu.hit_test_index(x, y) {
                let action = menu.items[idx].action;
                return ClickOutcome::ContextMenuExecuted {
                    target: menu.target,
                    action,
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

        let style = self.glass_style;
        let pressed = self.pressed_target.take();
        self.press_origin_dip = None;
        let dragged_out = self.press_dragged_out;
        self.press_dragged_out = false;

        let current_hit = self.layout.hit_test(x, y);

        // 连续字母轨松手：吸附到最近有效槽位并保留速度
        if matches!(pressed, Some(HitTarget::RailSlot(_))) {
            let slot = self.layout.rail_slot_for_y(y);
            let switched = self.wave.slot_has_items(slot)
                && (slot != self.active_slot || self.is_search_active());
            if switched {
                if self.is_search_active() {
                    self.top_bar = TopBarMode::Hidden;
                    self.search_editor.clear();
                    self.search_results.clear();
                    self.search_selected = 0;
                }
                self.active_slot = slot;
                self.scroll_offset = 0.0;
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

        if current_hit == HitTarget::TopBarField {
            return ClickOutcome::FocusTopBar(x);
        }
        self.activate_target(current_hit)
    }

    pub(super) fn activate_target(&mut self, target: HitTarget) -> ClickOutcome {
        let style = self.glass_style;
        match target {
            HitTarget::RailSlot(slot) => {
                if self.wave.slot_has_items(slot)
                    && (slot != self.active_slot || self.is_search_active())
                {
                    if self.is_search_active() {
                        self.top_bar = TopBarMode::Hidden;
                        self.search_editor.clear();
                        self.search_results.clear();
                        self.search_selected = 0;
                    }
                    self.active_slot = slot;
                    self.rail_tab_motion.set_position_target(
                        slot as f64,
                        1.0,
                        style.reduce_motion,
                    );
                    self.scroll_offset = 0.0;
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
                    ClickOutcome::LaunchAndHide(app.target.clone())
                } else {
                    ClickOutcome::None
                }
            }
            HitTarget::FolderRow(id) => {
                if self.open_folder_id.as_deref() == Some(id.as_str()) {
                    self.close_folder();
                    self.suppressed_hover_folder = Some(id);
                    return ClickOutcome::NeedFrame;
                }
                self.suppressed_hover_folder = None;
                ClickOutcome::OpenFolder(id)
            }
            HitTarget::PopoverOpenDirButton => {
                if let Some(path) = self.open_folder_spec().and_then(|f| f.path.clone()) {
                    ClickOutcome::LaunchAndHide(path)
                } else {
                    ClickOutcome::None
                }
            }
            HitTarget::PopoverFileRow(idx) => {
                if let Some(item) = self.popover_items.get(idx) {
                    ClickOutcome::LaunchAndHide(item.path.clone())
                } else {
                    ClickOutcome::None
                }
            }
            HitTarget::SearchButton => ClickOutcome::EnterSearch,
            HitTarget::TopBarField => ClickOutcome::FocusTopBar(0.0),
            HitTarget::TopBarAction => ClickOutcome::TopBarAction,
            HitTarget::EmptySwitchAppsMode => ClickOutcome::SwitchToAppsMode,
            _ => ClickOutcome::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::AppConfig;
    use crate::core::i18n::UiLang;
    use crate::core::model::{AppEntry, AppKind, FolderKind, FolderSort, FolderSpec, LauncherSnapshot};

    fn make_app_state() -> AppState {
        let mut app = AppState::new(AppConfig::default(), 360.0, 800.0, UiLang::ZhCn);
        let snap = LauncherSnapshot {
            favorites: vec![AppEntry {
                id: "app1".to_string(),
                name: "Alpha".to_string(),
                target: r"C:\Apps\Alpha.exe".to_string(),
                kind: AppKind::Exe,
                letter: "A".to_string(),
                pinyin_initials: "a".to_string(),
                pinyin_full: "alpha".to_string(),
                icon_path: None,
                is_favorite: true,
                is_custom: false,
            }],
            folders: vec![FolderSpec {
                id: "dir1".to_string(),
                name: "Docs".to_string(),
                kind: FolderKind::Directory,
                path: Some(r"C:\Docs".to_string()),
                app_names: Vec::new(),
                max_items: 15,
                sort_by: FolderSort::Name,
            }],
            ..LauncherSnapshot::default()
        };
        app.on_snapshot(snap);
        app.on_show();
        app
    }

    #[test]
    fn clicking_top_bar_field_preserves_search_query_and_action_splits_cleanly() {
        let mut app = make_app_state();
        app.enter_search_mode();
        assert!(app.on_search_char('a'));
        assert!(app.on_search_char('l'));

        let bar = app.layout.top_bar_rect.expect("top bar rect");
        let action = app.layout.top_bar_action_rect.expect("top bar action rect");

        assert!(!app.on_pointer_down(bar.x + 12.0, bar.y + 12.0));
        match app.on_left_click(bar.x + 12.0, bar.y + 12.0) {
            ClickOutcome::FocusTopBar(cx) => assert!((cx - (bar.x + 12.0)).abs() < 0.01),
            other => panic!("unexpected outcome: {other:?}"),
        }
        assert!(app.is_search_active());
        assert_eq!(app.search_query(), "al");

        assert!(!app.on_pointer_down(action.x + 12.0, action.y + 12.0));
        assert!(matches!(
            app.on_left_click(action.x + 12.0, action.y + 12.0),
            ClickOutcome::TopBarAction
        ));
        assert!(app.clear_search_query());
        assert!(app.is_search_active());
        assert!(app.search_query().is_empty());
        assert!(!app.clear_search_query());
    }

    #[test]
    fn clicking_top_bar_field_preserves_folder_rename_draft() {
        let mut app = make_app_state();
        app.enter_folder_rename("dir1".to_string(), "Docs".to_string());
        assert!(app.on_rename_char('2'));

        let bar = app.layout.top_bar_rect.expect("top bar rect");
        assert!(!app.on_pointer_down(bar.x + 20.0, bar.y + 16.0));
        match app.on_left_click(bar.x + 20.0, bar.y + 16.0) {
            ClickOutcome::FocusTopBar(cx) => assert!((cx - (bar.x + 20.0)).abs() < 0.01),
            other => panic!("unexpected outcome: {other:?}"),
        }
        match &app.top_bar {
            TopBarMode::RenameFolder { folder_id, editor } => {
                assert_eq!(folder_id, "dir1");
                assert_eq!(editor.text(), "Docs2");
            }
            other => panic!("unexpected top bar mode: {other:?}"),
        }
    }

    #[test]
    fn clicking_open_folder_collapses_and_suppresses_immediate_hover_reopen() {
        let mut app = make_app_state();
        let _ = app.open_folder("dir1");
        assert_eq!(app.open_folder_id.as_deref(), Some("dir1"));

        let folder_row = app
            .layout
            .rows
            .iter()
            .find(|r| r.is_folder && r.id == "dir1")
            .expect("folder row")
            .rect;
        let fx = folder_row.x + 20.0;
        let fy = folder_row.y + 16.0;

        assert!(app.on_pointer_down(fx, fy));
        assert!(matches!(app.on_left_click(fx, fy), ClickOutcome::NeedFrame));
        assert!(app.open_folder_id.is_none());

        // 同位置移动不得立即重新挂起悬停定时器
        let (_, arm_same) = app.on_pointer_move(fx + 2.0, fy + 1.0, 100);
        assert!(!arm_same);
        assert!(app.pending_hover_folder.is_none());

        // 移出到空白区后再移回该文件夹行，才允许重新挂起
        let (_, arm_out) = app.on_pointer_move(fx + 10.0, 20.0, 150);
        assert!(!arm_out);
        let (_, arm_back) = app.on_pointer_move(fx, fy, 200);
        assert!(arm_back);
        assert_eq!(app.pending_hover_folder.as_deref(), Some("dir1"));
    }

    #[test]
    fn wheel_over_popover_scrolls_popover_without_bleeding_to_main_list() {
        let mut app = make_app_state();
        app.on_resize(620.0, 800.0);
        let _ = app.open_folder("dir1");
        let many: Vec<crate::core::model::FolderItem> = (0..30)
            .map(|i| crate::core::model::FolderItem {
                name: format!("file_{i:02}.txt"),
                path: format!(r"C:\Docs\file_{i:02}.txt"),
                is_dir: false,
                modified_ts: 1000 - i as i64,
                icon_path: None,
            })
            .collect();
        assert!(app.on_folder_items_ready("dir1", many));
        let pop_rect = app.layout.popover.as_ref().expect("popover").panel_rect;
        assert!(app.layout.popover.as_ref().unwrap().max_scroll > 0.0);

        // 光标位于弹出层内滚动：仅推进 popover_scroll_offset，不影响主列表 scroll_offset
        app.cursor_dip = Some((pop_rect.x + 20.0, pop_rect.y + 60.0));
        assert!(app.on_wheel(-2.0));
        assert!(app.popover_scroll_offset > 0.0);
        assert_eq!(app.scroll_offset, 0.0);

        // 关闭文件夹后重置滚动位置
        assert!(app.close_folder());
        assert_eq!(app.popover_scroll_offset, 0.0);
    }

    #[test]
    fn toast_enters_silent_hold_so_tick_can_stop_animation_timer() {
        let mut app = make_app_state();
        // 先让入场动画收敛
        for _ in 0..40 {
            app.tick(0.05);
        }
        assert!(!app.tick(0.016));

        assert!(!app.show_toast("已复制路径", 68.0));
        assert!(app.toast_rect().is_some());
        assert!(app.tick(0.05));
        assert!(!app.take_toast_entered_hold());

        // 淡入完毕进入保持态后，tick 返回 false 允许主循环停帧
        assert!(!app.tick(0.15));
        assert!(app.take_toast_entered_hold());
        assert!(!app.tick(0.016));

        // 定时器触发淡出 -> 动画收敛后自动清除 Toast
        assert!(app.begin_toast_fade_out());
        assert!(app.tick(0.08));
        assert!(!app.tick(0.25));
        assert!(app.toast.is_none());
    }

    #[test]
    fn create_app_group_top_bar_captures_input_and_preserves_initial_app() {
        let mut app = make_app_state();
        app.enter_create_app_group(Some("Alpha".to_string()));
        assert!(app.is_creating_app_group());
        assert!(app.needs_interactive_top_bar());
        assert!(app.on_create_group_char('办'));
        assert!(app.on_create_group_char('公'));

        let bar = app.layout.top_bar_rect.expect("top bar rect");
        assert!(!app.on_pointer_down(bar.x + 16.0, bar.y + 16.0));
        assert!(matches!(
            app.on_left_click(bar.x + 16.0, bar.y + 16.0),
            ClickOutcome::FocusTopBar(_)
        ));
        let (name, initial) = app
            .take_create_app_group_submission()
            .expect("submission should succeed");
        assert_eq!(name, "办公");
        assert_eq!(initial.as_deref(), Some("Alpha"));
        assert!(!app.is_creating_app_group());
    }
}
