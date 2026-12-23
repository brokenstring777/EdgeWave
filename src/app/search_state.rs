use super::{AppState, TopBarMode, RENAME_MAX_CHARS};
use crate::core::layout::{HitTarget, ROW_HEIGHT_DIP};
use crate::core::search;
use crate::core::text_edit::SingleLineEditor;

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

    pub fn is_creating_app_group(&self) -> bool {
        matches!(self.top_bar, TopBarMode::CreateAppGroup { .. })
    }

    pub fn needs_interactive_top_bar(&self) -> bool {
        self.is_search_active()
            || self.is_recording_hotkey()
            || self.is_renaming_folder()
            || self.is_creating_app_group()
            || self.is_editing_app_group()
    }

    pub fn search_query(&self) -> &str {
        self.search_editor.text()
    }

    pub fn active_editor(&self) -> Option<&SingleLineEditor> {
        match &self.top_bar {
            TopBarMode::Search | TopBarMode::EditAppGroup { .. } => Some(&self.search_editor),
            TopBarMode::RenameFolder { editor, .. }
            | TopBarMode::CreateAppGroup { editor, .. } => Some(editor),
            TopBarMode::Hidden | TopBarMode::RecordingHotkey { .. } => None,
        }
    }

    pub fn active_editor_mut(&mut self) -> Option<&mut SingleLineEditor> {
        match &mut self.top_bar {
            TopBarMode::Search | TopBarMode::EditAppGroup { .. } => Some(&mut self.search_editor),
            TopBarMode::RenameFolder { editor, .. }
            | TopBarMode::CreateAppGroup { editor, .. } => Some(editor),
            TopBarMode::Hidden | TopBarMode::RecordingHotkey { .. } => None,
        }
    }

    pub fn sync_search_after_edit(&mut self) {
        self.search_selected = 0;
        self.scroll_offset = 0.0;
        self.cancel_list_scroll_cue();
        if self.is_editing_app_group() {
            self.refresh_group_picker_results();
        } else {
            self.refresh_search_results();
        }
        self.rebuild_layout();
    }

    pub fn enter_folder_rename(&mut self, folder_id: String, current_name: String) {
        self.search_editor.clear_ime_preedit();
        let editor = SingleLineEditor::with_text(current_name.trim(), RENAME_MAX_CHARS);
        self.top_bar = TopBarMode::RenameFolder { folder_id, editor };
        self.hover = HitTarget::None;
        self.context_menu = None;
        self.rebuild_layout();
    }

    pub fn enter_create_app_group(&mut self, initial_app: Option<String>) {
        self.search_editor.clear_ime_preedit();
        let editor = SingleLineEditor::new(RENAME_MAX_CHARS);
        self.top_bar = TopBarMode::CreateAppGroup {
            initial_app,
            editor,
        };
        self.hover = HitTarget::None;
        self.context_menu = None;
        self.rebuild_layout();
    }

    pub fn exit_top_bar_mode(&mut self) {
        self.search_editor.clear_ime_preedit();
        self.top_bar = TopBarMode::Hidden;
        self.search_entered_from_peek = false;
        self.rebuild_layout();
    }

    pub fn on_rename_char(&mut self, ch: char) -> bool {
        let TopBarMode::RenameFolder { editor, .. } = &mut self.top_bar else {
            return false;
        };
        editor.insert_char(ch)
    }

    pub fn on_create_group_char(&mut self, ch: char) -> bool {
        let TopBarMode::CreateAppGroup { editor, .. } = &mut self.top_bar else {
            return false;
        };
        editor.insert_char(ch)
    }

    pub fn take_rename_submission(&mut self) -> Option<(String, String)> {
        let submitted = match &self.top_bar {
            TopBarMode::RenameFolder { folder_id, editor } => {
                let trimmed = editor.text().trim();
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

    pub fn take_create_app_group_submission(&mut self) -> Option<(String, Option<String>)> {
        let submitted = match &self.top_bar {
            TopBarMode::CreateAppGroup {
                initial_app,
                editor,
            } => {
                let trimmed = editor.text().trim();
                if trimmed.is_empty() {
                    return None;
                }
                (trimmed.to_string(), initial_app.clone())
            }
            _ => return None,
        };
        self.top_bar = TopBarMode::Hidden;
        self.rebuild_layout();
        Some(submitted)
    }

    pub fn enter_search_mode(&mut self) {
        self.top_bar = TopBarMode::Search;
        self.search_editor.clear();
        self.search_selected = 0;
        self.scroll_offset = 0.0;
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
            self.search_editor.text(),
            &self.recent_launches,
        );
        if self.search_results.is_empty() || self.search_selected >= self.search_results.len() {
            self.search_selected = 0;
        }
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
        if !(self.is_search_active() || self.is_editing_app_group())
            || self.search_results.is_empty()
        {
            return false;
        }
        let len = self.search_results.len() as isize;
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

    pub(super) fn ensure_search_selection_visible(&mut self) -> bool {
        if self.layout.max_scroll <= 0.0 {
            return false;
        }
        let before = self.scroll_offset;
        let safe_h = (self.layout.list_clip_rect.h - 8.0).max(ROW_HEIGHT_DIP);
        let item_top = self.search_selected as f32 * ROW_HEIGHT_DIP;
        let item_bot = item_top + ROW_HEIGHT_DIP;
        if item_top < self.scroll_offset {
            self.scroll_offset = item_top;
        } else if item_bot > self.scroll_offset + safe_h {
            self.scroll_offset = (item_bot - safe_h).max(0.0);
        }
        (self.scroll_offset - before).abs() > 0.5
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
