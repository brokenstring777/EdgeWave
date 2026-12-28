use crate::core::logger;
use crate::core::model::AppEvent;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM,
};
use windows::Win32::Storage::FileSystem::{
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
    FILE_NOTIFY_CHANGE_ATTRIBUTES, FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME,
    FILE_NOTIFY_CHANGE_LAST_WRITE,
};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, INFINITE};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

const DEBOUNCE_MS: u32 = 400;
const MAX_DEBOUNCE_WINDOW_MS: u32 = 2000;
/// 进程退出时等待桌面监听线程退出的上限（与 P1-2 StaWorker 统一为 1.5 秒）。
pub const WATCHER_SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DebounceDecision {
    Wait(u32),
    EmitNow,
}

fn on_debounce_event(pending_since: &mut Option<Instant>, now: Instant) -> DebounceDecision {
    let since = *pending_since.get_or_insert(now);
    let elapsed_ms = now.duration_since(since).as_millis() as u64;
    if elapsed_ms >= u64::from(MAX_DEBOUNCE_WINDOW_MS) {
        *pending_since = None;
        DebounceDecision::EmitNow
    } else {
        let rem_max = MAX_DEBOUNCE_WINDOW_MS.saturating_sub(elapsed_ms as u32).max(1);
        DebounceDecision::Wait(DEBOUNCE_MS.min(rem_max))
    }
}

fn next_debounce_timeout_ms(pending_since: Option<Instant>, now: Instant) -> u32 {
    let Some(since) = pending_since else {
        return INFINITE;
    };
    let elapsed_ms = now.duration_since(since).as_millis() as u64;
    if elapsed_ms >= u64::from(MAX_DEBOUNCE_WINDOW_MS) {
        0
    } else {
        let rem_max = MAX_DEBOUNCE_WINDOW_MS.saturating_sub(elapsed_ms as u32).max(1);
        DEBOUNCE_MS.min(rem_max)
    }
}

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

struct WatcherExitState {
    exited: Mutex<bool>,
    cv: Condvar,
}

impl WatcherExitState {
    fn new() -> Self {
        Self {
            exited: Mutex::new(false),
            cv: Condvar::new(),
        }
    }

    fn mark_exited(&self) {
        let mut guard = self.exited.lock().unwrap_or_else(|e| e.into_inner());
        *guard = true;
        drop(guard);
        self.cv.notify_all();
    }

    fn wait_exited(&self, timeout: Duration) -> bool {
        let mut guard = self.exited.lock().unwrap_or_else(|e| e.into_inner());
        let deadline = Instant::now() + timeout;
        while !*guard {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            if remaining.is_zero() {
                return false;
            }
            let (next_guard, wait_res) = self
                .cv
                .wait_timeout(guard, remaining)
                .unwrap_or_else(|e| e.into_inner());
            guard = next_guard;
            if wait_res.timed_out() && !*guard {
                return false;
            }
        }
        true
    }
}

struct WatcherExitGuard(Arc<WatcherExitState>);

impl Drop for WatcherExitGuard {
    fn drop(&mut self) {
        self.0.mark_exited();
    }
}

/// 桌面双目录（个人桌面 + 公共桌面）事件驱动监听器。
/// 使用 `FindFirstChangeNotificationW + WaitForMultipleObjects`，静默期零轮询 0% CPU；
/// 即使 Windows 勾选“隐藏桌面图标”，目录内的增删改与重命名依然实时同步。
/// `stop_event` 所有权单一归属本句柄；后台线程仅借用其句柄值、绝不关闭。
pub struct DesktopWatcherHandle {
    stop_event: Option<HANDLE>,
    exit_state: Option<Arc<WatcherExitState>>,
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
                stop_event: None,
                exit_state: None,
                join: None,
            };
        }

        // SAFETY: 创建匿名手动重置退出事件，所有权唯一由 DesktopWatcherHandle 持有。
        let stop_event = match unsafe { CreateEventW(None, true, false, None) } {
            Ok(h) => h,
            Err(err) => {
                logger::warn(&format!("创建桌面目录监听退出事件失败: {err}"));
                return Self {
                    stop_event: None,
                    exit_state: None,
                    join: None,
                };
            }
        };

        let exit_state = Arc::new(WatcherExitState::new());
        let thread_exit = Arc::clone(&exit_state);
        let stop_raw = stop_event.0 as isize;
        let join = thread::spawn(move || {
            let _exit_guard = WatcherExitGuard(thread_exit);
            watch_loop(
                HANDLE(stop_raw as *mut _),
                hwnd_raw,
                wake_msg,
                event_tx,
                dirs,
            );
        });

        Self {
            stop_event: Some(stop_event),
            exit_state: Some(exit_state),
            join: Some(join),
        }
    }
}

