use crate::app::{AppState, ClickOutcome, TopBarMode};
use crate::core::config::AppConfig;
use crate::core::i18n::UiLang;
use crate::core::model::{AppKind, FolderKind, FolderSort, FolderSpec, LauncherSnapshot};

fn app_entry(id: &str, name: &str, initials: &str, full: &str) -> crate::core::model::AppEntry {
    crate::core::model::AppEntry {
        id: id.to_string(),
        name: name.to_string(),
        kind: AppKind::Exe,
        target: format!(r"C:\Apps\{id}.exe"),
        letter: "A".to_string(),
        pinyin_full: full.to_string(),
        pinyin_initials: initials.to_string(),
        aliases: Vec::new(),
        icon_path: None,
        is_favorite: false,
        is_custom: false,
    }
}

fn dir_folder(id: &str, name: &str) -> FolderSpec {
    FolderSpec {
        id: id.to_string(),
        name: name.to_string(),
        kind: FolderKind::Directory,
        path: Some(format!(r"C:\{id}")),
        app_names: Vec::new(),
        max_items: 15,
        sort_by: FolderSort::Modified,
    }
}

fn make_search_state() -> AppState {
    let mut app = AppState::new(AppConfig::default(), 360.0, 800.0, UiLang::ZhCn);
    let snap = LauncherSnapshot {
        favorites: vec![
            app_entry("alpha", "Alpha", "a", "alpha"),
            app_entry("beta", "Beta", "b", "beta"),
        ],
        folders: vec![dir_folder("dir-alpha", "Alpha Folder")],
        total_apps: 2,
        ..LauncherSnapshot::default()
    };
    app.on_snapshot(snap);
    app.on_show();
    app
}

#[test]
fn search_selection_flows_continuously_between_apps_and_folders_with_wrap() {
    let mut app = make_search_state();
    app.enter_search_mode();
    // 空搜索框只展示应用，不返回文件夹。
    assert!(app.search_folder_results.is_empty());
    assert!(app.visible_folders().is_empty());

    for ch in "alpha".chars() {
        assert!(app.on_search_char(ch));
    }
    assert_eq!(
        app.visible_apps().iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
        vec!["Alpha"]
    );
    assert_eq!(
        app.visible_folders().iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
        vec!["Alpha Folder"]
    );
    assert_eq!(app.layout.rows.len(), 2);
    assert!(!app.layout.rows[0].is_folder);
    assert!(app.layout.rows[1].is_folder);
    assert_eq!(app.layout.rows[1].id, "dir-alpha");

    // 0 为应用行。
    assert_eq!(app.search_selected, 0);
    assert_eq!(app.selected_search_target().as_deref(), Some(r"C:\Apps\alpha.exe"));
    assert!(app.selected_search_folder_id().is_none());

    // 下键：应用 -> 文件夹。
    assert!(app.on_search_move_selection(1));
    assert_eq!(app.search_selected, 1);
    assert!(app.selected_search_target().is_none());
    assert_eq!(app.selected_search_folder_id().as_deref(), Some("dir-alpha"));
    // 文件夹行激活返回 OpenFolder（不误当应用启动）。
    assert!(matches!(
        app.on_keyboard_activate(),
        ClickOutcome::OpenFolder(fid) if fid == "dir-alpha"
    ));

    // 下键越过末尾回绕到应用；上键从应用回绕到文件夹。
    assert!(app.on_search_move_selection(1));
    assert_eq!(app.search_selected, 0);
    assert!(app.on_search_move_selection(-1));
    assert_eq!(app.search_selected, 1);
    assert!(!app.on_search_move_selection(0));

    // Home/End 覆盖合并结果边界。
    assert!(app.on_keyboard_home_end(false));
    assert_eq!(app.search_selected, 0);
    assert!(matches!(app.on_keyboard_activate(), ClickOutcome::LaunchAndHide(_)));
    assert!(app.on_keyboard_home_end(true));
    assert_eq!(app.search_selected, 1);
    assert_eq!(app.selected_search_folder_id().as_deref(), Some("dir-alpha"));
}

