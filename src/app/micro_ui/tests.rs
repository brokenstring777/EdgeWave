use super::*;
use crate::core::config::AppConfig;
use crate::core::i18n::UiLang;
use crate::core::layout::PanelSide;
use crate::core::micro_ui::ListScrollCuePhase;
use crate::core::model::{
    AppEntry, AppKind, FolderItem, FolderKind, FolderSort, FolderSpec, LauncherSnapshot,
};

fn app_entry(i: usize) -> AppEntry {
    AppEntry {
        id: format!("app-{i:02}"),
        name: format!("Alpha {i:02}"),
        target: format!(r"C:\Apps\Alpha{i:02}.exe"),
        kind: AppKind::Exe,
        letter: "A".to_string(),
        pinyin_initials: "a".to_string(),
        pinyin_full: "alpha".to_string(),
        aliases: Vec::new(),
        icon_path: None,
        is_favorite: true,
        is_custom: false,
    }
}

fn scrollable_snapshot(count: usize) -> LauncherSnapshot {
    LauncherSnapshot {
        favorites: (0..count).map(app_entry).collect(),
        ..Default::default()
    }
}

fn make_app(width: f32, height: f32, count: usize) -> AppState {
    let mut app = AppState::new(AppConfig::default(), width, height, UiLang::ZhCn);
    app.on_snapshot(scrollable_snapshot(count));
    app.on_show();
    app
}

fn settle(app: &mut AppState) {
    for _ in 0..60 {
        app.tick(0.05);
    }
}

#[test]
fn rail_bubble_shows_while_scrubbing_and_fades_to_silent_rest() {
    let mut app = make_app(360.0, 800.0, 0);
    app.config.appearance.rail_scrub_bubble = true;
    settle(&mut app);
    assert!(!app.tick(0.016));
    assert!(app.rail_bubble_rect().is_none());

    app.active_slot = 23;
    app.rebuild_layout();
    app.wave.is_scrubbing = true;
    assert!(app.tick(0.05));
    assert!((app.rail_bubble_alpha() - 0.5).abs() < 1e-4);
    assert!(!app.tick(0.06));
    assert!((app.rail_bubble_alpha() - 1.0).abs() < 1e-4);
    let rect = app.rail_bubble_rect().expect("scrubbing bubble");
    assert_eq!(app.rail_bubble.label(), "W");
    assert!((rect.w - 32.0).abs() < 1e-4);
    assert!(!app.tick(0.016));

    app.wave.on_leave_rail();
    assert!(app.tick(0.07));
    assert!((app.rail_bubble_alpha() - 0.5).abs() < 1e-4);
    assert!(!app.tick(0.08));
    assert!(app.rail_bubble_alpha() <= f32::EPSILON);
    assert!(app.rail_bubble_rect().is_none());
    assert!(!app.tick(0.25));

    app.wave.is_scrubbing = true;
    app.tick(0.05);
    app.on_hide();
    assert!(app.rail_bubble_alpha() <= f32::EPSILON);
    assert!(app.rail_bubble_rect().is_none());
}

#[test]
fn rail_bubble_disabled_never_activates_or_returns_rect() {
    let mut app = make_app(360.0, 800.0, 0);
    assert!(!app.config.appearance.rail_scrub_bubble);
    settle(&mut app);
    app.active_slot = 23;
    app.rebuild_layout();
    app.wave.is_scrubbing = true;
    assert!(!app.tick(0.05));
    assert!(app.rail_bubble_alpha() <= f32::EPSILON);
    assert!(app.rail_bubble_rect().is_none());
    assert!(!app.take_rail_bubble_render_pending());
}