impl Drop for DesktopWatcherHandle {
    fn drop(&mut self) {
        let Some(stop_event) = self.stop_event.take() else {
            return;
        };
        // SAFETY: stop_event 仅由本 Drop 在确认线程已退出后关闭一次，此处句柄必然有效且未被复用。
        unsafe {
            let _ = SetEvent(stop_event);
        }

        let exited = self
            .exit_state
            .as_ref()
            .is_none_or(|state| state.wait_exited(WATCHER_SHUTDOWN_TIMEOUT));

        if exited {
            if let Some(handle) = self.join.take() {
                let _ = handle.join();
            }
            if !stop_event.is_invalid() {
                // SAFETY: 已确认监听线程彻底退出且不再使用该事件句柄，此处唯一配对关闭一次。
                unsafe {
                    let _ = CloseHandle(stop_event);
                }
            }
        } else {
            // 等待超时：后台线程可能仍在等待 stop_event，严禁关闭句柄（否则触发 use-after-close）；
            // 故意泄漏该句柄并放弃 join，由进程退出交内核统一回收。
            logger::warn(&format!(
                "桌面目录监听线程退出等待超时 ({}ms)，放弃 join 且保留 stop_event 句柄不关闭，交由进程退出回收",
                WATCHER_SHUTDOWN_TIMEOUT.as_millis()
            ));
            let _ = self.join.take();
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
        logger::warn("未能注册任何桌面目录变更通知，桌面目录监听线程提前退出");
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

    let mut pending_since: Option<Instant> = None;

    loop {
        let timeout = next_debounce_timeout_ms(pending_since, Instant::now());

        // SAFETY: handles 中全部句柄均在本函数栈帧存活期间有效。
        let wait_res = unsafe { WaitForMultipleObjects(&handles, false, timeout) };

        if wait_res == WAIT_OBJECT_0 {
            // 收到退出信号
            break;
        }

        if wait_res == WAIT_TIMEOUT {
            if pending_since.take().is_some() {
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
                logger::warn("FindNextChangeNotification 失败，桌面目录监听线程提前退出");
                break;
            }
            if on_debounce_event(&mut pending_since, Instant::now()) == DebounceDecision::EmitNow {
                let _ = event_tx.send(AppEvent::DesktopChanged);
                // SAFETY: 连续高频变更超出最大防抖窗口，立即派发并重置窗口防止饿死。
                unsafe {
                    let _ = PostMessageW(HWND(hwnd_raw as *mut _), wake_msg, WPARAM(0), LPARAM(0));
                }
            }
        } else {
            // SAFETY: WaitForMultipleObjects 异常返回后立即查询本线程最近错误码用于告警。
            let last_err = unsafe { GetLastError() };
            logger::warn(&format!(
                "桌面目录监听 WaitForMultipleObjects 异常提前退出: {:?} (Win32 error={})",
                wait_res, last_err.0
            ));
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn empty_dirs_handle_drops_cleanly() {
        let (tx, _rx) = mpsc::channel();
        let handle = DesktopWatcherHandle::spawn(0, 0, tx, Vec::new());
        drop(handle);
    }

    #[test]
    fn early_exit_watcher_keeps_stop_event_valid_until_handle_drop() {
        let (tx, _rx) = mpsc::channel();
        let missing = PathBuf::from(r"Z:\__edgewave_nonexistent_desktop_dir_9f8e7d6c__");
        let handle = DesktopWatcherHandle::spawn(0, 0, tx, vec![missing]);

        // 等待后台线程因注册失败提前退出；stop_event 仍由 Handle 持有，不得被线程提前关闭。
        let exited = handle
            .exit_state
            .as_ref()
            .expect("应存在退出状态同步器")
            .wait_exited(Duration::from_secs(2));
        assert!(exited, "无效目录的监听线程应立即提前退出");

        // 此时 Drop 执行 SetEvent + join + CloseHandle 应完全安全。
        drop(handle);
    }

    #[test]
    fn watcher_exit_state_distinguishes_completed_and_timed_out() {
        let done = Arc::new(WatcherExitState::new());
        done.mark_exited();
        assert!(done.wait_exited(Duration::from_millis(50)));

        let stuck = Arc::new(WatcherExitState::new());
        let started = Instant::now();
        assert!(!stuck.wait_exited(Duration::from_millis(40)));
        assert!(started.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn debounce_max_window_emits_and_resets_under_continuous_events() {
        let t0 = Instant::now();
        let mut pending = None;

        // 首个事件开启防抖窗口，返回标准 DEBOUNCE_MS
        assert_eq!(on_debounce_event(&mut pending, t0), DebounceDecision::Wait(DEBOUNCE_MS));
        assert_eq!(pending, Some(t0));

        // 1800ms 时仍未满 2000ms，超时收敛为剩余 200ms
        let t1800 = t0 + Duration::from_millis(1800);
        assert_eq!(on_debounce_event(&mut pending, t1800), DebounceDecision::Wait(200));
        assert_eq!(next_debounce_timeout_ms(pending, t1800), 200);

        // 达到 2000ms 上限时立即派发并清空窗口，防止高频通知饿死
        let t2000 = t0 + Duration::from_millis(2000);
        assert_eq!(on_debounce_event(&mut pending, t2000), DebounceDecision::EmitNow);
        assert_eq!(pending, None);
        assert_eq!(next_debounce_timeout_ms(pending, t2000), INFINITE);

        // 后续事件重新开启新窗口
        let t2100 = t0 + Duration::from_millis(2100);
        assert_eq!(on_debounce_event(&mut pending, t2100), DebounceDecision::Wait(DEBOUNCE_MS));
        assert_eq!(pending, Some(t2100));
    }
}
