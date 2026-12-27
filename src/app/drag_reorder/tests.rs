use super::*;
use crate::core::config::AppConfig;
use crate::core::i18n::UiLang;
use crate::core::model::{AppEntry, AppKind, FolderKind, FolderSort, FolderSpec, LauncherSnapshot};
use std::collections::BTreeMap;

fn make_entry(id: &str, name: &str, letter: &str, is_fav: bool) -> AppEntry {
    AppEntry {
        id: id.to_string(),
        name: name.to_string(),
        target: format!(r"C:\Apps\{name}.exe"),
        kind: AppKind::Exe,
        letter: letter.to_string(),
        pinyin_initials: letter.to_ascii_lowercase(),
        pinyin_full: name.to_ascii_lowercase(),
        aliases: Vec::new(),
        icon_path: None,
        is_favorite: is_fav,
        is_custom: false,
    }
}

fn make_rich_state(with_favorites: bool) -> AppState {
    let mut cfg = AppConfig::default();
    if with_favorites {
        cfg.favorites.apps = vec!["Alpha".into(), "Beta".into(), "Gamma".into()];
    }
    let mut app = AppState::new(cfg, 620.0, 800.0, UiLang::ZhCn);
    let a = make_entry("fav1", "Alpha", "A", true);
    let b = make_entry("fav2", "Beta", "B", true);
    let c = make_entry("fav3", "Gamma", "G", true);
    let mut groups = BTreeMap::new();
    groups.insert("A".to_string(), vec![a.clone()]);
    groups.insert("B".to_string(), vec![b.clone()]);
    groups.insert("G".to_string(), vec![c.clone()]);
    let snap = LauncherSnapshot {
        favorites: if with_favorites {
            vec![a, b, c]
        } else {
            Vec::new()
        },
        folders: vec![
            FolderSpec {
                id: "dir1".to_string(),
                name: "Docs".to_string(),
                kind: FolderKind::Directory,
                path: Some(r"C:\Docs".to_string()),
                app_names: Vec::new(),
                max_items: 15,
                sort_by: FolderSort::Name,
            },
            FolderSpec {
                id: "grp1".to_string(),
                name: "Dev".to_string(),
                kind: FolderKind::AppGroup,
                path: None,
                app_names: vec!["Alpha".into(), "Beta".into(), "Gamma".into()],
                max_items: 15,
                sort_by: FolderSort::Modified,
            },
        ],
        groups,
        total_apps: 3,
        ..LauncherSnapshot::default()
    };
    app.on_snapshot(snap);
    app.on_show();
    app
}

#[test]
fn deadzone_keeps_click_alive_below_8_dip_and_promotes_drag_at_8_dip() {
    let mut app = make_rich_state(true);
    let row0 = app.layout.rows[0].rect;
    let x = row0.x + 20.0;
    let y = row0.y + row0.h * 0.5;

    // 7.9 DIP 移动：仍是 Pending，松手照常 LaunchApp
    assert!(app.on_pointer_down(x, y));
    assert!(app.drag.is_pending());
    let _ = app.on_pointer_move(x, y + 7.9, 100);
    assert!(!app.drag.is_active());
    assert!(matches!(
        app.on_left_click(x, y + 7.9),
        ClickOutcome::LaunchApp { .. }
    ));
    assert!(!app.drag.is_active() && !app.drag.is_pending());

    // 8.0+ DIP 移动：晋升 Active，拖回原位松手静默返回 NeedFrame，绝不启动应用
    assert!(app.on_pointer_down(x, y));
    let (changed, arm) = app.on_pointer_move(x, y + 8.0, 200);
    assert!(changed && !arm);
    assert!(app.drag.is_active());
    assert!(matches!(
        app.on_left_click(x, y + 8.0),
        ClickOutcome::NeedFrame
    ));
    assert!(!app.drag.is_active());
}

