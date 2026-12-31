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

/// 在途实时抓帧保护阈值（毫秒）：超过该时长才允许新节拍递增代数覆盖。
pub(in crate::render::window) const LIVE_BACKDROP_IN_FLIGHT_TIMEOUT_MS: u64 = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::render::window) enum LiveBackdropTickAction {
    Skip,
    Dispatch,
}

/// 实时跟随节拍决策：未就绪、面板被遮挡或在途未超时时直接跳过，绝不递增请求代数造成饥饿。
pub(in crate::render::window) fn decide_live_backdrop_tick(
    ready: bool,
    external_window_occluding: bool,
    in_flight_elapsed_ms: Option<u64>,
) -> LiveBackdropTickAction {
    let still_in_flight =
        in_flight_elapsed_ms.is_some_and(|ms| ms < LIVE_BACKDROP_IN_FLIGHT_TIMEOUT_MS);
    if !ready || external_window_occluding || still_in_flight {
        LiveBackdropTickAction::Skip
    } else {
        LiveBackdropTickAction::Dispatch
    }
}

/// 计算面板当前实际可见宽度像素（`360 DIP` / `620 DIP`）。
pub(in crate::render::window) fn visible_panel_width_px(panel_width_dip: f32, dpi: f32) -> i32 {
    (panel_width_dip * (dpi.max(96.0) / 96.0)).round().max(1.0) as i32
}

/// 由锚点与像素宽高拼装可见面板物理矩形 `(left, top, right, bottom)`。
pub(in crate::render::window) fn panel_rect_px(
    pos_x: i32,
    mon_top: i32,
    width_px: i32,
    height_px: i32,
) -> (i32, i32, i32, i32) {
    (
        pos_x,
        mon_top,
        pos_x + width_px.max(1),
        mon_top + height_px.max(1),
    )
}

/// 弹出层展开（360 -> 620 DIP）防穿帮判定：仅当实时跟随生效、宽度显著增加且新矩形被遮挡时兜底重抓。
pub(in crate::render::window) fn should_refresh_on_panel_expand(
    live_active: bool,
    prev_width_dip: f32,
    next_width_dip: f32,
    external_occluding: bool,
) -> bool {
    live_active && next_width_dip > prev_width_dip + 1.0 && external_occluding
}

/// `TIMER_WALLPAPER_POLL` 是否向实时折射窄条让路，避免双线并发争抢 `PrintWindow` 单飞锁。
pub(in crate::render::window) fn should_yield_wallpaper_poll(
    live_enabled: bool,
    last_occluded: bool,
    consecutive_failures: u32,
) -> bool {
    live_enabled && !last_occluded && consecutive_failures == 0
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
