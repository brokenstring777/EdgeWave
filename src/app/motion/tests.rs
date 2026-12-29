use super::*;
use crate::app::ClickOutcome;
use crate::core::config::AppConfig;
use crate::core::i18n::UiLang;
use crate::core::model::{
    AppEntry, AppKind, FolderItem, FolderKind, FolderSort, FolderSpec, LauncherSnapshot,
};

fn make_entry(i: usize) -> AppEntry {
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

fn make_motion_app(width: f32, height: f32, fav_count: usize) -> AppState {
    let mut app = AppState::new(AppConfig::default(), width, height, UiLang::ZhCn);
    let mut snap = LauncherSnapshot {
        favorites: (0..fav_count).map(make_entry).collect(),
        folders: vec![FolderSpec {
            id: "dir1".to_string(),
            name: "Docs".to_string(),
            kind: FolderKind::Directory,
            path: Some(r"C:\Docs".to_string()),
            app_names: Vec::new(),
            max_items: 30,
            sort_by: FolderSort::Name,
        }],
        ..LauncherSnapshot::default()
    };
    let mut w_app = make_entry(99);
    w_app.id = "w-only".to_string();
    w_app.name = "Writer".to_string();
    w_app.letter = "W".to_string();
    snap.groups.insert("W".to_string(), vec![w_app]);
    app.on_snapshot(snap);
    app.on_show();
    for _ in 0..60 {
        app.tick(0.05);
    }
    let _ = app.take_motion_render_pending();
    let _ = app.take_popover_geometry_sync_request();
    app
}

fn sample_folder_items(count: usize) -> Vec<FolderItem> {
    (0..count)
        .map(|i| FolderItem {
            name: format!("file_{i:02}.txt"),
            path: format!(r"C:\Docs\file_{i:02}.txt"),
            is_dir: false,
            file_size: 0,
            modified_ts: 1000 - i as i64,
            icon_path: None,
        })
        .collect()
}

#[test]
fn main_list_smooth_wheel_converges_and_stops_frame_loop() {
    let mut app = make_motion_app(360.0, 640.0, 28);
    assert!(app.layout.max_scroll > 100.0);
    assert!(!app.tick(0.008));

    assert!(app.on_wheel(-1.0));
    assert!(app.on_wheel(-1.0));
    assert!((app.list_scroll.target() - 84.0).abs() < 1e-4);
    assert_eq!(app.scroll_offset, 0.0);

    let mut prev = app.scroll_offset;
    let mut frames = 0usize;
    while app.list_scroll.is_moving() {
        let _ = app.tick(0.008);
        frames += 1;
        assert!(app.scroll_offset >= prev);
        prev = app.scroll_offset;
        assert!(frames < 120, "8ms loop must settle smoothly within finite frames");
    }
    assert!(frames > 5);
    assert!((app.scroll_offset - 84.0).abs() < 1e-4);
    assert!(app.take_motion_render_pending());
    // 滚动收口且微交互稳态后可完全停帧
    for _ in 0..10 {
        let _ = app.tick(0.05);
    }
    let _ = app.take_motion_render_pending();
    assert!(!app.tick(0.008));
    assert!(!app.take_motion_render_pending());

    // reduce_motion 下滚轮立即直达，零动画帧
    app.glass_style.reduce_motion = true;
    assert!(app.on_wheel(-1.0));
    assert!((app.scroll_offset - 126.0).abs() < 1e-4);
    assert!(!app.list_scroll.is_moving());
    assert!(!app.tick(0.008));
}

#[test]
fn popover_open_close_syncs_geometry_and_blocks_closing_interaction() {
    let mut app = make_motion_app(620.0, 720.0, 8);
    let _ = app.open_folder("dir1");
    let req_id = app.popover_request_id();
    assert!(app.on_folder_items_ready("dir1", req_id, sample_folder_items(24), None));
    assert!(app.popover_anim.is_animating() && !app.popover_anim.is_closing());

    // 进场动画收敛到 Open
    let mut open_frames = 0usize;
    while app.popover_anim.is_animating() {
        let _ = app.tick(0.016);
        open_frames += 1;
        assert!(open_frames < 30);
    }
    assert_eq!(app.popover_anim.alpha(), 1.0);
    assert!(app.take_motion_render_pending());
    assert!(!app.tick(0.016));

    // 先把光标停在弹出层内文件行上，然后发起关闭动画
    let pop = app.layout.popover.as_ref().expect("popover layout").clone();
    let row0 = pop.rows[0].rect;
    let rx = row0.x + 20.0;
    let ry = row0.y + 12.0;
    app.cursor_dip = Some((rx, ry));
    app.hover = HitTarget::PopoverFileRow(0);

    assert!(app.begin_close_folder());
    assert!(app.popover_anim.is_closing());
    assert_eq!(app.open_folder_id.as_deref(), Some("dir1"));
    assert_eq!(app.hover, HitTarget::None);

    // 退场期间禁止把正在淡出的弹出层当作点击或滚轮目标
    assert!(!app.on_pointer_down(rx, ry));
    assert!(matches!(app.on_left_click(rx, ry), ClickOutcome::None));
    assert!(!app.on_wheel(-2.0));
    assert_eq!(app.popover_scroll.target(), 0.0);

    // 退场动画完成后自动 close_folder 并请求窗口缩回
    let mut close_frames = 0usize;
    while app.open_folder_id.is_some() {
        let _ = app.tick(0.016);
        close_frames += 1;
        assert!(close_frames < 20);
    }
    assert!(app.take_popover_geometry_sync_request());
    assert!(!app.popover_anim.is_visible());
    assert!(!app.tick(0.016));
}

#[test]
fn popover_close_interrupted_by_same_folder_rebounds_without_clearing_items() {
    let mut app = make_motion_app(620.0, 720.0, 6);
    let _ = app.open_folder("dir1");
    let req_id = app.popover_request_id();
    assert!(app.on_folder_items_ready("dir1", req_id, sample_folder_items(10), None));
    for _ in 0..12 {
        let _ = app.tick(0.02);
    }
    assert_eq!(app.popover_anim.alpha(), 1.0);

    assert!(app.begin_close_folder());
    let _ = app.tick(0.05); // 关闭过半
    assert!(app.popover_anim.is_closing());
    let alpha_mid = app.popover_anim.alpha();
    assert!(alpha_mid > 0.2 && alpha_mid < 0.95);

    // 同文件夹重新打开：无缝回弹，不闪回 Loading，不跳变透明度
    let _ = app.open_folder("dir1");
    assert!(!app.popover_anim.is_closing());
    assert!(app.popover_anim.is_animating());
    assert!((app.popover_anim.alpha() - alpha_mid).abs() < 1e-5);
    assert!(!app.popover_loading);
    assert_eq!(app.popover_items.len(), 10);

    for _ in 0..12 {
        let _ = app.tick(0.02);
    }
    assert_eq!(app.popover_anim.alpha(), 1.0);
    assert!(!app.take_popover_geometry_sync_request());
    assert_eq!(app.open_folder_id.as_deref(), Some("dir1"));
}

#[test]
fn popover_begin_close_under_reduce_motion_closes_immediately() {
    let mut app = make_motion_app(620.0, 720.0, 6);
    app.glass_style.reduce_motion = true;
    let _ = app.open_folder("dir1");
    assert_eq!(app.popover_anim.alpha(), 1.0);
    assert!(!app.popover_anim.is_animating());

    assert!(app.begin_close_folder());
    assert!(app.open_folder_id.is_none());
    assert!(!app.popover_anim.is_visible());
    assert!(!app.tick(0.016));
}

#[test]
fn keyboard_navigation_accumulates_target_and_rail_switch_snaps_scroll() {
    let mut app = make_motion_app(360.0, 560.0, 26);
    assert!(app.layout.max_scroll > 100.0);

    // 连续按向下键超过视口底部，目标递增不因 current 滞后而抖动
    for _ in 0..18 {
        assert!(app.on_keyboard_move_vertical(1));
    }
    let first_target = app.list_scroll.target();
    assert!(first_target > 0.0);
    assert!(app.on_keyboard_move_vertical(1));
    assert!(app.list_scroll.target() >= first_target);

    for _ in 0..60 {
        let _ = app.tick(0.016);
    }
    assert!((app.scroll_offset - app.list_scroll.target()).abs() < 1e-4);

    // 切换字母槽位瞬切：立即归零平滑滚动目标与当前值
    assert!(app.step_active_rail_slot(1));
    assert_eq!(app.scroll_offset, 0.0);
    assert_eq!(app.list_scroll.target(), 0.0);
}

#[test]
fn compact_density_aligns_wheel_steps_and_keyboard_search_scroll_visibility() {
    use crate::core::config::ListDensity;

    let mut cfg = AppConfig::default();
    cfg.set_list_density(ListDensity::Compact);
    let mut app = AppState::new(cfg, 620.0, 560.0, UiLang::ZhCn);
    let entries: Vec<AppEntry> = (0..26).map(make_entry).collect();
    let mut snap = LauncherSnapshot {
        favorites: entries.clone(),
        folders: vec![FolderSpec {
            id: "dir1".to_string(),
            name: "Docs".to_string(),
            kind: FolderKind::Directory,
            path: Some(r"C:\Docs".to_string()),
            app_names: Vec::new(),
            max_items: 30,
            sort_by: FolderSort::Name,
        }],
        ..LauncherSnapshot::default()
    };
    snap.groups.insert("A".to_string(), entries);
    app.on_snapshot(snap);
    app.on_show();
    for _ in 0..60 {
        app.tick(0.05);
    }

    assert_eq!(app.layout.row_height_dip, 36.0);
    assert_eq!(app.layout.icon_size_dip, 22.0);
    assert!(app.layout.max_scroll > 100.0);

    // 1. Compact 主列表滚轮步进精确为 36.0 DIP / 格
    assert!(app.on_wheel(-1.0));
    assert!((app.list_scroll.target() - 36.0).abs() < 1e-4);
    assert!(app.on_wheel(-1.0));
    assert!((app.list_scroll.target() - 72.0).abs() < 1e-4);

    // 2. Compact 弹出层滚轮步进精确为 30.0 DIP / 格，键盘选行滚入可视区按 30.0 DIP 对齐
    let _ = app.open_folder("dir1");
    let req_id = app.popover_request_id();
    assert!(app.on_folder_items_ready("dir1", req_id, sample_folder_items(24), None));
    for _ in 0..20 {
        app.tick(0.02);
    }
    let pop = app.layout.popover.as_ref().expect("compact popover").clone();
    assert_eq!(pop.row_height_dip, 30.0);
    assert_eq!(pop.icon_size_dip, 18.0);
    assert!(pop.max_scroll > 0.0);

    app.cursor_dip = Some((pop.panel_rect.x + 24.0, pop.panel_rect.y + 60.0));
    assert!(app.on_wheel(-1.0));
    assert!((app.popover_scroll.target() - 30.0).abs() < 1e-4);

    app.snap_popover_scroll(0.0);
    app.rebuild_layout();
    app.keyboard_focus = Some(HitTarget::PopoverFileRow(0));
    for _ in 0..16 {
        assert!(app.on_keyboard_move_vertical(1));
    }
    let pop_after = app.layout.popover.as_ref().expect("popover after kb");
    let pop_viewport_h = (pop_after.list_clip_rect.h - 4.0).max(30.0);
    let expected_pop_target = ((17.0 * 30.0) - pop_viewport_h).clamp(0.0, pop_after.max_scroll);
    assert!(expected_pop_target > 0.0);
    assert!((app.popover_scroll.target() - expected_pop_target).abs() < 0.05);

    // 3. Compact 主列表键盘移动：ensure_list_row_visible 按 36.0 DIP 精确滚动
    assert!(app.close_folder());
    app.snap_main_scroll(0.0);
    app.rebuild_layout();
    app.keyboard_focus = None;
    for _ in 0..16 {
        assert!(app.on_keyboard_move_vertical(1));
    }
    // 第 16 次向下移动落到第 15 行（0-indexed），item_bot = 16 * 36.0
    let main_safe_h = (app.layout.list_clip_rect.h - 8.0).max(36.0);
    let expected_main_target = ((16.0 * 36.0) - main_safe_h).clamp(0.0, app.layout.max_scroll);
    assert!(expected_main_target > 0.0);
    assert!((app.list_scroll.target() - expected_main_target).abs() < 0.05);

    // 4. Compact 搜索态选行：ensure_search_selection_visible 按 36.0 DIP 精确滚动
    app.enter_search_mode();
    assert!(app.search_results.len() >= 20);
    for _ in 0..15 {
        assert!(app.on_search_move_selection(1));
    }
    assert_eq!(app.search_selected, 15);
    let search_safe_h = (app.layout.list_clip_rect.h - 8.0).max(36.0);
    let expected_search_target = ((16.0 * 36.0) - search_safe_h).clamp(0.0, app.layout.max_scroll);
    assert!(expected_search_target > 0.0);
    assert!((app.list_scroll.target() - expected_search_target).abs() < 0.05);
}

#[test]
fn drag_autoscroll_velocity_handles_zones_deadband_and_bounds() {
    let top = 100.0;
    let bottom = 500.0;
    assert_eq!(drag_autoscroll_velocity_dip_per_sec(105.0, top, bottom, 50.0, 0.0), 0.0);
    assert!(drag_autoscroll_velocity_dip_per_sec(105.0, top, bottom, 50.0, 200.0) < 0.0);
    assert_eq!(drag_autoscroll_velocity_dip_per_sec(105.0, top, bottom, 0.0, 200.0), 0.0);
    assert_eq!(drag_autoscroll_velocity_dip_per_sec(300.0, top, bottom, 50.0, 200.0), 0.0);
    assert!(drag_autoscroll_velocity_dip_per_sec(495.0, top, bottom, 50.0, 200.0) > 0.0);
    assert_eq!(drag_autoscroll_velocity_dip_per_sec(495.0, top, bottom, 200.0, 200.0), 0.0);
    assert_eq!(drag_autoscroll_velocity_dip_per_sec(100.0, 100.0, 106.0, 50.0, 200.0), 0.0);
    assert!((drag_autoscroll_velocity_dip_per_sec(top, top, bottom, 50.0, 200.0) + DRAG_AUTOSCROLL_MAX_SPEED).abs() < 1e-3);
    assert!((drag_autoscroll_velocity_dip_per_sec(bottom, top, bottom, 50.0, 200.0) - DRAG_AUTOSCROLL_MAX_SPEED).abs() < 1e-3);
}

#[test]
fn long_list_drag_at_edge_autoscrolls_and_clamps_indicator_inside_clip() {
    let mut app = make_motion_app(360.0, 520.0, 30);
    assert!(app.layout.max_scroll > 100.0);
    let r0 = app.layout.rows[0].rect;
    let clip = app.layout.list_clip_rect;
    assert!(app.on_pointer_down(r0.x + 16.0, r0.y + 12.0));
    let _ = app.on_pointer_move(r0.x + 16.0, clip.y + clip.h + 40.0, 100);
    assert!(app.drag.is_active());
    let ind0 = app.drag.active().unwrap().indicator_y_dip;
    assert!(ind0 >= clip.y + 3.0 && ind0 <= clip.y + clip.h - 3.0);

    let scroll_before = app.scroll_offset;
    assert!(app.tick_smooth_motion(0.05));
    assert!(app.scroll_offset > scroll_before);
    assert!(app.take_motion_render_pending());
    let ind1 = app.drag.active().unwrap().indicator_y_dip;
    assert!(ind1 >= clip.y + 3.0 && ind1 <= clip.y + clip.h - 3.0);
}
