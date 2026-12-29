//! 虚拟应用分组（`app_group`）快速勾选组建模式的纯状态逻辑：筛选、置顶排序、连续切换与退出汇总。

use super::{AppState, TopBarMode};
use crate::core::layout::HitTarget;
use crate::core::model::{AppEntry, FolderKind};
use crate::core::search;

impl AppState {
    pub fn is_editing_app_group(&self) -> bool {
        matches!(self.top_bar, TopBarMode::EditAppGroup { .. })
    }

    pub fn active_group_picker_id(&self) -> Option<&str> {
        match &self.top_bar {
            TopBarMode::EditAppGroup { group_id, .. } => Some(group_id.as_str()),
            _ => None,
        }
    }

    pub fn active_group_picker_info(&self) -> Option<(&str, &str, usize)> {
        let TopBarMode::EditAppGroup {
            group_id,
            group_name,
            ..
        } = &self.top_bar
        else {
            return None;
        };
        let count = self
            .snapshot
            .folders
            .iter()
            .find(|f| f.id == *group_id && f.kind == FolderKind::AppGroup)
            .map_or(0, |f| f.app_names.len());
        Some((group_id.as_str(), group_name.as_str(), count))
    }

    pub fn is_app_in_active_group(&self, app_name: &str) -> bool {
        let Some(gid) = self.active_group_picker_id() else {
            return false;
        };
        let needle = app_name.trim();
        self.snapshot
            .folders
            .iter()
            .find(|f| f.id == gid && f.kind == FolderKind::AppGroup)
            .is_some_and(|f| {
                f.app_names
                    .iter()
                    .any(|n| n.trim().eq_ignore_ascii_case(needle))
            })
    }

    pub fn enter_group_picker(&mut self, group_id: String, group_name: String) {
        let initial_count = self
            .snapshot
            .folders
            .iter()
            .find(|f| f.id == group_id && f.kind == FolderKind::AppGroup)
            .map_or(0, |f| f.app_names.len());
        self.top_bar = TopBarMode::EditAppGroup {
            group_id,
            group_name,
            initial_count,
        };
        self.search_entered_from_peek = false;
        self.search_editor.clear();
        self.search_folder_results.clear();
        self.search_selected = 0;
        self.snap_main_scroll(0.0);
        self.keyboard_focus = None;
        self.hover = HitTarget::None;
        self.context_menu = None;
        self.cancel_list_scroll_cue();
        self.close_folder();
        self.refresh_group_picker_results();
        self.entrance.restart_list();
        self.rebuild_layout();
    }

    /// 退出快速勾选模式；若成员数量相对进入时发生变化，返回最新成员数以供汇总 Toast。
    pub fn exit_group_picker(&mut self) -> Option<usize> {
        let TopBarMode::EditAppGroup {
            group_id,
            initial_count,
            ..
        } = self.top_bar.clone()
        else {
            return None;
        };
        let final_count = self
            .snapshot
            .folders
            .iter()
            .find(|f| f.id == group_id && f.kind == FolderKind::AppGroup)
            .map_or(0, |f| f.app_names.len());
        self.search_editor.clear();
        self.clear_search_buffers();
        self.search_selected = 0;
        self.snap_main_scroll(0.0);
        self.keyboard_focus = None;
        self.top_bar = TopBarMode::Hidden;
        self.cancel_list_scroll_cue();
        self.rebuild_layout();
        (final_count != initial_count).then_some(final_count)
    }

