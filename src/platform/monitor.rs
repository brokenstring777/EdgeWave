use std::mem::size_of;
use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

const MONITORINFOF_PRIMARY: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonitorInfo {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub work_left: i32,
    pub work_top: i32,
    pub work_right: i32,
    pub work_bottom: i32,
    pub dpi: f32,
    pub is_primary: bool,
}

impl MonitorInfo {
    #[allow(dead_code)]
    pub fn width_px(self) -> i32 {
        (self.right - self.left).max(1)
    }

    pub fn height_px(self) -> i32 {
        (self.bottom - self.top).max(1)
    }

    /// 返回相对于 `(self.left, self.top)` 的工作区局部像素矩形；无效时回退整屏。
    pub fn work_rect_local_px(self) -> (i32, i32, i32, i32) {
        if self.work_right <= self.work_left || self.work_bottom <= self.work_top {
            return (0, 0, self.width_px(), self.height_px());
        }
        (
            self.work_left - self.left,
            self.work_top - self.top,
            self.work_right - self.left,
            self.work_bottom - self.top,
        )
    }

    pub fn trigger_y_bounds(self, vertical_range: [f32; 2]) -> (i32, i32) {
        let top_ratio = vertical_range[0].clamp(0.0, 0.95);
        let bot_ratio = vertical_range[1].clamp(top_ratio + 0.05, 1.0);
        let h = self.height_px() as f32;
        let y0 = self.top + (h * top_ratio).round() as i32;
        let y1 = self.top + (h * bot_ratio).round() as i32;
        (y0, y1)
    }
}

pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    let mut list: Vec<MonitorInfo> = Vec::new();
    // SAFETY: EnumDisplayMonitors 同步回调，list 指针在调用期间保持有效。
    unsafe {
        let ptr = &mut list as *mut Vec<MonitorInfo> as isize;
        let _ = EnumDisplayMonitors(HDC::default(), None, Some(enum_proc), LPARAM(ptr));
    }

    if list.is_empty() {
        list.push(MonitorInfo {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
            work_left: 0,
            work_top: 0,
            work_right: 1920,
            work_bottom: 1080,
            dpi: 96.0,
            is_primary: true,
        });
    }
    list
}

/// 过滤物理外边缘显示器：屏蔽与另一块显示器拼接的内侧边（容差 8px 且 Y 区间重叠）。
pub fn is_outer_edge(monitors: &[MonitorInfo], index: usize, is_right: bool) -> bool {
    let Some(&a) = monitors.get(index) else {
        return false;
    };
    for (j, &b) in monitors.iter().enumerate() {
        if j == index {
            continue;
        }
        let y_overlap = a.top < b.bottom && b.top < a.bottom;
        if !y_overlap {
            continue;
        }
        let touches = if is_right {
            (b.left - a.right).abs() <= 8
        } else {
            (b.right - a.left).abs() <= 8
        };
        if touches {
            return false;
        }
    }
    true
}

pub fn primary_index(monitors: &[MonitorInfo]) -> usize {
    monitors
        .iter()
        .position(|m| m.is_primary)
        .unwrap_or(0)
}

/// 按旧显示器快照在刷新后的显示器列表中匹配索引：
/// 优先矩形完全一致，其次交集面积最大（> 0），再否则回退主屏索引。
pub fn match_monitor_index(monitors: &[MonitorInfo], prev: Option<MonitorInfo>) -> usize {
    if monitors.is_empty() {
        return 0;
    }
    if let Some(old) = prev {
        if let Some(exact) = monitors.iter().position(|m| {
            m.left == old.left
                && m.top == old.top
                && m.right == old.right
                && m.bottom == old.bottom
        }) {
            return exact;
        }
        let mut best_idx = None;
        let mut best_area = 0i64;
        for (i, m) in monitors.iter().enumerate() {
            let ix = (m.right.min(old.right) - m.left.max(old.left)).max(0) as i64;
            let iy = (m.bottom.min(old.bottom) - m.top.max(old.top)).max(0) as i64;
            let area = ix * iy;
            if area > best_area {
                best_area = area;
                best_idx = Some(i);
            }
        }
        if let Some(idx) = best_idx {
            return idx;
        }
    }
    primary_index(monitors)
}

