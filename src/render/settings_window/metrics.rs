//! 设置窗口纯逻辑几何换算辅助（零 Win32 调用，可直接单元测试）。

use crate::core::model::RectF;
use crate::core::settings_ui::{MIN_WINDOW_H_DIP, MIN_WINDOW_W_DIP, SCROLL_STEP_DIP};
use crate::platform::monitor::MonitorInfo;

/// 解析窗口真实 DPI：仅当系统返回值 `>= 96` 时直接采用（允许高 DPI 降回低 DPI 屏），否则回退 `fallback_dpi`。
pub(super) fn resolve_window_dpi(reported_dpi: u32, fallback_dpi: f32) -> f32 {
    if reported_dpi >= 96 {
        reported_dpi as f32
    } else {
        fallback_dpi.max(96.0)
    }
}

/// 将 DIP 逻辑尺寸按窗口 DPI 向上取整换算为物理像素（保证最小不小于 1px）。
pub(super) fn dip_to_px_ceil(dip: f32, dpi: f32) -> i32 {
    let scale = dpi.max(96.0) / 96.0;
    (dip.max(0.0) * scale).ceil().max(1.0) as i32
}

/// 将物理像素按窗口 DPI 换算为逻辑 DIP。
pub(super) fn px_to_dip(px: i32, dpi: f32) -> f32 {
    let scale = dpi.max(96.0) / 96.0;
    (px.max(0) as f32) / scale
}

/// 按当前 DPI 与非客户区边框差值计算 `WM_GETMINMAXINFO` 最小跟踪尺寸（px）。
pub(super) fn min_track_size_px(
    dpi: f32,
    non_client_extra_w_px: i32,
    non_client_extra_h_px: i32,
) -> (i32, i32) {
    let w = dip_to_px_ceil(MIN_WINDOW_W_DIP, dpi) + non_client_extra_w_px.max(0);
    let h = dip_to_px_ceil(MIN_WINDOW_H_DIP, dpi) + non_client_extra_h_px.max(0);
    (w, h)
}

/// 将设置窗口按目标显示器 DPI 换算、夹紧至工作区并居中（支持负坐标副屏与混合 DPI）。
/// 返回 `(x, y, width_px, height_px)` 外框像素矩形。
pub(super) fn centered_window_rect_on_work_area(
    client_w_dip: f32,
    client_h_dip: f32,
    non_client_extra_w_px: i32,
    non_client_extra_h_px: i32,
    mon: MonitorInfo,
) -> (i32, i32, i32, i32) {
    let (wl, wt, wr, wb) = if mon.work_right > mon.work_left && mon.work_bottom > mon.work_top {
        (mon.work_left, mon.work_top, mon.work_right, mon.work_bottom)
    } else {
        (mon.left, mon.top, mon.right, mon.bottom)
    };
    let work_w = (wr - wl).max(1);
    let work_h = (wb - wt).max(1);
    let desired_w = dip_to_px_ceil(client_w_dip, mon.dpi) + non_client_extra_w_px.max(0);
    let desired_h = dip_to_px_ceil(client_h_dip, mon.dpi) + non_client_extra_h_px.max(0);
    let w = desired_w.min(work_w).max(1);
    let h = desired_h.min(work_h).max(1);
    let x = (wl + (work_w - w) / 2).clamp(wl, (wr - w).max(wl));
    let y = (wt + (work_h - h) / 2).clamp(wt, (wb - h).max(wt));
    (x, y, w, h)
}

/// 将标准 `WM_MOUSEWHEEL` 增量换算为内容滚动偏移（向下滚为正，单格 = `SCROLL_STEP_DIP`）。
pub(super) fn wheel_delta_to_scroll_dip(wheel_delta: i16) -> f32 {
    if wheel_delta == 0 {
        return 0.0;
    }
    -(f32::from(wheel_delta) / 120.0) * SCROLL_STEP_DIP
}

/// 将拖动滚动条滑块时的光标 Y 坐标（DIP）映射为夹紧后的 `scroll_y`。
pub(super) fn scrollbar_drag_to_scroll_y(
    pointer_y_dip: f32,
    grab_offset_dip: f32,
    track: RectF,
    thumb_h: f32,
    max_scroll: f32,
) -> f32 {
    let movable = (track.h - thumb_h).max(0.0);
    if movable <= 0.5 || !max_scroll.is_finite() || max_scroll <= 0.0 {
        return 0.0;
    }
    let ratio = ((pointer_y_dip - grab_offset_dip - track.y) / movable).clamp(0.0, 1.0);
    ratio * max_scroll
}
