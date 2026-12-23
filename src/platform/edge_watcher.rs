use crate::core::config::{config_path, AppConfig};
use crate::core::edge_guard::{HoverReleaseGuard, PauseState, TempPauseClickIntent};
use crate::core::logger;
use crate::core::model::AppEvent;
use crate::platform::fullscreen;
use crate::platform::monitor::{is_outer_edge, primary_index, MonitorInfo};
use crate::platform::tray_zone::{
    is_any_mouse_button_down, is_escape_key_down, is_point_in_system_tray, query_cursor_pos,
};
use crate::platform::wallpaper;
use std::fs;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

const POLL_INTERVAL: Duration = Duration::from_millis(33);
const CONFIG_CHECK_INTERVAL: Duration = Duration::from_secs(2);
const WALLPAPER_CHECK_INTERVAL_EXPANDED: Duration = Duration::from_millis(400);
const WALLPAPER_CHECK_INTERVAL_HIDDEN: Duration = Duration::from_secs(2);
const AMBIENT_CHECK_INTERVAL: Duration = Duration::from_millis(300);
const SCENE_CHECK_INTERVAL: Duration = Duration::from_millis(100);
const SCENE_SETTLE_DELAY: Duration = Duration::from_millis(320);
const INTERACTIVE_PAD_PX: i32 = 12;

#[derive(Debug, Clone)]
pub struct WatcherShared {
    pub is_expanded: bool,
    pub paused: bool,
    /// 30 分钟临时暂停到期时间点（纯运行态，绝不写入 config.toml）。
    pub temp_pause_until: Option<Instant>,
    /// 模态系统弹窗/菜单（托盘菜单、原生右键、文件选择器）期间完全暂停收起检测。
    pub pause_auto_hide: bool,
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
    pub config: AppConfig,
    pub monitors: Vec<MonitorInfo>,
    /// 运行态有效抓屏资格（省电态下为 false）：与用户保存的玻璃档位解耦，
    /// 由宿主层按当前电源档位同步更新。
    pub effective_allows_backdrop: bool,
    pub last_foreground_exe: Option<String>,
    pub stop: bool,
}

