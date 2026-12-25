use super::metrics::{
    centered_window_rect_on_work_area, dip_to_px_ceil, min_track_size_px, px_to_dip,
    resolve_window_dpi, scrollbar_drag_to_scroll_y, wheel_delta_to_scroll_dip,
};
use crate::core::model::RectF;
use crate::core::settings_ui::{
    DEFAULT_WINDOW_H_DIP, DEFAULT_WINDOW_W_DIP, MIN_WINDOW_H_DIP, MIN_WINDOW_W_DIP, SCROLL_STEP_DIP,
};
use crate::platform::monitor::MonitorInfo;

#[test]
fn dip_px_and_min_track_size_scale_with_mixed_dpi() {
    assert_eq!(dip_to_px_ceil(MIN_WINDOW_W_DIP, 96.0), 640);
    assert_eq!(dip_to_px_ceil(MIN_WINDOW_H_DIP, 96.0), 460);
    assert_eq!(dip_to_px_ceil(MIN_WINDOW_W_DIP, 144.0), 960);
    assert_eq!(dip_to_px_ceil(MIN_WINDOW_H_DIP, 192.0), 920);
    assert_eq!(min_track_size_px(192.0, 32, 78), (1280 + 32, 920 + 78));
    assert!((px_to_dip(1520, 192.0) - 760.0).abs() < 1e-3);
    assert!((px_to_dip(-20, 96.0)).abs() < 1e-3);
}

#[test]
fn centered_window_rect_handles_negative_coords_and_small_work_area() {
    let secondary_neg = MonitorInfo {
        left: -1920,
        top: 100,
        right: 0,
        bottom: 1180,
        work_left: -1920,
        work_top: 100,
        work_right: -48,
        work_bottom: 1132,
        dpi: 96.0,
        is_primary: false,
        device_hash: 0,
    };
    let (x, y, w, h) = centered_window_rect_on_work_area(
        DEFAULT_WINDOW_W_DIP,
        DEFAULT_WINDOW_H_DIP,
        16,
        39,
        secondary_neg,
    );
    assert_eq!((w, h), (776, 619));
    assert!(x >= secondary_neg.work_left && x + w <= secondary_neg.work_right);
    assert!(y >= secondary_neg.work_top && y + h <= secondary_neg.work_bottom);

    // 小工作区 + 高 DPI 时必须夹紧在工作区内不跑出屏幕
    let tiny_hidpi = MonitorInfo {
        left: 0,
        top: 0,
        right: 1280,
        bottom: 800,
        work_left: 0,
        work_top: 0,
        work_right: 1280,
        work_bottom: 720,
        dpi: 192.0,
        is_primary: true,
        device_hash: 0,
    };
    let (tx, ty, tw, th) = centered_window_rect_on_work_area(
        DEFAULT_WINDOW_W_DIP,
        DEFAULT_WINDOW_H_DIP,
        32,
        78,
        tiny_hidpi,
    );
    assert_eq!((tx, ty, tw, th), (0, 0, 1280, 720));

    // 无效工作区回退整屏边界
    let invalid_work = MonitorInfo {
        work_left: 200,
        work_right: 200,
        ..tiny_hidpi
    };
    let (ix, iy, iw, ih) = centered_window_rect_on_work_area(760.0, 580.0, 16, 39, invalid_work);
    assert!(ix >= 0 && ix + iw <= 1280);
    assert!(iy >= 0 && iy + ih <= 800);
}

#[test]
fn wheel_delta_and_scrollbar_drag_map_and_clamp_cleanly() {
    assert_eq!(wheel_delta_to_scroll_dip(0), 0.0);
    assert!((wheel_delta_to_scroll_dip(-120) - SCROLL_STEP_DIP).abs() < 1e-4);
    assert!((wheel_delta_to_scroll_dip(120) + SCROLL_STEP_DIP).abs() < 1e-4);
    assert!((wheel_delta_to_scroll_dip(-60) - SCROLL_STEP_DIP * 0.5).abs() < 1e-4);

    let track = RectF {
        x: 740.0,
        y: 8.0,
        w: 6.0,
        h: 200.0,
    };
    assert_eq!(scrollbar_drag_to_scroll_y(-50.0, 10.0, track, 40.0, 500.0), 0.0);
    assert_eq!(scrollbar_drag_to_scroll_y(999.0, 10.0, track, 40.0, 500.0), 500.0);
    let mid = scrollbar_drag_to_scroll_y(98.0, 10.0, track, 40.0, 500.0);
    assert!((mid - 250.0).abs() < 1e-3);
    assert_eq!(scrollbar_drag_to_scroll_y(50.0, 10.0, track, 200.0, 500.0), 0.0);
}

#[test]
fn resolve_window_dpi_drops_from_high_to_low_and_falls_back_on_zero() {
    // 从高 DPI (192) 拖回低 DPI (96) 必须真实回落到 96，不得被旧高 DPI 卡死。
    assert_eq!(resolve_window_dpi(96, 192.0), 96.0);
    assert_eq!(resolve_window_dpi(120, 192.0), 120.0);
    assert_eq!(resolve_window_dpi(192, 96.0), 192.0);
    // 系统返回 0 或异常低值时回退至 fallback_dpi（且不低于 96）。
    assert_eq!(resolve_window_dpi(0, 144.0), 144.0);
    assert_eq!(resolve_window_dpi(0, 72.0), 96.0);
    assert_eq!(resolve_window_dpi(48, 192.0), 192.0);
    assert_eq!(resolve_window_dpi(0, f32::NAN), 96.0);
}
