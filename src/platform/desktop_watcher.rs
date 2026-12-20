use crate::core::logger;
use crate::core::model::AppEvent;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread::{self, JoinHandle};
use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM};
use windows::Win32::Storage::FileSystem::{
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
    FILE_NOTIFY_CHANGE_ATTRIBUTES, FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME,
    FILE_NOTIFY_CHANGE_LAST_WRITE,
};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, INFINITE};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

const DEBOUNCE_MS: u32 = 400;

/// RAII 封装：确保退出时关闭目录监听句柄。
struct ChangeHandleGuard(HANDLE);

impl Drop for ChangeHandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 当前结构体独占该变更通知句柄，析构时配对关闭一次。
            unsafe {
                let _ = FindCloseChangeNotification(self.0);
            }
        }
    }
}

/// RAII 封装：确保退出时关闭事件内核句柄。
struct EventHandleGuard(HANDLE);

impl Drop for EventHandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 当前结构体独占该事件句柄，析构时关闭一次。
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// 桌面双目录（个人桌面 + 公共桌面）事件驱动监听器。
/// 使用 `FindFirstChangeNotificationW + WaitForMultipleObjects`，静默期零轮询 0% CPU；
/// 即使 Windows 勾选“隐藏桌面图标”，目录内的增删改与重命名依然实时同步。
pub struct DesktopWatcherHandle {
    stop_event_raw: isize,
    join: Option<JoinHandle<()>>,
}

impl DesktopWatcherHandle {
    pub fn spawn(
        hwnd_raw: isize,
        wake_msg: u32,
        event_tx: Sender<AppEvent>,
        dirs: Vec<PathBuf>,
    ) -> Self {
        if dirs.is_empty() {
            return Self {
                stop_event_raw: 0,
                join: None,
            };
        }

        // SAFETY: 创建匿名手动重置退出事件，由主线程 Drop 时触发唤醒监听线程。
        let stop_event = match unsafe { CreateEventW(None, true, false, None) } {
            Ok(h) => h,
            Err(err) => {
                logger::warn(&format!("创建桌面目录监听退出事件失败: {err}"));
                return Self {
                    stop_event_raw: 0,
                    join: None,
                };
            }
        };

        let stop_raw = stop_event.0 as isize;
        let join = thread::spawn(move || {
            let stop_guard = EventHandleGuard(HANDLE(stop_raw as *mut _));
            watch_loop(stop_guard.0, hwnd_raw, wake_msg, event_tx, dirs);
        });

        Self {
            stop_event_raw: stop_raw,
            join: Some(join),
        }
    }
}

impl Drop for DesktopWatcherHandle {
    fn drop(&mut self) {
        if self.stop_event_raw != 0 {
            // SAFETY: stop_event 句柄生命周期由后台线程的 EventHandleGuard 持有，在 join() 返回前一直有效。
            unsafe {
                let _ = SetEvent(HANDLE(self.stop_event_raw as *mut _));
            }
        }
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

fn watch_loop(
    stop_event: HANDLE,
    hwnd_raw: isize,
    wake_msg: u32,
    event_tx: Sender<AppEvent>,
    dirs: Vec<PathBuf>,
) {
    let filter = FILE_NOTIFY_CHANGE_FILE_NAME
        | FILE_NOTIFY_CHANGE_DIR_NAME
        | FILE_NOTIFY_CHANGE_ATTRIBUTES
        | FILE_NOTIFY_CHANGE_LAST_WRITE;

    let mut guards: Vec<ChangeHandleGuard> = Vec::new();
    let mut watched_labels: Vec<String> = Vec::new();

    for dir in &dirs {
        let wide = HSTRING::from(dir.as_os_str());
        // SAFETY: 对存在的本地目录注册系统文件变更通知，句柄装入 RAII ChangeHandleGuard。
        match unsafe { FindFirstChangeNotificationW(&wide, false, filter) } {
            Ok(h) if !h.is_invalid() => {
                guards.push(ChangeHandleGuard(h));
                watched_labels.push(dir.to_string_lossy().into_owned());
            }
            Ok(_) => {
                logger::warn(&format!(
                    "注册桌面目录监听返回无效句柄: {}",
                    logger::redact_path(&dir.to_string_lossy())
                ));
            }
            Err(err) => {
                logger::warn(&format!(
                    "注册桌面目录监听失败 ({}): {err}",
                    logger::redact_path(&dir.to_string_lossy())
                ));
            }
        }
    }

    if guards.is_empty() {
        return;
    }

    if logger::is_diagnostic_enabled() {
        logger::info(&format!(
            "桌面目录实时同步已就绪 ({} 个目录): {}",
            watched_labels.len(),
            watched_labels.join(" | ")
        ));
    } else {
        logger::info(&format!(
            "桌面目录实时同步已就绪 ({} 个目录)",
            watched_labels.len()
        ));
    }

    // handles[0] = stop_event，handles[1..] = 各桌面目录通知句柄
    let mut handles: Vec<HANDLE> = Vec::with_capacity(1 + guards.len());
    handles.push(stop_event);
    for g in &guards {
        handles.push(g.0);
    }

    let mut pending_debounce = false;

    loop {
        let timeout = if pending_debounce {
            DEBOUNCE_MS
        } else {
            INFINITE
        };

        // SAFETY: handles 中全部句柄均在本函数栈帧存活期间有效。
        let wait_res = unsafe { WaitForMultipleObjects(&handles, false, timeout) };

        if wait_res == WAIT_OBJECT_0 {
            // 收到退出信号
            break;
        }

        if wait_res == WAIT_TIMEOUT {
            if pending_debounce {
                pending_debounce = false;
                let _ = event_tx.send(AppEvent::DesktopChanged);
                // SAFETY: 投递轻量唤醒消息到主 UI 线程。
                unsafe {
                    let _ = PostMessageW(HWND(hwnd_raw as *mut _), wake_msg, WPARAM(0), LPARAM(0));
                }
            }
            continue;
        }

        let idx = wait_res.0.saturating_sub(WAIT_OBJECT_0.0) as usize;
        if idx >= 1 && idx < handles.len() {
            // SAFETY: 重置已触发的通知句柄继续监听后续变更。
            let reset_ok = unsafe { FindNextChangeNotification(handles[idx]).is_ok() };
            if !reset_ok {
                logger::warn("FindNextChangeNotification 失败，停止该目录监听循环");
                break;
            }
            pending_debounce = true;
        } else {
            // WAIT_FAILED 等异常情况，优雅退出避免死循环占 CPU
            logger::warn(&format!("桌面目录监听 WaitForMultipleObjects 异常退出: {:?}", wait_res));
            break;
        }
    }
}
