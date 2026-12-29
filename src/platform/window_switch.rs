//! 平台层普通桌面应用「已运行则切回窗口」安全枚举与前台激活（零常驻定时器 / 零线程）。

use super::app_scanner;
use crate::core::config;
use crate::core::logger;
use crate::core::window_switch::{
    classify_switch_target, normalize_exe_path_key, should_try_switch_to_running,
    SwitchTargetResolution, WindowCandidate, WindowCycleState,
};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, BOOL, HANDLE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW,
    GetWindowRect, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    SetForegroundWindow, ShowWindow, GWL_EXSTYLE, GW_OWNER, SW_RESTORE, WS_EX_APPWINDOW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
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

struct RunningKeysProbe {
    self_pid: u32,
    exclude_hwnds: Vec<isize>,
    pid_cache: HashMap<u32, Option<String>>,
    keys: HashSet<String>,
}

/// 单次只读 `EnumWindows` 收集当前全部符合过滤条件的顶层应用窗口规范化 `.exe` 键（零定时器 / 零线程）。
pub fn collect_running_exe_keys(exclude_hwnds: &[HWND]) -> HashSet<String> {
    let mut probe = RunningKeysProbe {
        self_pid: std::process::id(),
        exclude_hwnds: exclude_hwnds.iter().map(|h| h.0 as isize).collect(),
        pid_cache: HashMap::new(),
        keys: HashSet::new(),
    };
    // SAFETY: EnumWindows 同步回调，probe 在调用期间保持有效且仅单线程访问。
    unsafe {
        let _ = EnumWindows(
            Some(enum_running_keys_proc),
            LPARAM(&mut probe as *mut RunningKeysProbe as isize),
        );
    }
    probe.keys
}

struct WindowMatchProbe {
    target_exe: String,
    self_pid: u32,
    exclude_hwnds: Vec<isize>,
    pid_cache: HashMap<u32, Option<String>>,
    candidates: Vec<WindowCandidate>,
}

/// 切回已有运行窗口的结果分类（区分同权限未确认前台锁与未命中/UIPI 拦截）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowSwitchOutcome {
    Switched,
    FocusedUnconfirmedSamePrivilege,
    NotSwitched,
}

/// 按系统 Z 序收集全部匹配的运行中普通应用窗口，并通过轮切状态机激活目标窗口。
///
/// 未命中、存在启动参数、或受 UIPI/系统前台限制无法激活时安全返回 `false` 且不污染 `cycle_state`。
#[allow(dead_code)]
pub fn try_switch_to_running_window(
    target: &str,
    cached_exe_key: Option<&str>,
    exclude_hwnds: &[HWND],
    active_fg_hwnd: Option<HWND>,
    cycle_state: &mut WindowCycleState,
) -> bool {
    try_switch_to_running_window_ex(
        target,
        cached_exe_key,
        exclude_hwnds,
        active_fg_hwnd,
        cycle_state,
        false,
    ) == WindowSwitchOutcome::Switched
}

