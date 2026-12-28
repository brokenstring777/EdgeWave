use crate::app::{AppState, ClickOutcome, SearchSlotTarget, TopBarMode};
use crate::core::config::AppConfig;
use crate::core::i18n::UiLang;
use crate::core::model::{AppKind, FolderKind, FolderSort, FolderSpec, LauncherSnapshot};
use crate::core::search_highlight::Utf16HighlightRange;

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
    assert!(matches!(app.on_keyboard_activate(), ClickOutcome::LaunchApp { .. }));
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
    assert!(
        app.list_scroll.target() > 0.0,
        "folder row at merged tail must set scroll target into view"
    );
    for _ in 0..20 {
        app.tick(0.05);
    }
    assert!(app.scroll_offset > 0.0, "folder row at merged tail must scroll into view");
    assert!(app.on_search_move_selection(-1));
    assert_eq!(app.search_selected, 13);
    assert!(app.on_keyboard_home_end(false));
    assert_eq!(app.search_selected, 0);
    assert_eq!(app.list_scroll.target(), 0.0);
    for _ in 0..20 {
        app.tick(0.05);
    }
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
        file_size: 0,
        modified_ts: 1000,
        icon_path: None,
    }
}

fn open_dir_popover(app: &mut AppState) {
    let _task = app.open_folder("dir-alpha");
    let req_id = app.popover_request_id();
    assert!(app.on_folder_items_ready("dir-alpha", req_id, vec![sample_folder_item()], None));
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

#[test]
fn search_highlights_cache_updates_and_clears_across_search_and_group_picker() {
    let mut cfg = AppConfig::default();
    let gid = cfg
        .add_app_group("工作".to_string(), Some("Alpha"))
        .expect("create group");
    let mut app = AppState::new(cfg, 360.0, 800.0, UiLang::ZhCn);
    let snap = LauncherSnapshot {
        favorites: vec![
            app_entry("alpha", "Alpha", "a", "alpha"),
            app_entry("wx", "微信", "wx", "weixin"),
        ],
        folders: vec![
            dir_folder("dir-alpha", "Alpha Folder"),
            FolderSpec {
                id: gid.clone(),
                name: "工作".to_string(),
                kind: FolderKind::AppGroup,
                path: None,
                app_names: vec!["Alpha".to_string()],
                max_items: 15,
                sort_by: FolderSort::Modified,
            },
        ],
        total_apps: 2,
        ..LauncherSnapshot::default()
    };
    app.on_snapshot(snap);
    app.on_show();

    // 进入搜索态但查询为空：高亮缓存必须为空
    app.enter_search_mode();
    assert!(app.search_highlights.is_empty());
    assert!(app.highlight_ranges_for("alpha").is_empty());

    // 非空查询：应用与文件夹均预计算高亮区间
    for ch in "alpha".chars() {
        assert!(app.on_search_char(ch));
    }
    assert_eq!(
        app.highlight_ranges_for("alpha"),
        &[Utf16HighlightRange { start: 0, len: 5 }]
    );
    assert_eq!(
        app.highlight_ranges_for("dir-alpha"),
        &[Utf16HighlightRange { start: 0, len: 5 }]
    );

    // 清空查询：高亮缓存清空
    assert!(app.clear_search_query());
    assert!(app.search_highlights.is_empty());

    // 拼音命中再退出顶栏：退出搜索后高亮缓存清空
    for ch in "wx".chars() {
        assert!(app.on_search_char(ch));
    }
    assert_eq!(
        app.highlight_ranges_for("wx"),
        &[Utf16HighlightRange { start: 0, len: 2 }]
    );
    let _ = app.exit_top_bar_mode();
    assert!(app.search_highlights.is_empty());

    // 分组快速勾选筛选模式同样缓存高亮，退出时清空
    app.enter_group_picker(gid, "工作".to_string());
    assert!(app.search_highlights.is_empty());
    for ch in "wx".chars() {
        assert!(app.on_search_char(ch));
    }
    assert_eq!(
        app.highlight_ranges_for("wx"),
        &[Utf16HighlightRange { start: 0, len: 2 }]
    );
    let _ = app.exit_group_picker();
    assert!(app.search_highlights.is_empty());
}

#[test]
fn search_slot_target_maps_merged_apps_then_folders_and_guards_bounds() {
    let mut app = make_search_state();
    // 非搜索态始终返回 None
    assert_eq!(app.search_slot_target(0), None);

    app.enter_search_mode();
    for ch in "alpha".chars() {
        assert!(app.on_search_char(ch));
    }
    assert_eq!(app.search_results.len(), 1);
    assert_eq!(app.search_folder_results.len(), 1);

    // 0 -> 应用目标路径与精确 app_id，1 -> 文件夹 id，>= 2 -> None
    assert_eq!(
        app.search_slot_target(0),
        Some(SearchSlotTarget::App {
            app_id: "alpha".to_string(),
            target: r"C:\Apps\alpha.exe".to_string(),
        })
    );
    assert_eq!(
        app.search_slot_target(1),
        Some(SearchSlotTarget::Folder("dir-alpha".to_string()))
    );
    assert_eq!(app.search_slot_target(2), None);
    assert_eq!(app.search_slot_target(8), None);
}

#[test]
fn multi_profile_same_exe_preserves_distinct_app_id_across_launch_paths() {
    use crate::core::model::{app_entry_id, AppEntry, CustomLaunchOptions};
    use std::collections::{BTreeMap, HashMap};

    let exe = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
    let id_work = app_entry_id(exe, Some("--profile-directory=Work"));
    let id_personal = app_entry_id(exe, Some("--profile-directory=Personal"));
    assert_ne!(id_work, id_personal);

    let work = AppEntry {
        id: id_work.clone(),
        name: "Chrome Work".to_string(),
        kind: AppKind::Exe,
        target: exe.to_string(),
        letter: "C".to_string(),
        pinyin_full: "chromework".to_string(),
        pinyin_initials: "cw".to_string(),
        aliases: Vec::new(),
        icon_path: None,
        is_favorite: true,
        is_custom: true,
    };
    let personal = AppEntry {
        id: id_personal.clone(),
        name: "Chrome Personal".to_string(),
        kind: AppKind::Exe,
        target: exe.to_string(),
        letter: "C".to_string(),
        pinyin_full: "chromepersonal".to_string(),
        pinyin_initials: "cp".to_string(),
        aliases: Vec::new(),
        icon_path: None,
        is_favorite: true,
        is_custom: true,
    };

    let mut groups = BTreeMap::new();
    groups.insert("C".to_string(), vec![work.clone(), personal.clone()]);
    let mut custom_launch_options = HashMap::new();
    custom_launch_options.insert(
        id_work.clone(),
        CustomLaunchOptions {
            args: Some("--profile-directory=Work".to_string()),
            working_dir: Some(r"D:\Work".to_string()),
            run_as_admin: false,
        },
    );
    custom_launch_options.insert(
        id_personal.clone(),
        CustomLaunchOptions {
            args: Some("--profile-directory=Personal".to_string()),
            working_dir: None,
            run_as_admin: true,
        },
    );

    let mut cfg = AppConfig::default();
    cfg.edge.switch_to_running = true;
    let mut app = AppState::new(cfg, 620.0, 640.0, UiLang::ZhCn);
    app.glass_style.reduce_motion = true;
    let snap = LauncherSnapshot {
        favorites: vec![work, personal],
        folders: vec![FolderSpec {
            id: "grp-browsers".to_string(),
            name: "Browsers".to_string(),
            kind: FolderKind::AppGroup,
            path: None,
            app_names: vec!["Chrome Work".to_string(), "Chrome Personal".to_string()],
            max_items: 15,
            sort_by: FolderSort::Modified,
        }],
        groups,
        custom_launch_options,
        total_apps: 2,
        ..LauncherSnapshot::default()
    };
    app.on_snapshot(snap);
    app.on_show();

    // 带参数/默认提权自定义项未进入 switch_exe_keys：即使 chrome.exe 正在运行，虚拟分组也不误亮运行微点
    let mut running = std::collections::HashSet::new();
    running.insert(exe.to_ascii_lowercase());
    app.set_running_exe_keys(running);
    assert!(!app.is_app_running(&id_work));
    assert!(!app.is_popover_app_running("Chrome Work", exe));

    // 1. 主列表左键点击第 2 行（Chrome Personal）携带精确 id_personal
    let r1 = app.layout.rows[1].rect;
    assert!(matches!(
        app.on_left_click(r1.x + 20.0, r1.y + r1.h * 0.5),
        ClickOutcome::LaunchApp { ref app_id, ref target } if app_id == &id_personal && target == exe
    ));

    // 2. 虚拟分组弹出层保留同 EXE 双 Profile 并分别携带各自精确 app_id
    let _ = app.open_folder("grp-browsers");
    assert_eq!(app.popover_items.len(), 2);
    let pop = app.layout.popover.as_ref().expect("popover open");
    let pop_r0 = pop.rows[0].rect;
    let pop_r1 = pop.rows[1].rect;
    assert!(matches!(
        app.on_left_click(pop_r0.x + 12.0, pop_r0.y + pop_r0.h * 0.5),
        ClickOutcome::LaunchApp { ref app_id, ref target } if app_id == &id_work && target == exe
    ));
    assert!(matches!(
        app.on_left_click(pop_r1.x + 12.0, pop_r1.y + pop_r1.h * 0.5),
        ClickOutcome::LaunchApp { ref app_id, ref target } if app_id == &id_personal && target == exe
    ));

    // 3. 搜索态回车与 Ctrl+1..9 按精确 app_id 区分两个 Profile
    app.enter_search_mode();
    for ch in "personal".chars() {
        assert!(app.on_search_char(ch));
    }
    assert_eq!(
        app.selected_search_app_launch(),
        Some((id_personal.clone(), exe.to_string()))
    );
    assert_eq!(
        app.search_slot_target(0),
        Some(SearchSlotTarget::App {
            app_id: id_personal,
            target: exe.to_string(),
        })
    );
}

#[test]
fn search_mode_popover_keyboard_flow_routes_to_popover_and_esc_keeps_query() {
    let mut app = AppState::new(AppConfig::default(), 620.0, 640.0, UiLang::ZhCn);
    app.glass_style.reduce_motion = true;
    let snap = LauncherSnapshot {
        folders: vec![FolderSpec {
            id: "dir-work".to_string(),
            name: "Work".to_string(),
            kind: FolderKind::Directory,
            path: Some(r"C:\Work".to_string()),
            app_names: Vec::new(),
            max_items: 20,
            sort_by: FolderSort::Name,
        }],
        ..LauncherSnapshot::default()
    };
    app.on_snapshot(snap);
    app.on_show();
    app.enter_search_mode();
    for ch in "work".chars() {
        assert!(app.on_search_char(ch));
    }
    assert_eq!(app.selected_search_folder_id().as_deref(), Some("dir-work"));

    // 模拟搜索态按 Enter 打开文件夹弹出层：焦点落到弹出层且保留搜索态与搜索词
    let _ = app.open_folder("dir-work");
    let req_id = match app.open_folder("dir-work") {
        Some(crate::core::model::WorkerTask::ReadFolder { request_id, .. }) => request_id,
        _ => panic!("expected ReadFolder"),
    };
    assert!(app.on_folder_items_ready(
        "dir-work",
        req_id,
        vec![crate::core::model::FolderItem {
            name: "note.txt".to_string(),
            path: r"C:\Work\note.txt".to_string(),
            is_dir: false,
            file_size: 128,
            modified_ts: 1_776_000_000,
            icon_path: None,
        }],
        None,
    ));
    app.keyboard_focus = Some(app.default_popover_keyboard_focus());
    assert!(app.is_search_active());
    assert!(app.is_popover_keyboard_focused());
    assert_eq!(
        app.keyboard_focus,
        Some(crate::core::layout::HitTarget::PopoverOpenDirButton)
    );

    // 方向键应移动弹出层焦点，而非改变背后 search_selected
    let prev_search_sel = app.search_selected;
    assert!(app.on_keyboard_move_vertical(1));
    assert_eq!(app.search_selected, prev_search_sel);
    assert_eq!(
        app.keyboard_focus,
        Some(crate::core::layout::HitTarget::PopoverFileRow(0))
    );

    // 回车激活应落在弹出层文件行，而非再次打开文件夹搜索项
    assert!(matches!(
        app.on_keyboard_activate(),
        ClickOutcome::LaunchAndHide(ref p) if p == r"C:\Work\note.txt"
    ));

    // 分层 Esc：先关弹出层并清除 Popover 焦点，搜索态与关键词完整保留
    assert!(app.begin_close_folder());
    if app.is_popover_keyboard_focused() {
        app.keyboard_focus = None;
    }
    assert!(app.open_folder_id.is_none());
    assert!(app.is_search_active());
    assert_eq!(app.search_query(), "work");
    assert!(!app.is_popover_keyboard_focused());
}

#[test]
fn apply_config_dismisses_indexed_top_bar_editors_only() {
    let cfg = AppConfig::default();
    let mut app = AppState::new(cfg.clone(), 360.0, 800.0, UiLang::ZhCn);

    app.enter_custom_args_editor(0, "Tool".to_string(), Some("--flag"));
    assert!(app.is_editing_custom_args());
    app.apply_config(cfg.clone());
    assert!(!app.is_editing_custom_args());
    assert!(!app.needs_interactive_top_bar());

    app.enter_custom_link_editor(Some(0), "Docs", "https://example.com");
    assert!(app.is_editing_custom_link());
    app.apply_config(cfg.clone());
    assert!(!app.is_editing_custom_link());
    assert!(!app.needs_interactive_top_bar());

    app.enter_folder_rename("f0".to_string(), "Old".to_string());
    assert!(app.is_renaming_folder());
    app.apply_config(cfg.clone());
    assert!(!app.is_renaming_folder());
    assert!(!app.needs_interactive_top_bar());

    // 非裸下标模式（搜索/别名编辑）在 apply_config 后保持原样
    app.enter_search_mode();
    app.apply_config(cfg.clone());
    assert!(app.is_search_active());

    app.enter_app_alias_editor("WeChat".to_string(), &["wx".to_string()]);
    app.apply_config(cfg);
    assert!(app.is_editing_app_aliases());
}
