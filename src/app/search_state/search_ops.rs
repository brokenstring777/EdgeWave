use super::{AppState, TopBarMode};
use crate::core::layout::{HitTarget, FOLDER_SECTION_GAP_DIP};
use crate::core::model::{AppEntry, FolderSpec};
use crate::core::search;
use crate::core::search_highlight::{compute_highlight_ranges, Utf16HighlightRange};

/// 搜索态合并顺位（`Ctrl+1..9`）映射目标，与 `layout.rows`（先应用后文件夹）顺序严格一致。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchSlotTarget {
    App { app_id: String, target: String },
    Folder(String),
}

impl AppState {
    pub fn enter_search_mode(&mut self) {
        self.top_bar = TopBarMode::Search;
        self.search_editor.clear();
        self.search_selected = 0;
        self.snap_main_scroll(0.0);
        self.cancel_list_scroll_cue();
        self.hover = HitTarget::None;
        self.context_menu = None;
        self.close_folder();
        self.refresh_search_results();
        self.entrance.restart_list();
        self.rebuild_layout();
    }

    pub fn enter_hotkey_recording(&mut self) {
        self.top_bar = TopBarMode::RecordingHotkey {
            status_msg: None,
            is_error: false,
        };
        self.search_entered_from_peek = false;
        self.search_editor.clear();
        self.search_highlights.clear();
        self.search_selected = 0;
        self.hover = HitTarget::None;
        self.context_menu = None;
        self.close_folder();
        self.rebuild_layout();
    }

    pub fn set_hotkey_record_status(&mut self, msg: String, is_error: bool) {
        if matches!(self.top_bar, TopBarMode::RecordingHotkey { .. }) {
            self.top_bar = TopBarMode::RecordingHotkey {
                status_msg: Some(msg),
                is_error,
            };
        }
    }

    pub(in crate::app) fn clear_search_buffers(&mut self) {
        self.search_results.clear();
        self.search_folder_results.clear();
        self.search_highlights.clear();
    }

    pub(in crate::app) fn refresh_search_highlights(&mut self) {
        self.search_highlights.clear();
        let query = self.search_editor.text();
        if query.trim().is_empty() {
            return;
        }
        for app in &self.search_results {
            let ranges = compute_highlight_ranges(&app.name, query);
            if !ranges.is_empty() {
                self.search_highlights.insert(app.id.clone(), ranges);
            }
        }
        if self.is_search_active() {
            for folder in &self.search_folder_results {
                let ranges = compute_highlight_ranges(&folder.name, query);
                if !ranges.is_empty() {
                    self.search_highlights.insert(folder.id.clone(), ranges);
                }
            }
        }
    }

