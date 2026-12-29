use super::*;
use crate::app::ClickOutcome;
use crate::core::config::AppConfig;
use crate::core::i18n::UiLang;
use crate::core::model::{AppKind, FolderSort, FolderSpec, LauncherSnapshot};

fn entry(id: &str, name: &str, initials: &str, full: &str, letter: &str) -> AppEntry {
    AppEntry {
        id: id.to_string(),
        name: name.to_string(),
        target: format!(r"C:\Apps\{id}.exe"),
        kind: AppKind::Exe,
        letter: letter.to_string(),
        pinyin_initials: initials.to_string(),
        pinyin_full: full.to_string(),
        aliases: Vec::new(),
        icon_path: None,
        is_favorite: false,
        is_custom: false,
    }
}

fn make_picker_app() -> AppState {
    let mut cfg = AppConfig::default();
    let gid = cfg
        .add_app_group("工作".to_string(), Some("微信"))
        .expect("create group");
    let mut app = AppState::new(cfg, 360.0, 800.0, UiLang::ZhCn);
    let mut groups = std::collections::BTreeMap::new();
    groups.insert(
        "V".to_string(),
        vec![entry("vscode", "Visual Studio Code", "vsc", "visualstudiocode", "V")],
    );
    groups.insert("W".to_string(), vec![entry("wx", "微信", "wx", "weixin", "W")]);
    groups.insert("Z".to_string(), vec![entry("zoom", "Zoom", "z", "zoom", "Z")]);
    groups.insert(
        "B".to_string(),
        vec![entry("bili", "哔哩哔哩", "blbl", "bilibili", "B")],
    );
    let snap = LauncherSnapshot {
        groups,
        folders: vec![FolderSpec {
            id: gid.clone(),
            name: "工作".to_string(),
            kind: FolderKind::AppGroup,
            path: None,
            app_names: vec!["微信".to_string()],
            max_items: 15,
            sort_by: FolderSort::Modified,
        }],
        total_apps: 4,
        ..LauncherSnapshot::default()
    };
    app.on_snapshot(snap);
    app.on_show();
    app.enter_group_picker(gid, "工作".to_string());
    app
}

#[test]
fn group_picker_orders_members_first_then_pinyin_and_filters_multi_word() {
    let mut app = make_picker_app();
    let names: Vec<&str> = app.visible_apps().iter().map(|a| a.name.as_str()).collect();
    // 成员“微信”置顶，其余按拼音升序（bilibili < visualstudiocode < zoom）
    assert_eq!(names, vec!["微信", "哔哩哔哩", "Visual Studio Code", "Zoom"]);
    assert!(app.is_app_in_active_group("微信"));
    assert!(!app.is_app_in_active_group("Zoom"));

    // 拼音首字母过滤
    assert!(app.on_search_char('w'));
    assert!(app.on_search_char('x'));
    assert_eq!(app.visible_apps().len(), 1);
    assert_eq!(app.visible_apps()[0].name, "微信");

    // 多词空格过滤
    assert!(app.clear_group_picker_filter_if_non_empty());
    assert!(app.is_editing_app_group());
    for ch in "vs code".chars() {
        assert!(app.on_search_char(ch));
    }
    let filtered: Vec<&str> = app.visible_apps().iter().map(|a| a.name.as_str()).collect();
    assert_eq!(filtered, vec!["Visual Studio Code"]);
}

#[test]
fn group_picker_click_and_keyboard_toggle_without_launching_or_exiting() {
    let mut app = make_picker_app();
    let gid = app.active_group_picker_id().unwrap().to_string();

    let zoom_row = app
        .layout
        .rows
        .iter()
        .find(|r| r.id == "zoom")
        .expect("zoom row")
        .rect;
    let zx = zoom_row.x + 20.0;
    let zy = zoom_row.y + 16.0;
    assert!(app.on_pointer_down(zx, zy));
    match app.on_left_click(zx, zy) {
        ClickOutcome::ToggleGroupMember(name) => assert_eq!(name, "Zoom"),
        other => panic!("expected ToggleGroupMember, got {other:?}"),
    }

    // 模拟 Host 执行原位切换：不退出模式且实时重排
    let added = app.config.toggle_app_in_group_by_id(&gid, "Zoom").unwrap();
    assert!(added);
    app.apply_group_member_toggle(&gid, "Zoom", added);
    assert!(app.is_editing_app_group());
    assert!(app.is_app_in_active_group("Zoom"));
    let names: Vec<&str> = app.visible_apps().iter().map(|a| a.name.as_str()).collect();
    // 组内保持稳定顺序：微信 -> Zoom
    assert_eq!(&names[..2], &["微信", "Zoom"]);

    // 键盘激活首项（微信）也仅返回 ToggleGroupMember，绝不启动应用
    match app.on_keyboard_activate() {
        ClickOutcome::ToggleGroupMember(name) => assert_eq!(name, "微信"),
        other => panic!("expected ToggleGroupMember, got {other:?}"),
    }
    let removed = app.config.toggle_app_in_group_by_id(&gid, "微信").unwrap();
    assert!(!removed);
    app.apply_group_member_toggle(&gid, "微信", removed);
    assert!(!app.is_app_in_active_group("微信"));
    assert!(app.is_editing_app_group());
    assert_eq!(app.exit_group_picker(), None);
    assert!(!app.is_editing_app_group());
}

