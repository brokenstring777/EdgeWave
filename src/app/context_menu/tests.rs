use super::*;
use crate::core::config::AppConfig;
use crate::core::context_menu::{ContextMenuState, MENU_ITEM_HEIGHT_DIP};
use crate::core::i18n::UiLang;
use crate::core::model::{
    AppEntry, FolderItem, FolderKind, FolderSort, FolderSpec, LauncherSnapshot,
};

fn entry(id: &str, name: &str, target: &str, kind: AppKind, letter: &str, fav: bool) -> AppEntry {
    AppEntry {
        id: id.to_string(),
        name: name.to_string(),
        target: target.to_string(),
        kind,
        letter: letter.to_string(),
        pinyin_initials: "a".to_string(),
        pinyin_full: "alpha".to_string(),
        aliases: Vec::new(),
        icon_path: None,
        is_favorite: fav,
        is_custom: false,
    }
}

fn folder_spec(id: &str, name: &str, kind: FolderKind, path: Option<&str>) -> FolderSpec {
    FolderSpec {
        id: id.to_string(),
        name: name.to_string(),
        kind,
        path: path.map(str::to_string),
        app_names: Vec::new(),
        max_items: 30,
        sort_by: FolderSort::Name,
    }
}

fn app_with_group_members() -> AppState {
    let mut app = AppState::new(AppConfig::default(), 360.0, 800.0, UiLang::ZhCn);
    app.glass_style.reduce_motion = true;
    app.config.edge.switch_to_running = true;

    let exe = entry("app-alpha", "Alpha", r"C:\Apps\Alpha.exe", AppKind::Exe, "A", false);
    let lnk = entry("app-lnk", "LnkTool", r"C:\Apps\LnkTool.lnk", AppKind::Shortcut, "L", false);
    let uwp = entry(
        "app-calc",
        "Calc",
        r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
        AppKind::Uwp,
        "C",
        false,
    );
    let uri = entry("app-docs", "DocsLink", "https://example.com/docs", AppKind::Uri, "D", false);
    let url = entry("app-web", "WebUrl", r"C:\Links\Web.url", AppKind::Shortcut, "W", false);

    let mut grp = folder_spec("grp1", "DevGroup", FolderKind::AppGroup, None);
    grp.app_names = vec![
        "Alpha".to_string(),
        "LnkTool".to_string(),
        "Calc".to_string(),
        "DocsLink".to_string(),
        "WebUrl".to_string(),
    ];

    let mut groups = std::collections::BTreeMap::new();
    groups.insert("A".to_string(), vec![exe]);
    groups.insert("L".to_string(), vec![lnk]);
    groups.insert("C".to_string(), vec![uwp]);
    groups.insert("D".to_string(), vec![uri]);
    groups.insert("W".to_string(), vec![url]);

    let snap = LauncherSnapshot {
        favorites: Vec::new(),
        folders: vec![grp, folder_spec("dir1", "Docs", FolderKind::Directory, Some(r"C:\Docs"))],
        groups,
        ..LauncherSnapshot::default()
    };
    app.on_snapshot(snap);
    app.on_show();
    app
}

fn popover_row_center(app: &AppState, item_idx: usize) -> (f32, f32) {
    let row = app
        .layout
        .popover
        .as_ref()
        .expect("popover layout")
        .rows
        .iter()
        .find(|r| r.index == item_idx)
        .expect("popover row visible");
    (row.rect.x + row.rect.w * 0.5, row.rect.y + row.rect.h * 0.5)
}

fn selected_search_row_center(app: &AppState) -> (f32, f32) {
    let target = if let Some(entry) = app.selected_search_app() {
        HitTarget::AppRow(entry.id.clone())
    } else {
        HitTarget::FolderRow(app.selected_search_folder_id().expect("selected search folder"))
    };
    let rect = app.target_rect(&target).expect("search row rect");
    (rect.x + rect.w * 0.5, rect.y + rect.h * 0.5)
}

fn app_in_search_with_popover_row_focus() -> AppState {
    let mut app = app_with_group_members();
    app.enter_search_mode();
    let _ = app.open_folder("grp1");
    app.keyboard_focus = Some(HitTarget::PopoverFileRow(0));
    app
}

fn menu_actions(app: &AppState) -> Vec<ContextMenuAction> {
    app.context_menu
        .as_ref()
        .expect("context menu open")
        .items
        .iter()
        .map(|i| i.action)
        .collect()
}

