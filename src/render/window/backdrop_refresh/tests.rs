use super::decision::SCENE_REFRESH_COOLDOWN_MS;
use super::*;
use crate::core::qyin_glass::GlassDensity;

#[test]
fn hidden_capture_matrix_never_captures_when_visible_or_minimal() {
    for density in [
        GlassDensity::Minimal,
        GlassDensity::Balanced,
        GlassDensity::Crystal,
    ] {
        let allows = density.allows_backdrop_capture();
        for window_visible in [false, true] {
            for has_backdrop in [false, true] {
                let expected = if !allows {
                    HiddenCaptureAction::ClearBackdrop
                } else if window_visible {
                    HiddenCaptureAction::SkipVisible
                } else {
                    HiddenCaptureAction::CaptureNow
                };
                assert_eq!(
                    decide_hidden_capture(allows, window_visible, has_backdrop),
                    expected,
                    "density={density:?}, window_visible={window_visible}, has_backdrop={has_backdrop}"
                );
            }
        }
    }
}

#[test]
fn visible_refresh_matrix_enforces_privacy_and_hides_before_capture() {
    for density in [
        GlassDensity::Minimal,
        GlassDensity::Balanced,
        GlassDensity::Crystal,
    ] {
        let allows = density.allows_backdrop_capture();
        for app_visible in [false, true] {
            for has_glass in [false, true] {
                for window_visible in [false, true] {
                    for has_backdrop in [false, true] {
                        let expected = if !app_visible {
                            RefreshBackdropAction::SkipHidden
                        } else if !allows {
                            RefreshBackdropAction::ClearAndRedraw
                        } else if !has_glass || has_backdrop {
                            RefreshBackdropAction::RedrawOnly
                        } else if window_visible {
                            RefreshBackdropAction::HideFlushCaptureRenderShow
                        } else {
                            RefreshBackdropAction::CaptureDirectly
                        };
                        assert_eq!(
                            decide_visible_refresh(
                                app_visible,
                                has_glass,
                                allows,
                                window_visible,
                                has_backdrop,
                            ),
                            expected,
                            "density={density:?}, app_visible={app_visible}, has_glass={has_glass}, window_visible={window_visible}, has_backdrop={has_backdrop}"
                        );
                    }
                }
            }
        }
    }
    assert_eq!(
        decide_visible_refresh(
            true,
            true,
            GlassDensity::Balanced.allows_backdrop_capture(),
            true,
            true,
        ),
        RefreshBackdropAction::RedrawOnly
    );
    assert_eq!(
        decide_visible_refresh(
            true,
            true,
            GlassDensity::Crystal.allows_backdrop_capture(),
            true,
            true,
        ),
        RefreshBackdropAction::RedrawOnly
    );
    assert_eq!(
        decide_visible_refresh(
            true,
            false,
            GlassDensity::Crystal.allows_backdrop_capture(),
            true,
            false,
        ),
        RefreshBackdropAction::RedrawOnly
    );
}

#[test]
fn force_recapture_refreshes_visible_backdrop_in_place_and_respects_allows_guard() {
    // force_recapture = true 时即使已有底图，effective_has_backdrop 也归零，不再早退 RedrawOnly
    let force_recapture = true;
    let has_backdrop = true;
    let effective_has_backdrop = !force_recapture && has_backdrop;
    assert!(!effective_has_backdrop);
    for density in [GlassDensity::Balanced, GlassDensity::Crystal] {
        assert!(density.allows_backdrop_capture());
        assert_eq!(
            decide_visible_refresh(true, true, true, true, effective_has_backdrop),
            RefreshBackdropAction::HideFlushCaptureRenderShow,
            "density={density:?} 应原地重抓更新底图"
        );
    }
    assert_eq!(
        decide_visible_refresh(
            true,
            true,
            GlassDensity::Minimal.allows_backdrop_capture(),
            true,
            effective_has_backdrop,
        ),
        RefreshBackdropAction::ClearAndRedraw
    );
}

