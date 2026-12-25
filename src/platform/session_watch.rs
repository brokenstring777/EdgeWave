//! 零新依赖的 Windows 会话锁屏/解锁通知注册与电源广播常量（M23）。
//!
//! 通过 `LoadLibraryExW("wtsapi32.dll", ..., LOAD_LIBRARY_SEARCH_SYSTEM32)` + `GetProcAddress` 动态解析
//! `WTSRegisterSessionNotification` / `WTSUnRegisterSessionNotification`，
//! 无需修改 `Cargo.toml` 的 `windows` features；环境缺少 DLL 或服务未启时优雅降级。

use crate::core::logger;
use windows::core::{s, w};
use windows::Win32::Foundation::{FreeLibrary, GetLastError, BOOL, HMODULE, HWND};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};

/// Win32 电源广播消息。
pub const WM_POWERBROADCAST: u32 = 0x0218;
/// 系统即将挂起（睡眠/休眠）。
pub const PBT_APMSUSPEND: usize = 0x0004;
/// 用户主动触发从挂起恢复。
pub const PBT_APMRESUMESUSPEND: usize = 0x0007;
/// 系统电源状态（插电 / 电池 / 节能模式）变化。
pub const PBT_APMPOWERSTATUSCHANGE: usize = 0x000A;
/// 系统从挂起自动恢复（无论是否由用户触发）。
pub const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;

/// Win32 会话状态变化消息（需通过 `WTSRegisterSessionNotification` 注册）。
pub const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
/// 当前用户会话已锁屏（如 `Win+L`）。
pub const WTS_SESSION_LOCK: usize = 0x7;
/// 当前用户会话已解锁。
pub const WTS_SESSION_UNLOCK: usize = 0x8;

/// 仅接收当前桌面会话通知。
const NOTIFY_FOR_THIS_SESSION: u32 = 0;

type WtsRegisterFn = unsafe extern "system" fn(HWND, u32) -> BOOL;
type WtsUnregisterFn = unsafe extern "system" fn(HWND) -> BOOL;

/// `LoadLibraryExW` 临时守卫：注册任一步提前失败时自动 `FreeLibrary`，杜绝句柄泄漏。
struct ModuleGuard(HMODULE);

impl ModuleGuard {
    fn into_raw(mut self) -> HMODULE {
        let raw = self.0;
        self.0 = HMODULE::default();
        raw
    }
}

impl Drop for ModuleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 成对释放 LoadLibraryExW 返回的模块句柄。
            unsafe {
                let _ = FreeLibrary(self.0);
            }
            self.0 = HMODULE::default();
        }
    }
}

/// RAII 会话锁屏通知守卫：`Drop` 时先注销通知，再释放 `wtsapi32.dll`。
pub struct SessionWatchGuard {
    hwnd: HWND,
    hmodule: HMODULE,
    unregister_fn: WtsUnregisterFn,
    registered: bool,
}