#[test]
fn virtual_group_members_admin_and_new_instance_parity_with_main_list() {
    let mut app = app_with_group_members();
    let _ = app.open_folder("grp1");
    assert_eq!(app.popover_items.len(), 5);

    // 普通 Exe：含提权 + 打开新实例，紧跟 Open，且携带精确 app_id
    let (ax, ay) = popover_row_center(&app, 0);
    assert!(app.open_context_menu_at(ax, ay));
    let m = app.context_menu.as_ref().unwrap();
    assert!(matches!(
        &m.target,
        ContextMenuTarget::PopoverFile {
            parent_app_group_id: Some(g),
            can_run_as_admin: true,
            show_open_new_instance: true,
            ..
        } if g == "grp1"
    ));
    assert_eq!(m.app_id.as_deref(), Some("app-alpha"));
    let acts = menu_actions(&app);
    assert_eq!(acts[0], ContextMenuAction::Open);
    assert_eq!(acts[1], ContextMenuAction::OpenNewInstance);
    assert_eq!(acts[2], ContextMenuAction::RunAsAdmin);
    assert!(app.close_context_menu());

    // 普通 .lnk 快捷方式：同样具备提权 + 新实例资格
    let (lx, ly) = popover_row_center(&app, 1);
    assert!(app.open_context_menu_at(lx, ly));
    assert_eq!(app.context_menu.as_ref().unwrap().app_id.as_deref(), Some("app-lnk"));
    let lacts = menu_actions(&app);
    assert!(lacts.contains(&ContextMenuAction::RunAsAdmin));
    assert!(lacts.contains(&ContextMenuAction::OpenNewInstance));
    assert!(app.close_context_menu());

    // UWP / 白名单 URI / .url：两者均不含
    for idx in [2usize, 3, 4] {
        let (ux, uy) = popover_row_center(&app, idx);
        assert!(app.open_context_menu_at(ux, uy));
        let acts = menu_actions(&app);
        assert!(!acts.contains(&ContextMenuAction::RunAsAdmin), "idx={idx} 不应含提权");
        assert!(!acts.contains(&ContextMenuAction::OpenNewInstance), "idx={idx} 不应含新实例");
        assert!(app.close_context_menu());
    }

    // switch_to_running 关闭时：RunAsAdmin 保留，OpenNewInstance 与主列表同源隐藏
    app.config.edge.switch_to_running = false;
    let (ax2, ay2) = popover_row_center(&app, 0);
    assert!(app.open_context_menu_at(ax2, ay2));
    let acts_off = menu_actions(&app);
    assert!(acts_off.contains(&ContextMenuAction::RunAsAdmin));
    assert!(!acts_off.contains(&ContextMenuAction::OpenNewInstance));
    assert!(app.close_context_menu());

    // 真实目录弹出项：即便是 .exe 文件也两者恒为 false
    app.config.edge.switch_to_running = true;
    let _ = app.open_folder("dir1");
    let req_id = app.popover_request_id();
    assert!(app.on_folder_items_ready(
        "dir1",
        req_id,
        vec![
            FolderItem {
                name: "DirTool.exe".to_string(),
                path: r"C:\Docs\DirTool.exe".to_string(),
                is_dir: false,
                file_size: 1,
                modified_ts: 1,
                icon_path: None,
            },
            FolderItem {
                name: "SubDir".to_string(),
                path: r"C:\Docs\SubDir".to_string(),
                is_dir: true,
                file_size: 0,
                modified_ts: 2,
                icon_path: None,
            },
        ],
        None,
    ));
    for idx in [0usize, 1] {
        let (dx, dy) = popover_row_center(&app, idx);
        assert!(app.open_context_menu_at(dx, dy));
        assert!(matches!(
            app.context_menu.as_ref().unwrap().target,
            ContextMenuTarget::PopoverFile {
                parent_app_group_id: None,
                can_run_as_admin: false,
                show_open_new_instance: false,
                ..
            }
        ));
        let acts = menu_actions(&app);
        assert!(!acts.contains(&ContextMenuAction::RunAsAdmin));
        assert!(!acts.contains(&ContextMenuAction::OpenNewInstance));
        assert!(app.close_context_menu());
    }
}

