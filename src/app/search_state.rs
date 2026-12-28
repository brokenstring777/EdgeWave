use super::{
    AppState, TopBarMode, ALIAS_EDITOR_MAX_CHARS, CUSTOM_ARGS_MAX_CHARS, CUSTOM_LINK_MAX_CHARS,
    RENAME_MAX_CHARS,
};
use crate::core::config;
use crate::core::layout::HitTarget;
use crate::core::text_edit::SingleLineEditor;
mod search_ops;
pub use search_ops::SearchSlotTarget;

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

    pub fn is_editing_app_aliases(&self) -> bool {
        matches!(self.top_bar, TopBarMode::EditAppAliases { .. })
    }

    pub fn is_editing_custom_args(&self) -> bool {
        matches!(self.top_bar, TopBarMode::EditCustomArgs { .. })
    }

    pub fn is_editing_custom_link(&self) -> bool {
        matches!(self.top_bar, TopBarMode::EditCustomLink { .. })
    }

    pub fn needs_interactive_top_bar(&self) -> bool {
        self.is_search_active()
            || self.is_recording_hotkey()
            || self.is_renaming_folder()
            || self.is_creating_app_group()
            || self.is_editing_app_aliases()
            || self.is_editing_custom_args()
            || self.is_editing_custom_link()
            || self.is_editing_app_group()
            || self.popover_filter_active
    }

    pub fn search_query(&self) -> &str {
        self.search_editor.text()
    }

    pub fn active_editor(&self) -> Option<&SingleLineEditor> {
        if self.popover_filter_active {
            return Some(&self.popover_filter_editor);
        }
        match &self.top_bar {
            TopBarMode::Search | TopBarMode::EditAppGroup { .. } => Some(&self.search_editor),
            TopBarMode::RenameFolder { editor, .. }
            | TopBarMode::CreateAppGroup { editor, .. }
            | TopBarMode::EditAppAliases { editor, .. }
            | TopBarMode::EditCustomArgs { editor, .. } => Some(editor),
            | TopBarMode::EditCustomLink { editor, .. } => Some(editor),
            TopBarMode::Hidden | TopBarMode::RecordingHotkey { .. } => None,
        }
    }

    pub fn active_editor_mut(&mut self) -> Option<&mut SingleLineEditor> {
        if self.popover_filter_active {
            return Some(&mut self.popover_filter_editor);
        }
        match &mut self.top_bar {
            TopBarMode::Search | TopBarMode::EditAppGroup { .. } => Some(&mut self.search_editor),
            TopBarMode::RenameFolder { editor, .. }
            | TopBarMode::CreateAppGroup { editor, .. }
            | TopBarMode::EditAppAliases { editor, .. }
            | TopBarMode::EditCustomArgs { editor, .. } => Some(editor),
            | TopBarMode::EditCustomLink { editor, .. } => Some(editor),
            TopBarMode::Hidden | TopBarMode::RecordingHotkey { .. } => None,
        }
    }

    /// 搜索/筛选词变化后刷新结果；若当时展开了文件夹弹出层则先收起。
    /// 返回是否关闭了原先打开的弹出层，供宿主缩回面板宽度。
    pub fn sync_search_after_edit(&mut self) -> bool {
        let had_popover = self.open_folder_id.is_some();
        if had_popover {
            self.close_folder();
        }
        self.search_selected = 0;
        self.snap_main_scroll(0.0);
        self.cancel_list_scroll_cue();
        if self.is_editing_app_group() {
            self.refresh_group_picker_results();
        } else {
            self.refresh_search_results();
        }
        self.rebuild_layout();
        had_popover
    }

    pub fn enter_folder_rename(&mut self, folder_id: String, current_name: String) {
        let _ = self.exit_popover_filter();
        self.search_editor.clear_ime_preedit();
        self.search_highlights.clear();
        let editor = SingleLineEditor::with_text(current_name.trim(), RENAME_MAX_CHARS);
        self.top_bar = TopBarMode::RenameFolder { folder_id, editor };
        self.hover = HitTarget::None;
        self.context_menu = None;
        self.rebuild_layout();
    }

    pub fn enter_create_app_group(&mut self, initial_app: Option<String>) {
        let _ = self.exit_popover_filter();
        self.search_editor.clear_ime_preedit();
        self.search_highlights.clear();
        let editor = SingleLineEditor::new(RENAME_MAX_CHARS);
        self.top_bar = TopBarMode::CreateAppGroup {
            initial_app,
            editor,
        };
        self.hover = HitTarget::None;
        self.context_menu = None;
        self.rebuild_layout();
    }

    /// 打开应用搜索别名编辑（复用顶部原生输入框，预填已有别名，空提交表示清除全部）。
    pub fn enter_app_alias_editor(&mut self, app_name: String, current_aliases: &[String]) {
        let _ = self.exit_popover_filter();
        self.search_editor.clear_ime_preedit();
        self.search_highlights.clear();
        let prefill = config::format_alias_input(current_aliases);
        let editor = SingleLineEditor::with_text(&prefill, ALIAS_EDITOR_MAX_CHARS);
        self.top_bar = TopBarMode::EditAppAliases { app_name, editor };
        self.hover = HitTarget::None;
        self.context_menu = None;
        self.rebuild_layout();
    }

    /// 打开自定义快捷方式启动参数编辑（复用顶部原生输入框，空提交表示清除参数）。
    pub fn enter_custom_args_editor(
        &mut self,
        custom_index: usize,
        app_name: String,
        current_args: Option<&str>,
    ) {
        let _ = self.exit_popover_filter();
        self.search_editor.clear_ime_preedit();
        self.search_highlights.clear();
        let prefill = current_args.map(str::trim).unwrap_or("");
        let editor = SingleLineEditor::with_text(prefill, CUSTOM_ARGS_MAX_CHARS);
        self.top_bar = TopBarMode::EditCustomArgs {
            custom_index,
            app_name,
            editor,
        };
        self.hover = HitTarget::None;
        self.context_menu = None;
        self.rebuild_layout();
    }

    /// 退出依赖裸下标的顶栏编辑器（自定义参数 / 自定义链接 / 文件夹重命名）。
    /// 返回是否实际退出了上述任一模式。
    pub fn dismiss_indexed_top_bar_editors(&mut self) -> bool {
        if matches!(
            self.top_bar,
            TopBarMode::EditCustomArgs { .. }
                | TopBarMode::EditCustomLink { .. }
                | TopBarMode::RenameFolder { .. }
        ) {
            self.top_bar = TopBarMode::Hidden;
            true
        } else {
            false
        }
    }

    /// 退出顶栏编辑模式；若仍有文件夹弹出层一并收起，返回是否关闭了弹出层。
    pub fn exit_top_bar_mode(&mut self) -> bool {
        let had_popover = self.open_folder_id.is_some();
        if had_popover {
            self.close_folder();
        }
        self.search_editor.clear_ime_preedit();
        self.search_highlights.clear();
        self.top_bar = TopBarMode::Hidden;
        self.search_entered_from_peek = false;
        self.rebuild_layout();
        had_popover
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

    pub fn on_alias_char(&mut self, ch: char) -> bool {
        let TopBarMode::EditAppAliases { editor, .. } = &mut self.top_bar else {
            return false;
        };
        editor.insert_char(ch)
    }

    pub fn on_custom_args_char(&mut self, ch: char) -> bool {
        let TopBarMode::EditCustomArgs { editor, .. } = &mut self.top_bar else {
            return false;
        };
        editor.insert_char(ch)
    }

    /// 回车提交自定义启动参数编辑：空文本同样返回，表示清除启动参数。
    pub fn take_custom_args_submission(&mut self) -> Option<(usize, String, String)> {
        let submitted = match &self.top_bar {
            TopBarMode::EditCustomArgs {
                custom_index,
                app_name,
                editor,
            } => (
                *custom_index,
                app_name.clone(),
                editor.text().trim().to_string(),
            ),
            _ => return None,
        };
        self.top_bar = TopBarMode::Hidden;
        self.rebuild_layout();
        Some(submitted)
    }

    /// 打开白名单链接编辑（单行输入「名称 | 链接」，省略名称时按链接自动生成）。
    pub fn enter_custom_link_editor(
        &mut self,
        edit_index: Option<usize>,
        initial_name: &str,
        initial_uri: &str,
    ) {
        let _ = self.exit_popover_filter();
        self.search_editor.clear_ime_preedit();
        self.search_highlights.clear();
        let prefill = if initial_uri.is_empty() {
            String::new()
        } else if initial_name.trim().is_empty() {
            format!("| {initial_uri}")
        } else {
            format!("{} | {initial_uri}", initial_name.trim())
        };
        let editor = SingleLineEditor::with_text(&prefill, CUSTOM_LINK_MAX_CHARS);
        self.top_bar = TopBarMode::EditCustomLink { edit_index, editor };
        self.hover = HitTarget::None;
        self.context_menu = None;
        self.rebuild_layout();
    }

    pub fn on_custom_link_char(&mut self, ch: char) -> bool {
        let TopBarMode::EditCustomLink { editor, .. } = &mut self.top_bar else {
            return false;
        };
        editor.insert_char(ch)
    }

    /// 回车提交链接编辑；返回 `(编辑下标, 名称, URI)`，空输入返回 `None`。
    pub fn take_custom_link_submission(&mut self) -> Option<(Option<usize>, String, String)> {
        let (edit_index, name, uri) = match &self.top_bar {
            TopBarMode::EditCustomLink { edit_index, editor } => {
                let raw = editor.text().trim();
                if raw.is_empty() {
                    return None;
                }
                if let Some((left, right)) = raw.split_once('|') {
                    (*edit_index, left.trim().to_string(), right.trim().to_string())
                } else {
                    (*edit_index, String::new(), raw.to_string())
                }
            }
            _ => return None,
        };
        self.top_bar = TopBarMode::Hidden;
        self.rebuild_layout();
        Some((edit_index, name, uri))
    }

    /// 回车提交别名编辑：空文本也返回 `Some((app_name, vec![]))`，用于清除全部别名。
    pub fn take_alias_submission(&mut self) -> Option<(String, Vec<String>)> {
        let submitted = match &self.top_bar {
            TopBarMode::EditAppAliases { app_name, editor } => {
                (app_name.clone(), config::parse_alias_input(editor.text()))
            }
            _ => return None,
        };
        self.top_bar = TopBarMode::Hidden;
        self.rebuild_layout();
        Some(submitted)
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
}

#[cfg(test)]
mod tests;