#[test]
fn group_picker_esc_clears_filter_first_and_exit_reports_changed_count() {
    let mut app = make_picker_app();
    let gid = app.active_group_picker_id().unwrap().to_string();
    assert!(app.on_search_char('z'));
    assert!(app.clear_group_picker_filter_if_non_empty());
    assert!(app.is_editing_app_group());
    assert!(!app.clear_group_picker_filter_if_non_empty());

    let added = app.config.toggle_app_in_group_by_id(&gid, "Zoom").unwrap();
    app.apply_group_member_toggle(&gid, "Zoom", added);
    assert_eq!(app.exit_group_picker(), Some(2));
    assert!(!app.is_editing_app_group());
}

#[test]
fn group_picker_backspace_edit_sync_restores_full_candidate_list() {
    let mut app = make_picker_app();
    assert!(app.on_search_char('w'));
    assert!(app.on_search_char('x'));
    assert_eq!(app.visible_apps().len(), 1);
    assert_eq!(app.visible_apps()[0].name, "微信");

    // 模拟 text_input.rs 在 EditAppGroup 下执行 Backspace 后调用 sync_search_after_edit()
    assert!(app.active_editor_mut().unwrap().backspace());
    app.sync_search_after_edit();
    assert_eq!(app.search_query(), "w");

    assert!(app.active_editor_mut().unwrap().backspace());
    app.sync_search_after_edit();
    assert!(app.search_query().is_empty());

    let names: Vec<&str> = app.visible_apps().iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, vec!["微信", "哔哩哔哩", "Visual Studio Code", "Zoom"]);
    assert_eq!(app.layout.rows.len(), 4);
}

#[test]
fn group_picker_surfaces_missing_members_filters_and_removes_them() {
    let mut cfg = AppConfig::default();
    let gid = cfg.add_app_group("清理测试".to_string(), Some("OldGhostApp")).unwrap();
    let mut app = AppState::new(cfg, 360.0, 800.0, UiLang::ZhCn);
    let mut groups = std::collections::BTreeMap::new();
    groups.insert("W".to_string(), vec![entry("wx", "微信", "wx", "weixin", "W")]);
    app.on_snapshot(LauncherSnapshot {
        groups,
        folders: vec![FolderSpec {
            id: gid.clone(), name: "清理测试".to_string(), kind: FolderKind::AppGroup,
            path: None, app_names: vec!["OldGhostApp".to_string()], max_items: 15, sort_by: FolderSort::Modified,
        }],
        total_apps: 1,
        ..LauncherSnapshot::default()
    });
    app.on_show();
    app.enter_group_picker(gid.clone(), "清理测试".to_string());

    let first = &app.visible_apps()[0];
    assert_eq!(first.name, "OldGhostApp");
    assert!(first.target.is_empty());
    assert!(first.id.starts_with("missing_member:"));
    assert!(app.is_app_in_active_group(&first.name));
    assert_eq!(app.active_group_picker_info().unwrap().2, 1);

    for ch in "ghost".chars() { assert!(app.on_search_char(ch)); }
    assert_eq!(app.visible_apps().len(), 1);
    assert_eq!(app.visible_apps()[0].name, "OldGhostApp");
    assert!(app.clear_group_picker_filter_if_non_empty());

    let row = app.layout.rows.iter().find(|r| r.id.starts_with("missing_member:")).unwrap().rect;
    assert!(app.on_pointer_down(row.x + 12.0, row.y + 12.0));
    match app.on_left_click(row.x + 12.0, row.y + 12.0) {
        ClickOutcome::ToggleGroupMember(name) => assert_eq!(name, "OldGhostApp"),
        other => panic!("expected ToggleGroupMember, got {other:?}"),
    }
    let added = app.config.toggle_app_in_group_by_id(&gid, "OldGhostApp").unwrap();
    assert!(!added);
    app.apply_group_member_toggle(&gid, "OldGhostApp", added);
    assert_eq!(app.active_group_picker_info().unwrap().2, 0);
    assert!(app.visible_apps().iter().all(|a| !a.id.starts_with("missing_member:")));
    assert_eq!(app.exit_group_picker(), Some(0));
}
