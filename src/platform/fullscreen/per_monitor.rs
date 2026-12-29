use super::{
    foreground_process_name, is_dwm_cloaked, is_non_app_ex_style, is_shell_desktop_window,
    is_thin_edge_bar_rect, process_name_by_pid, resolve_real_window_pid, window_and_monitor_rect,
};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowLongW, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, GWL_EXSTYLE, GWL_STYLE, WS_CAPTION,
};

const FULLSCREEN_TOLERANCE_PX: i32 = 2;
const MIN_WINDOW_WIDTH_PX: i32 = 80;
const MIN_WINDOW_HEIGHT_PX: i32 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RectPx {
    pub(super) left: i32,
    pub(super) top: i32,
    pub(super) right: i32,
    pub(super) bottom: i32,
}

impl RectPx {
    pub(super) const fn from_tuple(rc: (i32, i32, i32, i32)) -> Self {
        Self {
            left: rc.0,
            top: rc.1,
            right: rc.2,
            bottom: rc.3,
        }
    }

    pub(super) const fn from_rect(rc: RECT) -> Self {
        Self {
            left: rc.left,
            top: rc.top,
            right: rc.right,
            bottom: rc.bottom,
        }
    }

    const fn to_tuple(self) -> (i32, i32, i32, i32) {
        (self.left, self.top, self.right, self.bottom)
    }

    pub(super) const fn width(self) -> i32 {
        let w = self.right.saturating_sub(self.left);
        if w > 0 {
            w
        } else {
            0
        }
    }

    pub(super) const fn height(self) -> i32 {
        let h = self.bottom.saturating_sub(self.top);
        if h > 0 {
            h
        } else {
            0
        }
    }