pub struct EdgeWatcherHandle {
    pub shared: Arc<Mutex<WatcherShared>>,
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
            drag_active: false,
            pause_leave_timer: false,
            wait_for_entry: false,
            ignore_outside_click_until: None,
            interactive_rect_px: (0, 0, 0, 0),
            interactive_hit_rects_px: Vec::new(),
            cooldown_until: None,
            self_saved_cfg_mtime: None,
            config,
            monitors,
            effective_allows_backdrop,
            last_foreground_exe: None,
            stop: false,
        }));
        let state_ref = Arc::clone(&shared);
        let join = thread::spawn(move || {
            watcher_loop(hwnd_raw, wake_msg, tx, state_ref);
        });
        Self {
            shared,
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
        if let Ok(mut g) = self.shared.lock() {
            g.stop = true;
        }
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

fn watcher_loop(
    hwnd_raw: isize,
    wake_msg: u32,
    tx: Sender<AppEvent>,
    shared: Arc<Mutex<WatcherShared>>,
) {
    let mut hover_start: Option<(usize, Instant)> = None;
    let mut trigger_sent_for_hover = false;
    let mut leave_start: Option<Instant> = None;
    let mut hide_sent_for_leave = false;
    let mut prev_mouse_down = false;
    let mut prev_esc_down = false;
    let mut release_guard = HoverReleaseGuard::new();

    let cfg_path = config_path();
    let mut last_cfg_check = Instant::now();
    let mut last_cfg_mtime: Option<SystemTime> = read_mtime(&cfg_path);
    let mut last_wp_check = Instant::now();
    let mut last_wp_fp: Option<(u64, u64)> = wallpaper::current_wallpaper_fingerprint();
    let mut last_ambient_check = Instant::now();
    let mut last_ambient_exposed = false;
    let mut last_scene_check = Instant::now();
    let mut scene_tracker = fullscreen::BackdropSceneTracker::new();
    let mut last_fg_hwnd: isize = 0;
    // 电源状态低频复查基线：复用既有 2 秒配置检查节拍，不新增线程或常驻定时器。
    let mut last_power_snapshot = crate::platform::power::query_system_power();

    loop {
        thread::sleep(POLL_INTERVAL);
        let snap = {
            let Ok(g) = shared.lock() else {
                break;
            };
            if g.stop {
                break;
            }
            g.clone()
        };

        let now = Instant::now();
        // 30 分钟临时暂停到期检查：复用现有 30Hz 轮询循环，不新增后台线程或常驻定时器。
        if let Some(until) = snap.temp_pause_until {
            if now >= until {
                let expired = if let Ok(mut g) = shared.lock() {
                    if g.temp_pause_until == Some(until) {
                        let state = PauseState::from_parts(g.paused, g.temp_pause_until);
                        let (next, expired) = state.expire_if_due(now);
                        apply_pause_state(&mut g, next);
                        expired
                    } else {
                        false
                    }
                } else {
                    false
                };
                if expired {
                    logger::info("30 分钟临时暂停已到期，自动恢复边缘唤醒与桌面欣赏态");
                }
            }
        }
        let paused_now = shared
            .lock()
            .map(|g| {
                PauseState::from_parts(g.paused, g.temp_pause_until).is_paused_at(now)
            })
            .unwrap_or(snap.paused);
        if snap.drag_active {
            let esc_down = is_escape_key_down();
            if !prev_esc_down && esc_down {
                emit_event(hwnd_raw, wake_msg, &tx, AppEvent::DragCancelRequested);
            }
            prev_esc_down = esc_down;
        } else {
            prev_esc_down = false;
        }
        let fg = fullscreen::foreground_hwnd_raw();
        if fg != 0 && fg != last_fg_hwnd {
            last_fg_hwnd = fg;
            if let Some(exe) = fullscreen::query_app_exe_for_hwnd(fg, hwnd_raw) {
                if let Ok(mut g) = shared.lock() {
                    g.last_foreground_exe = Some(exe);
                }
            }
        }
        if now.duration_since(last_cfg_check) >= CONFIG_CHECK_INTERVAL {
            last_cfg_check = now;
            let cur_mtime = read_mtime(&cfg_path);
            let should_emit = if let Ok(mut g) = shared.lock() {
                should_emit_config_change(
                    cur_mtime,
                    &mut last_cfg_mtime,
                    &mut g.self_saved_cfg_mtime,
                )
            } else {
                false
            };
            if should_emit {
                emit_event(hwnd_raw, wake_msg, &tx, AppEvent::ConfigFileChanged);
            }
            // 兜底监听：部分 Windows 11 版本切换节能模式不广播 PBT_APMPOWERSTATUSCHANGE，
            // 这里以 2 秒节拍复查电源快照，仅在真正变化时派发事件。
            let cur_power = crate::platform::power::query_system_power();
            if cur_power != last_power_snapshot {
                last_power_snapshot = cur_power;
                emit_event(
                    hwnd_raw,
                    wake_msg,
                    &tx,
                    AppEvent::PowerStatusChanged(cur_power),
                );
            }
        }

        let should_watch_wp = snap.config.appearance.theme.eq_ignore_ascii_case("auto")
            || snap.config.appearance.follow_wallpaper_accent
            || (snap.is_expanded && snap.effective_allows_backdrop);
        if should_watch_wp
            && now.duration_since(last_wp_check) >= wallpaper_check_interval(snap.is_expanded)
        {
            last_wp_check = now;
            let cur_wp_fp = wallpaper::current_wallpaper_fingerprint();
            if cur_wp_fp != last_wp_fp && cur_wp_fp.is_some() {
                last_wp_fp = cur_wp_fp;
                emit_event(hwnd_raw, wake_msg, &tx, AppEvent::WallpaperChanged);
            }
        }

        if now.duration_since(last_ambient_check) >= AMBIENT_CHECK_INTERVAL {
            last_ambient_check = now;
            let exposed = if snap.config.appearance.desktop_ambient
                && !snap.is_expanded
                && !paused_now
            {
                fullscreen::is_desktop_exposed(hwnd_raw)
            } else {
                false
            };
            if exposed != last_ambient_exposed {
                last_ambient_exposed = exposed;
                emit_event(
                    hwnd_raw,
                    wake_msg,
                    &tx,
                    AppEvent::DesktopAmbientChanged(exposed),
                );
            }
        }

        if !snap.is_expanded || !snap.effective_allows_backdrop {
            scene_tracker.reset();
        } else if !snap.pause_auto_hide
            && now.duration_since(last_scene_check) >= SCENE_CHECK_INTERVAL
        {
            last_scene_check = now;
            let fp = fullscreen::backdrop_scene_fingerprint(snap.interactive_rect_px);
            if scene_tracker.observe(now, snap.interactive_rect_px, fp, SCENE_SETTLE_DELAY) {
                emit_event(hwnd_raw, wake_msg, &tx, AppEvent::BackdropSceneChanged);
            }
        }

        let Some(pt) = query_cursor_pos() else {
            continue;
        };
        let mouse_down = is_any_mouse_button_down();
        let just_pressed = mouse_down && !prev_mouse_down;
        prev_mouse_down = mouse_down;
        let hover_blocked =
            release_guard.is_blocked(mouse_down, now, snap.config.resolved_release_guard_ms());

        if !snap.is_expanded {
            leave_start = None;
            hide_sent_for_leave = false;

            let in_cooldown = snap.cooldown_until.is_some_and(|until| now < until);
            if paused_now || in_cooldown || hover_blocked {
                hover_start = None;
                trigger_sent_for_hover = false;
                continue;
            }

            let is_right = snap.config.edge.side.eq_ignore_ascii_case("right");
            let trigger_w = snap.config.edge.trigger_width_px.max(1);
            let matched_mon = find_triggered_monitor(
                &snap.monitors,
                pt,
                is_right,
                trigger_w,
                snap.config.edge.vertical_range,
                snap.config.edge.primary_monitor_only,
            );

            match matched_mon {
                Some(mon_idx) => {
                    let started = match hover_start {
                        Some((prev_idx, t0)) if prev_idx == mon_idx => t0,
                        _ => {
                            hover_start = Some((mon_idx, now));
                            trigger_sent_for_hover = false;
                            now
                        }
                    };
                    let delay = Duration::from_millis(snap.config.edge.hover_delay_ms);
                    if !trigger_sent_for_hover && now.duration_since(started) >= delay {
                        if !fullscreen::is_blocked(
                            hwnd_raw,
                            snap.config.edge.ignore_fullscreen,
                            &snap.config.edge.fullscreen_blacklist,
                        ) {
                            trigger_sent_for_hover = true;
                            emit_event(
                                hwnd_raw,
                                wake_msg,
                                &tx,
                                AppEvent::EdgeHoverTriggered {
                                    monitor_index: mon_idx,
                                    cursor_y_px: pt.y,
                                },
                            );
                        } else {
                            hover_start = None;
                        }
                    }
                }
                None => {
                    hover_start = None;
                    trigger_sent_for_hover = false;
                }
            }
        } else {
            hover_start = None;
            trigger_sent_for_hover = false;

            if snap.pause_auto_hide {
                leave_start = None;
                hide_sent_for_leave = false;
                continue;
            }

            let hit = classify_expanded_pointer(
                pt,
                snap.interactive_rect_px,
                &snap.interactive_hit_rects_px,
            );
            let in_tray_zone = !hit.in_hit_region && is_point_in_system_tray(pt);
            let click_grace = snap
                .ignore_outside_click_until
                .is_some_and(|until| now < until);

            if should_trigger_outside_click(
                just_pressed,
                hit.in_hit_region,
                in_tray_zone,
                click_grace,
                hide_sent_for_leave,
            ) {
                hide_sent_for_leave = true;
                emit_event(hwnd_raw, wake_msg, &tx, AppEvent::OutsideClickTriggered);
                continue;
            }

            if hit.in_panel_bounds || in_tray_zone {
                leave_start = None;
                hide_sent_for_leave = false;
                if hit.in_hit_region && snap.wait_for_entry {
                    if let Ok(mut g) = shared.lock() {
                        g.wait_for_entry = false;
                    }
                }
            } else {
                if snap.wait_for_entry || snap.pause_leave_timer || click_grace {
                    leave_start = None;
                    continue;
                }
                let started = *leave_start.get_or_insert(now);
                let hide_delay = Duration::from_millis(snap.config.edge.auto_hide_delay_ms);
                if !hide_sent_for_leave && now.duration_since(started) >= hide_delay {
                    hide_sent_for_leave = true;
                    emit_event(hwnd_raw, wake_msg, &tx, AppEvent::AutoHideTriggered);
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ExpandedPointerHit {
    in_panel_bounds: bool,
    in_hit_region: bool,
}

fn classify_expanded_pointer(
    pt: POINT,
    interactive_rect_px: (i32, i32, i32, i32),
    interactive_hit_rects_px: &[(i32, i32, i32, i32)],
) -> ExpandedPointerHit {
    let (l, t, r, b) = interactive_rect_px;
    let in_panel_bounds = pt.x >= l - INTERACTIVE_PAD_PX
        && pt.x <= r + INTERACTIVE_PAD_PX
        && pt.y >= t - INTERACTIVE_PAD_PX
        && pt.y <= b + INTERACTIVE_PAD_PX;
    let in_hit_region = if interactive_hit_rects_px.is_empty() {
        in_panel_bounds
    } else {
        interactive_hit_rects_px
            .iter()
            .any(|&(hl, ht, hr, hb)| pt.x >= hl && pt.x < hr && pt.y >= ht && pt.y < hb)
    };
    ExpandedPointerHit {
        in_panel_bounds,
        in_hit_region,
    }
}

fn should_trigger_outside_click(
    just_pressed: bool,
    in_hit_region: bool,
    in_tray_zone: bool,
    click_grace: bool,
    hide_sent_for_leave: bool,
) -> bool {
    just_pressed && !in_hit_region && !in_tray_zone && !click_grace && !hide_sent_for_leave
}

fn effective_trigger_width_px(base_px: i32, dpi: f32) -> i32 {
    ((base_px.max(1) as f32) * (dpi.max(96.0) / 96.0))
        .round()
        .clamp(1.0, 24.0) as i32
}

fn find_triggered_monitor(
    monitors: &[MonitorInfo],
    pt: POINT,
    is_right: bool,
    trigger_w: i32,
    vertical_range: [f32; 2],
    primary_only: bool,
) -> Option<usize> {
    let primary_idx = primary_index(monitors);
    for (idx, mon) in monitors.iter().enumerate() {
        if primary_only {
            if idx != primary_idx {
                continue;
            }
        } else if !is_outer_edge(monitors, idx, is_right) {
            continue;
        }
        let (y0, y1) = mon.trigger_y_bounds(vertical_range);
        if pt.y < y0 || pt.y > y1 {
            continue;
        }
        let eff_w = effective_trigger_width_px(trigger_w, mon.dpi);
        let in_edge = if is_right {
            pt.x >= mon.right - eff_w && pt.x <= mon.right
        } else {
            pt.x >= mon.left && pt.x <= mon.left + eff_w
        };
        if in_edge {
            return Some(idx);
        }
    }
    None
}

fn emit_event(hwnd_raw: isize, wake_msg: u32, tx: &Sender<AppEvent>, ev: AppEvent) {
    let _ = tx.send(ev);
    // SAFETY: PostMessageW 向主 UI 线程发送无数据轻量唤醒消息。
    unsafe {
        let _ = PostMessageW(HWND(hwnd_raw as *mut _), wake_msg, WPARAM(0), LPARAM(0));
    }
}

fn read_mtime(path: &std::path::Path) -> Option<SystemTime> {
    fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

fn extend_deadline(current: Option<Instant>, now: Instant, dur: Duration) -> Instant {
    let target = now + dur;
    match current {
        Some(existing) if existing > target => existing,
        _ => target,
    }
}

/// 将互斥的暂停状态写回共享快照字段，保证手动长期暂停与临时倒计时不会同时残留。
fn apply_pause_state(shared: &mut WatcherShared, state: PauseState) {
    match state {
        PauseState::Active => {
            shared.paused = false;
            shared.temp_pause_until = None;
        }
        PauseState::Manual => {
            shared.paused = true;
            shared.temp_pause_until = None;
        }
        PauseState::Temporary { until } => {
            shared.paused = false;
            shared.temp_pause_until = Some(until);
        }
    }
}

fn wallpaper_check_interval(is_expanded: bool) -> Duration {
    if is_expanded {
        WALLPAPER_CHECK_INTERVAL_EXPANDED
    } else {
        WALLPAPER_CHECK_INTERVAL_HIDDEN
    }
}

fn should_emit_config_change(
    cur_mtime: Option<SystemTime>,
    last_cfg_mtime: &mut Option<SystemTime>,
    self_saved_mtime: &mut Option<SystemTime>,
) -> bool {
    if cur_mtime == *last_cfg_mtime {
        if *self_saved_mtime == cur_mtime {
            *self_saved_mtime = None;
        }
        return false;
    }
    *last_cfg_mtime = cur_mtime;
    let saved = self_saved_mtime.take();
    !(saved.is_some() && saved == cur_mtime)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_saved_mtime_is_suppressed_once_then_external_change_emits() {
        let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
        let t1 = t0 + Duration::from_secs(5);
        let t2 = t1 + Duration::from_secs(5);
        let (mut last, mut self_saved) = (Some(t0), Some(t1));

        // 自写 mtime 相同：更新 last、清除 self_saved、不发 ConfigFileChanged
        assert!(!should_emit_config_change(Some(t1), &mut last, &mut self_saved));
        assert_eq!((last, self_saved), (Some(t1), None));
        // 随后 mtime 未再变化：不触发
        assert!(!should_emit_config_change(Some(t1), &mut last, &mut self_saved));
        // 外部修改产生不同 mtime：正常触发
        assert!(should_emit_config_change(Some(t2), &mut last, &mut self_saved));
        assert_eq!((last, self_saved), (Some(t2), None));
    }

    #[test]
    fn external_edit_with_different_mtime_beats_stale_self_saved_marker() {
        let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
        let t1 = t0 + Duration::from_secs(5);
        let t2 = t1 + Duration::from_secs(2);
        let (mut last, mut self_saved) = (Some(t0), Some(t1));

        // 轮询前用户外部改写导致 mtime != self_saved：必须放行并清掉旧标记
        assert!(should_emit_config_change(Some(t2), &mut last, &mut self_saved));
        assert_eq!((last, self_saved), (Some(t2), None));
    }

    #[test]
    fn deleting_config_file_with_no_self_save_emits_change() {
        let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
        let (mut last, mut self_saved) = (Some(t0), None);
        assert!(should_emit_config_change(None, &mut last, &mut self_saved));
        assert_eq!((last, self_saved), (None, None));
    }

    #[test]
    fn same_mtime_clears_matching_self_saved_marker() {
        let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
        let (mut last, mut self_saved) = (Some(t0), Some(t0));
        assert!(!should_emit_config_change(Some(t0), &mut last, &mut self_saved));
        assert_eq!(self_saved, None);
    }

    #[test]
    fn extend_deadline_never_shortens_existing_longer_grace() {
        let now = Instant::now();
        let short = now + Duration::from_millis(200);
        let long = now + Duration::from_millis(900);
        assert_eq!(extend_deadline(None, now, Duration::from_millis(500)), now + Duration::from_millis(500));
        assert_eq!(extend_deadline(Some(short), now, Duration::from_millis(500)), now + Duration::from_millis(500));
        assert_eq!(extend_deadline(Some(long), now, Duration::from_millis(500)), long);
    }

    #[test]
    fn wallpaper_check_interval_is_faster_when_expanded() {
        assert_eq!(wallpaper_check_interval(true), Duration::from_millis(400));
        assert_eq!(wallpaper_check_interval(false), Duration::from_secs(2));
    }

    #[test]
    fn find_triggered_monitor_respects_primary_only_and_internal_seam() {
        // [副屏 (-1920..0)][主屏 (0..1920)]
        let monitors = vec![
            MonitorInfo {
                left: -1920,
                top: 0,
                right: 0,
                bottom: 1080,
                work_left: -1920,
                work_top: 0,
                work_right: 0,
                work_bottom: 1032,
                dpi: 96.0,
                is_primary: false,
            },
            MonitorInfo {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
                work_left: 0,
                work_top: 0,
                work_right: 1920,
                work_bottom: 1032,
                dpi: 96.0,
                is_primary: true,
            },
        ];
        let vrange = [0.16, 0.84];

        // primary_only = false：屏蔽主屏拼接内侧左边，允许副屏外侧左边
        assert_eq!(
            find_triggered_monitor(&monitors, POINT { x: 0, y: 500 }, false, 2, vrange, false),
            None
        );
        assert_eq!(
            find_triggered_monitor(
                &monitors,
                POINT { x: -1920, y: 500 },
                false,
                2,
                vrange,
                false
            ),
            Some(0)
        );

        // primary_only = true：即使主屏在右侧，主屏左边仍可触发，副屏外侧左边被屏蔽
        assert_eq!(
            find_triggered_monitor(&monitors, POINT { x: 0, y: 500 }, false, 2, vrange, true),
            Some(1)
        );
        assert_eq!(
            find_triggered_monitor(
                &monitors,
                POINT { x: -1920, y: 500 },
                false,
                2,
                vrange,
                true
            ),
            None
        );
        assert_eq!(
            find_triggered_monitor(&monitors, POINT { x: 1919, y: 500 }, true, 2, vrange, true),
            Some(1)
        );
    }

    #[test]
    fn expanded_pointer_hit_splits_hover_bounds_from_pass_through_clicks() {
        let panel = (0, 0, 360, 800);
        let hit_rects = vec![(0, 100, 48, 700), (56, 200, 312, 242)];

        // 落在整窗 360x800 内部但不在精确控件矩形内：
        // 悬停不误触发离开倒计时（in_panel_bounds=true），但点击必须触发外部收起（in_hit_region=false）
        let blank_hit = classify_expanded_pointer(POINT { x: 180, y: 50 }, panel, &hit_rects);
        assert!(blank_hit.in_panel_bounds);
        assert!(!blank_hit.in_hit_region);
        assert!(should_trigger_outside_click(
            true,
            blank_hit.in_hit_region,
            false,
            false,
            false
        ));
        assert!(!should_trigger_outside_click(
            false,
            blank_hit.in_hit_region,
            false,
            false,
            false
        ));

        // 落在控件矩形内：点击不得触发外部收起
        let ctrl_hit = classify_expanded_pointer(POINT { x: 100, y: 220 }, panel, &hit_rects);
        assert!(ctrl_hit.in_panel_bounds);
        assert!(ctrl_hit.in_hit_region);
        assert!(!should_trigger_outside_click(
            true,
            ctrl_hit.in_hit_region,
            false,
            false,
            false
        ));

        // 精确矩形为空时（如单窗回退）：安全回退整窗包围盒
        let fallback_in = classify_expanded_pointer(POINT { x: 180, y: 50 }, panel, &[]);
        assert!(fallback_in.in_panel_bounds);
        assert!(fallback_in.in_hit_region);
        assert!(!should_trigger_outside_click(
            true,
            fallback_in.in_hit_region,
            false,
            false,
            false
        ));
        let fallback_out = classify_expanded_pointer(POINT { x: 500, y: 50 }, panel, &[]);
        assert!(!fallback_out.in_panel_bounds);
        assert!(!fallback_out.in_hit_region);
        assert!(should_trigger_outside_click(
            true,
            fallback_out.in_hit_region,
            false,
            false,
            false
        ));
    }

    #[test]
    fn effective_trigger_width_scales_with_dpi_and_mixed_dpi_trigger() {
        assert_eq!(effective_trigger_width_px(2, 96.0), 2);
        assert_eq!(effective_trigger_width_px(2, 144.0), 3);
        assert_eq!(effective_trigger_width_px(2, 192.0), 4);
        assert_eq!(effective_trigger_width_px(2, 72.0), 2);
        assert_eq!(effective_trigger_width_px(20, 192.0), 24);

        let monitors = vec![
            MonitorInfo {
                left: -1920,
                top: 0,
                right: 0,
                bottom: 1080,
                work_left: -1920,
                work_top: 0,
                work_right: 0,
                work_bottom: 1032,
                dpi: 96.0,
                is_primary: false,
            },
            MonitorInfo {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1600,
                work_left: 0,
                work_top: 0,
                work_right: 2560,
                work_bottom: 1552,
                dpi: 192.0,
                is_primary: true,
            },
        ];
        let vrange = [0.16, 0.84];
        // 96 DPI 左外边：有效宽度 2px（-1918 命中，-1917 未命中）
        assert_eq!(
            find_triggered_monitor(&monitors, POINT { x: -1918, y: 500 }, false, 2, vrange, false),
            Some(0)
        );
        assert_eq!(
            find_triggered_monitor(&monitors, POINT { x: -1917, y: 500 }, false, 2, vrange, false),
            None
        );
        // 192 DPI 右外边：有效宽度 4px（2556 命中，2555 未命中）
        assert_eq!(
            find_triggered_monitor(&monitors, POINT { x: 2556, y: 800 }, true, 2, vrange, false),
            Some(1)
        );
        assert_eq!(
            find_triggered_monitor(&monitors, POINT { x: 2555, y: 800 }, true, 2, vrange, false),
            None
        );
    }
}
