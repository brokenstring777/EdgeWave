#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::render::window) enum HiddenCaptureAction {
    ClearBackdrop,
    SkipVisible,
    CaptureNow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::render::window) enum RefreshBackdropAction {
    SkipHidden,
    ClearAndRedraw,
    RedrawOnly,
    HideFlushCaptureRenderShow,
    CaptureDirectly,
}

pub(in crate::render::window) fn decide_hidden_capture(
    allows_capture: bool,
    window_visible: bool,
    _has_backdrop: bool,
) -> HiddenCaptureAction {
    if !allows_capture {
        HiddenCaptureAction::ClearBackdrop
    } else if window_visible {
        HiddenCaptureAction::SkipVisible
    } else {
        HiddenCaptureAction::CaptureNow
    }
}

/// `BackdropSceneChanged` 可见重抓冷却窗口（毫秒）。
pub(in crate::render::window) const SCENE_REFRESH_COOLDOWN_MS: u64 = 1000;

/// 场景变化可见重抓判定：隐藏 / 右键菜单 / 无玻璃直接跳过，冷却期内跳过一次防抖重抓。
pub(in crate::render::window) fn should_refresh_backdrop_scene(
    app_expanded_visible: bool,
    context_menu_open: bool,
    has_glass: bool,
    elapsed_since_last_ms: Option<u64>,
) -> bool {
    if !app_expanded_visible || context_menu_open || !has_glass {
        return false;
    }
    elapsed_since_last_ms.is_none_or(|elapsed| elapsed >= SCENE_REFRESH_COOLDOWN_MS)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::render::window) enum LiveBackdropTickAction {
    Skip,
    Dispatch,
}

/// 实时跟随节拍决策：未就绪或面板区域被外部窗口遮挡时直接短路，绝不派发抓屏。
pub(in crate::render::window) fn decide_live_backdrop_tick(
    ready: bool,
    external_window_occluding: bool,
) -> LiveBackdropTickAction {
    if !ready || external_window_occluding {
        LiveBackdropTickAction::Skip
    } else {
        LiveBackdropTickAction::Dispatch
    }
}

pub(in crate::render::window) fn decide_visible_refresh(
    app_visible: bool,
    has_glass: bool,
    allows_capture: bool,
    window_visible: bool,
    has_backdrop: bool,
) -> RefreshBackdropAction {
    if !app_visible {
        RefreshBackdropAction::SkipHidden
    } else if !allows_capture {
        RefreshBackdropAction::ClearAndRedraw
    } else if !has_glass || has_backdrop {
        RefreshBackdropAction::RedrawOnly
    } else if window_visible {
        RefreshBackdropAction::HideFlushCaptureRenderShow
    } else {
        RefreshBackdropAction::CaptureDirectly
    }
}
