use super::*;
use std::time::{Duration, Instant};

#[test]
fn is_non_app_ex_style_filters_tool_noactivate_and_transparent() {
    assert!(!is_non_app_ex_style(0));
    assert!(!is_non_app_ex_style(WS_EX_APPWINDOW.0));
    // topbar.exe 实查样式：TOOLWINDOW | NOACTIVATE | LAYERED | TOPMOST
    assert!(is_non_app_ex_style(0x0808_0098));
    assert!(is_non_app_ex_style(WS_EX_TOOLWINDOW.0));
    assert!(!is_non_app_ex_style(WS_EX_TOOLWINDOW.0 | WS_EX_APPWINDOW.0));
    assert!(is_non_app_ex_style(WS_EX_NOACTIVATE.0));
    assert!(is_non_app_ex_style(WS_EX_TRANSPARENT.0));
    assert!(is_non_app_ex_style(
        WS_EX_TOOLWINDOW.0 | WS_EX_APPWINDOW.0 | WS_EX_NOACTIVATE.0
    ));
}

#[test]
fn is_thin_edge_bar_rect_catches_bars_and_keeps_fullscreen_games() {
    let mon = (0, 0, 2560, 1600);
    // 2560x96 顶栏（可见顶边 & 隐藏底边）
    assert!(is_thin_edge_bar_rect((0, 0, 2560, 96), mon, false));
    assert!(is_thin_edge_bar_rect((0, 1600, 2560, 1696), mon, false));
    // 侧边 Dock（左右）
    assert!(is_thin_edge_bar_rect((0, 200, 72, 1400), mon, false));
    assert!(is_thin_edge_bar_rect((2488, 100, 2560, 1500), mon, false));
    // 带 WS_CAPTION 不误判
    assert!(!is_thin_edge_bar_rect((0, 0, 2560, 96), mon, true));
    // 2560x1600 无边框全屏游戏绝不误判
    assert!(!is_thin_edge_bar_rect((0, 0, 2560, 1600), mon, false));
    // 居中细长条不贴边，或宽度不足显示器一半
    assert!(!is_thin_edge_bar_rect((0, 400, 2560, 496), mon, false));
    assert!(!is_thin_edge_bar_rect((0, 0, 1000, 96), mon, false));
}

#[test]
fn rects_intersect_handles_overlap_touch_and_disjoint() {
    let panel = (1560, 0, 1920, 1080);
    assert!(rects_intersect((0, 0, 1600, 900), panel));
    assert!(!rects_intersect((0, 0, 1560, 900), panel));
    assert!(!rects_intersect((0, 0, 1200, 900), panel));
    assert!(!rects_intersect((1560, 1080, 1920, 1120), panel));
    assert!(rects_intersect((1560, 1079, 1920, 1120), panel));
}

#[test]
fn backdrop_scene_tracker_debounces_resets_baseline_and_fires_once() {
    let t0 = Instant::now();
    let delay = Duration::from_millis(320);
    let rect_base = (1560, 0, 1920, 1080);
    let rect_wide = (1300, 0, 1920, 1080);
    let mut tracker = BackdropSceneTracker::new();

    // 初始基线不触发
    assert!(!tracker.observe(t0, rect_base, 100, delay));
    assert!(!tracker.observe(t0 + Duration::from_millis(50), rect_base, 100, delay));

    // 指纹变化后 settle_delay 前不触发
    let t1 = t0 + Duration::from_millis(100);
    assert!(!tracker.observe(t1, rect_base, 200, delay));
    assert!(!tracker.observe(t1 + Duration::from_millis(200), rect_base, 200, delay));

    // 连续变化重置防抖
    let t2 = t1 + Duration::from_millis(250);
    assert!(!tracker.observe(t2, rect_base, 300, delay));
    assert!(!tracker.observe(t2 + Duration::from_millis(319), rect_base, 300, delay));

    // 到期触发一次，随后不重复触发
    assert!(tracker.observe(t2 + Duration::from_millis(320), rect_base, 300, delay));
    assert!(!tracker.observe(t2 + Duration::from_millis(500), rect_base, 300, delay));

    // rect_px 变化（如 360↔620 扩宽）重设基线不误触发
    assert!(!tracker.observe(t2 + Duration::from_millis(600), rect_wide, 999, delay));
    assert!(!tracker.observe(t2 + Duration::from_millis(1000), rect_wide, 999, delay));

    // reset() 清空状态后再次观察视为新基线
    let t3 = t2 + Duration::from_millis(1100);
    assert!(!tracker.observe(t3, rect_wide, 1000, delay));
    tracker.reset();
    assert!(!tracker.observe(t3 + Duration::from_millis(400), rect_wide, 1000, delay));
    assert!(!tracker.observe(t3 + Duration::from_millis(800), rect_wide, 1000, delay));
}