#[test]
fn drag_commit_reorders_favorites_folders_and_app_group_in_memory() {
    let mut app = make_rich_state(true);
    // 1. 常用区：将 Alpha (row 0) 拖到 Gamma (row 2) 之后
    let r0 = app.layout.rows[0].rect;
    let r2 = app.layout.rows[2].rect;
    assert!(app.on_pointer_down(r0.x + 20.0, r0.y + 10.0));
    let _ = app.on_pointer_move(r0.x + 20.0, r2.y + r2.h - 2.0, 50);
    assert!(app.drag.is_active());
    let cmd = match app.on_left_click(r0.x + 20.0, r2.y + r2.h - 2.0) {
        ClickOutcome::ReorderCommitted(c) => c,
        other => panic!("expected ReorderCommitted, got {other:?}"),
    };
    assert!(app.apply_reorder_in_memory(&cmd));
    let fav_names: Vec<&str> = app.snapshot.favorites.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(fav_names, vec!["Beta", "Gamma", "Alpha"]);

    // 2. 文件夹区：将 grp1 拖到 dir1 之前
    let f0 = app.layout.rows.iter().find(|r| r.is_folder && r.id == "dir1").unwrap().rect;
    let f1 = app.layout.rows.iter().find(|r| r.is_folder && r.id == "grp1").unwrap().rect;
    assert!(app.on_pointer_down(f1.x + 20.0, f1.y + 10.0));
    let _ = app.on_pointer_move(f1.x + 20.0, f0.y + 2.0, 100);
    let fcmd = match app.on_left_click(f1.x + 20.0, f0.y + 2.0) {
        ClickOutcome::ReorderCommitted(c) => c,
        other => panic!("expected ReorderCommitted, got {other:?}"),
    };
    assert!(app.apply_reorder_in_memory(&fcmd));
    let folder_ids: Vec<&str> = app.snapshot.folders.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(folder_ids, vec!["grp1", "dir1"]);

    // 3. 虚拟分组弹出层：将 Alpha 拖到 Gamma 之后
    assert!(app.open_folder("grp1").is_none());
    assert_eq!(app.popover_items.len(), 3);
    let pop = app.layout.popover.as_ref().unwrap();
    let p0 = pop.rows[0].rect;
    let p2 = pop.rows[2].rect;
    assert!(app.on_pointer_down(p0.x + 16.0, p0.y + 10.0));
    let _ = app.on_pointer_move(p0.x + 16.0, p2.y + p2.h - 2.0, 150);
    assert!(app.drag.is_active());
    let gcmd = match app.on_left_click(p0.x + 16.0, p2.y + p2.h - 2.0) {
        ClickOutcome::ReorderCommitted(c) => c,
        other => panic!("expected ReorderCommitted, got {other:?}"),
    };
    assert!(app.apply_reorder_in_memory(&gcmd));
    let pop_names: Vec<&str> = app.popover_items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(pop_names, vec!["Beta", "Gamma", "Alpha"]);
    assert_eq!(app.open_folder_id.as_deref(), Some("grp1"));
}

#[test]
fn disallowed_modes_and_directory_popover_refuse_drag() {
    // 1. 预览态（favorites 为空）严禁拖拽常用/预览行
    let mut preview = make_rich_state(false);
    let p0 = preview.layout.rows.iter().find(|r| !r.is_folder).unwrap().rect;
    assert!(preview.on_pointer_down(p0.x + 10.0, p0.y + 10.0));
    assert!(!preview.drag.is_pending());

    // 2. 真实目录弹出层严禁拖拽
    let mut app = make_rich_state(true);
    let _ = app.open_folder("dir1");
    let req_id = app.popover_request_id();
    app.on_folder_items_ready(
        "dir1",
        req_id,
        vec![
            crate::core::model::FolderItem {
                name: "a.txt".into(),
                path: r"C:\Docs\a.txt".into(),
                is_dir: false,
                file_size: 0,
                modified_ts: 1,
                icon_path: None,
            },
            crate::core::model::FolderItem {
                name: "b.txt".into(),
                path: r"C:\Docs\b.txt".into(),
                is_dir: false,
                file_size: 0,
                modified_ts: 2,
                icon_path: None,
            },
        ],
        None,
    );
    let pr0 = app.layout.popover.as_ref().unwrap().rows[0].rect;
    assert!(app.on_pointer_down(pr0.x + 10.0, pr0.y + 10.0));
    assert!(!app.drag.is_pending());
    app.keyboard_focus = Some(HitTarget::PopoverFileRow(0));
    assert!(app.plan_keyboard_reorder(1).is_none());

    // 3. 字母槽 A-Z 拒绝拖拽
    app.close_folder();
    app.active_slot = 1;
    app.rebuild_layout();
    let slot_row = app.layout.rows[0].rect;
    assert!(app.on_pointer_down(slot_row.x + 10.0, slot_row.y + 10.0));
    assert!(!app.drag.is_pending());

    // 4. 搜索态拒绝拖拽
    app.active_slot = 0;
    app.enter_search_mode();
    assert!(app.on_search_char('a'));
    let srow = app.layout.rows[0].rect;
    assert!(app.on_pointer_down(srow.x + 10.0, srow.y + 10.0));
    assert!(!app.drag.is_pending());

    // 5. 分组快选态拒绝拖拽
    app.exit_top_bar_mode();
    app.enter_group_picker("grp1".into(), "Dev".into());
    assert!(!app.can_reorder_in_current_mode());

    // 6. 引导卡片与欣赏态拒绝拖拽
    app.exit_top_bar_mode();
    app.show_onboarding();
    assert!(!app.can_reorder_in_current_mode());
    app.dismiss_onboarding();
    app.enter_ambient("12:00".into(), "1月1日".into());
    assert!(!app.can_reorder_in_current_mode());
}