/// 与 [`try_switch_to_running_window`] 相同，但保留「同权限非最小化窗口前台锁未确认」状态，
/// 供工作区齐发定时器驱动的后续项避免重复拉起新实例。
pub fn try_switch_to_running_window_ex(
    target: &str,
    cached_exe_key: Option<&str>,
    exclude_hwnds: &[HWND],
    active_fg_hwnd: Option<HWND>,
    cycle_state: &mut WindowCycleState,
    allow_unconfirmed_switch: bool,
) -> WindowSwitchOutcome {
    let Some(target_exe) = cached_exe_key
        .and_then(normalize_exe_path_key)
        .or_else(|| resolve_switchable_exe(target))
    else {
        return WindowSwitchOutcome::NotSwitched;
    };
    let exclude_raw: Vec<isize> = exclude_hwnds.iter().map(|h| h.0 as isize).collect();
    let mut probe = WindowMatchProbe {
        target_exe: target_exe.clone(),
        self_pid: std::process::id(),
        exclude_hwnds: exclude_raw.clone(),
        pid_cache: HashMap::new(),
        candidates: Vec::new(),
    };

    // SAFETY: EnumWindows 同步回调，probe 在调用期间保持有效且仅单线程访问。
    unsafe {
        let _ = EnumWindows(
            Some(enum_switch_target_proc),
            LPARAM(&mut probe as *mut WindowMatchProbe as isize),
        );
    }

    let normalize_fg = |h: HWND| -> Option<isize> {
        let raw = h.0 as isize;
        (!h.0.is_null() && !exclude_raw.contains(&raw)).then_some(raw)
    };
    let active_fg_raw = active_fg_hwnd.and_then(normalize_fg).or_else(|| {
        // SAFETY: 只读查询当前前台窗口句柄，用于判断目标应用是否已在前台。
        normalize_fg(unsafe { GetForegroundWindow() })
    });

    let Some((hwnd_raw, next_cycle_state)) =
        cycle_state.plan_next_window(&target_exe, &probe.candidates, active_fg_raw)
    else {
        return WindowSwitchOutcome::NotSwitched;
    };
    let total = probe.candidates.len();
    let hwnd = HWND(hwnd_raw as *mut c_void);
    let shown = logger::redact_path(target);

    // SAFETY: 仅恢复并尝试激活命中的外部顶层应用窗口；高权限 UIPI 拒绝时返回 NotSwitched 并安全回退。
    unsafe {
        let was_iconic = IsIconic(hwnd).as_bool();
        if was_iconic {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let bring_ok = BringWindowToTop(hwnd).is_ok();
        if SetForegroundWindow(hwnd).as_bool() {
            *cycle_state = next_cycle_state;
            if total > 1 {
                logger::info(&format!("已轮切至运行中窗口（共 {total} 个窗口）: {shown}"));
            } else {
                logger::info(&format!("已切回运行中窗口: {shown}"));
            }
            WindowSwitchOutcome::Switched
        } else if was_iconic && !IsIconic(hwnd).as_bool() {
            *cycle_state = next_cycle_state;
            if total > 1 {
                logger::info(&format!(
                    "运行中窗口已从最小化状态还原并轮切（前台激活未获确认，共 {total} 个窗口）: {shown}"
                ));
            } else {
                logger::info(&format!(
                    "运行中窗口已从最小化状态还原（前台激活未获确认）: {shown}"
                ));
            }
            WindowSwitchOutcome::Switched
        } else if !was_iconic && bring_ok && can_open_process_same_privilege(hwnd) {
            if allow_unconfirmed_switch {
                *cycle_state = next_cycle_state;
                logger::info(&format!(
                    "运行中窗口已置顶（同权限前台激活未获确认，共 {total} 个窗口）: {shown}"
                ));
                WindowSwitchOutcome::FocusedUnconfirmedSamePrivilege
            } else {
                WindowSwitchOutcome::NotSwitched
            }
        } else {
            logger::info(&format!(
                "切回运行中窗口未获前台激活（可能受 UIPI 限制），已回退正常启动: {shown}"
            ));
            WindowSwitchOutcome::NotSwitched
        }
    }
}

unsafe fn can_open_process_same_privilege(hwnd: HWND) -> bool {
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 {
        return false;
    }
    OpenProcess(PROCESS_QUERY_INFORMATION, false, pid)
        .ok()
        .map(HandleGuard)
        .is_some()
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

/// # Safety
/// 调用方须传入由 `EnumWindows` 提供的顶层窗口句柄。
unsafe fn inspect_candidate_window(
    hwnd: HWND,
    self_pid: u32,
    exclude_hwnds: &[isize],
) -> Option<(u32, bool)> {
    if exclude_hwnds.contains(&(hwnd.0 as isize)) {
        return None;
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 || pid == self_pid {
        return None;
    }
    if !IsWindowVisible(hwnd).as_bool() || is_dwm_cloaked(hwnd) {
        return None;
    }
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    let tool_only = (ex_style & WS_EX_TOOLWINDOW.0) != 0 && (ex_style & WS_EX_APPWINDOW.0) == 0;
    if tool_only || (ex_style & (WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0)) != 0 {
        return None;
    }
    let has_owner = GetWindow(hwnd, GW_OWNER)
        .ok()
        .is_some_and(|owner| !owner.0.is_null());
    if has_owner && (ex_style & WS_EX_APPWINDOW.0) == 0 {
        return None;
    }

    let mut class_buf = [0u16; 64];
    let class_len = GetClassNameW(hwnd, &mut class_buf);
    if class_len > 0 {
        let class_name = String::from_utf16_lossy(&class_buf[..class_len as usize]);
        if is_ignored_window_class(&class_name) {
            return None;
        }
    }

    if GetWindowTextLengthW(hwnd) <= 0 {
        return None;
    }
    let is_iconic = IsIconic(hwnd).as_bool();
    if !is_iconic {
        let mut rc = RECT::default();
        if GetWindowRect(hwnd, &mut rc).is_err()
            || (rc.right - rc.left) <= MIN_WINDOW_DIM_PX
            || (rc.bottom - rc.top) <= MIN_WINDOW_DIM_PX
        {
            return None;
        }
    }
    Some((pid, is_iconic))
}

/// # Safety
/// 同一次枚举内按 PID 缓存进程可执行文件规范化键，减少重复 `OpenProcess`。
unsafe fn cached_normalized_exe(
    pid: u32,
    cache: &mut HashMap<u32, Option<String>>,
) -> Option<&str> {
    cache
        .entry(pid)
        .or_insert_with(|| query_process_exe_path(pid).and_then(|p| normalize_exe_path_key(&p)))
        .as_deref()
}

unsafe extern "system" fn enum_running_keys_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let probe = &mut *(lparam.0 as *mut RunningKeysProbe);
    let Some((pid, _)) = inspect_candidate_window(hwnd, probe.self_pid, &probe.exclude_hwnds)
    else {
        return BOOL(1);
    };
    if let Some(exe_key) = cached_normalized_exe(pid, &mut probe.pid_cache) {
        if !probe.keys.contains(exe_key) {
            probe.keys.insert(exe_key.to_string());
        }
    }
    BOOL(1)
}

unsafe extern "system" fn enum_switch_target_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let probe = &mut *(lparam.0 as *mut WindowMatchProbe);
    let Some((pid, is_iconic)) =
        inspect_candidate_window(hwnd, probe.self_pid, &probe.exclude_hwnds)
    else {
        return BOOL(1);
    };
    if cached_normalized_exe(pid, &mut probe.pid_cache) == Some(probe.target_exe.as_str()) {
        probe.candidates.push(WindowCandidate {
            hwnd_raw: hwnd.0 as isize,
            is_iconic,
        });
    }
    BOOL(1)
}
