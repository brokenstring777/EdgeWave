use super::{AppState, ClickOutcome};
use crate::core::layout::HitTarget;
use crate::core::wave_physics::RAIL_COUNT;

impl AppState {
    /// 当前键盘焦点是否落在弹出层内部控件或条目上。
    pub fn is_popover_keyboard_focused(&self) -> bool {
        matches!(
            self.keyboard_focus,
            Some(
                HitTarget::PopoverBackButton
                    | HitTarget::PopoverFilterButton
                    | HitTarget::PopoverSortToggleButton
                    | HitTarget::PopoverOpenDirButton
                    | HitTarget::PopoverLaunchGroupButton
                    | HitTarget::PopoverManageGroupButton
                    | HitTarget::PopoverFileRow(_)
            )
        )
    }

    pub fn is_popover_keyboard_active(&self) -> bool {
        self.open_folder_id.is_some()
            && !self.popover_anim.is_closing()
            && self.is_popover_keyboard_focused()
    }

    /// 键盘方向键 / Home / End 移动当前焦点行（支持主列表、弹出文件夹与壁纸欣赏态）。
    pub fn on_keyboard_move_vertical(&mut self, delta: isize) -> bool {
        if self.is_popover_filter_active() {
            return self.on_popover_filter_move_selection(delta);
        }
        if (self.is_search_active() || self.is_editing_app_group())
            && !self.is_popover_keyboard_active()
        {
            return self.on_search_move_selection(delta);
        }
        // 若焦点在字母轨，上下键直接在有效字母槽间连续切换
        if matches!(self.keyboard_focus, Some(HitTarget::RailSlot(_))) {
            return self.step_active_rail_slot(delta);
        }
        // 若焦点在弹出文件夹，先在打开按钮与文件行间切换
        if let Some(pop) = self
            .layout
            .popover
            .as_ref()
            .filter(|_| !self.popover_anim.is_closing())
        {
            let mut targets: Vec<HitTarget> = Vec::new();
            if pop.back_btn.is_some() {
                targets.push(HitTarget::PopoverBackButton);
            }
            if pop.filter_btn.is_some() {
                targets.push(HitTarget::PopoverFilterButton);
            }
            if pop.sort_toggle_btn.is_some() {
                targets.push(HitTarget::PopoverSortToggleButton);
            }
            if pop.open_dir_btn.is_some() {
                targets.push(HitTarget::PopoverOpenDirButton);
            } else {
                if pop.launch_group_btn.is_some() {
                    targets.push(HitTarget::PopoverLaunchGroupButton);
                }
                if pop.manage_group_btn.is_some() {
                    targets.push(HitTarget::PopoverManageGroupButton);
                }
            }
            for r in &pop.rows {
                targets.push(HitTarget::PopoverFileRow(r.index));
            }
            if !targets.is_empty()
                && matches!(
                    self.keyboard_focus,
                    Some(
                        HitTarget::PopoverBackButton
                            | HitTarget::PopoverFilterButton
                            | HitTarget::PopoverSortToggleButton
                            | HitTarget::PopoverOpenDirButton
                            | HitTarget::PopoverLaunchGroupButton
                            | HitTarget::PopoverManageGroupButton
                            | HitTarget::PopoverFileRow(_)
                    )
                )
            {
                let cur = self
                    .keyboard_focus
                    .as_ref()
                    .and_then(|f| targets.iter().position(|t| t == f))
                    .unwrap_or(0);
                let next = (cur as isize + delta).rem_euclid(targets.len() as isize) as usize;
                let next_target = targets[next].clone();
                self.keyboard_focus = Some(next_target.clone());
                match next_target {
                    HitTarget::PopoverFileRow(row_idx) => self.ensure_popover_row_visible(row_idx),
                    HitTarget::PopoverBackButton
                    | HitTarget::PopoverFilterButton
                    | HitTarget::PopoverSortToggleButton
                    | HitTarget::PopoverOpenDirButton
                    | HitTarget::PopoverLaunchGroupButton
                    | HitTarget::PopoverManageGroupButton => {
                        let _ = self.scroll_popover_to_target(0.0);
                    }
                    _ => {}
                }
                self.rebuild_layout();
                return true;
            }
        }

        let rows = if let Some(amb) = &self.layout.ambient {
            &amb.rows
        } else {
            &self.layout.rows
        };
        if rows.is_empty() {
            return false;
        }
        let targets: Vec<HitTarget> = rows
            .iter()
            .map(|r| {
                if r.is_folder {
                    HitTarget::FolderRow(r.id.clone())
                } else {
                    HitTarget::AppRow(r.id.clone())
                }
            })
            .collect();
        let next_idx = match self
            .keyboard_focus
            .as_ref()
            .and_then(|f| targets.iter().position(|t| t == f))
        {
            Some(cur) => (cur as isize + delta).rem_euclid(targets.len() as isize) as usize,
            None => {
                if delta >= 0 {
                    0
                } else {
                    targets.len() - 1
                }
            }
        };
        self.keyboard_focus = Some(targets[next_idx].clone());
        let scrolled = self.ensure_list_row_visible(next_idx);
        self.rebuild_layout();
        if scrolled {
            self.note_main_list_scroll_activity();
        }
        true
    }