impl SessionWatchGuard {
    /// 为目标窗口注册 `WM_WTSSESSION_CHANGE` 通知；任一步失败记录警告并返回 `None`。
    pub fn register(hwnd: HWND) -> Option<Self> {
        if hwnd.0.is_null() {
            logger::warn("跳过 WTS 会话锁屏监听注册：窗口句柄为空");
            return None;
        }

        // SAFETY: 仅从 System32 安全加载系统库 wtsapi32.dll 防 DLL 劫持，校验导出符号后按精确 Win32 stdcall 签名调用。
        unsafe {
            let hmodule =
                match LoadLibraryExW(w!("wtsapi32.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) {
                    Ok(h) if !h.is_invalid() => ModuleGuard(h),
                    Ok(_) => {
                        logger::warn(
                            "LoadLibraryExW(wtsapi32.dll) 返回空句柄，降级禁用锁屏即刻深休眠",
                        );
                        return None;
                    }
                    Err(err) => {
                        logger::warn(&format!(
                            "加载 wtsapi32.dll (System32) 失败，降级禁用锁屏即刻深休眠: {err}"
                        ));
                        return None;
                    }
                };

            let Some(reg_proc) = GetProcAddress(hmodule.0, s!("WTSRegisterSessionNotification"))
            else {
                logger::warn(
                    "wtsapi32.dll 缺少 WTSRegisterSessionNotification 导出，降级禁用锁屏监听",
                );
                return None;
            };
            let Some(unreg_proc) =
                GetProcAddress(hmodule.0, s!("WTSUnRegisterSessionNotification"))
            else {
                logger::warn(
                    "wtsapi32.dll 缺少 WTSUnRegisterSessionNotification 导出，降级禁用锁屏监听",
                );
                return None;
            };

            // SAFETY: 两个导出函数均来自系统 wtsapi32.dll，严格匹配 Win32 ABI 签名。
            let register_fn: WtsRegisterFn =
                std::mem::transmute::<unsafe extern "system" fn() -> isize, WtsRegisterFn>(
                    reg_proc,
                );
            let unregister_fn: WtsUnregisterFn =
                std::mem::transmute::<unsafe extern "system" fn() -> isize, WtsUnregisterFn>(
                    unreg_proc,
                );

            if !register_fn(hwnd, NOTIFY_FOR_THIS_SESSION).as_bool() {
                let code = GetLastError().0;
                logger::warn(&format!(
                    "WTSRegisterSessionNotification 注册失败 (Win32 error={code})，降级禁用锁屏监听"
                ));
                return None;
            }

            Some(Self {
                hwnd,
                hmodule: hmodule.into_raw(),
                unregister_fn,
                registered: true,
            })
        }
    }
}

impl Drop for SessionWatchGuard {
    fn drop(&mut self) {
        if self.registered {
            self.registered = false;
            // SAFETY: unregister_fn 指向尚未卸载的 wtsapi32.dll，在 FreeLibrary 之前注销通知。
            unsafe {
                let _ = (self.unregister_fn)(self.hwnd);
            }
        }
        if !self.hmodule.is_invalid() {
            // SAFETY: 成对释放 LoadLibraryExW 获取的 wtsapi32.dll 模块句柄。
            unsafe {
                let _ = FreeLibrary(self.hmodule);
            }
            self.hmodule = HMODULE::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win32_session_and_power_constants_match_sdk_values() {
        assert_eq!(WM_POWERBROADCAST, 0x0218);
        assert_eq!(PBT_APMSUSPEND, 0x0004);
        assert_eq!(PBT_APMRESUMESUSPEND, 0x0007);
        assert_eq!(PBT_APMPOWERSTATUSCHANGE, 0x000A);
        assert_eq!(PBT_APMRESUMEAUTOMATIC, 0x0012);
        assert_eq!(WM_WTSSESSION_CHANGE, 0x02B1);
        assert_eq!(WTS_SESSION_LOCK, 0x7);
        assert_eq!(WTS_SESSION_UNLOCK, 0x8);
    }

    #[test]
    fn register_rejects_null_hwnd_cleanly() {
        assert!(SessionWatchGuard::register(HWND::default()).is_none());
    }

    #[test]
    fn register_invalid_hwnd_cleans_up_loaded_library_gracefully() {
        let bogus = HWND(std::ptr::without_provenance_mut(0x1));
        assert!(SessionWatchGuard::register(bogus).is_none());
    }

    #[test]
    fn register_and_unregister_roundtrip_on_hidden_window() {
        use windows::Win32::Foundation::{ERROR_CLASS_ALREADY_EXISTS, LPARAM, LRESULT, WPARAM};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, WNDCLASSEXW,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
        };

        unsafe extern "system" fn test_wts_wnd_proc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }

        // SAFETY: 创建临时隐藏窗口测试 wtsapi32.dll 注册与 Drop 注销 + FreeLibrary 闭环。
        unsafe {
            let hinstance = GetModuleHandleW(None).expect("GetModuleHandleW");
            let class_name = w!("EdgeWaveWtsTestWindow");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(test_wts_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            let reg = RegisterClassExW(&wc);
            assert!(reg != 0 || GetLastError() == ERROR_CLASS_ALREADY_EXISTS);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class_name,
                w!("EdgeWaveWtsTest"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                hinstance,
                None,
            )
            .expect("CreateWindowExW 应成功");
            // 无论 TermService 是否启用都不应 panic；若注册成功则在窗口销毁前 drop 触发注销与 FreeLibrary
            let guard = SessionWatchGuard::register(hwnd);
            drop(guard);
            let _ = DestroyWindow(hwnd);
        }
    }
}
