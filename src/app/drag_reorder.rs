//! 应用层有限拖拽排序与键盘 `Alt+↑/↓` 后备协调（零 `unsafe`、零 `windows::`）。

use super::{AppState, ClickOutcome, TopBarMode};
use crate::core::drag_reorder::{
    build_reorder_command, compute_insertion_slot, reorder_vec_relative, DragActive, DragCandidate,
    DragSession, DragZone, ReorderCommand,
};
use crate::core::layout::HitTarget;
use crate::core::model::FolderKind;

impl AppState {
    /// 当前界面模式是否允许发起或继续拖拽/键盘排序。
    pub fn can_reorder_in_current_mode(&self) -> bool {
        self.is_expanded
            && !self.is_ambient
            && !self.onboarding_active
            && self.context_menu.is_none()
            && self.top_bar == TopBarMode::Hidden
    }

    /// 识别可排序命中目标及其所属隔离作用域、源索引与行 ID。
    /// 严禁：预览态（`favorites` 为空）、字母槽 `A–Z`、搜索态、分组快选态、引导态、右键菜单态、真实磁盘目录弹出层。
    pub fn reorder_target_for_hit(&self, hit: &HitTarget) -> Option<(DragZone, usize, String)> {
        if !self.can_reorder_in_current_mode() {
            return None;
        }
        match hit {
            HitTarget::AppRow(id) => {
                if self.active_slot != 0
                    || self.snapshot.favorites.is_empty()
                    || self.snapshot.favorites.len() < 2
                {
                    return None;
                }
                let pos = self.snapshot.favorites.iter().position(|a| a.id == *id)?;
                Some((DragZone::Favorites, pos, id.clone()))
            }
            HitTarget::FolderRow(id) => {
                if self.active_slot != 0 || self.snapshot.folders.len() < 2 {
                    return None;
                }
                let pos = self.snapshot.folders.iter().position(|f| f.id == *id)?;
                Some((DragZone::Folders, pos, id.clone()))
            }
            HitTarget::PopoverFileRow(idx) => {
                let spec = self.open_folder_spec()?;
                if spec.kind != FolderKind::AppGroup
                    || self.has_active_popover_filter_query()
                    || self.popover_items.len() < 2
                    || *idx >= self.popover_items.len()
                {
                    return None;
                }
                Some((
                    DragZone::AppGroupItems {
                        group_id: spec.id.clone(),
                    },
                    *idx,
                    idx.to_string(),
                ))
            }
            _ => None,
        }
    }

    pub(super) fn begin_press_and_drag(&mut self, hit: &HitTarget, x: f32, y: f32) {
        self.pressed_target = Some(hit.clone());
        self.press_origin_dip = Some((x, y));
        self.press_dragged_out = false;
        self.drag = match self.reorder_target_for_hit(hit) {
            Some((zone, source_index, source_id)) => DragSession::Pending(DragCandidate {
                zone,
                source_index,
                source_id,
                origin_dip: (x, y),
            }),
            None => DragSession::Idle,
        };
    }

    pub(super) fn take_press_for_click(&mut self) -> (Option<HitTarget>, bool) {
        self.press_origin_dip = None;
        (self.pressed_target.take(), std::mem::take(&mut self.press_dragged_out))
    }

    /// 在 `on_pointer_move` 中推进拖拽状态机。
    /// 返回 `Some((changed, arm_folder_timer))` 表示拖拽已接管本次移动；
    /// 返回 `None` 表示当前无活跃拖拽且仍在死区内，交由原有按压弹簧与悬停逻辑处理。
    pub(super) fn update_drag_on_move(&mut self, x: f32, y: f32) -> Option<(bool, bool)> {
        match self.drag.clone() {
            DragSession::Idle => None,
            DragSession::Pending(cand) => {
                if !self.can_reorder_in_current_mode() {
                    self.drag.clear();
                    return None;
                }
                if !DragSession::exceeds_threshold(cand.origin_dip, (x, y)) {
                    return None;
                }
                let rects = self.zone_row_rects(&cand.zone);
                if rects.len() < 2 || cand.source_index >= rects.len() {
                    self.drag.clear();
                    return None;
                }
                // 晋升为 Active：立即取消悬停展开定时器，清空按压行微拖偏移。
                self.pending_hover_folder = None;
                self.suppressed_hover_folder = None;
                self.hover = HitTarget::None;
                if self.wave.is_scrubbing {
                    self.wave.on_leave_rail();
                }
                self.reset_pressed_motion_for_drag();
                let (insert_before, indicator_y_dip) = compute_insertion_slot(&rects, y);
                self.drag = DragSession::Active(DragActive {
                    zone: cand.zone.clone(),
                    source_index: cand.source_index,
                    source_id: cand.source_id,
                    origin_dip: cand.origin_dip,
                    cursor_y_dip: y,
                    insert_before,
                    indicator_y_dip: self.clamp_indicator_y(&cand.zone, indicator_y_dip),
                    row_count: rects.len(),
                });
                Some((true, false))
            }
            DragSession::Active(mut active) => {
                if !self.can_reorder_in_current_mode() {
                    self.cancel_active_drag();
                    return Some((true, false));
                }
                let rects = self.zone_row_rects(&active.zone);
                if rects.len() < 2 || active.source_index >= rects.len() {
                    self.cancel_active_drag();
                    return Some((true, false));
                }
                let (insert_before, indicator_y_dip) = compute_insertion_slot(&rects, y);
                active.cursor_y_dip = y;
                active.insert_before = insert_before;
                active.indicator_y_dip = self.clamp_indicator_y(&active.zone, indicator_y_dip);
                active.row_count = rects.len();
                self.pending_hover_folder = None;
                self.hover = HitTarget::None;
                self.drag = DragSession::Active(active);
                Some((true, false))
            }
        }
    }

