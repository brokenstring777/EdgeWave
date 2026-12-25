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