#[test]
fn home_end_and_scroll_tracking_include_folder_rows() {
    let mut app = AppState::new(AppConfig::default(), 360.0, 520.0, UiLang::ZhCn);
    let mut favorites = Vec::new();
    for i in 1..=14 {
        favorites.push(app_entry(
            &format!("alpha-{i:02}"),
            &format!("Alpha {i:02}"),
            "a",
            &format!("alpha{i:02}"),
        ));
    }
    let snap = LauncherSnapshot {
        favorites,
        folders: vec![dir_folder("dir-alpha", "Alpha Folder")],
        total_apps: 14,
        ..LauncherSnapshot::default()
    };
    app.on_snapshot(snap);
    app.on_show();
    app.enter_search_mode();
    for ch in "alpha".chars() {
        assert!(app.on_search_char(ch));
    }
    assert_eq!(app.search_results.len(), 14);
    assert_eq!(app.search_folder_results.len(), 1);
    assert!(app.layout.max_scroll > 0.0);

    assert!(app.on_keyboard_home_end(true));
    assert_eq!(app.search_selected, 14);
    assert!(app.scroll_offset > 0.0, "folder row at merged tail must scroll into view");
    assert!(app.on_search_move_selection(-1));
    assert_eq!(app.search_selected, 13);
    assert!(app.on_keyboard_home_end(false));
    assert_eq!(app.search_selected, 0);
    assert_eq!(app.scroll_offset, 0.0);
}

#[test]
fn group_picker_mode_never_mixes_folder_results() {
    let mut cfg = AppConfig::default();
    let gid = cfg
        .add_app_group("工作".to_string(), Some("微信"))
        .expect("create group");
    let mut app = AppState::new(cfg, 360.0, 800.0, UiLang::ZhCn);
    let mut groups = std::collections::BTreeMap::new();
    groups.insert(
        "W".to_string(),
        vec![app_entry("wx", "微信", "wx", "weixin")],
    );
    let snap = LauncherSnapshot {
        groups,
        folders: vec![
            FolderSpec {
                id: gid.clone(),
                name: "工作".to_string(),
                kind: FolderKind::AppGroup,
                path: None,
                app_names: vec!["微信".to_string()],
                max_items: 15,
                sort_by: FolderSort::Modified,
            },
            dir_folder("dir-work", "工作目录"),
        ],
        total_apps: 1,
        ..LauncherSnapshot::default()
    };
    app.on_snapshot(snap);
    app.on_show();
    app.enter_group_picker(gid, "工作".to_string());
    assert!(app.is_editing_app_group());
    assert!(app.visible_folders().is_empty());
    assert!(app.search_folder_results.is_empty());
    assert!(app.layout.rows.iter().all(|row| !row.is_folder));
    assert!(app.on_search_char('工'));
    assert!(app.visible_folders().is_empty());
    assert!(app.search_folder_results.is_empty());
}

#[test]
fn alias_editor_prefills_and_submits_parsed_or_cleared_aliases() {
    let mut app = make_search_state();
    app.enter_app_alias_editor("Alpha".to_string(), &["wx".to_string(), "聊天".to_string()]);
    assert!(app.is_editing_app_aliases());
    assert!(app.needs_interactive_top_bar());
    match &app.top_bar {
        TopBarMode::EditAppAliases { app_name, editor } => {
            assert_eq!(app_name, "Alpha");
            assert_eq!(editor.text(), "wx, 聊天");
        }
        other => panic!("unexpected top bar mode: {other:?}"),
    }
    assert!(app.active_editor().is_some());
    assert!(app.active_editor_mut().is_some());
    for ch in "，WeChat；".chars() {
        assert!(app.on_alias_char(ch));
    }
    let (name, aliases) = app.take_alias_submission().expect("submit");
    assert_eq!(name, "Alpha");
    assert_eq!(aliases, vec!["wx", "聊天", "WeChat"]);
    assert!(!app.is_editing_app_aliases());

    // 空文本提交返回空列表（清除全部别名），而不是取消提交。
    app.enter_app_alias_editor("Alpha".to_string(), &["wx".to_string()]);
    assert!(app.active_editor_mut().unwrap().clear());
    let (name, aliases) = app.take_alias_submission().expect("empty submit clears");
    assert_eq!(name, "Alpha");
    assert!(aliases.is_empty());
}

#[test]
fn search_from_non_home_slot_still_renders_and_opens_matching_folder() {
    let mut app = make_search_state();
    // 模拟用户先浏览字母槽（active_slot > 0）再直接进入搜索。
    app.active_slot = 23;
    app.enter_search_mode();
    for ch in "folder".chars() {
        assert!(app.on_search_char(ch));
    }
    assert_eq!(app.search_results.len(), 0);
    assert_eq!(app.search_folder_results.len(), 1);
    let folder_rows: Vec<_> = app.layout.rows.iter().filter(|r| r.is_folder).collect();
    assert_eq!(folder_rows.len(), 1);
    assert_eq!(folder_rows[0].id, "dir-alpha");
    assert_eq!(app.search_selected, 0);
    assert!(matches!(
        app.on_keyboard_activate(),
        ClickOutcome::OpenFolder(fid) if fid == "dir-alpha"
    ));
}