    /// 滚动或布局变化后同步重算活跃拖拽的指示线位置，防止与列表错位。
    pub fn sync_drag_indicator(&mut self) {
        let DragSession::Active(mut active) = self.drag.clone() else {
            return;
        };
        let rects = self.zone_row_rects(&active.zone);
        if rects.len() < 2 || active.source_index >= rects.len() {
            self.cancel_active_drag();
            return;
        }
        let (insert_before, indicator_y_dip) =
            compute_insertion_slot(&rects, active.cursor_y_dip);
        active.insert_before = insert_before;
        active.indicator_y_dip = self.clamp_indicator_y(&active.zone, indicator_y_dip);
        active.row_count = rects.len();
        self.drag = DragSession::Active(active);
    }

    /// 鼠标松手时结算拖拽：
    /// - `Active` 拖拽绝不触发 `LaunchAndHide` / `OpenFolder`；有效换位返回 `ReorderCommitted`，否则静默返回 `NeedFrame`；
    /// - `Pending` 拖拽（未超死区）静默清除并返回 `None`，让原有单击逻辑照常执行。
    pub(super) fn finish_drag_on_pointer_up(&mut self) -> Option<ClickOutcome> {
        let suppressed = std::mem::take(&mut self.suppress_next_left_click);
        match std::mem::take(&mut self.drag) {
            DragSession::Idle | DragSession::Pending(_) => {
                if suppressed {
                    self.pressed_target = None;
                    self.press_origin_dip = None;
                    self.press_dragged_out = false;
                    Some(ClickOutcome::NeedFrame)
                } else {
                    None
                }
            }
            DragSession::Active(active) => {
                self.reset_pressed_motion_for_drag();
                self.pressed_target = None;
                self.press_origin_dip = None;
                self.press_dragged_out = false;
                if suppressed {
                    return Some(ClickOutcome::NeedFrame);
                }
                Some(match self.build_zone_reorder_command(
                    &active.zone,
                    active.source_index,
                    active.insert_before,
                ) {
                    Some(cmd) => ClickOutcome::ReorderCommitted(cmd),
                    None => ClickOutcome::NeedFrame,
                })
            }
        }
    }

    /// 取消活跃拖拽（`Esc`、右键取消、失焦或捕获丢失时调用），绝不修改配置或顺序。
    pub fn cancel_active_drag(&mut self) -> bool {
        if !self.drag.cancel_active() {
            return false;
        }
        self.suppress_next_left_click = true;
        self.reset_pressed_motion_for_drag();
        self.pressed_target = None;
        self.press_origin_dip = None;
        self.press_dragged_out = false;
        true
    }

    /// 彻底归零拖拽候选/活跃状态（隐藏面板、快照变更、切换配置等退出路径调用）。
    pub fn clear_drag_state(&mut self) -> bool {
        let was_active = self.drag.is_active();
        let was_busy = self.drag.clear();
        if was_active {
            self.suppress_next_left_click = true;
        }
        if was_busy {
            self.reset_pressed_motion_for_drag();
        }
        was_busy
    }

    pub(super) fn clear_press_and_drag(&mut self) {
        self.pressed_target = None;
        self.press_origin_dip = None;
        self.press_dragged_out = false;
        self.drag.clear();
        self.suppress_next_left_click = false;
    }

