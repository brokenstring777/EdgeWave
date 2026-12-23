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
            aliases: Vec::new(),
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
    app.on_resize(620.0, 800.0);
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