unsafe extern "system" fn enum_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let list = &mut *(data.0 as *mut Vec<MonitorInfo>);
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(hmon, &mut info).as_bool() {
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        let rc = info.rcMonitor;
        let work = info.rcWork;
        list.push(MonitorInfo {
            left: rc.left,
            top: rc.top,
            right: rc.right,
            bottom: rc.bottom,
            work_left: work.left,
            work_top: work.top,
            work_right: work.right,
            work_bottom: work.bottom,
            dpi: (dpi_x as f32).max(96.0),
            is_primary: (info.dwFlags & MONITORINFOF_PRIMARY) != 0,
        });
    }
    BOOL(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outer_edge_filters_internal_seam() {
        let mons = vec![
            MonitorInfo {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
                work_left: 0,
                work_top: 0,
                work_right: 1920,
                work_bottom: 1032,
                dpi: 96.0,
                is_primary: true,
            },
            MonitorInfo {
                left: 1920,
                top: 0,
                right: 3840,
                bottom: 1080,
                work_left: 1920,
                work_top: 0,
                work_right: 3840,
                work_bottom: 1032,
                dpi: 96.0,
                is_primary: false,
            },
        ];
        assert!(is_outer_edge(&mons, 0, false));
        assert!(!is_outer_edge(&mons, 0, true));
        assert!(!is_outer_edge(&mons, 1, false));
        assert!(is_outer_edge(&mons, 1, true));
    }

    #[test]
    fn stacked_vertical_monitors_both_keep_outer_left_and_right_edges() {
        let mons = vec![
            MonitorInfo {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1440,
                work_left: 0,
                work_top: 0,
                work_right: 2560,
                work_bottom: 1392,
                dpi: 144.0,
                is_primary: true,
            },
            MonitorInfo {
                left: 0,
                top: -1080,
                right: 1920,
                bottom: 0,
                work_left: 0,
                work_top: -1080,
                work_right: 1920,
                work_bottom: -48,
                dpi: 96.0,
                is_primary: false,
            },
        ];
        // 上下拼接无水平交界边，两屏左右均为物理外边缘
        assert!(is_outer_edge(&mons, 0, false));
        assert!(is_outer_edge(&mons, 0, true));
        assert!(is_outer_edge(&mons, 1, false));
        assert!(is_outer_edge(&mons, 1, true));
    }

    #[test]
    fn triple_horizontal_and_mixed_dpi_only_allows_far_outer_edges() {
        let mons = vec![
            MonitorInfo {
                left: -1920,
                top: 120,
                right: 0,
                bottom: 1200,
                work_left: -1920,
                work_top: 120,
                work_right: 0,
                work_bottom: 1152,
                dpi: 96.0,
                is_primary: false,
            },
            MonitorInfo {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1600,
                work_left: 0,
                work_top: 0,
                work_right: 2560,
                work_bottom: 1552,
                dpi: 192.0,
                is_primary: true,
            },
            MonitorInfo {
                left: 2560,
                top: 200,
                right: 4480,
                bottom: 1280,
                work_left: 2560,
                work_top: 200,
                work_right: 4480,
                work_bottom: 1232,
                dpi: 120.0,
                is_primary: false,
            },
        ];
        assert!(is_outer_edge(&mons, 0, false));
        assert!(!is_outer_edge(&mons, 0, true));
        assert!(!is_outer_edge(&mons, 1, false));
        assert!(!is_outer_edge(&mons, 1, true));
        assert!(!is_outer_edge(&mons, 2, false));
        assert!(is_outer_edge(&mons, 2, true));
        assert_eq!(primary_index(&mons), 1);
    }

    #[test]
    fn work_rect_local_px_offsets_and_falls_back_when_invalid() {
        let mon = MonitorInfo {
            left: -1920,
            top: 100,
            right: 0,
            bottom: 1180,
            work_left: -1920,
            work_top: 140,
            work_right: -48,
            work_bottom: 1132,
            dpi: 96.0,
            is_primary: false,
        };
        assert_eq!(mon.work_rect_local_px(), (0, 40, 1872, 1032));

        let invalid = MonitorInfo {
            left: 100,
            top: 200,
            right: 2020,
            bottom: 1280,
            work_left: 500,
            work_top: 200,
            work_right: 500,
            work_bottom: 1280,
            dpi: 96.0,
            is_primary: true,
        };
        assert_eq!(invalid.work_rect_local_px(), (0, 0, 1920, 1080));
    }

    #[test]
    fn match_monitor_index_preserves_exact_overlap_and_falls_back_to_primary() {
        let primary = MonitorInfo {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1600,
            work_left: 0,
            work_top: 0,
            work_right: 2560,
            work_bottom: 1552,
            dpi: 192.0,
            is_primary: true,
        };
        let secondary = MonitorInfo {
            left: 2560,
            top: 0,
            right: 4480,
            bottom: 1080,
            work_left: 2560,
            work_top: 0,
            work_right: 4480,
            work_bottom: 1032,
            dpi: 96.0,
            is_primary: false,
        };
        let mons = vec![primary, secondary];

        // 同矩形精确匹配（含混合 DPI 屏且 work rect / dpi 可能变化）
        let mut secondary_updated = secondary;
        secondary_updated.work_top = 48;
        secondary_updated.dpi = 120.0;
        assert_eq!(match_monitor_index(&mons, Some(secondary_updated)), 1);

        // 分辨率微变时按最大交集面积保留副屏
        let resized_secondary = MonitorInfo {
            left: 2560,
            top: 0,
            right: 5120,
            bottom: 1440,
            work_left: 2560,
            work_top: 0,
            work_right: 5120,
            work_bottom: 1392,
            dpi: 144.0,
            is_primary: false,
        };
        assert_eq!(match_monitor_index(&mons, Some(resized_secondary)), 1);

        // 副屏拔出无交集时安全回退主屏
        let only_primary = vec![primary];
        assert_eq!(match_monitor_index(&only_primary, Some(secondary)), 0);
        // 无历史快照时回退主屏
        assert_eq!(match_monitor_index(&[secondary, primary], None), 1);
    }
}
