use std::mem::size_of;
use std::path::Path;
use std::time::{Duration, Instant};
use windows::core::PWSTR;
use windows::Win32::Foundation::{BOOL, CloseHandle, HANDLE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, GWL_EXSTYLE, GWL_STYLE, WS_CAPTION,
    WS_EX_TOOLWINDOW,
};

struct HandleGuard(HANDLE);

impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 当前结构体独占该进程句柄，析构时关闭一次。
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// 全屏游戏/视频与黑名单双层免打扰判定。
pub fn is_blocked(self_hwnd_raw: isize, ignore_fullscreen: bool, blacklist: &[String]) -> bool {
    if !ignore_fullscreen {
        return false;
    }

    // SAFETY: 只读查询系统全屏通知状态与前台窗口属性。
    unsafe {
        // 注意：不要拦截 QUNS_BUSY！任务栏自动隐藏时（rcWork == rcMonitor），
        // Windows 会对所有普通最大化窗口（如 Chrome/记事本/VS Code）返回 QUNS_BUSY。
        // 独占全屏游戏由 QUNS_RUNNING_D3D_FULL_SCREEN 拦截，无边框全屏/视频由下方 !has_caption 精确识别。
        if let Ok(state) = SHQueryUserNotificationState() {
            if matches!(
                state,
                QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE
            ) {
                return true;
            }
        }

        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg.0 as isize == self_hwnd_raw {
            return false;
        }

        if is_shell_desktop_window(fg) {
            return false;
        }

        if !blacklist.is_empty() {
            if let Some(exe_name) = foreground_process_name(fg) {
                if blacklist
                    .iter()
                    .any(|b| !b.is_empty() && b.eq_ignore_ascii_case(&exe_name))
                {
                    return true;
                }
            }
        }

        let mut win_rc = RECT::default();
        if GetWindowRect(fg, &mut win_rc).is_err() {
            return false;
        }

        let hmon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(hmon, &mut info).as_bool() {
            return false;
        }
        let mon = info.rcMonitor;

        let covers_monitor = win_rc.left <= mon.left + 2
            && win_rc.top <= mon.top + 2
            && win_rc.right >= mon.right - 2
            && win_rc.bottom >= mon.bottom - 2;
        if !covers_monitor {
            return false;
        }

        let style = GetWindowLongW(fg, GWL_STYLE) as u32;
        let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0;
        !has_caption
    }
}

unsafe fn is_shell_desktop_window(hwnd: HWND) -> bool {
    let mut buf = [0u16; 64];
    let len = GetClassNameW(hwnd, &mut buf);
    if len <= 0 {
        return false;
    }
    let class_name = String::from_utf16_lossy(&buf[..len as usize]);
    matches!(
        class_name.as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}

unsafe fn foreground_process_name(hwnd: HWND) -> Option<String> {
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 {
        return None;
    }
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let guard = HandleGuard(handle);

    let mut buf = [0u16; 260];
    let mut size = buf.len() as u32;
    QueryFullProcessImageNameW(
        guard.0,
        PROCESS_NAME_WIN32,
        PWSTR(buf.as_mut_ptr()),
        &mut size,
    )
    .ok()?;
    let full = String::from_utf16_lossy(&buf[..size as usize]);
    Path::new(&full)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
}

struct DesktopExposeProbe {
    self_hwnd_raw: isize,
    has_blocking_window: bool,
}

/// 检测当前是否处于“所有普通窗口均已最小化/隐藏、纯桌面壁纸露出”状态，供壁纸欣赏模式使用。
pub fn is_desktop_exposed(self_hwnd_raw: isize) -> bool {
    let mut probe = DesktopExposeProbe {
        self_hwnd_raw,
        has_blocking_window: false,
    };
    // SAFETY: EnumWindows 同步回调，probe 在调用期间保持有效。
    unsafe {
        let ptr = &mut probe as *mut DesktopExposeProbe as isize;
        let _ = EnumWindows(Some(enum_expose_proc), LPARAM(ptr));
    }
    !probe.has_blocking_window
}

unsafe extern "system" fn enum_expose_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let probe = &mut *(lparam.0 as *mut DesktopExposeProbe);
    if hwnd.0 as isize == probe.self_hwnd_raw {
        return BOOL(1);
    }
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return BOOL(1);
    }

    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
        return BOOL(1);
    }

    // 跳过被 DWM 隐匿（例如其他虚拟桌面或后台 UWP 挂起态）的窗口
    let mut cloaked = 0u32;
    if DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        (&mut cloaked as *mut u32).cast(),
        size_of::<u32>() as u32,
    )
    .is_ok()
        && cloaked != 0
    {
        return BOOL(1);
    }

    let mut rc = RECT::default();
    if GetWindowRect(hwnd, &mut rc).is_err()
        || (rc.right - rc.left) < 80
        || (rc.bottom - rc.top) < 60
    {
        return BOOL(1);
    }

    let mut buf = [0u16; 64];
    let len = GetClassNameW(hwnd, &mut buf);
    if len > 0 {
        let cname = String::from_utf16_lossy(&buf[..len as usize]);
        if matches!(
            cname.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Windows.UI.Core.CoreWindow"
                | "EdgeWaveOverlayWindow"
                | "XamlExplorerHostIslandWindow"
                | "Shell_InputSwitchTopLevelWindow"
        ) {
            return BOOL(1);
        }
    }

    probe.has_blocking_window = true;
    BOOL(0)
}

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv_mix_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn rects_intersect(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.2 && a.2 > b.0 && a.1 < b.3 && a.3 > b.1
}