    /// 为键盘 `Alt+↑/↓` 生成同域锚点重排命令（复用与鼠标拖拽完全一致的门禁与落盘通道）。
    pub fn plan_keyboard_reorder(&self, delta: isize) -> Option<ReorderCommand> {
        if (delta != -1 && delta != 1) || self.drag.is_active() {
            return None;
        }
        let focus = self.keyboard_focus.as_ref()?;
        let (zone, source_index, _) = self.reorder_target_for_hit(focus)?;
        let insert_before = if delta < 0 {
            if source_index == 0 {
                return None;
            }
            source_index - 1
        } else {
            if source_index + 1 >= self.zone_ordered_keys(&zone).len() {
                return None;
            }
            source_index + 2
        };
        self.build_zone_reorder_command(&zone, source_index, insert_before)
    }

    fn build_zone_reorder_command(
        &self,
        zone: &DragZone,
        source_index: usize,
        insert_before: usize,
    ) -> Option<ReorderCommand> {
        let keys = self.zone_ordered_keys(zone);
        let mut cmd = build_reorder_command(zone, &keys, source_index, insert_before)?;
        if let ReorderCommand::Favorite { source_id, before_id, .. } = &mut cmd {
            *source_id = self.snapshot.favorites.get(source_index).map(|a| a.id.clone());
            *before_id = self.snapshot.favorites.get(insert_before).map(|a| a.id.clone());
        }
        Some(cmd)
    }

    /// 原位更新内存快照、焦点与布局（避免全盘重扫闪烁，保持虚拟分组弹出层原位不关闭）。
    pub fn apply_reorder_in_memory(&mut self, cmd: &ReorderCommand) -> bool {
        match cmd {
            ReorderCommand::Favorite {
                source_name,
                before_name,
                source_id,
                before_id,
            } => {
                let src = source_name.trim();
                let before = before_name.as_deref().map(str::trim);
                let changed = if let Some(sid) = source_id.as_deref() {
                    reorder_vec_relative(
                        &mut self.snapshot.favorites,
                        |a| a.id == sid,
                        before_id
                            .as_deref()
                            .map(|bid| move |a: &crate::core::model::AppEntry| a.id == bid),
                    )
                } else {
                    reorder_vec_relative(
                        &mut self.snapshot.favorites,
                        |a| a.name.trim().eq_ignore_ascii_case(src),
                        before.map(|b| move |a: &crate::core::model::AppEntry| a.name.trim().eq_ignore_ascii_case(b)),
                    )
                };
                if changed {
                    self.home_apps = self.snapshot.favorites.clone();
                    if let Some(HitTarget::AppRow(id)) = self.keyboard_focus.clone() {
                        if let Some(pos) = self.snapshot.favorites.iter().position(|a| a.id == id) {
                            let _ = self.ensure_list_row_visible(pos);
                        }
                    }
                    self.rebuild_layout();
                }
                changed
            }
            ReorderCommand::Folder {
                source_id,
                before_id,
            } => {
                let src = source_id.trim();
                let before = before_id.as_deref().map(str::trim);
                let changed = reorder_vec_relative(
                    &mut self.snapshot.folders,
                    |f| f.id == src,
                    before.map(|b| move |f: &crate::core::model::FolderSpec| f.id == b),
                );
                if changed {
                    if let Some(HitTarget::FolderRow(id)) = self.keyboard_focus.clone() {
                        if let Some(pos) = self.snapshot.folders.iter().position(|f| f.id == id) {
                            let row_idx = self.home_apps.len() + pos;
                            let _ = self.ensure_list_row_visible(row_idx);
                        }
                    }
                    self.rebuild_layout();
                }
                changed
            }
            ReorderCommand::AppGroupMember {
                group_id,
                source_name,
                before_name,
                source_index,
                before_index,
            } => {
                let src = source_name.trim();
                let before = before_name.as_deref().map(str::trim);
                let mut changed = false;
                if let Some(spec) = self
                    .snapshot
                    .folders
                    .iter_mut()
                    .find(|f| f.id == *group_id && f.kind == FolderKind::AppGroup)
                {
                    changed |= reorder_vec_relative(
                        &mut spec.app_names,
                        |n| n.trim().eq_ignore_ascii_case(src),
                        before.map(|b| move |n: &String| n.trim().eq_ignore_ascii_case(b)),
                    );
                }
                if self.open_folder_id.as_deref() == Some(group_id.as_str()) {
                    let moved_to = source_index
                        .and_then(|si| move_vec_by_index(&mut self.popover_items, si, *before_index));
                    let (pop_changed, focus_idx) = match moved_to {
                        Some(new_idx) => (true, Some(new_idx)),
                        None if source_index.is_some() => (false, None),
                        None => {
                            let c = reorder_vec_relative(
                                &mut self.popover_items,
                                |item| item.name.trim().eq_ignore_ascii_case(src),
                                before.map(|b| move |item: &crate::core::model::FolderItem| item.name.trim().eq_ignore_ascii_case(b)),
                            );
                            let idx = c.then(|| self.popover_items.iter().position(|item| item.name.trim().eq_ignore_ascii_case(src))).flatten();
                            (c, idx)
                        }
                    };
                    if pop_changed {
                        self.popover_row_motions.clear();
                        if matches!(self.keyboard_focus, Some(HitTarget::PopoverFileRow(_))) {
                            if let Some(new_idx) = focus_idx {
                                self.keyboard_focus = Some(HitTarget::PopoverFileRow(new_idx));
                                self.ensure_popover_row_visible(new_idx);
                            }
                        }
                        changed = true;
                    }
                }
                if changed {
                    self.rebuild_layout();
                }
                changed
            }
        }
    }

