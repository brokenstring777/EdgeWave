//! 平台层更新编排：懒创建一次性后台线程 `ew-updater`（任务结束即退出，隐藏冷启动 0 线程 0 网络）、
//! `--wait-pid` 父进程等待与同目录 `.old`/`.new` 残留清理。全部 WinHTTP / 进程 / 文件系统 `unsafe` 收口于此。

pub mod apply;
mod job;
#[cfg(test)]
mod tests;
pub mod winhttp;

use self::job::{run_job, UpdaterJob, Waker};
use crate::core::logger;
use crate::core::model::AppEvent;
use crate::core::updater::SemVer;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};

const THREAD_NAME: &str = "ew-updater";
const SHUTDOWN_WAIT_BOUND: Duration = Duration::from_millis(500);
const PARENT_EXIT_YIELD: Duration = Duration::from_millis(80);
/// 默认父进程等待超时（`main.rs` 传入 `WaitForSingleObject`）。
pub const WAIT_PARENT_DEFAULT_TIMEOUT_MS: u32 = 8_000;

/// 一次性后台更新句柄：仅在实际触发检查/下载时创建 `ew-updater` 线程；线程任务结束即退出。
pub struct UpdaterHandle {
    stop: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    done_rx: Option<Receiver<()>>,
    thread: Option<JoinHandle<()>>,
}

impl UpdaterHandle {
    pub fn new() -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(false)),
            running: Arc::new(AtomicBool::new(false)),
            done_rx: None,
            thread: None,
        }
    }

    pub fn is_busy(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    pub fn start_check(
        &mut self,
        manual: bool,
        hwnd_raw: isize,
        wake_msg: u32,
        event_tx: Sender<AppEvent>,
    ) -> bool {
        self.start(UpdaterJob::Check { manual }, hwnd_raw, wake_msg, event_tx)
    }

    pub fn start_apply(
        &mut self,
        version: SemVer,
        hwnd_raw: isize,
        wake_msg: u32,
        event_tx: Sender<AppEvent>,
    ) -> bool {
        self.start(
            UpdaterJob::Apply { version },
            hwnd_raw,
            wake_msg,
            event_tx,
        )
    }

    fn start(
        &mut self,
        job: UpdaterJob,
        hwnd_raw: isize,
        wake_msg: u32,
        event_tx: Sender<AppEvent>,
    ) -> bool {
        self.reap_finished();
        if self.running.swap(true, Ordering::AcqRel) {
            return false;
        }
        self.stop.store(false, Ordering::Release);
        let (done_tx, done_rx) = mpsc::channel();
        let stop = Arc::clone(&self.stop);
        let running = Arc::clone(&self.running);
        let waker = Waker::new(hwnd_raw, wake_msg, event_tx);
        let spawned = thread::Builder::new()
            .name(THREAD_NAME.to_string())
            .spawn(move || {
                struct RunningResetGuard {
                    running: Arc<AtomicBool>,
                    done_tx: Option<Sender<()>>,
                }
                impl Drop for RunningResetGuard {
                    fn drop(&mut self) {
                        self.running.store(false, Ordering::Release);
                        if let Some(tx) = self.done_tx.take() {
                            let _ = tx.send(());
                        }
                    }
                }
                let _guard = RunningResetGuard {
                    running,
                    done_tx: Some(done_tx),
                };
                run_job(job, &waker, &stop);
            });
        match spawned {
            Ok(handle) => {
                self.done_rx = Some(done_rx);
                self.thread = Some(handle);
                true
            }
            Err(err) => {
                self.running.store(false, Ordering::Release);
                logger::warn(&format!("创建更新线程失败: {err}"));
                false
            }
        }
    }

    fn reap_finished(&mut self) {
        if self.thread.is_some() && !self.running.load(Ordering::Acquire) {
            if let Some(handle) = self.thread.take() {
                let _ = handle.join();
            }
            self.done_rx = None;
        }
    }

    /// 设置取消标志并在 `<= 500 ms` 有界等待内收口；超时则放弃 join（线程观察到标志后自行退出）。
    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Release);
        let Some(rx) = self.done_rx.take() else {
            return;
        };
        if rx.recv_timeout(SHUTDOWN_WAIT_BOUND).is_ok() {
            if let Some(handle) = self.thread.take() {
                let _ = handle.join();
            }
        } else {
            let _ = self.thread.take();
        }
    }
}

impl Default for UpdaterHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for UpdaterHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// 等待旧进程完全退出（`OpenProcess(SYNCHRONIZE)` + `WaitForSingleObject(timeout_ms)`），
/// 退出后短暂让步以确保旧窗口类已销毁。旧进程已不存在时直接继续。
pub fn wait_for_parent_pid(pid: u32, timeout_ms: u32) {
    if pid == 0 {
        return;
    }
    struct HandleGuard(HANDLE);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            // SAFETY: 句柄由 OpenProcess 成功返回且仅在此关闭一次。
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    // SAFETY: 仅请求 SYNCHRONIZE 等待权限，不读取旧进程内存。
    match unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) } {
        Ok(handle) => {
            let guard = HandleGuard(handle);
            // SAFETY: 句柄有效；有界等待旧进程退出（超时后仍继续接管）。
            unsafe {
                let _ = WaitForSingleObject(guard.0, timeout_ms);
            }
            thread::sleep(PARENT_EXIT_YIELD);
            logger::info(&format!(
                "已等待旧进程退出 (pid={pid}, timeout_ms={timeout_ms})"
            ));
        }
        Err(_) => {
            thread::sleep(PARENT_EXIT_YIELD);
            logger::info(&format!("旧进程已不存在，直接接管启动 (pid={pid})"));
        }
    }
}

/// 清理同目录残留的 `EdgeWave.exe.old` / `EdgeWave.exe.new`；返回是否已无残留。
pub fn cleanup_old_binary() -> bool {
    match std::env::current_exe() {
        Ok(exe) => apply::cleanup_update_leftovers(&exe),
        Err(_) => true,
    }
}

/// 用资源管理器选中已校验的更新压缩包（精确 `/select,"<zip_path>"` 命令行）。
pub fn reveal_zip_in_explorer(zip_path: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt as _;
    let arg = format!("/select,\"{zip_path}\"");
    std::process::Command::new("explorer.exe")
        .raw_arg(arg)
        .spawn()
        .map_err(|e| format!("打开资源管理器失败: {e}"))?;
    logger::info("已在资源管理器中定位已校验的更新压缩包");
    Ok(())
}