    pub fn on_keyboard_home_end(&mut self, to_end: bool) -> bool {
        if (self.is_search_active() || self.is_editing_app_group())
            && !self.is_popover_keyboard_active()
        {
            let total = if self.is_search_active() {
                self.search_results.len() + self.search_folder_results.len()
            } else {
                self.search_results.len()
            };
            if total == 0 {
                return false;
            }
            self.search_selected = if to_end {
                total - 1
            } else {
                0
            };
            let scrolled = self.ensure_search_selection_visible();
            self.rebuild_layout();
            if scrolled {
                self.note_main_list_scroll_activity();
            }
            return true;
        }
        if let Some(pop) = self
            .layout
            .popover
            .as_ref()
            .filter(|_| !self.popover_anim.is_closing())
        {
            if matches!(
                self.keyboard_focus,
                Some(
                    HitTarget::PopoverBackButton
                        | HitTarget::PopoverFilterButton
                        | HitTarget::PopoverSortToggleButton
                        | HitTarget::PopoverOpenDirButton
                        | HitTarget::PopoverLaunchGroupButton
                        | HitTarget::PopoverManageGroupButton
                        | HitTarget::PopoverFileRow(_)
                )
            ) && !pop.rows.is_empty()
            {
                let row_idx = if to_end {
                    pop.rows.last().map(|r| r.index).unwrap_or(0)
                } else {
                    pop.rows.first().map(|r| r.index).unwrap_or(0)
                };
                self.keyboard_focus = Some(HitTarget::PopoverFileRow(row_idx));
                self.ensure_popover_row_visible(row_idx);
                self.rebuild_layout();
                return true;
            }
        }
        let rows = if let Some(amb) = &self.layout.ambient {
            &amb.rows
        } else {
            &self.layout.rows
        };
        if rows.is_empty() {
            return false;
        }
        let idx = if to_end { rows.len() - 1 } else { 0 };
        let r = &rows[idx];
        self.keyboard_focus = Some(if r.is_folder {
            HitTarget::FolderRow(r.id.clone())
        } else {
            HitTarget::AppRow(r.id.clone())
        });
        let scrolled = self.ensure_list_row_visible(idx);
        self.rebuild_layout();
        if scrolled {
            self.note_main_list_scroll_activity();
        }
        true
    }

    /// 键盘 Tab / Shift+Tab 在主要区域间切换焦点（字母切换轨 ↔ 主列表 ↔ 弹出文件夹）。
    pub fn on_keyboard_tab(&mut self, reverse: bool) -> bool {
        if self.is_ambient && !self.is_expanded {
            return self.on_keyboard_move_vertical(if reverse { -1 } else { 1 });
        }
        let mut zones: Vec<(u8, HitTarget)> = vec![(0, HitTarget::RailSlot(self.active_slot))];
        if let Some(first) = self.layout.rows.first() {
            zones.push((
                1,
                if first.is_folder {
                    HitTarget::FolderRow(first.id.clone())
                } else {
                    HitTarget::AppRow(first.id.clone())
                },
            ));
        }
        if let Some(pop) = self
            .layout
            .popover
            .as_ref()
            .filter(|_| !self.popover_anim.is_closing())
        {
            let popover_target = if pop.back_btn.is_some() {
                Some(HitTarget::PopoverBackButton)
            } else if pop.sort_toggle_btn.is_some() {
                Some(HitTarget::PopoverSortToggleButton)
            } else if pop.open_dir_btn.is_some() {
                Some(HitTarget::PopoverOpenDirButton)
            } else if pop.launch_group_btn.is_some() {
                Some(HitTarget::PopoverLaunchGroupButton)
            } else if pop.manage_group_btn.is_some() {
                Some(HitTarget::PopoverManageGroupButton)
            } else if pop.filter_btn.is_some() {
                Some(HitTarget::PopoverFilterButton)
            } else {
                pop.rows.first().map(|r0| HitTarget::PopoverFileRow(r0.index))
            };
            if let Some(target) = popover_target {
                zones.push((2, target));
            }
        }
        if zones.is_empty() {
            return false;
        }
        let cur_tag = match &self.keyboard_focus {
            Some(HitTarget::RailSlot(_)) => Some(0u8),
            Some(HitTarget::AppRow(_) | HitTarget::FolderRow(_)) => Some(1),
            Some(
                HitTarget::PopoverBackButton
                | HitTarget::PopoverFilterButton
                | HitTarget::PopoverSortToggleButton
                | HitTarget::PopoverOpenDirButton
                | HitTarget::PopoverLaunchGroupButton
                | HitTarget::PopoverManageGroupButton
                | HitTarget::PopoverFileRow(_),
            ) => Some(2),
            _ => None,
        };
        let cur_idx = cur_tag.and_then(|tag| zones.iter().position(|(t, _)| *t == tag));
        let next_idx = match cur_idx {
            Some(i) => {
                let step = if reverse { -1 } else { 1 };
                (i as isize + step).rem_euclid(zones.len() as isize) as usize
            }
            None => 0,
        };
        self.keyboard_focus = Some(zones[next_idx].1.clone());
        true
    }

