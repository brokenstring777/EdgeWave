use crate::core::config::AppConfig;
use crate::core::folder_reader;
use crate::core::icon_normalize::{decode_png_to_premul_bgra, IconStyle};
use crate::core::logger;
use crate::core::model::{AppEvent, DecodedIcon, FolderSort, WorkerTask};
use crate::platform::app_scanner;
use crate::platform::icon_cache::{extract_or_load_icon, IconCacheStats};
use crate::platform::wallpaper;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// 弹出文件夹首屏优先预解码的图标上限；滚出首屏的条目保留缓存路径由渲染端懒加载。
const POPOVER_PREDECODE_LIMIT: usize = 20;

/// 进程退出时等待后台 STA 工作线程结束的上限（1.5 秒）。
/// 常规空闲/桌面扫描/壁纸取色在数十至数百毫秒内结束；若 PrintWindow 或网络路径 Shell 卡死，
/// 超时后记 warn 并放弃 join，由进程退出自然回收，避免托盘退出无限挂死。
pub const WORKER_SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TaskKind {
    ScanApps,
    ReadFolder,
    SampleWallpaper,
}

#[derive(Debug)]
struct ReadFolderPayload {
    folder_id: String,
    path: String,
    max_items: usize,
    sort_by: FolderSort,
    icon_style: IconStyle,
}

#[derive(Debug)]
struct SampleWallpaperPayload {
    is_right: bool,
    prev_is_light: Option<bool>,
}

/// 有界合并任务队列（每类任务最多保留最新 1 份，总容量恒 ≤ 3）。
/// 发送端仅在短锁内覆写对应槽位，绝不阻塞 UI 线程或边缘监听线程。
#[derive(Debug, Default)]
struct CoalescingQueue {
    order: VecDeque<TaskKind>,
    scan_apps: Option<Box<AppConfig>>,
    read_folder: Option<ReadFolderPayload>,
    sample_wallpaper: Option<SampleWallpaperPayload>,
    closed: bool,
    exited: bool,
}

impl CoalescingQueue {
    fn clear_pending(&mut self) {
        self.order.clear();
        self.scan_apps = None;
        self.read_folder = None;
        self.sample_wallpaper = None;
    }

    fn push(&mut self, task: WorkerTask) {
        if self.closed {
            return;
        }
        match task {
            WorkerTask::ScanApps(cfg) => {
                if self.scan_apps.is_none() {
                    self.order.push_back(TaskKind::ScanApps);
                }
                self.scan_apps = Some(cfg);
            }
            WorkerTask::ReadFolder {
                folder_id,
                path,
                max_items,
                sort_by,
                icon_style,
            } => {
                if self.read_folder.is_none() {
                    self.order.push_back(TaskKind::ReadFolder);
                }
                self.read_folder = Some(ReadFolderPayload {
                    folder_id,
                    path,
                    max_items,
                    sort_by,
                    icon_style,
                });
            }
            WorkerTask::SampleWallpaper {
                is_right,
                prev_is_light,
            } => {
                if self.sample_wallpaper.is_none() {
                    self.order.push_back(TaskKind::SampleWallpaper);
                }
                self.sample_wallpaper = Some(SampleWallpaperPayload {
                    is_right,
                    prev_is_light,
                });
            }
            WorkerTask::Shutdown => {
                self.closed = true;
                self.clear_pending();
            }
        }
    }

    fn pop(&mut self) -> Option<WorkerTask> {
        if self.closed {
            return None;
        }
        while let Some(kind) = self.order.pop_front() {
            match kind {
                TaskKind::ScanApps => {
                    if let Some(cfg) = self.scan_apps.take() {
                        return Some(WorkerTask::ScanApps(cfg));
                    }
                }
                TaskKind::ReadFolder => {
                    if let Some(p) = self.read_folder.take() {
                        return Some(WorkerTask::ReadFolder {
                            folder_id: p.folder_id,
                            path: p.path,
                            max_items: p.max_items,
                            sort_by: p.sort_by,
                            icon_style: p.icon_style,
                        });
                    }
                }
                TaskKind::SampleWallpaper => {
                    if let Some(p) = self.sample_wallpaper.take() {
                        return Some(WorkerTask::SampleWallpaper {
                            is_right: p.is_right,
                            prev_is_light: p.prev_is_light,
                        });
                    }
                }
            }
        }
        None
    }