#[test]
fn scene_refresh_cooldown_boundary_and_gates() {
    // 首次（无历史时间戳）允许；冷却期内跳过；恰好到达 1000ms 允许；超出允许
    assert!(should_refresh_backdrop_scene(true, false, true, None));
    assert!(!should_refresh_backdrop_scene(true, false, true, Some(0)));
    assert!(!should_refresh_backdrop_scene(
        true, false, true, Some(SCENE_REFRESH_COOLDOWN_MS - 1)
    ));
    assert!(should_refresh_backdrop_scene(
        true, false, true, Some(SCENE_REFRESH_COOLDOWN_MS)
    ));
    assert!(should_refresh_backdrop_scene(
        true, false, true, Some(SCENE_REFRESH_COOLDOWN_MS + 250)
    ));
    // 隐藏 / 右键菜单 / 无玻璃：无论冷却状态一律拒绝
    for elapsed in [None, Some(0), Some(SCENE_REFRESH_COOLDOWN_MS + 1)] {
        assert!(!should_refresh_backdrop_scene(false, false, true, elapsed));
        assert!(!should_refresh_backdrop_scene(true, true, true, elapsed));
        assert!(!should_refresh_backdrop_scene(true, false, false, elapsed));
    }
}

#[test]
fn live_backdrop_tick_short_circuits_when_occluded_or_not_ready() {
    use super::decision::{
        decide_live_backdrop_tick, panel_rect_px, should_refresh_on_panel_expand,
        should_yield_wallpaper_poll, visible_panel_width_px, LiveBackdropTickAction,
        LIVE_BACKDROP_IN_FLIGHT_TIMEOUT_MS,
    };

    assert_eq!(SCENE_REFRESH_COOLDOWN_MS, 1000);
    assert_eq!(LIVE_BACKDROP_IN_FLIGHT_TIMEOUT_MS, 1000);

    // 播放频谱/动画中不再由 !anim_running 阻塞：ready=true 且无遮挡/无在途即派发
    assert_eq!(
        decide_live_backdrop_tick(true, false, None),
        LiveBackdropTickAction::Dispatch
    );
    // 在途未超 1000ms 时直接跳过，避免 200ms 节拍废帧造成饥饿
    assert_eq!(
        decide_live_backdrop_tick(true, false, Some(0)),
        LiveBackdropTickAction::Skip
    );
    assert_eq!(
        decide_live_backdrop_tick(true, false, Some(LIVE_BACKDROP_IN_FLIGHT_TIMEOUT_MS - 1)),
        LiveBackdropTickAction::Skip
    );
    // 在途达到保护阈值 1000ms 后允许重新派发
    assert_eq!(
        decide_live_backdrop_tick(true, false, Some(LIVE_BACKDROP_IN_FLIGHT_TIMEOUT_MS)),
        LiveBackdropTickAction::Dispatch
    );
    // 遮挡或未就绪（含 pending_hide / context_menu / minimal / energy saver）一律跳过
    for in_flight in [None, Some(1500)] {
        assert_eq!(
            decide_live_backdrop_tick(true, true, in_flight),
            LiveBackdropTickAction::Skip
        );
        assert_eq!(
            decide_live_backdrop_tick(false, false, in_flight),
            LiveBackdropTickAction::Skip
        );
        assert_eq!(
            decide_live_backdrop_tick(false, true, in_flight),
            LiveBackdropTickAction::Skip
        );
    }

    // 360 DIP vs 620 DIP 可见面板矩形（2560x1600 @ 192 DPI 右侧停靠）
    let w_collapsed = visible_panel_width_px(360.0, 192.0);
    let w_popover = visible_panel_width_px(620.0, 192.0);
    assert_eq!(w_collapsed, 720);
    assert_eq!(w_popover, 1240);
    assert_eq!(
        panel_rect_px(2560 - w_collapsed, 0, w_collapsed, 1600),
        (1840, 0, 2560, 1600)
    );
    assert_eq!(
        panel_rect_px(2560 - w_popover, 0, w_popover, 1600),
        (1320, 0, 2560, 1600)
    );

    // 弹出层从 360 扩到 620 DIP 且扩展区域被遮挡时触发兜底重抓防穿帮
    assert!(should_refresh_on_panel_expand(true, 360.0, 620.0, true));
    assert!(!should_refresh_on_panel_expand(true, 360.0, 620.0, false));
    assert!(!should_refresh_on_panel_expand(true, 620.0, 620.0, true));
    assert!(!should_refresh_on_panel_expand(false, 360.0, 620.0, true));

    // TIMER_WALLPAPER_POLL 仅在实时刷新开启、未遮挡且无连续失败时让路
    assert!(should_yield_wallpaper_poll(true, false, 0));
    assert!(!should_yield_wallpaper_poll(false, false, 0));
    assert!(!should_yield_wallpaper_poll(true, true, 0));
    assert!(!should_yield_wallpaper_poll(true, false, 1));
}
