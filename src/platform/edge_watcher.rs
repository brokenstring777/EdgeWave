mod watcher_loop;

#[cfg(test)]
mod tests;

use self::watcher_loop::{apply_pause_state, extend_deadline, read_mtime, watcher_loop};
use crate::core::config::{config_path, AppConfig};
use crate::core::edge_guard::{PauseState, TempPauseClickIntent};
use crate::core::logger;
use crate::core::model::AppEvent;
use crate::platform::monitor::MonitorInfo;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

/// 进程退出时等待边缘监控线程结束的上限（1.5 秒）。
pub const EDGE_WATCHER_SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(1500);

/// RAII 自保存守卫：进入时递增 `self_save_depth`，析构时先记录新 `mtime` 再递减计数，
/// 避免写盘与轮询线程检查 `config.toml` mtime 之间发生 TOCTOU 误触发热重载。
pub struct SelfConfigSaveGuard {
    shared: Arc<Mutex<WatcherShared>>,
}

impl Drop for SelfConfigSaveGuard {
    fn drop(&mut self) {
        let mtime = read_mtime(&config_path());
        if let Ok(mut g) = self.shared.lock() {
            g.self_saved_cfg_mtime = mtime;
            g.self_save_depth = g.self_save_depth.saturating_sub(1);
        }
    }
}

struct WatcherExitGuard {
    shared: Arc<Mutex<WatcherShared>>,
    exit_cv: Arc<Condvar>,
}

impl Drop for WatcherExitGuard {
    fn drop(&mut self) {
        if let Ok(mut g) = self.shared.lock() {
            g.exited = true;
        }
        self.exit_cv.notify_all();
    }
}

#[derive(Debug, Clone)]
pub struct WatcherShared {
    pub is_expanded: bool,
    pub paused: bool,
    /// 30 分钟临时暂停到期时间点（纯运行态，绝不写入 config.toml）。
    pub temp_pause_until: Option<Instant>,
    /// 模态系统弹窗/菜单（托盘菜单、原生右键、文件选择器）期间完全暂停收起检测。
    pub pause_auto_hide: bool,
    /// 用户显式钉住面板（防自动收起与外部点击），与 `pause_auto_hide` 严格正交互不覆盖。
    pub panel_pinned: bool,
    /// 仅在面板内存在活跃拖拽排序时置 `true`，供 30Hz 轮询检测无焦点态下的 `Esc` 取消按键。
    pub drag_active: bool,
    /// 自绘右键菜单展开期间暂停离开倒计时，但面板外点击仍可立即收起。
    pub pause_leave_timer: bool,
    /// 手动展开（如从右下角托盘点“立即展开面板”）后，等待鼠标先进入面板再启用离开自动收起。
    pub wait_for_entry: bool,
    pub ignore_outside_click_until: Option<Instant>,
    pub interactive_rect_px: (i32, i32, i32, i32),
    pub interactive_hit_rects_px: Vec<(i32, i32, i32, i32)>,
    pub cooldown_until: Option<Instant>,
    pub self_saved_cfg_mtime: Option<SystemTime>,
    pub self_save_depth: u32,
    pub exited: bool,
    pub config: AppConfig,
    pub monitors: Vec<MonitorInfo>,
    /// 运行态有效抓屏资格（省电态下为 false）：与用户保存的玻璃档位解耦，
    /// 由宿主层按当前电源档位同步更新。
    pub effective_allows_backdrop: bool,
    pub last_foreground_exe: Option<String>,
    /// 解锁/唤醒后请求重新检查空桌面露出状态（绝不强行重建 GPU）。
    pub ambient_recheck_requested: bool,
    pub stop: bool,
}

pub struct EdgeWatcherHandle {
    pub shared: Arc<Mutex<WatcherShared>>,
    exit_cv: Arc<Condvar>,
    join: Option<JoinHandle<()>>,
}

