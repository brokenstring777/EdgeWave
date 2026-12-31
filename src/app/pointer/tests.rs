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
    assert!(app.popover_anim.is_closing());

    // 同位置移动不得立即重新挂起悬停定时器（含退场动画期间）
    let (_, arm_same) = app.on_pointer_move(fx + 2.0, fy + 1.0, 100);
    assert!(!arm_same);
    assert!(app.pending_hover_folder.is_none());

    // 退场动画完成后自动收口并请求窗口几何同步
    for _ in 0..4 {
        app.tick(0.05);
    }
    assert!(app.open_folder_id.is_none());
    assert!(app.take_popover_geometry_sync_request());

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
    let req_id = app.popover_request_id();
    let many: Vec<crate::core::model::FolderItem> = (0..30)
        .map(|i| crate::core::model::FolderItem {
            name: format!("file_{i:02}.txt"),
            path: format!(r"C:\Docs\file_{i:02}.txt"),
            is_dir: false,
            file_size: 0,
            modified_ts: 1000 - i as i64,
            icon_path: None,
        })
        .collect();
    assert!(app.on_folder_items_ready("dir1", req_id, many, None));
    let pop_rect = app.layout.popover.as_ref().expect("popover").panel_rect;
    assert!(app.layout.popover.as_ref().unwrap().max_scroll > 0.0);

    // 光标位于弹出层内滚动：仅推进 popover_scroll，不影响主列表 scroll_offset
    app.cursor_dip = Some((pop_rect.x + 20.0, pop_rect.y + 60.0));
    assert!(app.on_wheel(-2.0));
    assert!(app.popover_scroll.target() > 0.0);
    assert!(app.tick(0.05));
    assert!(app.popover_scroll_offset > 0.0);
    assert_eq!(app.scroll_offset, 0.0);

    // 关闭文件夹后重置滚动位置与目标值
    assert!(app.close_folder());
    assert_eq!(app.popover_scroll_offset, 0.0);
    assert_eq!(app.popover_scroll.target(), 0.0);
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

#[test]
fn clicking_pin_button_toggles_pin_and_lifecycle_resets_panel_pinned() {
    let mut app = make_app_state();
    let pin = app.layout.pin_icon_rect.expect("pin button rect");
    assert_eq!(app.target_rect(&HitTarget::PinButton), Some(pin));

    assert!(!app.on_pointer_down(pin.x + 12.0, pin.y + 12.0));
    assert!(matches!(
        app.on_left_click(pin.x + 12.0, pin.y + 12.0),
        ClickOutcome::TogglePinPanel
    ));

    app.panel_pinned = true;
    assert!(app.open_context_menu_at(200.0, 20.0));
    assert!(matches!(
        app.context_menu.as_ref().map(|m| &m.target),
        Some(crate::core::context_menu::ContextMenuTarget::Blank {
            panel_pinned: true,
            ..
        })
    ));

    app.on_hide();
    assert!(!app.panel_pinned);

    app.on_show();
    app.panel_pinned = true;
    app.on_show();
    assert!(!app.panel_pinned);

    app.panel_pinned = true;
    app.enter_ambient("09:30".to_string(), "12月25日  星期五".to_string());
    assert!(!app.panel_pinned);
}

#[test]
fn music_strip_hover_expands_and_control_buttons_emit_commands() {
    let mut app = make_app_state();
    let raw = crate::core::music::MusicSessionRaw {
        app_id: "cloudmusic".to_string(),
        aumid: "cloudmusic".to_string(),
        title: "Track".to_string(),
        artist: "Artist".to_string(),
        album: "Album".to_string(),
        status: crate::core::music::PlaybackStatus::Playing,
        position_ms: 1_000,
        duration_ms: 60_000,
        is_current: true,
        can_play_pause: true,
        can_next: true,
        can_previous: true,
        has_cover: false,
    };
    app.apply_music_snapshot(Some(crate::core::music::MusicSnapshot::from_raw(&raw, 0)));
    let rest = app.layout.music_strip_rect.expect("rest strip");
    assert!(app.layout.search_icon_rect.is_some());
    assert!(app.update_music_hover(rest.x + 8.0, rest.y + 8.0));
    assert!(app.music.is_expanded());
    let expanded = app.layout.music_strip.as_ref().expect("expanded").clone();
    assert!(app.layout.search_icon_rect.is_none());
    assert!(app.layout.pin_icon_rect.is_none());

    let next = expanded.next_btn;
    assert!(app.on_pointer_down(next.x + 8.0, next.y + 8.0));
    assert!(matches!(
        app.on_left_click(next.x + 8.0, next.y + 8.0),
        ClickOutcome::MusicCommand(crate::core::music::MusicCommand::Next)
    ));
    assert!(app.collapse_music_hover());
    assert!(!app.music.is_expanded());
    assert!(app.layout.search_icon_rect.is_some());
    assert!(app.layout.music_strip_rect.is_some());
}