    #[cfg(test)]
    fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.order.len()
    }
}

struct WorkerSync {
    queue: Mutex<CoalescingQueue>,
    task_cv: Condvar,
    exit_cv: Condvar,
    shutdown: AtomicBool,
}

impl WorkerSync {
    fn new() -> Self {
        Self {
            queue: Mutex::new(CoalescingQueue::default()),
            task_cv: Condvar::new(),
            exit_cv: Condvar::new(),
            shutdown: AtomicBool::new(false),
        }
    }

    fn is_shutting_down(&self) -> bool {
        self.shutdown.load(Ordering::Acquire)
    }

    fn push(&self, task: WorkerTask) {
        if matches!(task, WorkerTask::Shutdown) {
            self.shutdown.store(true, Ordering::Release);
        }
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.push(task);
        drop(q);
        self.task_cv.notify_one();
    }

    fn recv(&self) -> Option<WorkerTask> {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if q.closed {
                return None;
            }
            if let Some(task) = q.pop() {
                return Some(task);
            }
            q = self.task_cv.wait(q).unwrap_or_else(|e| e.into_inner());
        }
    }

    fn mark_exited(&self) {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.exited = true;
        drop(q);
        self.exit_cv.notify_all();
    }

    fn close_and_wait_exit(&self, timeout: Duration) -> bool {
        self.shutdown.store(true, Ordering::Release);
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.push(WorkerTask::Shutdown);
        self.task_cv.notify_all();

        let deadline = Instant::now() + timeout;
        while !q.exited {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            if remaining.is_zero() {
                return false;
            }
            let (next_q, wait_res) = self
                .exit_cv
                .wait_timeout(q, remaining)
                .unwrap_or_else(|e| e.into_inner());
            q = next_q;
            if wait_res.timed_out() && !q.exited {
                return false;
            }
        }
        true
    }
}

struct ExitSignalGuard(Arc<WorkerSync>);

impl Drop for ExitSignalGuard {
    fn drop(&mut self) {
        self.0.mark_exited();
    }
}

/// 常驻后台 STA COM 工作线程：处理应用扫描、目录读取、图标预解码与壁纸亮度采样。
pub struct StaWorker {
    sync: Arc<WorkerSync>,
    join: Option<JoinHandle<()>>,
}