impl EdgeWatcherHandle {
    pub fn spawn(
        hwnd_raw: isize,
        wake_msg: u32,
        tx: Sender<AppEvent>,
        config: AppConfig,
        monitors: Vec<MonitorInfo>,
    ) -> Self {
        let effective_allows_backdrop = config.resolved_glass_density().allows_backdrop_capture();
        let shared = Arc::new(Mutex::new(WatcherShared {
            is_expanded: false,
            paused: false,
            temp_pause_until: None,
            pause_auto_hide: false,
            panel_pinned: false,
            drag_active: false,
            pause_leave_timer: false,
            wait_for_entry: false,
            ignore_outside_click_until: None,
            interactive_rect_px: (0, 0, 0, 0),
            interactive_hit_rects_px: Vec::new(),
            cooldown_until: None,
            self_saved_cfg_mtime: None,
            self_save_depth: 0,
            exited: false,
            config,
            monitors,
            effective_allows_backdrop,
            last_foreground_exe: None,
            ambient_recheck_requested: false,
            stop: false,
        }));
        let exit_cv = Arc::new(Condvar::new());
        let state_ref = Arc::clone(&shared);
        let thread_cv = Arc::clone(&exit_cv);
        let join = thread::spawn(move || {
            let _exit_guard = WatcherExitGuard {
                shared: Arc::clone(&state_ref),
                exit_cv: thread_cv,
            };
            watcher_loop(hwnd_raw, wake_msg, tx, state_ref);
        });
        Self {
            shared,
            exit_cv,
            join: Some(join),
        }
    }

    pub fn update_expanded(
        &self,
        expanded: bool,
        rect_px: (i32, i32, i32, i32),
        cooldown_ms: u64,
        wait_for_entry: Option<bool>,
    ) {
        if let Ok(mut g) = self.shared.lock() {
            g.is_expanded = expanded;
            g.interactive_rect_px = rect_px;
            if let Some(w) = wait_for_entry {
                g.wait_for_entry = w;
                if w {
                    g.ignore_outside_click_until = Some(Instant::now() + Duration::from_millis(300));
                }
            }
            if !expanded {
                g.panel_pinned = false;
                g.wait_for_entry = false;
                g.pause_leave_timer = false;
                g.ignore_outside_click_until = None;
                g.interactive_hit_rects_px.clear();
                if cooldown_ms > 0 {
                    g.cooldown_until = Some(Instant::now() + Duration::from_millis(cooldown_ms));
                }
            }
        }
    }

    pub fn update_interactive_hit_rects(&self, rects_px: Vec<(i32, i32, i32, i32)>) {
        if let Ok(mut g) = self.shared.lock() {
            g.interactive_hit_rects_px = rects_px;
        }
    }

    pub fn set_paused(&self, paused: bool) {
        if let Ok(mut g) = self.shared.lock() {
            let state = PauseState::from_parts(g.paused, g.temp_pause_until).set_manual(paused);
            apply_pause_state(&mut g, state);
        }
    }

    /// 有效暂停态：手动长期暂停或尚未到期的 30 分钟临时暂停。
    pub fn is_paused(&self) -> bool {
        self.shared
            .lock()
            .map(|g| {
                PauseState::from_parts(g.paused, g.temp_pause_until).is_paused_at(Instant::now())
            })
            .unwrap_or(false)
    }

    /// 托盘「暂停边缘唤醒」复选框只反映手动长期暂停；临时暂停由动态倒计时项表达。
    pub fn is_manual_paused(&self) -> bool {
        self.shared.lock().map(|g| g.paused).unwrap_or(false)
    }

    /// 按菜单打开瞬间确定的意图执行临时暂停切换，与点击时的当前倒计时无关；
    /// 返回是否新开启了临时暂停（决定隐藏面板与日志），绝不改写磁盘配置。
    pub fn apply_temporary_pause_click(&self, intent: TempPauseClickIntent) -> bool {
        if let Ok(mut g) = self.shared.lock() {
            let state = PauseState::from_parts(g.paused, g.temp_pause_until)
                .apply_temp_pause_click(intent, Instant::now());
            apply_pause_state(&mut g, state);
        }
        matches!(intent, TempPauseClickIntent::Start)
    }

    /// 临时暂停剩余分钟数（向上取整、至少 1 分钟）；不在临时暂停或已到期返回 `None`。
    pub fn temp_pause_remaining_minutes(&self) -> Option<u64> {
        self.shared.lock().ok().and_then(|g| {
            PauseState::from_parts(g.paused, g.temp_pause_until)
                .temp_remaining_minutes(Instant::now())
        })
    }

    pub fn last_foreground_exe(&self) -> Option<String> {
        self.shared
            .lock()
            .ok()
            .and_then(|g| g.last_foreground_exe.clone())
    }

    pub fn set_pause_auto_hide(&self, pause: bool) {
        if let Ok(mut g) = self.shared.lock() {
            g.pause_auto_hide = pause;
        }
    }