    pub(super) const fn area_i64(self) -> i64 {
        (self.width() as i64) * (self.height() as i64)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ForegroundSnapshot {
    pub(super) win_rc: RectPx,
    pub(super) mon_rc: Option<RectPx>,
    pub(super) has_caption: bool,
    pub(super) is_non_app: bool,
    pub(super) blacklisted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct MonitorWindowCandidate {
    pub(super) win_rc: RectPx,
    pub(super) has_caption: bool,
    pub(super) blacklisted: bool,
}

pub(super) fn covers_monitor(win_rc: RectPx, mon_rc: RectPx) -> bool {
    win_rc.left <= mon_rc.left.saturating_add(FULLSCREEN_TOLERANCE_PX)
        && win_rc.top <= mon_rc.top.saturating_add(FULLSCREEN_TOLERANCE_PX)
        && win_rc.right >= mon_rc.right.saturating_sub(FULLSCREEN_TOLERANCE_PX)
        && win_rc.bottom >= mon_rc.bottom.saturating_sub(FULLSCREEN_TOLERANCE_PX)
}

pub(super) fn window_belongs_to_monitor(
    win_rc: RectPx,
    win_mon_rc: Option<RectPx>,
    target_mon_rc: RectPx,
) -> bool {
    if covers_monitor(win_rc, target_mon_rc) {
        true
    } else {
        win_mon_rc == Some(target_mon_rc)
    }
}

pub(super) fn matches_blacklist(exe_name: Option<&str>, blacklist: &[String]) -> bool {
    let Some(exe) = exe_name.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    blacklist
        .iter()
        .map(|entry| entry.trim())
        .any(|entry| !entry.is_empty() && entry.eq_ignore_ascii_case(exe))
}

pub(super) fn is_substantial_normal_window(
    win_rc: RectPx,
    target_mon_rc: RectPx,
    has_caption: bool,
) -> bool {
    if !has_caption {
        return false;
    }
    let mon_area = target_mon_rc.area_i64();
    if mon_area <= 0 {
        return false;
    }
    let inter = RectPx {
        left: win_rc.left.max(target_mon_rc.left),
        top: win_rc.top.max(target_mon_rc.top),
        right: win_rc.right.min(target_mon_rc.right),
        bottom: win_rc.bottom.min(target_mon_rc.bottom),
    };
    inter.area_i64().saturating_mul(2) >= mon_area
}

pub(super) fn evaluate_foreground_decision(
    quns_fullscreen: bool,
    fg: Option<&ForegroundSnapshot>,
    target_mon_rc: RectPx,
) -> Option<bool> {
    let f = fg?;
    if !window_belongs_to_monitor(f.win_rc, f.mon_rc, target_mon_rc) {
        return None;
    }
    if quns_fullscreen
        || f.blacklisted
        || (covers_monitor(f.win_rc, target_mon_rc) && !f.has_caption)
    {
        return Some(true);
    }
    if !f.is_non_app {
        return Some(false);
    }
    None
}

fn decide_z_order_window(
    candidate: MonitorWindowCandidate,
    target_mon_rc: RectPx,
) -> Option<bool> {
    if candidate.blacklisted {
        return Some(true);
    }
    if covers_monitor(candidate.win_rc, target_mon_rc) {
        Some(!candidate.has_caption)
    } else if is_substantial_normal_window(
        candidate.win_rc,
        target_mon_rc,
        candidate.has_caption,
    ) {
        Some(false)
    } else {
        None
    }
}

pub(super) fn resolve_fallback_block(
    quns_fullscreen: bool,
    has_valid_fg: bool,
    z_order_decision: Option<bool>,
) -> bool {
    z_order_decision.unwrap_or(!has_valid_fg && quns_fullscreen)
}

#[cfg(test)]
pub(super) fn evaluate_z_order_candidates(
    candidates: &[MonitorWindowCandidate],
    target_mon_rc: RectPx,
) -> bool {
    for &candidate in candidates {
        if let Some(decision) = decide_z_order_window(candidate, target_mon_rc) {
            return decision;
        }
    }
    false
}

/// 按目标显示器物理矩形独立执行全屏与黑名单免打扰判定。
pub(super) fn is_blocked_for_monitor(
    self_hwnd_raw: isize,
    target_mon_rc: RectPx,
    ignore_fullscreen: bool,
    blacklist: &[String],
) -> bool {
    if !ignore_fullscreen {
        return false;
    }

    // 注意：不要拦截 QUNS_BUSY！任务栏自动隐藏时（rcWork == rcMonitor），
    // Windows 会对所有普通最大化窗口返回 QUNS_BUSY。
    // SAFETY: 只读查询系统全屏通知状态。
    let quns_fullscreen = unsafe { SHQueryUserNotificationState() }
        .is_ok_and(|state| matches!(state, QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE));

    let self_pid = std::process::id();
    let fg_snapshot = query_foreground_snapshot(self_hwnd_raw, self_pid, target_mon_rc, blacklist);
    if let Some(blocked) =
        evaluate_foreground_decision(quns_fullscreen, fg_snapshot.as_ref(), target_mon_rc)
    {
        return blocked;
    }

    let mut probe = MonitorFullscreenProbe {
        self_hwnd_raw,
        self_pid,
        target_mon_rc,
        blacklist,
        decision: None,
    };
    // SAFETY: EnumWindows 同步回调，probe 在调用期间保持有效且仅在当前线程访问。
    unsafe {
        let ptr = &mut probe as *mut MonitorFullscreenProbe<'_> as isize;
        let _ = EnumWindows(Some(enum_monitor_fullscreen_proc), LPARAM(ptr));
    }
    resolve_fallback_block(quns_fullscreen, fg_snapshot.is_some(), probe.decision)
}

fn query_foreground_snapshot(
    self_hwnd_raw: isize,
    self_pid: u32,
    target_mon_rc: RectPx,
    blacklist: &[String],
) -> Option<ForegroundSnapshot> {
    // SAFETY: 只读查询当前前台窗口的 PID、类名、几何与样式，不修改外部窗口状态。
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg.0 as isize == self_hwnd_raw {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == 0 || pid == self_pid || is_shell_desktop_window(fg) {
            return None;
        }
        if !IsWindowVisible(fg).as_bool() || IsIconic(fg).as_bool() || is_dwm_cloaked(fg) {
            return None;
        }
        let (raw_win_rc, raw_mon_rc) = window_and_monitor_rect(fg)?;
        let win_rc = RectPx::from_rect(raw_win_rc);
        let mon_rc = RectPx::from_rect(raw_mon_rc);
        let style = GetWindowLongW(fg, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(fg, GWL_EXSTYLE) as u32;
        let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0;
        let is_non_app = win_rc.width() < MIN_WINDOW_WIDTH_PX
            || win_rc.height() < MIN_WINDOW_HEIGHT_PX
            || is_non_app_ex_style(ex_style)
            || is_thin_edge_bar_rect(win_rc.to_tuple(), mon_rc.to_tuple(), has_caption);
        let blacklisted = window_belongs_to_monitor(win_rc, Some(mon_rc), target_mon_rc)
            && !blacklist.is_empty()
            && matches_blacklist(foreground_process_name(fg).as_deref(), blacklist);
        Some(ForegroundSnapshot {
            win_rc,
            mon_rc: Some(mon_rc),
            has_caption,
            is_non_app,
            blacklisted,
        })
    }
}

struct MonitorFullscreenProbe<'a> {
    self_hwnd_raw: isize,
    self_pid: u32,
    target_mon_rc: RectPx,
    blacklist: &'a [String],
    decision: Option<bool>,
}

unsafe extern "system" fn enum_monitor_fullscreen_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let probe = &mut *(lparam.0 as *mut MonitorFullscreenProbe<'_>);
    if hwnd.0 as isize == probe.self_hwnd_raw {
        return BOOL(1);
    }
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return BOOL(1);
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 || pid == probe.self_pid {
        return BOOL(1);
    }
    if is_dwm_cloaked(hwnd) || is_shell_desktop_window(hwnd) {
        return BOOL(1);
    }
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if is_non_app_ex_style(ex_style) {
        return BOOL(1);
    }
    let Some((raw_win_rc, raw_mon_rc)) = window_and_monitor_rect(hwnd) else {
        return BOOL(1);
    };
    let win_rc = RectPx::from_rect(raw_win_rc);
    if win_rc.width() < MIN_WINDOW_WIDTH_PX || win_rc.height() < MIN_WINDOW_HEIGHT_PX {
        return BOOL(1);
    }
    let win_mon_rc = RectPx::from_rect(raw_mon_rc);
    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
    let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0;
    if is_thin_edge_bar_rect(win_rc.to_tuple(), win_mon_rc.to_tuple(), has_caption)
        || !window_belongs_to_monitor(win_rc, Some(win_mon_rc), probe.target_mon_rc)
    {
        return BOOL(1);
    }
    let blacklisted = !probe.blacklist.is_empty()
        && matches_blacklist(
            process_name_by_pid(resolve_real_window_pid(hwnd, pid)).as_deref(),
            probe.blacklist,
        );
    let candidate = MonitorWindowCandidate {
        win_rc,
        has_caption,
        blacklisted,
    };
    if let Some(decision) = decide_z_order_window(candidate, probe.target_mon_rc) {
        probe.decision = Some(decision);
        return BOOL(0);
    }
    BOOL(1)
}