fn primary_and_secondary() -> (per_monitor::RectPx, per_monitor::RectPx) {
    (
        per_monitor::RectPx::from_tuple((0, 0, 1920, 1080)),
        per_monitor::RectPx::from_tuple((-1920, 0, 0, 1080)),
    )
}

#[test]
fn per_monitor_secondary_fullscreen_does_not_block_primary() {
    let (primary, secondary) = primary_and_secondary();
    let fg = per_monitor::ForegroundSnapshot {
        win_rc: secondary,
        mon_rc: Some(secondary),
        has_caption: false,
        is_non_app: false,
        blacklisted: false,
    };

    assert_eq!(
        per_monitor::evaluate_foreground_decision(true, Some(&fg), secondary),
        Some(true)
    );
    let primary_fg_decision = per_monitor::evaluate_foreground_decision(true, Some(&fg), primary);
    assert_eq!(primary_fg_decision, None);
    let primary_candidates = [per_monitor::MonitorWindowCandidate {
        win_rc: per_monitor::RectPx::from_tuple((100, 100, 1200, 800)),
        has_caption: true,
        blacklisted: false,
    }];
    assert!(!per_monitor::evaluate_z_order_candidates(
        &primary_candidates,
        primary
    ));
}

#[test]
fn per_monitor_unfocused_borderless_game_blocks_its_monitor() {
    let (primary, secondary) = primary_and_secondary();
    let fg_secondary = per_monitor::ForegroundSnapshot {
        win_rc: per_monitor::RectPx::from_tuple((-1800, 100, -400, 900)),
        mon_rc: Some(secondary),
        has_caption: true,
        is_non_app: false,
        blacklisted: false,
    };

    assert_eq!(
        per_monitor::evaluate_foreground_decision(false, Some(&fg_secondary), primary),
        None
    );
    let primary_candidates = [per_monitor::MonitorWindowCandidate {
        win_rc: per_monitor::RectPx::from_tuple((2, 2, 1918, 1078)),
        has_caption: false,
        blacklisted: false,
    }];
    assert!(per_monitor::covers_monitor(
        primary_candidates[0].win_rc,
        primary
    ));
    assert!(!per_monitor::covers_monitor(
        per_monitor::RectPx::from_tuple((3, 0, 1920, 1080)),
        primary
    ));
    assert!(per_monitor::evaluate_z_order_candidates(
        &primary_candidates,
        primary
    ));
}

#[test]
fn per_monitor_small_pip_above_borderless_game_still_blocks() {
    let (primary, secondary) = primary_and_secondary();
    let fg_secondary = per_monitor::ForegroundSnapshot {
        win_rc: per_monitor::RectPx::from_tuple((-1700, 80, -300, 920)),
        mon_rc: Some(secondary),
        has_caption: true,
        is_non_app: false,
        blacklisted: false,
    };
    let pip = per_monitor::MonitorWindowCandidate {
        win_rc: per_monitor::RectPx::from_tuple((1400, 700, 1880, 970)),
        has_caption: true,
        blacklisted: false,
    };
    let game = per_monitor::MonitorWindowCandidate {
        win_rc: primary,
        has_caption: false,
        blacklisted: false,
    };

    assert_eq!(
        per_monitor::evaluate_foreground_decision(false, Some(&fg_secondary), primary),
        None
    );
    assert!(!per_monitor::is_substantial_normal_window(
        pip.win_rc, primary, true
    ));
    assert!(per_monitor::evaluate_z_order_candidates(
        &[pip, game],
        primary
    ));
}

