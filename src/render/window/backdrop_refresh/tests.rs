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
    assert_eq!(SCENE_REFRESH_COOLDOWN_MS, 1000);
    assert_eq!(
        decide_live_backdrop_tick(true, false),
        LiveBackdropTickAction::Dispatch
    );
    assert_eq!(
        decide_live_backdrop_tick(true, true),
        LiveBackdropTickAction::Skip
    );
    assert_eq!(
        decide_live_backdrop_tick(false, false),
        LiveBackdropTickAction::Skip
    );
    assert_eq!(
        decide_live_backdrop_tick(false, true),
        LiveBackdropTickAction::Skip
    );
}
