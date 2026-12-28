use super::WatcherShared;
use crate::core::config::config_path;
use crate::core::edge_guard::{HoverReleaseGuard, PauseState};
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
use std::thread;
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

pub(super) fn watcher_loop(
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
        let (snap, recheck_ambient) = {
            let Ok(mut g) = shared.lock() else {
                break;
            };
            if g.stop {
                break;
            }
            let recheck = std::mem::take(&mut g.ambient_recheck_requested);
            (g.clone(), recheck)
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
            let should_emit = if snap.self_save_depth == 0 {
                let cur_mtime = read_mtime(&cfg_path);
                shared.lock().is_ok_and(|mut g| {
                    should_emit_config_change_if_idle(
                        g.self_save_depth,
                        cur_mtime,
                        &mut last_cfg_mtime,
                        &mut g.self_saved_cfg_mtime,
                    )
                })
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

        let force_ambient_check =
            apply_ambient_recheck_request(recheck_ambient, &mut last_ambient_exposed);
        if force_ambient_check || now.duration_since(last_ambient_check) >= AMBIENT_CHECK_INTERVAL {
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
            if paused_now || in_cooldown || hover_blocked || snap.pause_auto_hide {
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
                        let target_mon_rect = snap
                            .monitors
                            .get(mon_idx)
                            .map(|m| (m.left, m.top, m.right, m.bottom));
                        if !fullscreen::is_blocked_on_monitor(
                            hwnd_raw,
                            target_mon_rect,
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

            if should_suppress_expanded_auto_hide(snap.pause_auto_hide, snap.panel_pinned) {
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
pub(super) struct ExpandedPointerHit {
    pub(super) in_panel_bounds: bool,
    pub(super) in_hit_region: bool,
}

pub(super) fn classify_expanded_pointer(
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

pub(super) fn should_suppress_expanded_auto_hide(
    pause_auto_hide: bool,
    panel_pinned: bool,
) -> bool {
    pause_auto_hide || panel_pinned
}

pub(super) fn should_trigger_outside_click(
    just_pressed: bool,
    in_hit_region: bool,
    in_tray_zone: bool,
    click_grace: bool,
    hide_sent_for_leave: bool,
) -> bool {
    just_pressed && !in_hit_region && !in_tray_zone && !click_grace && !hide_sent_for_leave
}

pub(super) fn effective_trigger_width_px(base_px: i32, dpi: f32) -> i32 {
    ((base_px.max(1) as f32) * (dpi.max(96.0) / 96.0))
        .round()
        .clamp(1.0, 24.0) as i32
}

pub(super) fn find_triggered_monitor(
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

pub(super) fn read_mtime(path: &std::path::Path) -> Option<SystemTime> {
    fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

pub(super) fn extend_deadline(current: Option<Instant>, now: Instant, dur: Duration) -> Instant {
    let target = now + dur;
    match current {
        Some(existing) if existing > target => existing,
        _ => target,
    }
}

/// 将互斥的暂停状态写回共享快照字段，保证手动长期暂停与临时倒计时不会同时残留。
pub(super) fn apply_pause_state(shared: &mut WatcherShared, state: PauseState) {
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

pub(super) fn wallpaper_check_interval(is_expanded: bool) -> Duration {
    if is_expanded {
        WALLPAPER_CHECK_INTERVAL_EXPANDED
    } else {
        WALLPAPER_CHECK_INTERVAL_HIDDEN
    }
}

pub(super) fn apply_ambient_recheck_request(
    recheck_requested: bool,
    last_ambient_exposed: &mut bool,
) -> bool {
    if recheck_requested {
        *last_ambient_exposed = false;
        true
    } else {
        false
    }
}

pub(super) fn should_emit_config_change_if_idle(
    self_save_depth: u32,
    cur_mtime: Option<SystemTime>,
    last_cfg_mtime: &mut Option<SystemTime>,
    self_saved_mtime: &mut Option<SystemTime>,
) -> bool {
    if self_save_depth > 0 {
        return false;
    }
    should_emit_config_change(cur_mtime, last_cfg_mtime, self_saved_mtime)
}

pub(super) fn should_emit_config_change(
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