#[test]
fn per_monitor_maximized_or_half_area_normal_window_unblocks_game_below() {
    let (primary, secondary) = primary_and_secondary();
    let fg_secondary = per_monitor::ForegroundSnapshot {
        win_rc: per_monitor::RectPx::from_tuple((-1700, 80, -300, 920)),
        mon_rc: Some(secondary),
        has_caption: true,
        is_non_app: false,
        blacklisted: false,
    };
    let game = per_monitor::MonitorWindowCandidate {
        win_rc: primary,
        has_caption: false,
        blacklisted: false,
    };
    let maximized_normal = per_monitor::MonitorWindowCandidate {
        win_rc: primary,
        has_caption: true,
        blacklisted: false,
    };
    let half_normal = per_monitor::MonitorWindowCandidate {
        win_rc: per_monitor::RectPx::from_tuple((0, 0, 960, 1080)),
        has_caption: true,
        blacklisted: false,
    };
    let below_half_normal = per_monitor::RectPx::from_tuple((0, 0, 959, 1080));

    assert_eq!(
        per_monitor::evaluate_foreground_decision(false, Some(&fg_secondary), primary),
        None
    );
    assert!(per_monitor::is_substantial_normal_window(
        half_normal.win_rc,
        primary,
        true
    ));
    assert!(!per_monitor::is_substantial_normal_window(
        below_half_normal,
        primary,
        true
    ));
    assert!(!per_monitor::evaluate_z_order_candidates(
        &[maximized_normal, game],
        primary
    ));
    assert!(!per_monitor::evaluate_z_order_candidates(
        &[half_normal, game],
        primary
    ));
}

#[test]
fn per_monitor_primary_normal_foreground_allows_even_with_background_game() {
    let (primary, _) = primary_and_secondary();
    let fg_normal = per_monitor::ForegroundSnapshot {
        win_rc: per_monitor::RectPx::from_tuple((120, 80, 1400, 960)),
        mon_rc: Some(primary),
        has_caption: true,
        is_non_app: false,
        blacklisted: false,
    };

    assert_eq!(
        per_monitor::evaluate_foreground_decision(false, Some(&fg_normal), primary),
        Some(false)
    );
}

#[test]
fn per_monitor_blacklist_matches_only_on_same_monitor() {
    let (primary, secondary) = primary_and_secondary();
    let blacklist = vec!["  ".to_string(), "  Game.EXE ".to_string()];

    assert!(per_monitor::matches_blacklist(Some("game.exe"), &blacklist));
    assert!(per_monitor::matches_blacklist(
        Some("  GAME.EXE  "),
        &blacklist
    ));
    assert!(!per_monitor::matches_blacklist(
        Some("editor.exe"),
        &blacklist
    ));
    assert!(!per_monitor::matches_blacklist(None, &blacklist));

    let fg_primary_bl = per_monitor::ForegroundSnapshot {
        win_rc: per_monitor::RectPx::from_tuple((200, 150, 1200, 850)),
        mon_rc: Some(primary),
        has_caption: true,
        is_non_app: false,
        blacklisted: true,
    };
    let fg_secondary_bl = per_monitor::ForegroundSnapshot {
        win_rc: per_monitor::RectPx::from_tuple((-1600, 150, -600, 850)),
        mon_rc: Some(secondary),
        has_caption: true,
        is_non_app: false,
        blacklisted: true,
    };

    assert_eq!(
        per_monitor::evaluate_foreground_decision(false, Some(&fg_primary_bl), primary),
        Some(true)
    );
    assert_eq!(
        per_monitor::evaluate_foreground_decision(false, Some(&fg_secondary_bl), primary),
        None
    );
    assert!(!per_monitor::evaluate_z_order_candidates(&[], primary));
}