#[test]
fn scroll_cue_fade_in_hold_fade_out_renews_on_wheel_and_stops_animating() {
    let mut app = make_app(360.0, 800.0, 30);
    assert!(app.layout.max_scroll > 0.5);
    settle(&mut app);
    assert!(!app.tick(0.016));

    assert!(app.on_wheel(-1.0));
    assert_eq!(app.list_scroll_cue.phase(), ListScrollCuePhase::FadeIn);
    assert!(!app.take_list_scroll_cue_arm_request());
    assert!(app.tick(0.05));
    assert!(app.list_scroll_cue_alpha() > 0.5);
    assert!(app.tick(0.05));
    assert!(app.take_list_scroll_cue_arm_request());
    assert_eq!(app.list_scroll_cue.phase(), ListScrollCuePhase::Holding);
    assert!((app.list_scroll_cue_alpha() - 1.0).abs() < 1e-4);
    settle(&mut app);
    let _ = app.take_list_scroll_cue_arm_request();
    // 平滑滚动收敛后的 Holding 期主循环返回 false，仅依赖一次性定时器唤醒淡出
    assert!(!app.tick(0.016));
    assert!(!app.tick(0.5));

    let before = app.scroll_offset;
    assert!(app.on_wheel(-1.0));
    assert!(app.take_list_scroll_cue_arm_request());
    settle(&mut app);
    assert!(app.scroll_offset > before);
    assert!(!app.tick(0.25));
    assert!(app.begin_list_scroll_cue_fade_out());
    assert!(app.tick(0.125));
    assert!(app.list_scroll_cue_alpha() < 0.5);
    assert!(!app.tick(0.125));
    assert_eq!(app.list_scroll_cue.phase(), ListScrollCuePhase::Hidden);
    assert!(app.list_scroll_cue_alpha() <= f32::EPSILON);
    assert!(app.list_scroll_cue_rect().is_none());
    assert!(app.take_list_scroll_cue_cancel_request());
}

#[test]
fn scroll_cue_reduce_motion_goes_straight_to_holding_and_disappears_on_expiry() {
    let mut app = make_app(360.0, 800.0, 30);
    settle(&mut app);
    app.glass_style.reduce_motion = true;
    assert!(app.on_wheel(-1.0));
    assert_eq!(app.list_scroll_cue.phase(), ListScrollCuePhase::Holding);
    assert!((app.list_scroll_cue_alpha() - 1.0).abs() < 1e-4);
    assert!(app.take_list_scroll_cue_arm_request());
    assert!(!app.tick(0.016));
    assert!(app.list_scroll_cue_rect().is_some());
    assert!(!app.begin_list_scroll_cue_fade_out());
    assert!(app.list_scroll_cue.is_hidden());
    assert!(app.list_scroll_cue_rect().is_none());
}

#[test]
fn keyboard_and_search_selection_scrolling_trigger_the_cue() {
    let mut app = make_app(360.0, 800.0, 30);
    settle(&mut app);
    assert!(app.on_keyboard_move_vertical(-1));
    assert!(app.list_scroll.target() > 0.5);
    assert_eq!(app.list_scroll_cue.phase(), ListScrollCuePhase::FadeIn);
    assert!(app.tick(0.05));
    assert!(app.scroll_offset > 0.5);
    assert!(app.list_scroll_cue_alpha() > 0.5);

    let mut search_app = make_app(360.0, 800.0, 30);
    settle(&mut search_app);
    search_app.enter_search_mode();
    assert!(search_app.on_search_char('a'));
    assert_eq!(search_app.list_scroll_cue.phase(), ListScrollCuePhase::Hidden);
    assert!(search_app.on_keyboard_home_end(true));
    assert!(search_app.list_scroll.target() > 0.5);
    assert_eq!(search_app.list_scroll_cue.phase(), ListScrollCuePhase::FadeIn);
    assert!(search_app.tick(0.05));
    assert!(search_app.scroll_offset > 0.5);
    assert!(search_app.list_scroll_cue_alpha() > 0.5);
}