#[test]
fn open_context_menu_at_fills_fav_and_folder_top_bottom_flags_and_work_area() {
    let mut app = AppState::new(AppConfig::default(), 360.0, 720.0, UiLang::ZhCn);
    app.glass_style.reduce_motion = true;
    let favs: Vec<AppEntry> = (0..4)
        .map(|i| entry(&format!("fav-{i}"), &format!("Fav{i}"), &format!(r"C:\Fav{i}.exe"), AppKind::Exe, "F", true))
        .collect();
    let folders: Vec<FolderSpec> = (0..4)
        .map(|i| folder_spec(&format!("fld-{i}"), &format!("Folder{i}"), FolderKind::Directory, Some(r"C:\Docs")))
        .collect();
    app.on_snapshot(LauncherSnapshot {
        favorites: favs,
        folders,
        ..LauncherSnapshot::default()
    });
    app.on_show();
    app.set_work_insets_dip(0.0, 48.0);

    // 第 2 个收藏（fav_pos = 1）：可上移但不可置顶
    let r1 = app.target_rect(&HitTarget::AppRow("fav-1".to_string())).unwrap();
    assert!(app.open_context_menu_at(r1.x + 20.0, r1.y + r1.h * 0.5));
    assert!(matches!(
        app.context_menu.as_ref().unwrap().target,
        ContextMenuTarget::App {
            can_move_fav_up: true,
            can_move_fav_top: false,
            ..
        }
    ));
    let a1 = menu_actions(&app);
    assert!(a1.contains(&ContextMenuAction::MoveFavoriteUp));
    assert!(!a1.contains(&ContextMenuAction::MoveFavoriteToTop));
    assert!(app.close_context_menu());

    // 第 3 个收藏（倒数第 2，fav_pos = 2）：可上移/置顶、可下移但不可置底
    let r2 = app.target_rect(&HitTarget::AppRow("fav-2".to_string())).unwrap();
    assert!(app.open_context_menu_at(r2.x + 20.0, r2.y + r2.h * 0.5));
    assert!(matches!(
        app.context_menu.as_ref().unwrap().target,
        ContextMenuTarget::App {
            can_move_fav_up: true,
            can_move_fav_top: true,
            can_move_fav_down: true,
            can_move_fav_bottom: false,
            ..
        }
    ));
    assert!(app.close_context_menu());

    // 第 2 个文件夹（idx = 1）：可上移、不可置顶
    let rf1 = app.target_rect(&HitTarget::FolderRow("fld-1".to_string())).unwrap();
    assert!(app.open_context_menu_at(rf1.x + 20.0, rf1.y + rf1.h * 0.5));
    assert!(matches!(
        app.context_menu.as_ref().unwrap().target,
        ContextMenuTarget::Folder {
            can_move_up: true,
            can_move_top: false,
            ..
        }
    ));
    assert!(app.close_context_menu());

    // 倒数第 2 个文件夹（idx = total - 2）：可下移、不可置底
    let rf2 = app.target_rect(&HitTarget::FolderRow("fld-2".to_string())).unwrap();
    assert!(app.open_context_menu_at(rf2.x + 20.0, rf2.y + rf2.h * 0.5));
    assert!(matches!(
        app.context_menu.as_ref().unwrap().target,
        ContextMenuTarget::Folder {
            can_move_down: true,
            can_move_bottom: false,
            ..
        }
    ));
    assert!(app.close_context_menu());

    // 打开菜单的 panel_rect 落在工作区安全区内（避让底部 48 DIP 任务栏）
    assert!(app.open_context_menu_at(rf1.x + 20.0, 690.0));
    let m = app.context_menu.as_ref().unwrap();
    assert!(m.panel_rect.y >= 8.0 - 1e-4);
    assert!(m.panel_rect.y + m.panel_rect.h <= 720.0 - 48.0 - 8.0 + 1e-4);
}

fn custom_overflow_target() -> ContextMenuTarget {
    ContextMenuTarget::App {
        name: "Big Custom".to_string(),
        target: r"C:\Big.exe".to_string(),
        is_favorite: true,
        can_move_fav_up: true,
        can_move_fav_down: true,
        can_move_fav_top: true,
        can_move_fav_bottom: true,
        is_custom: true,
        is_uwp: false,
        can_run_as_admin: true,
        show_open_new_instance: true,
        has_custom_icon: false,
        has_working_dir: true,
        app_groups: (0..6)
            .map(|i| crate::core::context_menu::AppGroupMenuEntry {
                id: format!("g{i}"),
                name: format!("G{i}"),
                contains_app: false,
            })
            .collect(),
    }
}