    /// 在快速勾选模式下刷新候选清单：
    /// 空查询按「已加入（组内稳定顺序） -> 未加入（拼音/名称序）」排列；
    /// 非空查询复用拼音与多词空格分词过滤，同样保证已加入项置顶且组内稳定。
    pub fn refresh_group_picker_results(&mut self) {
        let Some(gid) = self.active_group_picker_id().map(str::to_string) else {
            return;
        };
        let member_names: Vec<String> = self
            .snapshot
            .folders
            .iter()
            .find(|f| f.id == gid && f.kind == FolderKind::AppGroup)
            .map(|f| f.app_names.clone())
            .unwrap_or_default();

        let query = self.search_editor.text();
        let mut items: Vec<AppEntry> = if query.trim().is_empty() {
            let mut all = self.all_apps_cache.clone();
            all.sort_by(|a, b| {
                a.pinyin_full
                    .to_lowercase()
                    .cmp(&b.pinyin_full.to_lowercase())
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
            all
        } else {
            search::filter_apps_with_recency_and_options(
                &self.all_apps_cache,
                query,
                &self.recent_launches,
                &self.snapshot.custom_launch_options,
            )
        };

        let missing_entries: Vec<AppEntry> = {
            let mut seen = std::collections::HashSet::new();
            member_names
                .iter()
                .filter_map(|member| {
                    let trimmed = member.trim();
                    if trimmed.is_empty() {
                        return None;
                    }
                    let key = trimmed.to_ascii_lowercase();
                    if !seen.insert(key.clone()) {
                        return None;
                    }
                    let exists = self
                        .all_apps_cache
                        .iter()
                        .any(|a| a.name.trim().eq_ignore_ascii_case(trimmed));
                    if exists {
                        return None;
                    }
                    let (letter, pinyin_full, pinyin_initials) =
                        crate::core::pinyin_index::build_index(member);
                    Some(AppEntry {
                        id: format!("missing_member:{}", crate::core::model::fnv1a64_hex(&key)),
                        name: member.clone(),
                        target: String::new(),
                        kind: crate::core::model::AppKind::File,
                        letter,
                        pinyin_initials,
                        pinyin_full,
                        aliases: Vec::new(),
                        icon_path: None,
                        is_favorite: false,
                        is_custom: false,
                    })
                })
                .collect()
        };
        if !missing_entries.is_empty() {
            if query.trim().is_empty() {
                items.extend(missing_entries);
            } else {
                items.extend(search::filter_apps_with_recency_and_options(
                    &missing_entries,
                    query,
                    &self.recent_launches,
                    &self.snapshot.custom_launch_options,
                ));
            }
        }

        let member_rank = |name: &str| -> Option<usize> {
            let needle = name.trim();
            member_names
                .iter()
                .position(|m| m.trim().eq_ignore_ascii_case(needle))
        };
        // 稳定排序：组内成员按原成员表顺序置顶，非成员保留既有的拼音/名称序或匹配序。
        items.sort_by_key(|entry| match member_rank(&entry.name) {
            Some(pos) => (0u8, pos),
            None => (1u8, 0),
        });

        self.search_results = items;
        if self.search_results.is_empty() || self.search_selected >= self.search_results.len() {
            self.search_selected = 0;
        }
        self.refresh_search_highlights();
    }

    /// 同步内存快照中的虚拟分组成员并刷新勾选列表（不退出模式、不重扫全盘）。
    pub fn apply_group_member_toggle(&mut self, group_id: &str, app_name: &str, added: bool) {
        if let Some(spec) = self
            .snapshot
            .folders
            .iter_mut()
            .find(|f| f.id == group_id && f.kind == FolderKind::AppGroup)
        {
            if added {
                if !spec
                    .app_names
                    .iter()
                    .any(|n| n.trim().eq_ignore_ascii_case(app_name.trim()))
                {
                    spec.app_names.push(app_name.to_string());
                }
            } else {
                spec.app_names
                    .retain(|n| !n.trim().eq_ignore_ascii_case(app_name.trim()));
            }
        }
        if self.active_group_picker_id() == Some(group_id) {
            self.refresh_group_picker_results();
            self.rebuild_layout();
        }
    }

    pub fn selected_group_picker_app_name(&self) -> Option<String> {
        if !self.is_editing_app_group() {
            return None;
        }
        self.search_results
            .get(self.search_selected)
            .or_else(|| self.search_results.first())
            .map(|a| a.name.clone())
    }

    /// `Esc` 行为：若筛选框非空则先清空筛选词并返回 `true`；若已为空则返回 `false` 交由外层退出模式。
    pub fn clear_group_picker_filter_if_non_empty(&mut self) -> bool {
        if !self.is_editing_app_group() || self.search_editor.is_empty_visual() {
            return false;
        }
        if self.search_editor.clear() {
            self.sync_search_after_edit();
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests;
