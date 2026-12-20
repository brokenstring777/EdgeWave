use std::mem::size_of;
use std::path::Path;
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