#[test]
fn context_menu_wheel_scrolls_menu_and_never_penetrates_lists_or_popovers() {
    let mut app = AppState::new(AppConfig::default(), 360.0, 720.0, UiLang::ZhCn);
    app.glass_style.reduce_motion = true;
    let favs: Vec<AppEntry> = (0..40)
        .map(|i| entry(&format!("app-{i}"), &format!("App{i}"), &format!(r"C:\App{i}.exe"), AppKind::Exe, "A", true))
        .collect();
    app.on_snapshot(LauncherSnapshot {
        favorites: favs,
        ..LauncherSnapshot::default()
    });
    app.on_show();
    assert!(app.layout.max_scroll > 100.0, "底层主列表本身可滚动");

    let menu = ContextMenuState::open_in_work_area(
        custom_overflow_target(),
        40.0,
        600.0,
        360.0,
        720.0,
        0.0,
        48.0,
        UiLang::ZhCn,
    );
    assert!(menu.max_scroll > 0.0);
    let (mx, my) = (menu.viewport_rect.x + 40.0, menu.viewport_rect.y + 50.0);
    let (panel_x, panel_y) = (menu.panel_rect.x, menu.panel_rect.y);
    app.context_menu = Some(menu);
    app.cursor_dip = Some((mx, my));

    let main_before = app.list_scroll.value();
    let offset_before = app.scroll_offset;
    assert!(app.on_wheel(-2.0));
    {
        let m = app.context_menu.as_ref().unwrap();
        assert!((m.scroll_offset - 2.0 * MENU_ITEM_HEIGHT_DIP).abs() < 1e-4);
        assert_eq!(m.hovered_index, m.hit_test_index(mx, my), "光标在菜单内滚轮后同步刷新 hover");
        assert!(m.hovered_index.is_some());
    }
    assert_eq!(app.list_scroll.value(), main_before, "滚轮不得穿透滚动主列表 target");
    assert_eq!(app.scroll_offset, offset_before, "滚轮不得穿透修改主列表 scroll_offset");

    // 光标在菜单卡片内但 viewport 外（内边距区）也刷新 hover 为 None
    app.cursor_dip = Some((panel_x + 2.0, panel_y + 2.0));
    assert!(app.on_wheel(-1.0));
    assert_eq!(app.context_menu.as_ref().unwrap().hovered_index, None);
    assert_eq!(app.list_scroll.value(), main_before);

    // 光标在菜单外：菜单仍可滚动并返回 true 吞掉滚轮，绝不穿透底层
    app.cursor_dip = Some((300.0, 20.0));
    assert!(app.on_wheel(100.0));
    assert_eq!(app.context_menu.as_ref().unwrap().scroll_offset, 0.0);
    assert_eq!(app.list_scroll.value(), main_before);

    // 不可滚动菜单：返回 false 吞掉事件，底层列表依然不动
    app.context_menu = Some(ContextMenuState::open_in_work_area(
        ContextMenuTarget::Blank { is_desktop_only: false, panel_pinned: false },
        40.0,
        100.0,
        360.0,
        720.0,
        0.0,
        48.0,
        UiLang::ZhCn,
    ));
    app.cursor_dip = Some((mx, my));
    assert_eq!(app.context_menu.as_ref().unwrap().max_scroll, 0.0);
    assert!(!app.on_wheel(-3.0));
    assert_eq!(app.list_scroll.value(), main_before);
    assert_eq!(app.scroll_offset, offset_before);
}