#[test]
fn middle_click_launch_resolves_apps_dirs_and_popovers_while_blocking_modal_states() {
    let mut app = make_app_state();
    app.snapshot
        .groups
        .insert("A".to_string(), app.snapshot.favorites.clone());
    app.snapshot.folders.push(FolderSpec {
        id: "grp1".to_string(),
        name: "Work".to_string(),
        kind: FolderKind::AppGroup,
        path: None,
        app_names: vec!["Alpha".to_string()],
        max_items: 15,
        sort_by: FolderSort::Name,
    });
    app.rebuild_layout();

    let app_row = app
        .layout
        .rows
        .iter()
        .find(|r| !r.is_folder && r.id == "app1")
        .expect("app row")
        .rect;
    let dir_row = app
        .layout
        .rows
        .iter()
        .find(|r| r.is_folder && r.id == "dir1")
        .expect("dir row")
        .rect;
    let grp_row = app
        .layout
        .rows
        .iter()
        .find(|r| r.is_folder && r.id == "grp1")
        .expect("group row")
        .rect;

    assert_eq!(
        app.resolve_middle_click_launch(app_row.x + 16.0, app_row.y + 16.0),
        Some((r"C:\Apps\Alpha.exe".to_string(), Some("app1".to_string())))
    );
    assert_eq!(
        app.resolve_middle_click_launch(dir_row.x + 16.0, dir_row.y + 16.0),
        Some((r"C:\Docs".to_string(), None))
    );
    assert_eq!(
        app.resolve_middle_click_launch(grp_row.x + 16.0, grp_row.y + 16.0),
        None
    );

    // 目录弹出层：普通文件与子目录均可中键直启；退场关闭动画中返回 None
    app.on_resize(620.0, 800.0);
    let _ = app.open_folder("dir1");
    let req_id = app.popover_request_id();
    assert!(app.on_folder_items_ready(
        "dir1",
        req_id,
        vec![
            crate::core::model::FolderItem {
                name: "notes.txt".to_string(),
                path: r"C:\Docs\notes.txt".to_string(),
                is_dir: false,
                file_size: 0,
                modified_ts: 100,
                icon_path: None,
            },
            crate::core::model::FolderItem {
                name: "Sub".to_string(),
                path: r"C:\Docs\Sub".to_string(),
                is_dir: true,
                file_size: 0,
                modified_ts: 90,
                icon_path: None,
            },
        ],
        None,
    ));
    let p_rows = app.layout.popover.as_ref().expect("dir popover").rows.clone();
    assert_eq!(
        app.resolve_middle_click_launch(p_rows[0].rect.x + 12.0, p_rows[0].rect.y + 12.0),
        Some((r"C:\Docs\notes.txt".to_string(), None))
    );
    assert_eq!(
        app.resolve_middle_click_launch(p_rows[1].rect.x + 12.0, p_rows[1].rect.y + 12.0),
        Some((r"C:\Docs\Sub".to_string(), None))
    );

    app.begin_close_folder();
    assert!(app.popover_anim.is_closing());
    assert_eq!(
        app.resolve_middle_click_launch(app_row.x + 16.0, app_row.y + 16.0),
        None
    );
    assert!(app.close_folder());

    // 虚拟应用分组弹出层：命中成员时反查精确 app_id
    let _ = app.open_folder("grp1");
    let g_row0 = app.layout.popover.as_ref().expect("group popover").rows[0].rect;
    assert_eq!(
        app.resolve_middle_click_launch(g_row0.x + 12.0, g_row0.y + 12.0),
        Some((r"C:\Apps\Alpha.exe".to_string(), Some("app1".to_string())))
    );
    assert!(app.close_folder());

    // 右键菜单、欢迎引导、分组勾选态必须屏蔽中键直启
    let app_row = app
        .layout
        .rows
        .iter()
        .find(|r| !r.is_folder && r.id == "app1")
        .expect("app row")
        .rect;
    assert!(app.open_context_menu_at(200.0, 20.0));
    assert_eq!(
        app.resolve_middle_click_launch(app_row.x + 16.0, app_row.y + 16.0),
        None
    );
    assert!(app.close_context_menu());

    app.show_onboarding();
    assert_eq!(
        app.resolve_middle_click_launch(app_row.x + 16.0, app_row.y + 16.0),
        None
    );
    assert!(app.dismiss_onboarding());

    app.enter_group_picker("grp1".to_string(), "Work".to_string());
    assert!(app.is_editing_app_group());
    let picker_row = app.layout.rows[0].rect;
    assert_eq!(
        app.resolve_middle_click_launch(picker_row.x + 16.0, picker_row.y + 16.0),
        None
    );
}