fn sample_folder_item() -> crate::core::model::FolderItem {
    crate::core::model::FolderItem {
        name: "report.txt".to_string(),
        path: r"C:\dir-alpha\report.txt".to_string(),
        is_dir: false,
        modified_ts: 1000,
        icon_path: None,
    }
}

fn open_dir_popover(app: &mut AppState) {
    let _task = app.open_folder("dir-alpha");
    assert!(app.on_folder_items_ready("dir-alpha", vec![sample_folder_item()]));
    assert_eq!(app.open_folder_id.as_deref(), Some("dir-alpha"));
    assert_eq!(app.popover_items.len(), 1);
    assert_eq!(
        app.desired_panel_width_dip(),
        crate::core::layout::POPOVER_PANEL_WIDTH_DIP
    );
}

#[test]
fn search_edits_clear_and_exit_top_bar_close_popover_and_restore_base_width() {
    let mut app = make_search_state();
    app.enter_search_mode();
    for ch in "alpha".chars() {
        assert!(app.on_search_char(ch));
    }

    // 1) 修改搜索词：旧弹出层与条目立即清空，面板宽度回到基础宽度。
    open_dir_popover(&mut app);
    assert!(app.on_search_char('x'));
    assert_eq!(app.search_query(), "alphax");
    assert!(app.open_folder_id.is_none());
    assert!(app.popover_items.is_empty());
    assert_eq!(
        app.desired_panel_width_dip(),
        crate::core::layout::BASE_PANEL_WIDTH_DIP
    );

    // 2) 显式调用 refresh/sync 时返回值告知宿主关闭了弹出层（供 sync_panel_geometry 使用）。
    app.clear_search_query();
    for ch in "alpha".chars() {
        assert!(app.on_search_char(ch));
    }
    open_dir_popover(&mut app);
    assert!(app.sync_search_after_edit());
    assert!(app.open_folder_id.is_none());
    assert!(app.popover_items.is_empty());
    assert_eq!(
        app.desired_panel_width_dip(),
        crate::core::layout::BASE_PANEL_WIDTH_DIP
    );

    // 3) 清空搜索词：同样关闭弹出层并缩回基础宽度。
    open_dir_popover(&mut app);
    assert!(app.clear_search_query());
    assert!(app.search_query().is_empty());
    assert!(app.open_folder_id.is_none());
    assert!(app.popover_items.is_empty());
    assert_eq!(
        app.desired_panel_width_dip(),
        crate::core::layout::BASE_PANEL_WIDTH_DIP
    );

    // 4) 退出顶栏模式：关闭弹出层、清空条目并回到基础宽度，返回值告知宿主。
    for ch in "alpha".chars() {
        assert!(app.on_search_char(ch));
    }
    open_dir_popover(&mut app);
    assert!(app.exit_top_bar_mode());
    assert!(matches!(app.top_bar, TopBarMode::Hidden));
    assert!(app.open_folder_id.is_none());
    assert!(app.popover_items.is_empty());
    assert_eq!(
        app.desired_panel_width_dip(),
        crate::core::layout::BASE_PANEL_WIDTH_DIP
    );
}

#[test]
fn ambient_clock_only_config_hides_favorite_rows_but_keeps_clock_and_date() {
    let mut app = make_search_state();
    app.enter_ambient("21:30".to_string(), "12月24日  星期四".to_string());
    let with_rows = app.layout.ambient.as_ref().expect("ambient");
    assert_eq!(with_rows.rows.len(), 2);

    let mut cfg = app.config.clone();
    cfg.appearance.ambient_clock_only = true;
    app.apply_config(cfg);
    let amb = app.layout.ambient.as_ref().expect("ambient clock only");
    assert!(amb.rows.is_empty(), "pure clock mode must hide favorite rows");
    assert!(amb.clock_rect.y >= 800.0 * 0.14);
    assert!(amb.date_rect.y + amb.date_rect.h <= 800.0 * 0.86);
    assert!((amb.clock_rect.y + (amb.clock_rect.h + amb.date_rect.h) * 0.5 - 800.0 * 0.46).abs() < 0.01);
    assert_eq!(app.ambient_time, "21:30");
    assert!(!app.ambient_date.is_empty());
    // 关闭纯时钟档后常用行恢复。
    let mut cfg = app.config.clone();
    cfg.appearance.ambient_clock_only = false;
    app.apply_config(cfg);
    assert_eq!(app.layout.ambient.as_ref().expect("ambient").rows.len(), 2);
}