#[test]
fn keyboard_anchor_and_app_selection_helpers_cover_search_rows_and_focus_rows() {
    let mut app = app_with_group_members();
    let alpha_rect = app.target_rect(&HitTarget::AppRow("app-alpha".to_string())).unwrap();
    app.keyboard_focus = Some(HitTarget::AppRow("app-alpha".to_string()));
    assert!(app.can_invoke_context_menu_from_keyboard());
    let (ax, ay) = app.context_menu_keyboard_anchor().expect("AppRow 焦点锚点");
    assert!((ax - (alpha_rect.x + alpha_rect.w * 0.5)).abs() < 1e-4);
    assert!((ay - (alpha_rect.y + alpha_rect.h * 0.5)).abs() < 1e-4);

    // 非行焦点（字母轨 / 空）不弹菜单
    app.keyboard_focus = Some(HitTarget::RailSlot(1));
    assert_eq!(app.context_menu_keyboard_anchor(), None);
    app.keyboard_focus = None;
    assert_eq!(app.context_menu_keyboard_anchor(), None);

    // 搜索态优先使用 search_selected 当前选中行（覆盖旧 keyboard_focus）
    app.enter_search_mode();
    assert!(app.is_search_active());
    assert!(app.can_invoke_context_menu_from_keyboard());
    let total = app.layout.rows.len();
    assert!(total >= 2, "搜索空查询应列出缓存应用");
    app.search_selected = 1;
    app.rebuild_layout();
    let row1 = app.layout.rows[1].rect;
    let (sx, sy) = app.context_menu_keyboard_anchor().expect("搜索态选中行锚点");
    assert!((sx - (row1.x + row1.w * 0.5)).abs() < 1e-4);
    assert!((sy - (row1.y + row1.h * 0.5)).abs() < 1e-4);
    assert_eq!(app.layout.hit_test(sx, sy), app.hit_test_ignoring_closing_popover(sx, sy));

    // 主动唤起菜单后默认选中第 0 项；Enter/Space 首次无 hover 不误执行，再次执行所选动作
    app.keyboard_focus = Some(HitTarget::AppRow("app-alpha".to_string()));
    assert!(app.open_context_menu_at(sx, sy));
    assert!(!app.can_invoke_context_menu_from_keyboard(), "菜单已打开时不再主动重开");
    assert_eq!(app.context_menu.as_ref().unwrap().hovered_index, None);
    assert!(app.context_menu_activate_or_select_first().is_none(), "无选中时仅选第 0 项");
    assert_eq!(app.context_menu.as_ref().unwrap().hovered_index, Some(0));
    assert!(app.context_menu.is_some(), "菜单保持打开");

    let first_action = app.context_menu.as_ref().unwrap().items[0].action;
    let invoked = app.context_menu_activate_or_select_first().expect("第 0 项应可执行");
    assert_eq!(invoked.1, first_action);
    assert!(app.context_menu.is_none(), "执行后菜单已取出关闭");

    // 编辑器 / 热键录制 / 速查卡 / 引导卡态拒绝主动唤起
    app.top_bar = TopBarMode::Hidden;
    app.top_bar = TopBarMode::RecordingHotkey { status_msg: None, is_error: false };
    assert!(!app.can_invoke_context_menu_from_keyboard());
    app.top_bar = TopBarMode::Hidden;
    assert!(app.open_shortcut_help());
    assert!(!app.can_invoke_context_menu_from_keyboard());
    assert!(app.dismiss_shortcut_help());
    app.show_onboarding();
    assert!(!app.can_invoke_context_menu_from_keyboard());
    assert!(!app.open_context_menu_at(20.0, 100.0), "引导态下禁止弹出底层右键菜单");
    assert!(app.dismiss_onboarding());

    // select_edge / move_selection 在 AppState 侧可用
    assert!(app.open_context_menu_at(20.0, 100.0));
    assert!(app.context_menu_move_selection(1));
    assert_eq!(app.context_menu.as_ref().unwrap().hovered_index, Some(0));
    assert!(app.context_menu_select_edge(true));
    let last = app.context_menu.as_ref().unwrap().items.len() - 1;
    assert_eq!(app.context_menu.as_ref().unwrap().hovered_index, Some(last));
}

#[test]
fn search_popover_file_row_keyboard_anchor_prefers_popover_row_center() {
    let app = app_in_search_with_popover_row_focus();
    assert!(app.is_search_active());
    assert!(app.is_popover_keyboard_active());
    let (pop_x, pop_y) = popover_row_center(&app, 0);
    let (search_x, search_y) = selected_search_row_center(&app);
    assert!(
        (pop_x - search_x).abs() > 1.0 || (pop_y - search_y).abs() > 1.0,
        "测试前提：弹出层第 0 行与背后搜索行中心不重合"
    );

    let (anchor_x, anchor_y) = app
        .context_menu_keyboard_anchor()
        .expect("搜索态弹出层文件行锚点");
    assert!((anchor_x - pop_x).abs() < 1e-4, "x 应取弹出层第 0 行中心");
    assert!((anchor_y - pop_y).abs() < 1e-4, "y 应取弹出层第 0 行中心");
    assert!(
        (anchor_x - search_x).abs() > 1.0 || (anchor_y - search_y).abs() > 1.0,
        "不得弹回背后搜索列表行"
    );
}

