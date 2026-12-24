//! 平台层普通桌面应用「已运行则切回窗口」安全枚举与前台激活（零常驻定时器 / 零线程）。

use super::app_scanner;
use crate::core::config;
use crate::core::logger;
use crate::core::window_switch::{
    classify_switch_target, exe_paths_match, normalize_exe_path_key, should_try_switch_to_running,
    SwitchTargetResolution,
};
use std::mem::size_of;
use std::path::Path;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, BOOL, HANDLE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GetClassNameW, GetWindowLongW, GetWindowRect,
    GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow,
    ShowWindow, GWL_EXSTYLE, SW_RESTORE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};

const MIN_WINDOW_DIM_PX: i32 = 40;

struct HandleGuard(HANDLE);

impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 当前守卫独占该进程句柄，析构时只关闭一次。
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// 解析可供切窗精确匹配的规范化 `.exe` 路径；带参数 `.lnk`、`.url`、文档、目录与 UWP 一律返回 `None`。
pub fn resolve_switchable_exe(target: &str) -> Option<String> {
    let expanded = config::expand_env_vars(target);
    let is_dir = Path::new(&expanded).is_dir();
    match classify_switch_target(true, false, false, false, is_dir, &expanded, None) {
        SwitchTargetResolution::EligibleExe => normalize_exe_path_key(&expanded),
        SwitchTargetResolution::EligibleShortcut => {
            let (resolved, args) = app_scanner::resolve_shortcut_target(&expanded);
            let exe = resolved?;
            let target_is_dir = Path::new(&exe).is_dir();
            if !should_try_switch_to_running(
                true,
                false,
                false,
                false,
                target_is_dir,
                &exe,
                args.as_deref(),
            ) {
                return None;
            }
            normalize_exe_path_key(&exe)
        }
        SwitchTargetResolution::ShortcutWithArgs
        | SwitchTargetResolution::UnsupportedNonExe
        | SwitchTargetResolution::DisabledOrBypassed => None,
    }
}

struct WindowMatchProbe {
    target_exe: String,
    self_pid: u32,
    exclude_hwnds: Vec<isize>,
    matched: Option<HWND>,
}

/// 按系统 Z 序从前到后查找首个匹配的运行中普通应用窗口并尝试切回前台。
///
/// 未命中、存在启动参数、或受 UIPI/系统前台限制无法激活时安全返回 `false`，交由原启动器正常拉起。
pub fn try_switch_to_running_window(target: &str, exclude_hwnds: &[HWND]) -> bool {
    let Some(target_exe) = resolve_switchable_exe(target) else {
        return false;
    };
    let mut probe = WindowMatchProbe {
        target_exe,
        self_pid: std::process::id(),
        exclude_hwnds: exclude_hwnds.iter().map(|h| h.0 as isize).collect(),
        matched: None,
    };

    // SAFETY: EnumWindows 同步回调，probe 在调用期间保持有效。
    unsafe {
        let _ = EnumWindows(
            Some(enum_switch_target_proc),
            LPARAM(&mut probe as *mut WindowMatchProbe as isize),
        );
    }

    let Some(hwnd) = probe.matched else {
        return false;
    };
    let shown = logger::redact_path(target);

    // SAFETY: 仅恢复并尝试激活命中的外部顶层应用窗口；高权限 UIPI 拒绝时返回 false 并安全回退。
    unsafe {
        let was_iconic = IsIconic(hwnd).as_bool();
        if was_iconic {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = BringWindowToTop(hwnd);
        if SetForegroundWindow(hwnd).as_bool() {
            logger::info(&format!("已切回运行中窗口: {shown}"));
            true
        } else if was_iconic && !IsIconic(hwnd).as_bool() {
            logger::info(&format!("运行中窗口已从最小化状态还原（前台激活未获确认）: {shown}"));
            true
        } else {
            logger::info(&format!(
                "切回运行中窗口未获前台激活（可能受 UIPI 限制），已回退正常启动: {shown}"
            ));
            false
        }
    }
}

fn is_ignored_window_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "TopLevelWindowForOverflowXamlIsland"
            | "NotifyIconOverflowWindow"
            | "Shell_InputSwitchTopLevelWindow"
            | "Windows.UI.Core.CoreWindow"
            | "EdgeWaveOverlayWindow"
            | "EdgeWaveSettingsWindow"
            | "XamlExplorerHostIslandWindow"
    )
}

unsafe fn is_dwm_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    let ptr = (&mut cloaked as *mut u32).cast();
    DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, ptr, size_of::<u32>() as u32).is_ok() && cloaked != 0
}

unsafe fn query_process_exe_path(pid: u32) -> Option<String> {
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let guard = HandleGuard(handle);
    let mut buf = [0u16; 1024];
    let mut size = buf.len() as u32;
    QueryFullProcessImageNameW(
        guard.0,
        PROCESS_NAME_WIN32,
        PWSTR(buf.as_mut_ptr()),
        &mut size,
    )
    .ok()?;
    Some(String::from_utf16_lossy(&buf[..size as usize]))
}

unsafe extern "system" fn enum_switch_target_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let probe = &mut *(lparam.0 as *mut WindowMatchProbe);
    if probe.exclude_hwnds.contains(&(hwnd.0 as isize)) {
        return BOOL(1);
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 || pid == probe.self_pid {
        return BOOL(1);
    }
    if !IsWindowVisible(hwnd).as_bool() || is_dwm_cloaked(hwnd) {
        return BOOL(1);
    }
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    let tool_only = (ex_style & WS_EX_TOOLWINDOW.0) != 0 && (ex_style & WS_EX_APPWINDOW.0) == 0;
    if tool_only || (ex_style & (WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0)) != 0 {
        return BOOL(1);
    }

    let mut class_buf = [0u16; 64];
    let class_len = GetClassNameW(hwnd, &mut class_buf);
    if class_len > 0 {
        let class_name = String::from_utf16_lossy(&class_buf[..class_len as usize]);
        if is_ignored_window_class(&class_name) {
            return BOOL(1);
        }
    }

    if GetWindowTextLengthW(hwnd) <= 0 {
        return BOOL(1);
    }
    if !IsIconic(hwnd).as_bool() {
        let mut rc = RECT::default();
        if GetWindowRect(hwnd, &mut rc).is_err()
            || (rc.right - rc.left) <= MIN_WINDOW_DIM_PX
            || (rc.bottom - rc.top) <= MIN_WINDOW_DIM_PX
        {
            return BOOL(1);
        }
    }

    if let Some(candidate_exe) = query_process_exe_path(pid) {
        if exe_paths_match(&candidate_exe, &probe.target_exe) {
            probe.matched = Some(hwnd);
            return BOOL(0);
        }
    }
    BOOL(1)
}
