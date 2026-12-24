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