#[test]
fn cancel_and_hide_clear_active_drag_without_mutating_order() {
    let mut app = make_rich_state(true);
    let r0 = app.layout.rows[0].rect;
    let r2 = app.layout.rows[2].rect;

    // cancel_active_drag (Esc / 右键)
    assert!(app.on_pointer_down(r0.x + 20.0, r0.y + 10.0));
    let _ = app.on_pointer_move(r0.x + 20.0, r2.y + 10.0, 50);
    assert!(app.drag.is_active());
    assert!(app.cancel_active_drag());
    assert!(!app.drag.is_active() && app.pressed_target.is_none());
    assert_eq!(
        app.snapshot.favorites.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
        vec!["Alpha", "Beta", "Gamma"]
    );

    // on_pointer_cancel (WM_CAPTURECHANGED)
    assert!(app.on_pointer_down(r0.x + 20.0, r0.y + 10.0));
    let _ = app.on_pointer_move(r0.x + 20.0, r2.y + 10.0, 100);
    assert!(app.on_pointer_cancel());
    assert!(!app.drag.is_active());

    // on_hide
    assert!(app.on_pointer_down(r0.x + 20.0, r0.y + 10.0));
    let _ = app.on_pointer_move(r0.x + 20.0, r2.y + 10.0, 150);
    app.on_hide();
    assert!(!app.drag.is_active() && !app.drag.is_pending());
}

#[test]
fn keyboard_alt_arrows_reorder_all_three_zones_and_keep_focus() {
    let mut app = make_rich_state(true);

    // Favorites
    app.keyboard_focus = Some(HitTarget::AppRow("fav1".into()));
    let cmd = app.plan_keyboard_reorder(1).expect("fav down");
    assert!(app.apply_reorder_in_memory(&cmd));
    assert_eq!(
        app.snapshot.favorites.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
        vec!["Beta", "Alpha", "Gamma"]
    );
    assert_eq!(app.keyboard_focus, Some(HitTarget::AppRow("fav1".into())));

    // Folders
    app.keyboard_focus = Some(HitTarget::FolderRow("grp1".into()));
    let fcmd = app.plan_keyboard_reorder(-1).expect("folder up");
    assert!(app.apply_reorder_in_memory(&fcmd));
    assert_eq!(
        app.snapshot.folders.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(),
        vec!["grp1", "dir1"]
    );
    assert_eq!(app.keyboard_focus, Some(HitTarget::FolderRow("grp1".into())));

    // AppGroup popover members
    assert!(app.open_folder("grp1").is_none());
    app.keyboard_focus = Some(HitTarget::PopoverFileRow(0));
    let gcmd = app.plan_keyboard_reorder(1).expect("group member down");
    assert!(app.apply_reorder_in_memory(&gcmd));
    assert_eq!(
        app.popover_items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
        vec!["Beta", "Alpha", "Gamma"]
    );
    assert_eq!(app.keyboard_focus, Some(HitTarget::PopoverFileRow(1)));
}