    /// 在非空字母轨槽位间前后切换并同步青音连续切换弹簧。
    pub fn step_active_rail_slot(&mut self, delta: isize) -> bool {
        let non_empty: Vec<usize> = (0..RAIL_COUNT)
            .filter(|&i| self.wave.slot_has_items(i))
            .collect();
        if non_empty.is_empty() {
            return false;
        }
        let cur_pos = non_empty
            .iter()
            .position(|&s| s == self.active_slot)
            .unwrap_or(0);
        let next_pos = (cur_pos as isize + delta).rem_euclid(non_empty.len() as isize) as usize;
        let next_slot = non_empty[next_pos];
        if next_slot == self.active_slot && matches!(self.keyboard_focus, Some(HitTarget::RailSlot(_))) {
            return false;
        }
        self.active_slot = next_slot;
        self.keyboard_focus = Some(HitTarget::RailSlot(next_slot));
        self.snap_main_scroll(0.0);
        self.cancel_list_scroll_cue();
        if next_slot != 0 {
            self.close_folder();
        }
        self.rail_tab_motion
            .set_position_target(next_slot as f64, 1.0, self.glass_style.reduce_motion);
        if !self.glass_style.reduce_motion {
            self.rail_tab_motion.begin(false);
            self.rail_tab_motion.end(true, false, self.glass_style);
        }
        self.entrance.restart_list();
        self.rebuild_layout();
        true
    }

    /// 回车 / 空格激活当前键盘焦点项并触发青音标准轻点脉冲。
    pub fn on_keyboard_activate(&mut self) -> ClickOutcome {
        if self.is_popover_filter_active() {
            return self.activate_popover_filter_selection();
        }
        if self.is_editing_app_group() {
            return self
                .selected_group_picker_app_name()
                .map_or(ClickOutcome::None, ClickOutcome::ToggleGroupMember);
        }
        if self.is_search_active() && !self.is_popover_keyboard_active() {
            if let Some(fid) = self.selected_search_folder_id() {
                return ClickOutcome::OpenFolder(fid);
            }
            if let Some((app_id, target)) = self.selected_search_app_launch() {
                return ClickOutcome::LaunchApp { app_id, target };
            }
            return ClickOutcome::None;
        }
        let Some(focus) = self.keyboard_focus.clone() else {
            return ClickOutcome::None;
        };
        let style = self.glass_style;
        if let Some(m) = self.motion_for_target_mut(&focus) {
            m.trigger_keyboard_tap(style);
        }
        self.activate_target(focus)
    }

    /// 键盘展开文件夹或应用分组弹出层时的默认首焦点：非空分组优先聚焦「齐发」按钮。
    pub fn default_popover_keyboard_focus(&self) -> HitTarget {
        let Some(pop) = self.layout.popover.as_ref() else {
            return HitTarget::PopoverOpenDirButton;
        };
        if pop.launch_group_btn.is_some() {
            HitTarget::PopoverLaunchGroupButton
        } else if pop.manage_group_btn.is_some() {
            HitTarget::PopoverManageGroupButton
        } else {
            HitTarget::PopoverOpenDirButton
        }
    }

    pub(super) fn ensure_popover_row_visible(&mut self, row_idx: usize) {
        let Some(pop) = &self.layout.popover else {
            return;
        };
        if pop.max_scroll <= 0.0 {
            return;
        }
        let Some(vis_idx) = pop.rows.iter().position(|r| r.index == row_idx) else {
            return;
        };
        let row_h = pop.row_height_dip.max(1.0);
        let viewport_h = (pop.list_clip_rect.h - 4.0).max(row_h);
        let item_top = vis_idx as f32 * row_h;
        let item_bot = item_top + row_h;
        let cur_target = self.popover_scroll.target();
        let next_target = if item_top < cur_target {
            Some(item_top)
        } else if item_bot > cur_target + viewport_h {
            Some(item_bot - viewport_h)
        } else {
            None
        };
        if let Some(target) = next_target {
            let _ = self.scroll_popover_to_target(target);
        }
    }

    pub(super) fn ensure_list_row_visible(&mut self, row_idx: usize) -> bool {
        if self.layout.max_scroll <= 0.0 {
            return false;
        }
        let row_h = self.layout.row_height_dip.max(1.0);
        let safe_h = (self.layout.list_clip_rect.h - 8.0).max(row_h);
        let item_top = row_idx as f32 * row_h;
        let item_bot = item_top + row_h;
        let cur_target = self.list_scroll.target();
        let next_target = if item_top < cur_target {
            Some(item_top)
        } else if item_bot > cur_target + safe_h {
            Some(item_bot - safe_h)
        } else {
            None
        };
        next_target.is_some_and(|t| self.scroll_main_to_target(t))
    }
}