fn mix_window_rect(hash: u64, hwnd_id: usize, rc: (i32, i32, i32, i32)) -> u64 {
    let h = fnv_mix_bytes(hash, &(hwnd_id as u64).to_le_bytes());
    let h = fnv_mix_bytes(h, &rc.0.to_le_bytes());
    let h = fnv_mix_bytes(h, &rc.1.to_le_bytes());
    let h = fnv_mix_bytes(h, &rc.2.to_le_bytes());
    fnv_mix_bytes(h, &rc.3.to_le_bytes())
}

/// 跟踪面板后方窗口 Z 序与几何指纹，带变化防抖与矩形基线重置。
#[derive(Debug, Default)]
pub struct BackdropSceneTracker {
    last_rect: Option<(i32, i32, i32, i32)>,
    last_fp: Option<u64>,
    pending_emit_at: Option<Instant>,
}

impl BackdropSceneTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.last_rect = None;
        self.last_fp = None;
        self.pending_emit_at = None;
    }

    pub fn observe(
        &mut self,
        now: Instant,
        rect_px: (i32, i32, i32, i32),
        fp: u64,
        settle_delay: Duration,
    ) -> bool {
        if self.last_rect != Some(rect_px) {
            self.last_rect = Some(rect_px);
            self.last_fp = Some(fp);
            self.pending_emit_at = None;
            return false;
        }
        if self.last_fp != Some(fp) {
            self.last_fp = Some(fp);
            self.pending_emit_at = Some(now + settle_delay);
            return false;
        }
        if self.pending_emit_at.is_some_and(|due| now >= due) {
            self.pending_emit_at = None;
            return true;
        }
        false
    }
}

struct SceneProbe {
    rect_px: (i32, i32, i32, i32),
    self_pid: u32,
    hash: u64,
}

/// 计算与 `rect_px` 相交的外部可见顶层窗口 Z 序与矩形指纹，用于识别背后窗口切换/最小化/关闭。
pub fn backdrop_scene_fingerprint(rect_px: (i32, i32, i32, i32)) -> u64 {
    if rect_px.2 <= rect_px.0 || rect_px.3 <= rect_px.1 {
        return FNV_OFFSET_BASIS;
    }
    let mut probe = SceneProbe {
        rect_px,
        self_pid: std::process::id(),
        hash: FNV_OFFSET_BASIS,
    };
    // SAFETY: EnumWindows 同步回调，probe 在调用期间保持有效。
    unsafe {
        let ptr = &mut probe as *mut SceneProbe as isize;
        let _ = EnumWindows(Some(enum_scene_proc), LPARAM(ptr));
    }
    probe.hash
}

struct IntersectProbe {
    rect_px: (i32, i32, i32, i32),
    self_pid: u32,
    found: bool,
}

/// 判断 `rect_px` 区域下是否存在非本进程、可见、非最小化、非隐匿的外部普通窗口。
pub fn has_external_window_intersecting(rect_px: (i32, i32, i32, i32)) -> bool {
    if rect_px.2 <= rect_px.0 || rect_px.3 <= rect_px.1 {
        return false;
    }
    let mut probe = IntersectProbe {
        rect_px,
        self_pid: std::process::id(),
        found: false,
    };
    // SAFETY: EnumWindows 同步回调，probe 在调用期间保持有效。
    unsafe {
        let ptr = &mut probe as *mut IntersectProbe as isize;
        let _ = EnumWindows(Some(enum_intersect_proc), LPARAM(ptr));
    }
    probe.found
}

