use super::{compute_interactive_rects_px, compute_window_region_rects_px, AppState};
use crate::core::config::AppConfig;
use crate::core::i18n::UiLang;
use crate::core::layout::PanelSide;
use crate::core::model::{AppEntry, AppKind, LauncherSnapshot};

fn point_in_any(rects: &[(i32, i32, i32, i32)], x: i32, y: i32) -> bool {
    rects.iter().any(|&(l, t, r, b)| x >= l && x < r && y >= t && y < b)
}

fn scrollable_snapshot(count: usize) -> LauncherSnapshot {
    LauncherSnapshot {
        favorites: (0..count)
            .map(|i| AppEntry {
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
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn rail_bubble_is_region_only_while_visible_and_reclaimed_after_fade() {
    let mut app = AppState::new(AppConfig::default(), 360.0, 1080.0, UiLang::ZhCn);
    app.config.appearance.rail_scrub_bubble = true;
    app.on_show();
    app.active_slot = 23;
    app.rebuild_layout();
    let baseline_interactive =
        compute_interactive_rects_px(&app, 96.0, 360, 1080, (0, 0, 360, 1032));
    app.glass_style.reduce_motion = true;
    app.wave.is_scrubbing = true;
    app.tick(0.016);

    let bubble = app.rail_bubble_rect().expect("可见滑选气泡矩形");
    let cx = (bubble.x + bubble.w * 0.5) as i32;
    let cy = (bubble.y + bubble.h * 0.5) as i32;
    assert_eq!(app.rail_bubble.label(), "W");
    let interactive = compute_interactive_rects_px(&app, 96.0, 360, 1080, (0, 0, 360, 1032));
    let region = compute_window_region_rects_px(
        &app,
        &interactive,
        96.0,
        360,
        1080,
        (0, 0, 360, 1032),
    );
    // 气泡浮于已有列表/字母轨之上，但不得为命中区新增任何矩形
    assert_eq!(interactive, baseline_interactive);
    assert!(point_in_any(&region, cx, cy));
    assert!(region.len() > interactive.len());

    // 离开字母轨后经淡出收敛，窗口区域立即回收到纯交互区
    app.glass_style.reduce_motion = false;
    app.wave.on_leave_rail();
    assert!(app.tick(0.07));
    assert!(app.rail_bubble_alpha() > 0.0);
    assert!(!app.tick(0.08));
    assert!(app.rail_bubble_rect().is_none());
    let region_after = compute_window_region_rects_px(
        &app,
        &interactive,
        96.0,
        360,
        1080,
        (0, 0, 360, 1032),
    );
    assert_eq!(region_after, interactive);
}

#[test]
fn list_scroll_cue_is_region_only_while_visible_and_reclaimed_when_hidden() {
    let mut app = AppState::new(AppConfig::default(), 360.0, 1080.0, UiLang::ZhCn);
    app.side = PanelSide::Right;
    app.glass_style.reduce_motion = true;
    app.on_snapshot(scrollable_snapshot(30));
    app.on_show();
    assert!(app.layout.max_scroll > 0.5);
    assert!(app.on_wheel(-2.0));
    let cue = app.list_scroll_cue_rect().expect("滚动指示条矩形");
    let cx = (cue.x + cue.w * 0.5) as i32;
    let cy = (cue.y + cue.h * 0.5) as i32;
    assert!((cue.w - 2.5).abs() < 1e-4);
    assert!(app.list_scroll_cue_alpha() > 0.99);

    let interactive = compute_interactive_rects_px(&app, 96.0, 360, 1080, (0, 0, 360, 1032));
    let region = compute_window_region_rects_px(
        &app,
        &interactive,
        96.0,
        360,
        1080,
        (0, 0, 360, 1032),
    );
    assert!(!point_in_any(&interactive, cx, cy));
    assert!(point_in_any(&region, cx, cy));
    assert!(region.len() > interactive.len());

    app.cancel_list_scroll_cue();
    assert!(app.list_scroll_cue_rect().is_none());
    let region_after = compute_window_region_rects_px(
        &app,
        &interactive,
        96.0,
        360,
        1080,
        (0, 0, 360, 1032),
    );
    assert!(!point_in_any(&region_after, cx, cy));
    assert_eq!(region_after, interactive);
}
