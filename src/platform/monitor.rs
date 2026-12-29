use crate::core::model::{hash_monitor_device_name, MonitorKey, MonitorSampleTarget};
use std::mem::size_of;
use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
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
    /// 规范化 GDI 设备名（如 `\\.\DISPLAY1`）的非零 FNV-1a 64 位哈希；无法获取时为 `0`。
    pub device_hash: u64,
}

impl MonitorInfo {
    /// 返回稳定显示器键：有设备名哈希时按设备名绑定（分辨率微变时不漂移），否则回退物理矩形。
    pub fn key(self) -> MonitorKey {
        MonitorKey::from_device_hash_or_rect(
            self.device_hash,
            self.left,
            self.top,
            self.right,
            self.bottom,
        )
    }

    /// 转换为跨线程按屏壁纸采样目标。
    pub fn to_sample_target(self) -> MonitorSampleTarget {
        MonitorSampleTarget {
            key: self.key(),
            left: self.left,
            top: self.top,
            right: self.right,
            bottom: self.bottom,
            is_primary: self.is_primary,
        }
    }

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
            device_hash: 0,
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
/// 优先非零设备名哈希一致，其次矩形完全一致，再次交集面积最大（> 0），再否则回退主屏索引。
pub fn match_monitor_index(monitors: &[MonitorInfo], prev: Option<MonitorInfo>) -> usize {
    if monitors.is_empty() {
        return 0;
    }
    if let Some(old) = prev {
        if old.device_hash != 0 {
            if let Some(by_dev) = monitors
                .iter()
                .position(|m| m.device_hash == old.device_hash)
            {
                return by_dev;
            }
        }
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
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: MONITORINFOEXW 为 #[repr(C)] 且首字段为 MONITORINFO，按 Win32 契约设置 cbSize 后传入 GetMonitorInfoW。
    if GetMonitorInfoW(hmon, (&mut info as *mut MONITORINFOEXW).cast::<MONITORINFO>()).as_bool() {
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        let rc = info.monitorInfo.rcMonitor;
        let work = info.monitorInfo.rcWork;
        let dev_len = info
            .szDevice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(info.szDevice.len());
        let dev_name = String::from_utf16_lossy(&info.szDevice[..dev_len]);
        let device_hash = hash_monitor_device_name(&dev_name);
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
            is_primary: (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0,
            device_hash,
        });
    }
    BOOL(1)
}

#[cfg(test)]
mod tests;