unsafe fn external_normal_window_rect(hwnd: HWND, self_pid: u32) -> Option<(i32, i32, i32, i32)> {
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == self_pid {
        return None;
    }
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return None;
    }
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
        return None;
    }
    let mut cloaked = 0u32;
    if DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        (&mut cloaked as *mut u32).cast(),
        size_of::<u32>() as u32,
    )
    .is_ok()
        && cloaked != 0
    {
        return None;
    }
    let mut buf = [0u16; 64];
    let len = GetClassNameW(hwnd, &mut buf);
    if len > 0 {
        let cname = String::from_utf16_lossy(&buf[..len as usize]);
        if matches!(
            cname.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Shell_InputSwitchTopLevelWindow"
        ) {
            return None;
        }
    }
    let mut rc = RECT::default();
    if GetWindowRect(hwnd, &mut rc).is_err() {
        return None;
    }
    Some((rc.left, rc.top, rc.right, rc.bottom))
}

unsafe extern "system" fn enum_intersect_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let probe = &mut *(lparam.0 as *mut IntersectProbe);
    if let Some(win_rc) = external_normal_window_rect(hwnd, probe.self_pid) {
        if rects_intersect(win_rc, probe.rect_px) {
            probe.found = true;
            return BOOL(0);
        }
    }
    BOOL(1)
}

unsafe extern "system" fn enum_scene_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let probe = &mut *(lparam.0 as *mut SceneProbe);
    if let Some(win_rc) = external_normal_window_rect(hwnd, probe.self_pid) {
        if rects_intersect(win_rc, probe.rect_px) {
            probe.hash = mix_window_rect(probe.hash, hwnd.0 as usize, win_rc);
        }
    }
    BOOL(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rects_intersect_handles_overlap_touch_and_disjoint() {
        let panel = (1560, 0, 1920, 1080);
        assert!(rects_intersect((0, 0, 1600, 900), panel));
        assert!(!rects_intersect((0, 0, 1560, 900), panel));
        assert!(!rects_intersect((0, 0, 1200, 900), panel));
        assert!(!rects_intersect((1560, 1080, 1920, 1120), panel));
        assert!(rects_intersect((1560, 1079, 1920, 1120), panel));
    }

    #[test]
    fn backdrop_scene_tracker_debounces_resets_baseline_and_fires_once() {
        let t0 = Instant::now();
        let delay = Duration::from_millis(320);
        let rect_base = (1560, 0, 1920, 1080);
        let rect_wide = (1300, 0, 1920, 1080);
        let mut tracker = BackdropSceneTracker::new();

        // 初始基线不触发
        assert!(!tracker.observe(t0, rect_base, 100, delay));
        assert!(!tracker.observe(t0 + Duration::from_millis(50), rect_base, 100, delay));

        // 指纹变化后 settle_delay 前不触发
        let t1 = t0 + Duration::from_millis(100);
        assert!(!tracker.observe(t1, rect_base, 200, delay));
        assert!(!tracker.observe(t1 + Duration::from_millis(200), rect_base, 200, delay));

        // 连续变化重置防抖
        let t2 = t1 + Duration::from_millis(250);
        assert!(!tracker.observe(t2, rect_base, 300, delay));
        assert!(!tracker.observe(t2 + Duration::from_millis(319), rect_base, 300, delay));

        // 到期触发一次，随后不重复触发
        assert!(tracker.observe(t2 + Duration::from_millis(320), rect_base, 300, delay));
        assert!(!tracker.observe(t2 + Duration::from_millis(500), rect_base, 300, delay));

        // rect_px 变化（如 360↔620 扩宽）重设基线不误触发
        assert!(!tracker.observe(t2 + Duration::from_millis(600), rect_wide, 999, delay));
        assert!(!tracker.observe(t2 + Duration::from_millis(1000), rect_wide, 999, delay));

        // reset() 清空状态后再次观察视为新基线
        let t3 = t2 + Duration::from_millis(1100);
        assert!(!tracker.observe(t3, rect_wide, 1000, delay));
        tracker.reset();
        assert!(!tracker.observe(t3 + Duration::from_millis(400), rect_wide, 1000, delay));
        assert!(!tracker.observe(t3 + Duration::from_millis(800), rect_wide, 1000, delay));
    }
}