    /// 供绘制层判断主列表某行是否正在被拖拽（略降不透明度）。
    pub fn is_list_row_dragging(&self, is_folder: bool, row_id: &str) -> bool {
        let Some(active) = self.drag.active() else {
            return false;
        };
        let zone = if is_folder {
            DragZone::Folders
        } else {
            DragZone::Favorites
        };
        active.is_source_row(&zone, row_id)
    }

    /// 供绘制层判断弹出层某行是否正在被拖拽（略降不透明度）。
    pub fn is_popover_row_dragging(&self, row_idx: usize) -> bool {
        let (Some(active), Some(open_id)) = (self.drag.active(), self.open_folder_id.as_deref())
        else {
            return false;
        };
        match &active.zone {
            DragZone::AppGroupItems { group_id } if group_id == open_id => {
                active.source_index == row_idx
            }
            _ => false,
        }
    }

    fn reset_pressed_motion_for_drag(&mut self) {
        let style = self.glass_style;
        if let Some(target) = self.pressed_target.clone() {
            if let Some(m) = self.motion_for_target_mut(&target) {
                m.end(false, true, style);
            }
        }
    }

    fn clamp_indicator_y(&self, zone: &DragZone, y: f32) -> f32 {
        let clip = if matches!(zone, DragZone::AppGroupItems { .. }) { self.layout.popover.as_ref().map(|p| p.list_clip_rect) } else { Some(self.layout.list_clip_rect) };
        clip.filter(|r| r.h >= 6.0).map_or(y, |r| y.clamp(r.y + 3.0, r.y + r.h - 3.0))
    }
    fn zone_row_rects(&self, zone: &DragZone) -> Vec<(f32, f32)> {
        match zone {
            DragZone::Favorites => self
                .layout
                .rows
                .iter()
                .filter(|r| !r.is_folder)
                .map(|r| (r.rect.y, r.rect.h))
                .collect(),
            DragZone::Folders => self
                .layout
                .rows
                .iter()
                .filter(|r| r.is_folder)
                .map(|r| (r.rect.y, r.rect.h))
                .collect(),
            DragZone::AppGroupItems { group_id } => {
                if self.open_folder_id.as_deref() != Some(group_id.as_str()) {
                    return Vec::new();
                }
                self.layout
                    .popover
                    .as_ref()
                    .map(|p| p.rows.iter().map(|r| (r.rect.y, r.rect.h)).collect())
                    .unwrap_or_default()
            }
        }
    }

    fn zone_ordered_keys(&self, zone: &DragZone) -> Vec<String> {
        match zone {
            DragZone::Favorites => self
                .snapshot
                .favorites
                .iter()
                .map(|a| a.name.clone())
                .collect(),
            DragZone::Folders => self
                .snapshot
                .folders
                .iter()
                .map(|f| f.id.clone())
                .collect(),
            DragZone::AppGroupItems { .. } => self
                .popover_items
                .iter()
                .map(|i| i.name.clone())
                .collect(),
        }
    }
}

fn move_vec_by_index<T>(items: &mut Vec<T>, src: usize, before: Option<usize>) -> Option<usize> {
    if src >= items.len() {
        return None;
    }
    let dst = match before {
        None => items.len() - 1,
        Some(b) if b < items.len() && b != src => if b > src { b - 1 } else { b },
        _ => return None,
    };
    if dst == src {
        return None;
    }
    let item = items.remove(src);
    items.insert(dst, item);
    Some(dst)
}

#[cfg(test)]
mod tests;