#[test]
fn app_group_popover_launch_button_activates_via_pointer_and_keyboard_and_hides_when_empty() {
    let mut app = make_app_state();
    app.snapshot
        .groups
        .insert("A".to_string(), app.snapshot.favorites.clone());
    app.snapshot.folders.push(FolderSpec {
        id: "grp_nonempty".to_string(),
        name: "Dev".to_string(),
        kind: FolderKind::AppGroup,
        path: None,
        app_names: vec!["Alpha".to_string()],
        max_items: 15,
        sort_by: FolderSort::Modified,
    });
    app.snapshot.folders.push(FolderSpec {
        id: "grp_empty".to_string(),
        name: "Empty".to_string(),
        kind: FolderKind::AppGroup,
        path: None,
        app_names: Vec::new(),
        max_items: 15,
        sort_by: FolderSort::Modified,
    });
    app.on_resize(620.0, 800.0);

    // 非空分组弹出层：出现「齐发」按钮，点击与键盘导航均可触发 LaunchAppGroup
    let _ = app.open_folder("grp_nonempty");
    let launch_btn = app
        .layout
        .popover
        .as_ref()
        .and_then(|p| p.launch_group_btn)
        .expect("non-empty group launch button");
    assert_eq!(
        app.target_rect(&HitTarget::PopoverLaunchGroupButton),
        Some(launch_btn)
    );
    assert!(app.on_pointer_down(launch_btn.x + 12.0, launch_btn.y + 12.0));
    assert!(matches!(
        app.on_left_click(launch_btn.x + 12.0, launch_btn.y + 12.0),
        ClickOutcome::LaunchAppGroup(ref id) if id == "grp_nonempty"
    ));

    // 键盘焦点顺序：default_popover_keyboard_focus 落到齐发，Down -> 管理 -> 第 0 项
    app.keyboard_focus = Some(app.default_popover_keyboard_focus());
    assert_eq!(app.keyboard_focus, Some(HitTarget::PopoverLaunchGroupButton));
    assert!(matches!(
        app.on_keyboard_activate(),
        ClickOutcome::LaunchAppGroup(ref id) if id == "grp_nonempty"
    ));
    assert!(app.on_keyboard_move_vertical(1));
    assert_eq!(app.keyboard_focus, Some(HitTarget::PopoverManageGroupButton));
    assert!(app.on_keyboard_move_vertical(1));
    assert_eq!(app.keyboard_focus, Some(HitTarget::PopoverFileRow(0)));

    // 退场关闭动画中屏蔽齐发按钮激活
    app.begin_close_folder();
    assert!(app.popover_anim.is_closing());
    assert!(matches!(
        app.on_left_click(launch_btn.x + 12.0, launch_btn.y + 12.0),
        ClickOutcome::None
    ));
    assert!(app.close_folder());

    // 空分组弹出层：不生成 launch_group_btn，默认焦点回退到管理按钮
    let _ = app.open_folder("grp_empty");
    assert!(app
        .layout
        .popover
        .as_ref()
        .and_then(|p| p.launch_group_btn)
        .is_none());
    assert_eq!(
        app.default_popover_keyboard_focus(),
        HitTarget::PopoverManageGroupButton
    );
}