impl StaWorker {
    pub fn spawn(hwnd_raw: isize, wake_msg: u32, event_tx: Sender<AppEvent>) -> Self {
        let sync = Arc::new(WorkerSync::new());
        let worker_sync = Arc::clone(&sync);
        let join = thread::spawn(move || {
            let _exit_guard = ExitSignalGuard(Arc::clone(&worker_sync));

            // SAFETY: 为后台工作线程初始化独立 STA COM 套间，退出前配对反初始化。
            let com_ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
            if !com_ok {
                logger::error("后台 STA 工作线程 CoInitializeEx 失败，STA 能力不可用，后续任务将降级继续");
            }

            while let Some(task) = worker_sync.recv() {
                match task {
                    WorkerTask::ScanApps(cfg) => {
                        let Some(snap) = app_scanner::scan_apps_in_current_sta_cancellable(
                            &cfg,
                            &worker_sync.shutdown,
                        ) else {
                            break;
                        };
                        let _ = event_tx.send(AppEvent::SnapshotReady(snap));
                        wake_ui(hwnd_raw, wake_msg);
                    }
                    WorkerTask::ReadFolder {
                        folder_id,
                        path,
                        max_items,
                        sort_by,
                        icon_style,
                    } => {
                        if worker_sync.is_shutting_down() {
                            break;
                        }
                        let mut items = folder_reader::read_directory_items_sorted(
                            Path::new(&path),
                            max_items,
                            sort_by,
                        );
                        let mut stats = IconCacheStats::default();
                        let mut predecoded_icons = HashMap::new();
                        let mut cancelled = false;
                        for item in &mut items {
                            if worker_sync.is_shutting_down() {
                                cancelled = true;
                                break;
                            }
                            item.icon_path =
                                extract_or_load_icon(&item.path, icon_style, &mut stats);
                            if worker_sync.is_shutting_down() {
                                cancelled = true;
                                break;
                            }
                            if predecoded_icons.len() < POPOVER_PREDECODE_LIMIT {
                                if let Some(ref p) = item.icon_path {
                                    if !predecoded_icons.contains_key(p) {
                                        if let Ok((width, height, premul_bgra)) =
                                            decode_png_to_premul_bgra(Path::new(p))
                                        {
                                            predecoded_icons.insert(
                                                p.clone(),
                                                DecodedIcon {
                                                    width,
                                                    height,
                                                    premul_bgra,
                                                },
                                            );
                                        }
                                    }
                                }
                            }
                        }
                        if cancelled || worker_sync.is_shutting_down() {
                            break;
                        }
                        let _ = event_tx.send(AppEvent::FolderItemsReady {
                            folder_id,
                            items,
                            predecoded_icons,
                        });
                        wake_ui(hwnd_raw, wake_msg);
                    }
                    WorkerTask::SampleWallpaper {
                        is_right,
                        prev_is_light,
                    } => {
                        let Some(sample) = wallpaper::sample_auto_theme_in_sta_cancellable(
                            is_right,
                            prev_is_light,
                            &worker_sync.shutdown,
                        ) else {
                            break;
                        };
                        let _ = event_tx.send(AppEvent::WallpaperThemeReady {
                            is_light: sample.is_light,
                            luminance: sample.luminance,
                            accent_rgb: sample.accent_rgb,
                            is_dynamic: sample.is_dynamic,
                            source: sample.source,
                        });
                        wake_ui(hwnd_raw, wake_msg);
                    }
                    WorkerTask::Shutdown => break,
                }
            }

            if com_ok {
                // SAFETY: 与本线程的 CoInitializeEx 成对调用。
                unsafe {
                    CoUninitialize();
                }
            }
        });

        Self {
            sync,
            join: Some(join),
        }
    }

    pub fn send(&self, task: WorkerTask) {
        self.sync.push(task);
    }
}

impl Drop for StaWorker {
    fn drop(&mut self) {
        // 仅在进程退出销毁 WindowHost 时调用；超时后放弃 join，交由进程退出回收线程。
        if self.sync.close_and_wait_exit(WORKER_SHUTDOWN_TIMEOUT) {
            if let Some(handle) = self.join.take() {
                let _ = handle.join();
            }
        } else {
            logger::warn(&format!(
                "后台 STA 工作线程退出等待超时 ({}ms)，放弃 join 交由进程退出回收",
                WORKER_SHUTDOWN_TIMEOUT.as_millis()
            ));
            let _ = self.join.take();
        }
    }
}