#[test]
fn wheel_over_popover_never_triggers_main_list_scroll_cue() {
    let mut app = AppState::new(AppConfig::default(), 620.0, 800.0, UiLang::ZhCn);
    let mut snap = scrollable_snapshot(30);
    snap.folders = vec![FolderSpec {
        id: "dir1".to_string(),
        name: "Docs".to_string(),
        kind: FolderKind::Directory,
        path: Some(r"C:\Docs".to_string()),
        app_names: Vec::new(),
        max_items: 15,
        sort_by: FolderSort::Name,
    }];
    app.on_snapshot(snap);
    app.on_show();
    app.glass_style.reduce_motion = true;
    assert!(app.layout.max_scroll > 0.5);
    let _ = app.open_folder("dir1");
    let req_id = app.popover_request_id();
    let items: Vec<FolderItem> = (0..30)
        .map(|i| FolderItem {
            name: format!("file_{i:02}.txt"),
            path: format!(r"C:\Docs\file_{i:02}.txt"),
            is_dir: false,
            file_size: 0,
            modified_ts: 1000 - i as i64,
            icon_path: None,
        })
        .collect();
    assert!(app.on_folder_items_ready("dir1", req_id, items, None));
    let pop_rect = app.layout.popover.as_ref().expect("popover").panel_rect;
    assert!(app.layout.popover.as_ref().unwrap().max_scroll > 0.0);
    assert!(app.layout.max_scroll > 0.5);

    app.cursor_dip = Some((pop_rect.x + 20.0, pop_rect.y + 60.0));
    assert!(app.on_wheel(-2.0));
    assert!(app.popover_scroll_offset > 0.0);
    assert_eq!(app.scroll_offset, 0.0);
    assert!(app.list_scroll_cue.is_hidden());
    assert!(app.list_scroll_cue_rect().is_none());
    assert!(!app.take_list_scroll_cue_arm_request());
}

#[test]
fn switching_to_short_group_or_search_or_hiding_cancels_pending_cue() {
    let mut app = AppState::new(AppConfig::default(), 360.0, 800.0, UiLang::ZhCn);
    let mut snap = scrollable_snapshot(30);
    let mut single = app_entry(99);
    single.id = "only-w".to_string();
    single.name = "Writer".to_string();
    snap.groups.insert("W".to_string(), vec![single]);
    app.on_snapshot(snap);
    app.on_show();
    app.glass_style.reduce_motion = true;
    assert!(app.on_wheel(-1.0));
    assert!(app.take_list_scroll_cue_arm_request());
    assert!((app.list_scroll_cue_alpha() - 1.0).abs() < 1e-4);

    assert!(app.step_active_rail_slot(1));
    assert_eq!(app.active_slot, 23);
    assert!(app.layout.max_scroll <= 0.5);
    assert!(app.list_scroll_cue.is_hidden());
    assert!(app.list_scroll_cue_rect().is_none());
    assert!(app.take_list_scroll_cue_cancel_request());

    assert!(app.step_active_rail_slot(-1));
    assert_eq!(app.active_slot, 0);
    assert!(app.on_wheel(-1.0));
    assert!(app.take_list_scroll_cue_arm_request());
    app.enter_search_mode();
    assert!(app.list_scroll_cue.is_hidden());
    assert!(app.list_scroll_cue_rect().is_none());
    assert!(app.take_list_scroll_cue_cancel_request());

    app.exit_top_bar_mode();
    assert!(app.on_wheel(-1.0));
    assert!(app.take_list_scroll_cue_arm_request());
    app.enter_ambient("12:00".to_string(), "12月23日".to_string());
    assert!(app.list_scroll_cue.is_hidden());
    assert!(app.list_scroll_cue_rect().is_none());
    assert!(app.take_list_scroll_cue_cancel_request());

    let mut right = AppState::new(AppConfig::default(), 360.0, 800.0, UiLang::ZhCn);
    right.side = PanelSide::Right;
    right.on_snapshot(scrollable_snapshot(30));
    right.on_show();
    right.glass_style.reduce_motion = true;
    assert!(right.on_wheel(-1.0));
    assert!(right.list_scroll_cue_rect().is_some());
    right.on_hide();
    assert!(right.list_scroll_cue_rect().is_none());
}