#[test]
fn custom_args_editor_popover_sort_toggle_footer_item_and_context_menu_work() {
    let mut app = make_app_state();
    let exe = r"C:\Apps\Alpha.exe";
    let custom_id = crate::core::model::app_entry_id(exe, Some("--work"));
    app.config.custom_apps.push(crate::core::config::CustomAppConfig {
        name: "Alpha".to_string(),
        path: exe.to_string(),
        args: Some("--work".to_string()),
        working_dir: Some(r"D:\Work".to_string()),
        run_as_admin: false,
    });
    app.snapshot.favorites[0].id = custom_id.clone();
    app.snapshot.favorites[0].is_custom = true;
    app.on_snapshot(app.snapshot.clone());
    app.on_show();

    // 右键菜单为带工作目录的自定义应用填入 has_working_dir = true
    let app_row = app
        .layout
        .rows
        .iter()
        .find(|r| !r.is_folder && r.id == custom_id)
        .expect("custom app row")
        .rect;
    assert!(app.open_context_menu_at(app_row.x + 12.0, app_row.y + 12.0));
    assert!(matches!(
        app.context_menu.as_ref().map(|m| &m.target),
        Some(crate::core::context_menu::ContextMenuTarget::App {
            is_custom: true,
            has_working_dir: true,
            ..
        })
    ));
    assert!(app.close_context_menu());

    // 启动参数顶栏编辑器：预填、输入、提交与清空
    app.enter_custom_args_editor(0, "Alpha".to_string(), Some("--work"));
    assert!(app.is_editing_custom_args());
    assert!(app.needs_interactive_top_bar());
    assert_eq!(app.active_editor().map(|e| e.text()), Some("--work"));
    assert!(app.on_custom_args_char(' '));
    assert!(app.on_custom_args_char('-'));
    assert!(app.on_custom_args_char('v'));
    assert_eq!(
        app.take_custom_args_submission(),
        Some((0, "Alpha".to_string(), "--work -v".to_string()))
    );
    assert!(!app.is_editing_custom_args());

    app.enter_custom_args_editor(0, "Alpha".to_string(), None);
    assert_eq!(
        app.take_custom_args_submission(),
        Some((0, "Alpha".to_string(), String::new()))
    );

    // 真实目录弹出层：排序切换按钮、底部详情微条与键盘导航
    app.on_resize(620.0, 800.0);
    let _ = app.open_folder("dir1");
    let req_id = app.popover_request_id();
    assert!(app.on_folder_items_ready(
        "dir1",
        req_id,
        vec![
            crate::core::model::FolderItem {
                name: "readme.md".to_string(),
                path: r"C:\Docs\readme.md".to_string(),
                is_dir: false,
                file_size: 2048,
                modified_ts: 1_776_000_000,
                icon_path: None,
            },
            crate::core::model::FolderItem {
                name: "Sub".to_string(),
                path: r"C:\Docs\Sub".to_string(),
                is_dir: true,
                file_size: 0,
                modified_ts: 1_775_999_000,
                icon_path: None,
            },
        ],
        None,
    ));
    let pop = app.layout.popover.as_ref().expect("dir popover");
    let sort_btn = pop.sort_toggle_btn.expect("sort toggle button");
    assert!(pop.footer_rect.is_some());
    assert_eq!(
        app.target_rect(&HitTarget::PopoverSortToggleButton),
        Some(sort_btn)
    );
    assert!(app.on_pointer_down(sort_btn.x + 12.0, sort_btn.y + 12.0));
    assert!(matches!(
        app.on_left_click(sort_btn.x + 12.0, sort_btn.y + 12.0),
        ClickOutcome::TogglePopoverSort
    ));

    // 无悬停无聚焦时不显示详情；聚焦行或悬停行时正确返回对应条目（悬停优先）
    app.hover = HitTarget::None;
    app.keyboard_focus = None;
    assert!(app.hovered_or_focused_popover_item().is_none());
    app.keyboard_focus = Some(HitTarget::PopoverSortToggleButton);
    assert!(matches!(
        app.on_keyboard_activate(),
        ClickOutcome::TogglePopoverSort
    ));
    assert!(app.on_keyboard_move_vertical(1));
    assert_eq!(app.keyboard_focus, Some(HitTarget::PopoverOpenDirButton));
    assert!(app.on_keyboard_move_vertical(1));
    assert_eq!(app.keyboard_focus, Some(HitTarget::PopoverFileRow(0)));
    assert_eq!(
        app.hovered_or_focused_popover_item().map(|i| i.name.as_str()),
        Some("readme.md")
    );
    app.hover = HitTarget::PopoverFileRow(1);
    assert_eq!(
        app.hovered_or_focused_popover_item().map(|i| i.name.as_str()),
        Some("Sub")
    );

    // 退场关闭动画期间屏蔽排序按钮点击
    app.begin_close_folder();
    assert!(app.popover_anim.is_closing());
    assert!(matches!(
        app.on_left_click(sort_btn.x + 12.0, sort_btn.y + 12.0),
        ClickOutcome::None
    ));
}

