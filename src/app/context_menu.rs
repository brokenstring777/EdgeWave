//! 右键菜单 App 侧纯逻辑辅助：虚拟分组启动资格、键盘唤起锚点与菜单键盘状态。
//! 独立小模块，避免改动已接近 500 行的 `pointer.rs` / `state_lifecycle.rs`。

use super::{AppState, TopBarMode};
use crate::core::context_menu::{ContextMenuAction, ContextMenuTarget};
use crate::core::custom_target::{classify_custom_target, CustomTargetKind};
use crate::core::layout::HitTarget;
use crate::core::model::{AppKind, FolderItem};

impl AppState {
    /// 弹出层成员的「管理员运行 / 打开新实例」资格：
    /// 仅虚拟应用分组成员开放，真实目录弹出项恒为 `(false, false)`。
    /// 与主列表 `AppRow` 同一公式：`can_run_as_admin` 仅 Exe / 非 .url 快捷方式，
    /// 并显式跳过目录、UWP、白名单 URI 与 `.url`；`show_open_new_instance` 同样受 `switch_to_running` 门控。
    pub(in crate::app) fn popover_app_context_flags(
        &self,
        item: &FolderItem,
        parent_app_group_id: Option<&str>,
    ) -> (bool, bool) {
        if parent_app_group_id.is_none() || item.is_dir {
            return (false, false);
        }
        let target = item.path.trim();
        let lower = target.to_ascii_lowercase();
        let is_url = lower.ends_with(".url");
        let is_uri = matches!(
            classify_custom_target(target),
            Ok(CustomTargetKind::AllowedUri(_))
        );
        let is_uwp = lower.starts_with("shell:appsfolder");
        let matched_kind = self
            .all_apps_cache
            .iter()
            .find(|a| {
                a.name.trim().eq_ignore_ascii_case(item.name.trim())
                    && super::view_layout::launch_targets_match(&a.target, target)
            })
            .map(|a| a.kind.clone())
            .or_else(|| {
                if lower.ends_with(".exe") {
                    Some(AppKind::Exe)
                } else if lower.ends_with(".lnk") {
                    Some(AppKind::Shortcut)
                } else {
                    None
                }
            });
        let can_run_as_admin = matches!(
            matched_kind,
            Some(AppKind::Exe | AppKind::Shortcut)
        ) && !is_url
            && !is_uri
            && !is_uwp;
        let show_open_new_instance = self.config.edge.switch_to_running && can_run_as_admin;
        (can_run_as_admin, show_open_new_instance)
    }

    /// 主动键盘唤起（VK_APPS / Shift+F10）门禁：非编辑器/热键录制/快筛/分组勾选/速查卡/引导卡，且面板展开可见。
    pub fn can_invoke_context_menu_from_keyboard(&self) -> bool {
        self.context_menu.is_none()
            && self.is_expanded
            && self.is_visible()
            && !self.is_ambient
            && !self.drag.is_active()
            && !self.onboarding_active
            && !self.is_shortcut_help_open()
            && !self.is_popover_filter_active()
            && matches!(&self.top_bar, TopBarMode::Hidden | TopBarMode::Search)
            && !self.popover_anim.is_closing()
    }

    /// 当前焦点行的菜单唤起中心坐标（必要时收敛到可视交集中心并复核命中，避免误弹 Blank）。
    pub fn context_menu_keyboard_anchor(&self) -> Option<(f32, f32)> {
        let focus = if self.is_search_active() && !self.is_popover_keyboard_active() {
            if let Some(app) = self.selected_search_app() {
                HitTarget::AppRow(app.id.clone())
            } else {
                let fid = self.selected_search_folder_id()?;
                HitTarget::FolderRow(fid)
            }
        } else {
            match self.keyboard_focus.as_ref()? {
                t @ (HitTarget::AppRow(_)
                | HitTarget::FolderRow(_)
                | HitTarget::PopoverFileRow(_)) => t.clone(),
                _ => return None,
            }
        };
        let r = self.target_rect(&focus)?;
        let ax = r.x + r.w * 0.5;
        let ay = r.y + r.h * 0.5;
        if self.hit_test_ignoring_closing_popover(ax, ay) == focus {
            return Some((ax, ay));
        }
        let clip = if matches!(focus, HitTarget::PopoverFileRow(_)) {
            self.layout.popover.as_ref()?.list_clip_rect
        } else {
            self.layout.list_clip_rect
        };
        let top = r.y.max(clip.y);
        let bottom = (r.y + r.h).min(clip.y + clip.h);
        if bottom - top > 4.0 {
            let cy = top + (bottom - top) * 0.5;
            if self.hit_test_ignoring_closing_popover(ax, cy) == focus {
                return Some((ax, cy));
            }
        }
        None
    }

    pub fn select_first_context_menu_item(&mut self) -> bool {
        let Some(menu) = self.context_menu.as_mut() else {
            return false;
        };
        if menu.items.is_empty() {
            return false;
        }
        let changed = menu.hovered_index != Some(0);
        menu.hovered_index = Some(0);
        let scrolled = menu.ensure_index_visible(0);
        changed || scrolled
    }

    pub fn context_menu_move_selection(&mut self, delta: i32) -> bool {
        self.context_menu
            .as_mut()
            .is_some_and(|menu| menu.move_selection(delta))
    }

    pub fn context_menu_select_edge(&mut self, to_end: bool) -> bool {
        self.context_menu
            .as_mut()
            .is_some_and(|menu| menu.select_edge(to_end))
    }

    /// Enter / Space：有选中项则取出菜单并返回待执行动作；无选中项则选中第 0 项（不误执行）。
    pub fn context_menu_activate_or_select_first(
        &mut self,
    ) -> Option<(ContextMenuTarget, ContextMenuAction, Option<String>)> {
        let menu = self.context_menu.as_ref()?;
        if let Some(idx) = menu.hovered_index.filter(|&i| i < menu.items.len()) {
            let action = menu.items[idx].action;
            let taken = self.context_menu.take()?;
            return Some((taken.target, action, taken.app_id));
        }
        let _ = self.select_first_context_menu_item();
        None
    }
}

#[cfg(test)]
mod tests;
