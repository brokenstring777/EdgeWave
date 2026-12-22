use super::{AppState, TopBarMode};
use crate::core::layout::{HitTarget, ROW_HEIGHT_DIP};
use crate::core::search;

impl AppState {
    pub fn is_search_active(&self) -> bool {
        self.top_bar == TopBarMode::Search
    }

    pub fn is_recording_hotkey(&self) -> bool {
        matches!(self.top_bar, TopBarMode::RecordingHotkey { .. })
    }

    pub fn is_renaming_folder(&self) -> bool {
        matches!(self.top_bar, TopBarMode::RenameFolder { .. })
    }

    pub fn needs_interactive_top_bar(&self) -> bool {
        self.is_search_active() || self.is_recording_hotkey() || self.is_renaming_folder()
    }

    pub fn enter_folder_rename(&mut self, folder_id: String, current_name: String) {
        let draft: String = current_name.trim().chars().take(32).collect();
        self.top_bar = TopBarMode::RenameFolder { folder_id, draft };
        self.hover = HitTarget::None;
        self.context_menu = None;
        self.rebuild_layout();
    }

    pub fn exit_top_bar_mode(&mut self) {
        self.top_bar = TopBarMode::Hidden;
        self.search_entered_from_peek = false;
        self.rebuild_layout();
    }

    pub fn on_rename_char(&mut self, ch: char) -> bool {
        let TopBarMode::RenameFolder { draft, .. } = &mut self.top_bar else {
            return false;
        };
        if ch.is_control() || draft.chars().count() >= 32 {
            return false;
        }
        draft.push(ch);
        true
    }

    pub fn on_rename_backspace(&mut self) -> bool {
        let TopBarMode::RenameFolder { draft, .. } = &mut self.top_bar else {
            return false;
        };
        draft.pop().is_some()
    }

    pub fn take_rename_submission(&mut self) -> Option<(String, String)> {
        let submitted = match &self.top_bar {
            TopBarMode::RenameFolder { folder_id, draft } => {
                let trimmed = draft.trim();
                if trimmed.is_empty() {
                    return None;
                }
                (folder_id.clone(), trimmed.to_string())
            }
            _ => return None,
        };
        self.top_bar = TopBarMode::Hidden;
        self.rebuild_layout();
        Some(submitted)
    }

    pub fn enter_search_mode(&mut self) {
        self.top_bar = TopBarMode::Search;
        self.search_query.clear();
        self.search_selected = 0;
        self.scroll_offset = 0.0;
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
        self.search_query.clear();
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

    pub(super) fn refresh_search_results(&mut self) {
        self.search_results = search::filter_apps_with_recency(
            &self.all_apps_cache,
            &self.search_query,
            &self.recent_launches,
        );
        if self.search_results.is_empty() || self.search_selected >= self.search_results.len() {
            self.search_selected = 0;
        }
    }

    pub fn on_search_char(&mut self, ch: char) -> bool {
        if !self.is_search_active() || ch.is_control() {
            return false;
        }
        if self.search_query.chars().count() >= 48 {
            return false;
        }
        self.search_query.push(ch);
        self.search_selected = 0;
        self.scroll_offset = 0.0;
        self.refresh_search_results();
        self.rebuild_layout();
        true
    }

    pub fn clear_search_query(&mut self) -> bool {
        if !self.is_search_active() || self.search_query.is_empty() {
            return false;
        }
        self.search_query.clear();
        self.search_selected = 0;
        self.scroll_offset = 0.0;
        self.refresh_search_results();
        self.rebuild_layout();
        true
    }

    pub fn on_search_backspace(&mut self) -> bool {
        if !self.is_search_active() {
            return false;
        }
        if self.search_query.pop().is_none() {
            return false;
        }
        self.search_selected = 0;
        self.scroll_offset = 0.0;
        self.refresh_search_results();
        self.rebuild_layout();
        true
    }

    pub fn on_search_move_selection(&mut self, delta: isize) -> bool {
        if !self.is_search_active() || self.search_results.is_empty() {
            return false;
        }
        let len = self.search_results.len() as isize;
        let next = (self.search_selected as isize + delta).rem_euclid(len) as usize;
        if next == self.search_selected {
            return false;
        }
        self.search_selected = next;
        self.ensure_search_selection_visible();
        self.rebuild_layout();
        true
    }

    pub(super) fn ensure_search_selection_visible(&mut self) {
        let safe_h = (self.layout.list_clip_rect.h - 8.0).max(ROW_HEIGHT_DIP);
        let item_top = self.search_selected as f32 * ROW_HEIGHT_DIP;
        let item_bot = item_top + ROW_HEIGHT_DIP;
        if item_top < self.scroll_offset {
            self.scroll_offset = item_top;
        } else if item_bot > self.scroll_offset + safe_h {
            self.scroll_offset = (item_bot - safe_h).max(0.0);
        }
    }

    pub fn selected_search_target(&self) -> Option<String> {
        if !self.is_search_active() {
            return None;
        }
        self.search_results
            .get(self.search_selected)
            .or_else(|| self.search_results.first())
            .map(|a| a.target.clone())
    }
}