#[test]
fn ambient_clock_area_click_expands_panel_and_prefers_app_row() {
    let mut app = make_app_state();
    // 纯时钟档（无常用行）：点击时钟与日期区域返回 ExpandFromAmbient
    app.snapshot.favorites.clear();
    app.on_snapshot(app.snapshot.clone());
    app.enter_ambient("12:34".to_string(), "12月27日 周日".to_string());
    let amb = app.layout.ambient.as_ref().expect("ambient layout").clone();
    assert!(amb.rows.is_empty());
    assert!(matches!(
        app.on_left_click(amb.clock_rect.x + 10.0, amb.clock_rect.y + 10.0),
        ClickOutcome::ExpandFromAmbient
    ));
    assert!(matches!(
        app.on_left_click(amb.date_rect.x + 10.0, amb.date_rect.y + 8.0),
        ClickOutcome::ExpandFromAmbient
    ));

    // 有常用行时：点击应用行仍优先返回 LaunchApp，点击时钟区仍可展开面板
    let mut app_with_fav = make_app_state();
    app_with_fav.enter_ambient("12:34".to_string(), "12月27日 周日".to_string());
    let amb_r = app_with_fav.layout.ambient.as_ref().expect("ambient layout").clone();
    assert!(!amb_r.rows.is_empty());
    assert!(matches!(
        app_with_fav.on_left_click(amb_r.rows[0].rect.x + 12.0, amb_r.rows[0].rect.y + 12.0),
        ClickOutcome::LaunchApp { .. }
    ));
    assert!(matches!(
        app_with_fav.on_left_click(amb_r.clock_rect.x + 10.0, amb_r.clock_rect.y + 10.0),
        ClickOutcome::ExpandFromAmbient
    ));
}

#[test]
fn dragging_rail_with_diagonal_exit_lock_preserves_active_slot() {
    let mut app = make_app_state();
    let alpha = app.snapshot.favorites[0].clone();
    let mut beta = alpha.clone();
    beta.id = "app2".to_string();
    beta.name = "Beta".to_string();
    beta.letter = "B".to_string();
    app.snapshot.groups.insert("A".to_string(), vec![alpha]);
    app.snapshot.groups.insert("B".to_string(), vec![beta]);
    app.on_snapshot(app.snapshot.clone());
    app.on_show();

    let rx = app.layout.rail_rect.x + 10.0;
    let y_a = app.layout.rail_slot_centers[1];
    let y_b = app.layout.rail_slot_centers[2];
    assert!(app.on_pointer_down(rx, y_a));
    // 先按住拖到 A 槽位（垂直拖动，正常切换 active_slot = 1）
    let _ = app.on_pointer_move(rx, y_a, 1000);
    assert_eq!(app.active_slot, 1);

    // 16ms 内快速斜向甩出（沿面板内侧方向触发 exit_lock_ms）
    let exit_x = rx + 14.0 * app.side.dir();
    let _ = app.on_pointer_move(exit_x, y_a + 2.0, 1016);
    assert!(app.wave.is_exit_locked(1016));
    // 锁定期内继续拖到 B 槽位纵坐标：active_slot 与 rail_tab_motion 目标不得误切换
    let _ = app.on_pointer_move(exit_x, y_b, 1032);
    assert_eq!(app.active_slot, 1);
    assert_eq!(app.rail_tab_motion.position.t, 1.0);
}