#[test]
fn release_after_cancel_never_launches_and_fresh_click_recovers() {
    let mut app = make_rich_state(true);
    let r0 = app.layout.rows[0].rect;
    let r2 = app.layout.rows[2].rect;
    let fx = r0.x + 20.0;
    let fy = r0.y + 10.0;

    // 1. 活跃拖拽被 cancel_active_drag()（Esc / 右键）取消后，紧接着松开左键绝不误启动应用或改序
    assert!(app.on_pointer_down(fx, fy));
    let _ = app.on_pointer_move(fx, r2.y + 10.0, 50);
    assert!(app.drag.is_active());
    assert!(app.cancel_active_drag());
    assert!(matches!(app.on_left_click(fx, fy), ClickOutcome::NeedFrame));
    assert_eq!(
        app.snapshot.favorites.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
        vec!["Alpha", "Beta", "Gamma"]
    );

    // 2. 紧接着全新的按下+松开正常启动应用
    assert!(app.on_pointer_down(fx, fy));
    assert!(matches!(
        app.on_left_click(fx, fy),
        ClickOutcome::LaunchApp { .. }
    ));

    // 3. 若取消后未在面板内松开左键、直接发起全新点击，也不会误吞新点击
    assert!(app.on_pointer_down(fx, fy));
    let _ = app.on_pointer_move(fx, r2.y + 10.0, 100);
    assert!(app.cancel_active_drag());
    assert!(app.on_pointer_down(fx, fy));
    assert!(matches!(
        app.on_left_click(fx, fy),
        ClickOutcome::LaunchApp { .. }
    ));
}

#[test]
fn release_after_pointer_cancel_or_snapshot_interrupt_never_launches() {
    let mut app = make_rich_state(true);
    let r0 = app.layout.rows[0].rect;
    let r2 = app.layout.rows[2].rect;
    let fx = r0.x + 20.0;
    let fy = r0.y + 10.0;

    // 1. WM_CAPTURECHANGED -> on_pointer_cancel() 中断活跃拖拽，随后松开左键不误启动
    assert!(app.on_pointer_down(fx, fy));
    let _ = app.on_pointer_move(fx, r2.y + 10.0, 50);
    assert!(app.drag.is_active());
    assert!(app.on_pointer_cancel());
    assert!(matches!(app.on_left_click(fx, fy), ClickOutcome::NeedFrame));

    // 2. 快照刷新 on_snapshot() 中断活跃拖拽，随后松开左键不误启动（文件夹行同样不误打开）
    let folder_rect = app
        .layout
        .rows
        .iter()
        .find(|r| r.is_folder && r.id == "dir1")
        .unwrap()
        .rect;
    let snap = app.snapshot.clone();
    assert!(app.on_pointer_down(fx, fy));
    let _ = app.on_pointer_move(fx, r2.y + 10.0, 100);
    assert!(app.drag.is_active());
    app.on_snapshot(snap);
    assert!(!app.drag.is_active());
    assert!(matches!(
        app.on_left_click(folder_rect.x + 20.0, folder_rect.y + 10.0),
        ClickOutcome::NeedFrame
    ));

    // 3. 紧接着重新点击应用行恢复正常
    assert!(app.on_pointer_down(fx, fy));
    assert!(matches!(
        app.on_left_click(fx, fy),
        ClickOutcome::LaunchApp { .. }
    ));
}

#[test]
fn duplicate_name_favorites_reorder_exact_id_not_first_match() {
    let mut cfg = AppConfig::default();
    cfg.favorites.apps = vec!["Chrome".into(), "Chrome".into(), "Notes".into()];
    let mut app = AppState::new(cfg, 620.0, 800.0, UiLang::ZhCn);
    let c1 = make_entry("chrome_work", "Chrome", "C", true);
    let c2 = make_entry("chrome_home", "Chrome", "C", true);
    let n = make_entry("notes_id", "Notes", "N", true);
    let snap = LauncherSnapshot {
        favorites: vec![c1, c2, n],
        total_apps: 3,
        ..LauncherSnapshot::default()
    };
    app.on_snapshot(snap);
    app.on_show();

    // 拖拽第 2 项 chrome_home（同名 Chrome）到末尾 Notes 之后
    let r1 = app.layout.rows[1].rect;
    let r2 = app.layout.rows[2].rect;
    assert!(app.on_pointer_down(r1.x + 20.0, r1.y + 10.0));
    let _ = app.on_pointer_move(r1.x + 20.0, r2.y + r2.h - 2.0, 50);
    let cmd = match app.on_left_click(r1.x + 20.0, r2.y + r2.h - 2.0) {
        ClickOutcome::ReorderCommitted(c) => c,
        other => panic!("expected ReorderCommitted, got {other:?}"),
    };
    assert!(app.apply_reorder_in_memory(&cmd));
    let ids: Vec<&str> = app.snapshot.favorites.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, vec!["chrome_work", "notes_id", "chrome_home"]);
}