#[test]
fn search_popover_escape_restores_keyboard_anchor_to_search_row() {
    let mut app = app_in_search_with_popover_row_focus();
    let (pop_x, pop_y) = popover_row_center(&app, 0);
    let (before_x, before_y) = app.context_menu_keyboard_anchor().expect("弹出层锚点");
    assert!((before_x - pop_x).abs() < 1e-4);
    assert!((before_y - pop_y).abs() < 1e-4);

    // 与搜索态 Esc 分层分支一致：先收起弹出层；焦点在弹出层时清空。
    assert!(app.begin_close_folder());
    if app.is_popover_keyboard_focused() {
        app.keyboard_focus = None;
    }
    assert!(app.is_search_active());
    assert!(!app.is_popover_keyboard_active());
    assert!(!app.is_popover_keyboard_focused());
    assert!(app.open_folder_id.is_none());

    let (search_x, search_y) = selected_search_row_center(&app);
    let (after_x, after_y) = app.context_menu_keyboard_anchor().expect("搜索行锚点");
    assert!((after_x - search_x).abs() < 1e-4);
    assert!((after_y - search_y).abs() < 1e-4);
    assert!((after_x - before_x).abs() > 1.0 || (after_y - before_y).abs() > 1.0);
}

#[test]
fn keyboard_tab_cycles_rail_and_popover_when_main_list_empty() {
    let mut app = app_with_group_members();
    app.enter_search_mode();
    for ch in "zzzz-no-match".chars() {
        app.on_search_char(ch);
    }
    let _ = app.open_folder("grp1");
    assert!(app.layout.rows.is_empty());
    assert!(app.layout.popover.is_some());

    app.keyboard_focus = Some(HitTarget::PopoverFileRow(0));
    assert!(app.on_keyboard_tab(false));
    assert_eq!(app.keyboard_focus, Some(HitTarget::RailSlot(app.active_slot)));
    assert!(app.on_keyboard_tab(false));
    assert!(matches!(
        app.keyboard_focus,
        Some(HitTarget::PopoverLaunchGroupButton)
    ));
    assert!(app.on_keyboard_tab(true));
    assert_eq!(app.keyboard_focus, Some(HitTarget::RailSlot(app.active_slot)));
    assert!(app.on_keyboard_tab(true));
    assert!(matches!(
        app.keyboard_focus,
        Some(HitTarget::PopoverLaunchGroupButton)
    ));
}

#[test]
fn keyboard_home_end_stays_in_popover_when_search_background_active() {
    let mut app = app_with_group_members();
    app.enter_search_mode();
    for ch in "alpha".chars() {
        app.on_search_char(ch);
    }
    let _ = app.open_folder("grp1");
    assert!(app.is_search_active());
    assert!(!app.search_results.is_empty());
    app.keyboard_focus = Some(HitTarget::PopoverFileRow(0));
    assert!(app.is_popover_keyboard_active());

    assert!(app.on_keyboard_home_end(true));
    assert_eq!(app.keyboard_focus, Some(HitTarget::PopoverFileRow(4)));
    assert_eq!(app.search_selected, 0);

    app.keyboard_focus = Some(HitTarget::PopoverFileRow(3));
    assert!(app.on_keyboard_home_end(false));
    assert_eq!(app.keyboard_focus, Some(HitTarget::PopoverFileRow(0)));
    assert_eq!(app.search_selected, 0);
}

#[test]
fn launch_targets_match_compares_uri_case_sensitively_and_paths_ignore_case() {
    use crate::app::view_layout::launch_targets_match;
    assert!(!launch_targets_match(
        "https://example.com/Docs",
        "https://example.com/docs"
    ));
    assert!(launch_targets_match(
        "HTTPS://Example.com/Docs",
        "https://example.com/Docs"
    ));
    assert!(launch_targets_match(r"C:\Apps\Tool.exe", r" c:\apps\tool.exe "));
    assert!(!launch_targets_match("https://example.com/Docs", r"C:\Docs"));
}