#[test]
fn per_monitor_z_order_captioned_blacklisted_fullscreen_blocks_monitor() {
    let (primary, secondary) = primary_and_secondary();
    let fg_secondary = per_monitor::ForegroundSnapshot {
        win_rc: per_monitor::RectPx::from_tuple((-1800, 100, -400, 900)),
        mon_rc: Some(secondary),
        has_caption: true,
        is_non_app: false,
        blacklisted: false,
    };
    let blacklisted_fullscreen = per_monitor::MonitorWindowCandidate {
        win_rc: primary,
        has_caption: true,
        blacklisted: true,
    };

    assert_eq!(
        per_monitor::evaluate_foreground_decision(false, Some(&fg_secondary), primary),
        None
    );
    assert!(per_monitor::evaluate_z_order_candidates(
        &[blacklisted_fullscreen],
        primary
    ));
}

#[test]
fn per_monitor_spanning_borderless_window_blocks_both_monitors() {
    let (primary, secondary) = primary_and_secondary();
    let span = per_monitor::RectPx::from_tuple((-1920, 0, 1920, 1080));
    let fg_span = per_monitor::ForegroundSnapshot {
        win_rc: span,
        mon_rc: Some(primary),
        has_caption: false,
        is_non_app: false,
        blacklisted: false,
    };
    let candidate = per_monitor::MonitorWindowCandidate {
        win_rc: span,
        has_caption: false,
        blacklisted: false,
    };

    assert!(per_monitor::window_belongs_to_monitor(
        span,
        Some(primary),
        primary
    ));
    assert!(per_monitor::window_belongs_to_monitor(
        span,
        Some(primary),
        secondary
    ));
    assert_eq!(
        per_monitor::evaluate_foreground_decision(false, Some(&fg_span), primary),
        Some(true)
    );
    assert_eq!(
        per_monitor::evaluate_foreground_decision(false, Some(&fg_span), secondary),
        Some(true)
    );
    assert!(per_monitor::evaluate_z_order_candidates(
        &[candidate],
        primary
    ));
    assert!(per_monitor::evaluate_z_order_candidates(
        &[candidate],
        secondary
    ));
}

#[test]
fn per_monitor_non_app_foreground_falls_through_to_z_order() {
    let (primary, _) = primary_and_secondary();
    let fg_tiny_helper = per_monitor::ForegroundSnapshot {
        win_rc: per_monitor::RectPx::from_tuple((10, 10, 11, 11)),
        mon_rc: Some(primary),
        has_caption: false,
        is_non_app: true,
        blacklisted: false,
    };
    let game = per_monitor::MonitorWindowCandidate {
        win_rc: primary,
        has_caption: false,
        blacklisted: false,
    };

    assert_eq!(
        per_monitor::evaluate_foreground_decision(false, Some(&fg_tiny_helper), primary),
        None
    );
    assert!(per_monitor::evaluate_z_order_candidates(&[game], primary));
}

#[test]
fn per_monitor_z_order_windowed_blacklisted_app_stays_blocked() {
    let (primary, _) = primary_and_secondary();
    let windowed_bl = per_monitor::MonitorWindowCandidate {
        win_rc: per_monitor::RectPx::from_tuple((200, 150, 1200, 850)),
        has_caption: true,
        blacklisted: true,
    };
    let tiny_bl = per_monitor::MonitorWindowCandidate {
        win_rc: per_monitor::RectPx::from_tuple((200, 150, 500, 350)),
        has_caption: true,
        blacklisted: true,
    };
    assert!(per_monitor::evaluate_z_order_candidates(&[windowed_bl], primary));
    assert!(per_monitor::evaluate_z_order_candidates(&[tiny_bl], primary));
}

#[test]
fn per_monitor_quns_fullscreen_fallback_without_valid_foreground() {
    // 无有效前台 + quns_fullscreen + Z 序未命中普通非全屏窗口 => 兜底拦截
    assert!(per_monitor::resolve_fallback_block(true, false, None));
    // 无有效前台 + quns_fullscreen + Z 序明确命中普通非全屏应用 => 放行
    assert!(!per_monitor::resolve_fallback_block(true, false, Some(false)));
    // 有他屏前台窗口时，不把 quns_fullscreen 误算到空的目标屏
    assert!(!per_monitor::resolve_fallback_block(true, true, None));
    // 非 quns_fullscreen 且 Z 序未命中 => 放行
    assert!(!per_monitor::resolve_fallback_block(false, false, None));
}