fn wake_ui(hwnd_raw: isize, wake_msg: u32) {
    // SAFETY: 向主 UI 线程投递无数据轻量唤醒消息。
    unsafe {
        let _ = PostMessageW(HWND(hwnd_raw as *mut _), wake_msg, WPARAM(0), LPARAM(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_scan_task(side: &str) -> WorkerTask {
        let mut cfg = AppConfig::default();
        cfg.edge.side = side.to_string();
        WorkerTask::ScanApps(Box::new(cfg))
    }

    #[test]
    fn coalescing_queue_keeps_only_latest_per_kind_and_bounds_capacity() {
        let mut q = CoalescingQueue::default();

        for i in 0..10 {
            q.push(make_scan_task(if i % 2 == 0 { "left" } else { "right" }));
            q.push(WorkerTask::ReadFolder {
                folder_id: format!("f{i}"),
                path: format!(r"C:\Dir{i}"),
                max_items: i + 1,
                sort_by: if i % 2 == 0 {
                    FolderSort::Modified
                } else {
                    FolderSort::Name
                },
                icon_style: IconStyle::LiquidGlass,
            });
            q.push(WorkerTask::SampleWallpaper {
                is_right: i % 2 == 1,
                prev_is_light: Some(i % 2 == 0),
            });
        }

        // 三类任务各自只保留最新一份，队列总长恒有界 (<= 3)
        assert_eq!(q.len(), 3);

        match q.pop().expect("应取出最新 ScanApps") {
            WorkerTask::ScanApps(cfg) => assert_eq!(cfg.edge.side, "right"),
            other => panic!("预期 ScanApps，实际 {other:?}"),
        }
        match q.pop().expect("应取出最新 ReadFolder") {
            WorkerTask::ReadFolder {
                folder_id,
                path,
                max_items,
                sort_by,
                ..
            } => {
                assert_eq!(folder_id, "f9");
                assert_eq!(path, r"C:\Dir9");
                assert_eq!(max_items, 10);
                assert_eq!(sort_by, FolderSort::Name);
            }
            other => panic!("预期 ReadFolder，实际 {other:?}"),
        }
        match q.pop().expect("应取出最新 SampleWallpaper") {
            WorkerTask::SampleWallpaper {
                is_right,
                prev_is_light,
            } => {
                assert!(is_right);
                assert_eq!(prev_is_light, Some(false));
            }
            other => panic!("预期 SampleWallpaper，实际 {other:?}"),
        }
        assert!(q.pop().is_none());
        assert!(q.is_empty());
    }

    #[test]
    fn coalescing_queue_shutdown_clears_pending_and_rejects_further_pushes() {
        let mut q = CoalescingQueue::default();
        q.push(make_scan_task("left"));
        q.push(WorkerTask::SampleWallpaper {
            is_right: false,
            prev_is_light: None,
        });
        assert_eq!(q.len(), 2);

        q.push(WorkerTask::Shutdown);
        assert!(q.is_empty());
        assert!(q.pop().is_none());

        q.push(make_scan_task("right"));
        assert!(q.is_empty());
        assert!(q.pop().is_none());
    }

    #[test]
    fn worker_sync_bounded_wait_succeeds_fast_and_times_out_when_stuck() {
        // 正常退出路径：立即唤醒并在远小于超时值内返回 true
        let fast = Arc::new(WorkerSync::new());
        let fast_bg = Arc::clone(&fast);
        let handle = thread::spawn(move || {
            let _guard = ExitSignalGuard(Arc::clone(&fast_bg));
            let _ = fast_bg.recv();
        });
        assert!(fast.close_and_wait_exit(Duration::from_millis(500)));
        handle.join().expect("正常退出线程应可立即 join");

        // 卡死路径：线程不标记退出时，应在有界时间内返回 false 而不无限阻塞
        let stuck = Arc::new(WorkerSync::new());
        let started = Instant::now();
        assert!(!stuck.close_and_wait_exit(Duration::from_millis(40)));
        assert!(stuck.is_shutting_down());
        assert!(started.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn worker_sync_shutdown_flag_cancels_in_progress_work_quickly() {
        let sync = Arc::new(WorkerSync::new());
        let bg = Arc::clone(&sync);
        let handle = thread::spawn(move || {
            let _guard = ExitSignalGuard(Arc::clone(&bg));
            while !bg.is_shutting_down() {
                thread::sleep(Duration::from_millis(5));
            }
        });
        let started = Instant::now();
        assert!(sync.close_and_wait_exit(Duration::from_millis(500)));
        assert!(started.elapsed() < Duration::from_millis(200));
        handle.join().expect("协作取消线程应快速 join");
    }
}
