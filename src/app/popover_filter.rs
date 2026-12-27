//! 应用层弹出层原地即时快筛状态机（零 `unsafe`、零 `windows::`）。

use super::{AppState, ClickOutcome, TopBarMode};
use crate::core::layout::HitTarget;
use crate::core::popover_filter::filter_popover_items;
use crate::core::search_highlight::Utf16HighlightRange;

impl AppState {
    pub fn is_popover_filter_active(&self) -> bool {
        self.popover_filter_active
    }

    #[allow(dead_code)]
    pub fn popover_filter_query(&self) -> &str {
        self.popover_filter_editor.text()
    }

    pub fn has_active_popover_filter_query(&self) -> bool {
        self.popover_filter_active && !self.popover_filter_editor.text().trim().is_empty()
    }

    pub fn popover_highlight_ranges_for(&self, item_idx: usize) -> &[Utf16HighlightRange] {
        self.popover_filter_highlights
            .get(&item_idx)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// 开启弹出层原地快筛：若当前处于其他顶栏编辑模式则干净退出，保留当前弹出层不关闭。
    pub fn enter_popover_filter(&mut self) -> bool {
        if self.open_folder_id.is_none() || self.popover_anim.is_closing() || self.popover_loading {
            return false;
        }
        if self.top_bar != TopBarMode::Hidden {
            self.search_editor.clear();
            self.search_editor.clear_ime_preedit();
            self.clear_search_buffers();
            self.search_selected = 0;
            self.search_entered_from_peek = false;
            self.top_bar = TopBarMode::Hidden;
        }
        self.context_menu = None;
        self.clear_drag_state();
        self.popover_filter_active = true;
        self.popover_filter_editor.clear();
        self.keyboard_focus = None;
        self.refresh_popover_filter();
        true
    }

    /// 退出弹出层原地快筛并重置筛选缓存与滚动位置。
    pub fn exit_popover_filter(&mut self) -> bool {
        if !self.popover_filter_active {
            return false;
        }
        self.popover_filter_active = false;
        self.popover_filter_editor.clear();
        self.popover_filter_editor.clear_ime_preedit();
        self.popover_filtered_indices.clear();
        self.popover_filter_highlights.clear();
        if matches!(
            self.hover,
            HitTarget::PopoverFilterField | HitTarget::PopoverFilterClear
        ) {
            self.hover = HitTarget::None;
        }
        if matches!(
            self.keyboard_focus,
            Some(HitTarget::PopoverFilterField | HitTarget::PopoverFilterClear)
        ) {
            self.keyboard_focus = None;
        }
        self.snap_popover_scroll(0.0);
        self.rebuild_layout();
        true
    }

    /// 依据当前快筛输入重算匹配下标与高亮区间，同步修正键盘焦点并重建布局。
    pub fn refresh_popover_filter(&mut self) {
        if !self.popover_filter_active {
            self.popover_filtered_indices.clear();
            self.popover_filter_highlights.clear();
            return;
        }
        let result = filter_popover_items(&self.popover_items, self.popover_filter_editor.text());
        self.popover_filtered_indices = result.indices;
        self.popover_filter_highlights = result.highlights;
        let focus_valid = matches!(
            self.keyboard_focus,
            Some(HitTarget::PopoverFileRow(idx)) if self.popover_filtered_indices.contains(&idx)
        );
        if !focus_valid {
            self.keyboard_focus = self
                .popover_filtered_indices
                .first()
                .copied()
                .map(HitTarget::PopoverFileRow);
        }
        self.snap_popover_scroll(0.0);
        self.rebuild_layout();
    }

    pub fn on_popover_filter_char(&mut self, ch: char) -> bool {
        if !self.popover_filter_active || !self.popover_filter_editor.insert_char(ch) {
            return false;
        }
        self.refresh_popover_filter();
        true
    }

    /// 两段式清除/退出：输入框视觉非空时清空筛选词并返回 `true`（留在快筛态）；
    /// 否则退出快筛并返回 `false`（通知宿主退出交互焦点）。
    pub fn clear_popover_filter_or_exit(&mut self) -> bool {
        if !self.popover_filter_active {
            return false;
        }
        if !self.popover_filter_editor.is_empty_visual() {
            self.popover_filter_editor.clear();
            self.refresh_popover_filter();
            true
        } else {
            let _ = self.exit_popover_filter();
            false
        }
    }

    /// 在弹出层快筛可见行间上下移动焦点（始终落在 `PopoverFileRow` 上）。
    pub fn on_popover_filter_move_selection(&mut self, delta: isize) -> bool {
        if !self.popover_filter_active || self.popover_anim.is_closing() {
            return false;
        }
        let Some(rows) = self
            .layout
            .popover
            .as_ref()
            .map(|p| p.rows.iter().map(|r| r.index).collect::<Vec<_>>())
        else {
            return false;
        };
        if rows.is_empty() {
            self.keyboard_focus = None;
            return false;
        }
        let next_pos = match self.keyboard_focus {
            Some(HitTarget::PopoverFileRow(cur_idx)) => {
                match rows.iter().position(|&i| i == cur_idx) {
                    Some(pos) => (pos as isize + delta).rem_euclid(rows.len() as isize) as usize,
                    None => if delta >= 0 { 0 } else { rows.len() - 1 },
                }
            }
            _ => if delta >= 0 { 0 } else { rows.len() - 1 },
        };
        let row_idx = rows[next_pos];
        if self.keyboard_focus == Some(HitTarget::PopoverFileRow(row_idx)) {
            return false;
        }
        self.keyboard_focus = Some(HitTarget::PopoverFileRow(row_idx));
        self.ensure_popover_row_visible(row_idx);
        self.rebuild_layout();
        true
    }

    /// 快筛态回车激活当前焦点行（或默认首个过滤行）。
    pub fn activate_popover_filter_selection(&self) -> ClickOutcome {
        if !self.popover_filter_active || self.popover_anim.is_closing() {
            return ClickOutcome::None;
        }
        let Some(pop) = self.layout.popover.as_ref() else {
            return ClickOutcome::None;
        };
        let target_idx = match self.keyboard_focus {
            Some(HitTarget::PopoverFileRow(idx)) if pop.rows.iter().any(|r| r.index == idx) => {
                Some(idx)
            }
            _ => pop.rows.first().map(|r| r.index),
        };
        target_idx.map_or(ClickOutcome::None, |idx| self.activate_popover_file_row(idx))
    }

    /// 供 `pointer.rs::activate_target` 单行委派处理弹出层快筛相关点击目标。
    pub fn handle_popover_filter_target(&mut self, target: &HitTarget) -> Option<ClickOutcome> {
        match target {
            HitTarget::PopoverFilterButton => Some(if self.popover_anim.is_closing() {
                ClickOutcome::None
            } else {
                ClickOutcome::TogglePopoverFilter
            }),
            HitTarget::PopoverFilterField => Some(if self.popover_anim.is_closing() {
                ClickOutcome::None
            } else {
                ClickOutcome::FocusPopoverFilter(0.0)
            }),
            HitTarget::PopoverFilterClear => Some(if self.popover_anim.is_closing() {
                ClickOutcome::None
            } else {
                ClickOutcome::ClearOrClosePopoverFilter
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::AppConfig;
    use crate::core::i18n::UiLang;
    use crate::core::model::{FolderItem, FolderKind, FolderSort, FolderSpec, LauncherSnapshot, WorkerTask};

    fn make_item(name: &str, is_dir: bool) -> FolderItem {
        FolderItem {
            name: name.to_string(),
            path: format!(r"C:\Docs\{name}"),
            is_dir,
            file_size: if is_dir { 0 } else { 2048 },
            modified_ts: 1_700_000_000,
            icon_path: None,
        }
    }

    fn make_app_with_open_dir() -> (AppState, u64) {
        let mut app = AppState::new(AppConfig::default(), 620.0, 640.0, UiLang::ZhCn);
        app.glass_style.reduce_motion = true;
        let snap = LauncherSnapshot {
            folders: vec![
                FolderSpec {
                    id: "dir1".to_string(),
                    name: "Docs".to_string(),
                    kind: FolderKind::Directory,
                    path: Some(r"C:\Docs".to_string()),
                    app_names: Vec::new(),
                    max_items: 50,
                    sort_by: FolderSort::Modified,
                },
                FolderSpec {
                    id: "dir2".to_string(),
                    name: "Work".to_string(),
                    kind: FolderKind::Directory,
                    path: Some(r"C:\Work".to_string()),
                    app_names: Vec::new(),
                    max_items: 50,
                    sort_by: FolderSort::Name,
                },
            ],
            ..LauncherSnapshot::default()
        };
        app.on_snapshot(snap);
        app.on_show();
        let req_id = match app.open_folder("dir1").expect("read task") {
            WorkerTask::ReadFolder { request_id, .. } => request_id,
            other => panic!("unexpected task: {other:?}"),
        };
        let items = vec![
            make_item("年度计划.docx", false),
            make_item("微信资料", true),
            make_item("Visual Studio Code.lnk", false),
            make_item("网易云音乐.mp3", false),
        ];
        assert!(app.on_folder_items_ready("dir1", req_id, items, None));
        (app, req_id)
    }

    #[test]
    fn enter_filter_exits_top_bar_without_closing_popover_and_filters_realtime() {
        let (mut app, _) = make_app_with_open_dir();
        // 先打开顶栏搜索，再切入弹出层快筛：必须退出顶栏但不关闭弹出层
        app.top_bar = TopBarMode::Search;
        app.search_editor.set_text("abc");
        assert!(app.enter_popover_filter());
        assert_eq!(app.top_bar, TopBarMode::Hidden);
        assert_eq!(app.open_folder_id.as_deref(), Some("dir1"));
        assert!(app.is_popover_filter_active());
        assert!(app.needs_interactive_top_bar());
        assert_eq!(app.keyboard_focus, Some(HitTarget::PopoverFileRow(0)));

        // 拼音首字母过滤“微信资料” -> 命中原下标 1
        assert!(app.on_popover_filter_char('w'));
        assert!(app.on_popover_filter_char('x'));
        assert_eq!(app.popover_filter_query(), "wx");
        assert!(app.has_active_popover_filter_query());
        assert_eq!(app.popover_filtered_indices, vec![1]);
        assert!(!app.popover_highlight_ranges_for(1).is_empty());
        assert_eq!(app.keyboard_focus, Some(HitTarget::PopoverFileRow(1)));
        let pop = app.layout.popover.as_ref().expect("popover");
        assert_eq!(pop.rows.len(), 1);
        assert_eq!(pop.rows[0].index, 1);

        // 回车直接钻取匹配到的首个目录项
        assert!(matches!(
            app.activate_popover_filter_selection(),
            ClickOutcome::DrillIntoPopoverDir { ref name, .. } if name == "微信资料"
        ));
    }

    #[test]
    fn two_stage_escape_clears_query_then_exits_and_navigation_resets_filter() {
        let (mut app, _) = make_app_with_open_dir();
        assert!(app.enter_popover_filter());
        assert!(app.on_popover_filter_char('音'));
        assert_eq!(app.popover_filtered_indices, vec![3]);

        // 第一段 Esc：仅清词，留在快筛态
        assert!(app.clear_popover_filter_or_exit());
        assert!(app.is_popover_filter_active());
        assert_eq!(app.popover_filter_query(), "");
        assert_eq!(app.popover_filtered_indices, vec![0, 1, 2, 3]);

        // 第二段 Esc：退出快筛态
        assert!(!app.clear_popover_filter_or_exit());
        assert!(!app.is_popover_filter_active());
        assert!(app.popover_filtered_indices.is_empty());
        assert!(app.popover_filter_highlights.is_empty());

        // 钻取子目录自动复位快筛
        assert!(app.enter_popover_filter());
        assert!(app.on_popover_filter_char('w'));
        let req_sub = match app
            .drill_into_popover_dir("微信资料".into(), r"C:\Docs\微信资料".into())
            .expect("sub task")
        {
            WorkerTask::ReadFolder { request_id, .. } => request_id,
            other => panic!("unexpected task: {other:?}"),
        };
        assert!(!app.is_popover_filter_active());
        assert!(app.on_folder_items_ready("dir1", req_sub, vec![make_item("子项.txt", false)], None));

        // 返回上级与关闭弹出层均自动复位快筛
        assert!(app.enter_popover_filter());
        assert!(app.navigate_popover_back().is_some());
        assert!(!app.is_popover_filter_active());

        let _ = app.open_folder("dir2");
        assert!(!app.is_popover_filter_active());
        assert!(app.close_folder());
        assert!(!app.is_popover_filter_active());
    }

    #[test]
    fn on_folder_items_ready_refreshes_active_filter_and_blocks_drag_when_query_active() {
        let (mut app, _) = make_app_with_open_dir();
        assert!(app.enter_popover_filter());
        assert!(app.on_popover_filter_char('v'));
        assert_eq!(app.popover_filtered_indices, vec![2]);

        // reload 原地刷新到达新列表时自动重算过滤结果
        let req_reload = match app.reload_current_popover().expect("reload task") {
            WorkerTask::ReadFolder { request_id, .. } => request_id,
            other => panic!("unexpected task: {other:?}"),
        };
        let new_items = vec![
            make_item("Alpha.txt", false),
            make_item("Vscode Notes.md", false),
        ];
        assert!(app.on_folder_items_ready("dir1", req_reload, new_items, None));
        assert!(app.is_popover_filter_active());
        assert_eq!(app.popover_filtered_indices, vec![1]);
        assert_eq!(app.keyboard_focus, Some(HitTarget::PopoverFileRow(1)));

        // 点击快筛微钮 / 输入框 / 清除键返回对应 ClickOutcome
        let pop = app.layout.popover.as_ref().expect("popover");
        let fbtn = pop.filter_btn.expect("filter_btn");
        let bar = pop.filter_bar_rect.expect("filter_bar");
        let clear = pop.filter_clear_rect.expect("filter_clear");
        assert!(matches!(
            app.on_left_click(bar.x + 12.0, bar.y + 10.0),
            ClickOutcome::FocusPopoverFilter(x) if (x - (bar.x + 12.0)).abs() < 0.01
        ));
        assert!(app.on_pointer_down(clear.x + 10.0, clear.y + 10.0));
        assert!(matches!(
            app.on_left_click(clear.x + 10.0, clear.y + 10.0),
            ClickOutcome::ClearOrClosePopoverFilter
        ));
        assert!(app.on_pointer_down(fbtn.x + 10.0, fbtn.y + 10.0));
        assert!(matches!(
            app.on_left_click(fbtn.x + 10.0, fbtn.y + 10.0),
            ClickOutcome::TogglePopoverFilter
        ));

        // 虚拟分组在有活跃快筛词时禁止拖拽排序，清空筛选词后恢复允许
        app.snapshot.groups.insert(
            "W".into(),
            vec![
                crate::core::model::AppEntry {
                    id: "a1".into(),
                    name: "WeChat".into(),
                    kind: crate::core::model::AppKind::Exe,
                    target: r"C:\Apps\WeChat.exe".into(),
                    letter: "W".into(),
                    pinyin_full: "wechat".into(),
                    pinyin_initials: "w".into(),
                    aliases: Vec::new(),
                    icon_path: None,
                    is_favorite: true,
                    is_custom: false,
                },
                crate::core::model::AppEntry {
                    id: "a2".into(),
                    name: "WinTerm".into(),
                    kind: crate::core::model::AppKind::Exe,
                    target: r"C:\Apps\wt.exe".into(),
                    letter: "W".into(),
                    pinyin_full: "winterm".into(),
                    pinyin_initials: "w".into(),
                    aliases: Vec::new(),
                    icon_path: None,
                    is_favorite: true,
                    is_custom: false,
                },
            ],
        );
        app.snapshot.folders.push(FolderSpec {
            id: "grp1".into(),
            name: "WorkGroup".into(),
            kind: FolderKind::AppGroup,
            path: None,
            app_names: vec!["WeChat".into(), "WinTerm".into()],
            max_items: 20,
            sort_by: FolderSort::Modified,
        });
        app.on_snapshot(app.snapshot.clone());
        let _ = app.open_folder("grp1");
        assert!(app.reorder_target_for_hit(&HitTarget::PopoverFileRow(0)).is_some());
        assert!(app.enter_popover_filter());
        assert!(app.on_popover_filter_char('w'));
        assert!(app.has_active_popover_filter_query());
        assert!(app.reorder_target_for_hit(&HitTarget::PopoverFileRow(0)).is_none());
        assert!(app.clear_popover_filter_or_exit());
        assert!(!app.has_active_popover_filter_query());
        assert!(app.reorder_target_for_hit(&HitTarget::PopoverFileRow(0)).is_some());
    }
}