    /// 只读查询缓存中的搜索高亮区间（渲染 60fps 热路径零重算）。
    pub fn highlight_ranges_for(&self, id: &str) -> &[Utf16HighlightRange] {
        self.search_highlights
            .get(id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn refresh_search_results(&mut self) {
        self.search_results = search::filter_apps_with_recency_and_options(
            &self.all_apps_cache,
            self.search_editor.text(),
            &self.recent_launches,
            &self.snapshot.custom_launch_options,
        );
        self.search_folder_results =
            search::filter_folders(&self.snapshot.folders, self.search_editor.text());
        let total = self.search_results.len() + self.search_folder_results.len();
        if total == 0 || self.search_selected >= total {
            self.search_selected = 0;
        }
        self.refresh_search_highlights();
    }

    pub fn on_search_char(&mut self, ch: char) -> bool {
        if !(self.is_search_active() || self.is_editing_app_group())
            || !self.search_editor.insert_char(ch)
        {
            return false;
        }
        self.sync_search_after_edit();
        true
    }

    pub fn clear_search_query(&mut self) -> bool {
        if !(self.is_search_active() || self.is_editing_app_group()) || !self.search_editor.clear() {
            return false;
        }
        self.sync_search_after_edit();
        true
    }

    pub fn on_search_move_selection(&mut self, delta: isize) -> bool {
        let total = if self.is_search_active() {
            self.search_results.len() + self.search_folder_results.len()
        } else {
            self.search_results.len()
        };
        if !(self.is_search_active() || self.is_editing_app_group())
            || total == 0
        {
            return false;
        }
        let len = total as isize;
        let next = (self.search_selected as isize + delta).rem_euclid(len) as usize;
        if next == self.search_selected {
            return false;
        }
        self.search_selected = next;
        let scrolled = self.ensure_search_selection_visible();
        self.rebuild_layout();
        if scrolled {
            self.note_main_list_scroll_activity();
        }
        true
    }

    pub(in crate::app) fn ensure_search_selection_visible(&mut self) -> bool {
        if self.layout.max_scroll <= 0.0 {
            return false;
        }
        let row_h = self.layout.row_height_dip.max(1.0);
        let safe_h = (self.layout.list_clip_rect.h - 8.0).max(row_h);
        let mut item_top = self.search_selected as f32 * row_h;
        // 搜索态应用行与文件夹行之间有分隔间距：选中文件夹行时补上该间距以精准滚动。
        if self.is_search_active()
            && self.search_selected >= self.search_results.len()
            && !self.search_results.is_empty()
            && !self.search_folder_results.is_empty()
        {
            item_top += FOLDER_SECTION_GAP_DIP;
        }
        let item_bot = item_top + row_h;
        let cur_target = self.list_scroll.target();
        let next_target = if item_top < cur_target {
            Some(item_top)
        } else if item_bot > cur_target + safe_h {
            Some((item_bot - safe_h).max(0.0))
        } else {
            None
        };
        next_target.is_some_and(|t| self.scroll_main_to_target(t))
    }

    /// 当前搜索选中的合并下标若落在应用区间，返回该应用；选中文件夹行时返回 `None`。
    pub fn selected_search_app(&self) -> Option<&AppEntry> {
        if !self.is_search_active() {
            return None;
        }
        self.search_results.get(self.search_selected)
    }

    /// 当前搜索选中的合并下标若落在文件夹/分组区间，返回对应 `FolderSpec`。
    pub fn selected_search_folder(&self) -> Option<&FolderSpec> {
        if !self.is_search_active() {
            return None;
        }
        let folder_idx = self.search_selected.checked_sub(self.search_results.len())?;
        self.search_folder_results.get(folder_idx)
    }

    #[allow(dead_code)]
    pub fn selected_search_target(&self) -> Option<String> {
        self.selected_search_app().map(|a| a.target.clone())
    }

    pub fn selected_search_app_launch(&self) -> Option<(String, String)> {
        self.selected_search_app()
            .map(|a| (a.id.clone(), a.target.clone()))
    }

    pub fn selected_search_folder_id(&self) -> Option<String> {
        self.selected_search_folder().map(|f| f.id.clone())
    }

    /// 按搜索态合并顺位（先应用后文件夹，与 `layout.rows` 严格一致）查询直达目标。
    pub fn search_slot_target(&self, index: usize) -> Option<SearchSlotTarget> {
        if !self.is_search_active() {
            return None;
        }
        if let Some(app) = self.search_results.get(index) {
            return Some(SearchSlotTarget::App {
                app_id: app.id.clone(),
                target: app.target.clone(),
            });
        }
        let folder_idx = index.checked_sub(self.search_results.len())?;
        self.search_folder_results
            .get(folder_idx)
            .map(|folder| SearchSlotTarget::Folder(folder.id.clone()))
    }

    /// 普通列表按名称查找可见应用（别名编辑打开时读取 `AppEntry.aliases` 等场景）。
    pub fn find_app_by_name(&self, name: &str) -> Option<&AppEntry> {
        self.visible_apps()
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(name.trim()))
    }
}