    pub fn is_pause_auto_hide(&self) -> bool {
        self.shared.lock().map(|g| g.pause_auto_hide).unwrap_or(false)
    }

    pub fn set_panel_pinned(&self, pinned: bool) {
        if let Ok(mut g) = self.shared.lock() {
            g.panel_pinned = pinned;
        }
    }

    /// 请求监控线程在下一轮立即复查桌面是否露出（用于锁屏解锁或睡眠唤醒后安全恢复欣赏态）。
    pub fn reset_ambient_exposed(&self) {
        if let Ok(mut g) = self.shared.lock() {
            g.ambient_recheck_requested = true;
        }
    }

    #[cfg(test)]
    fn new_for_test() -> Self {
        let config = AppConfig::default();
        let effective_allows_backdrop = config.resolved_glass_density().allows_backdrop_capture();
        Self {
            shared: Arc::new(Mutex::new(WatcherShared {
                is_expanded: false,
                paused: false,
                temp_pause_until: None,
                pause_auto_hide: false,
                panel_pinned: false,
                drag_active: false,
                pause_leave_timer: false,
                wait_for_entry: false,
                ignore_outside_click_until: None,
                interactive_rect_px: (0, 0, 0, 0),
                interactive_hit_rects_px: Vec::new(),
                cooldown_until: None,
                self_saved_cfg_mtime: None,
                self_save_depth: 0,
                exited: false,
                config,
                monitors: Vec::new(),
                effective_allows_backdrop,
                last_foreground_exe: None,
                ambient_recheck_requested: false,
                stop: false,
            })),
            exit_cv: Arc::new(Condvar::new()),
            join: None,
        }
    }

    pub fn set_drag_active(&self, active: bool) {
        if let Ok(mut g) = self.shared.lock() {
            g.drag_active = active;
        }
    }

    pub fn set_pause_leave_timer(&self, pause: bool) {
        if let Ok(mut g) = self.shared.lock() {
            g.pause_leave_timer = pause;
        }
    }

    pub fn extend_outside_click_grace(&self, dur: Duration) {
        if let Ok(mut g) = self.shared.lock() {
            g.ignore_outside_click_until = Some(extend_deadline(
                g.ignore_outside_click_until,
                Instant::now(),
                dur,
            ));
        }
    }

    pub fn begin_self_config_save(&self) -> SelfConfigSaveGuard {
        if let Ok(mut g) = self.shared.lock() {
            g.self_save_depth = g.self_save_depth.saturating_add(1);
        }
        SelfConfigSaveGuard {
            shared: Arc::clone(&self.shared),
        }
    }

    pub fn note_config_saved(&self) {
        let mtime = read_mtime(&config_path());
        if let Ok(mut g) = self.shared.lock() {
            g.self_saved_cfg_mtime = mtime;
        }
    }

    pub fn update_config_and_monitors(&self, config: AppConfig, monitors: Vec<MonitorInfo>) {
        if let Ok(mut g) = self.shared.lock() {
            g.config = config;
            g.monitors = monitors;
        }
    }

    /// 同步运行态有效抓屏资格（省电态强制关闭折射抓屏时为 false）。
    pub fn set_effective_allows_backdrop(&self, allows: bool) {
        if let Ok(mut g) = self.shared.lock() {
            g.effective_allows_backdrop = allows;
        }
    }
}

impl Drop for EdgeWatcherHandle {
    fn drop(&mut self) {
        let exited = {
            let mut g = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            g.stop = true;
            if self.join.is_none() {
                true
            } else {
                let deadline = Instant::now() + EDGE_WATCHER_SHUTDOWN_TIMEOUT;
                while !g.exited {
                    let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                        break;
                    };
                    if remaining.is_zero() {
                        break;
                    }
                    let (next_g, wait_res) = self
                        .exit_cv
                        .wait_timeout(g, remaining)
                        .unwrap_or_else(|e| e.into_inner());
                    g = next_g;
                    if wait_res.timed_out() && !g.exited {
                        break;
                    }
                }
                g.exited
            }
        };
        if exited {
            if let Some(handle) = self.join.take() {
                let _ = handle.join();
            }
        } else {
            logger::warn(&format!(
                "边缘监控线程退出等待超时 ({}ms)，放弃 join 交由进程退出回收",
                EDGE_WATCHER_SHUTDOWN_TIMEOUT.as_millis()
            ));
            let _ = self.join.take();
        }
    }
}
