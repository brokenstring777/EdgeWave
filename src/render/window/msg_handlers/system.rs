use super::super::host_lifecycle::{try_borrow_host, HostSlot};
use super::super::{
    query_system_reduce_motion, WindowHost, TIMER_AMBIENT_CLOCK, TIMER_ANIM, TIMER_FOLDER_HOVER,
    TIMER_GPU_HIBERNATE, TIMER_LIST_SCROLL_CUE, TIMER_LIVE_BACKDROP, TIMER_RECORD_DONE_HIDE,
    TIMER_SMOKE_EXIT, TIMER_TOAST_DISMISS, TIMER_WALLPAPER_BACKDROP, TIMER_WALLPAPER_DEBOUNCE,
    TIMER_WALLPAPER_POLL, TIMER_WORKSPACE_LAUNCH, TIMER_UPDATE_AUTO_CHECK,
};
use crate::core::logger;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, PostMessageW, SPI_SETDESKWALLPAPER, SPI_SETWORKAREA, WM_NULL, WM_SETTINGCHANGE,
};

pub(super) unsafe fn handle_display_change(hwnd: HWND) -> LRESULT {
    if let Some(mut host) = try_borrow_host(hwnd) {
        if host.app.close_context_menu() {
            host.watcher
                .set_pause_leave_timer(host.app.needs_interactive_top_bar());
            host.dirty = true;
            host.request_frame();
        }
        host.refresh_monitors();
        if host.app.is_visible() {
            host.last_region_rects.clear();
            host.last_interactive_rects.clear();
            host.last_region_origin = None;
            host.sync_panel_geometry(false, None);
            if host.app.effective_glass_density().allows_backdrop_capture() {
                let _ = host.refresh_backdrop_if_visible_ex(true, true, false);
            } else {
                if let Some(glass) = &mut host.glass {
                    glass.clear_backdrop();
                }
                host.dirty = true;
                host.request_frame();
            }
        }
    }
    LRESULT(0)
}

pub(super) unsafe fn handle_setting_change(hwnd: HWND, msg: u32, wparam: WPARAM) -> LRESULT {
    if let Some(mut host) = try_borrow_host(hwnd) {
        let is_wallpaper_change =
            msg == WM_SETTINGCHANGE && wparam.0 == SPI_SETDESKWALLPAPER.0 as usize;
        if msg == WM_SETTINGCHANGE && wparam.0 == SPI_SETWORKAREA.0 as usize {
            if host.app.close_context_menu() {
                host.watcher
                    .set_pause_leave_timer(host.app.needs_interactive_top_bar());
                host.dirty = true;
                host.request_frame();
            }
            host.refresh_monitors();
            if host.app.is_visible() {
                host.last_region_rects.clear();
                host.last_interactive_rects.clear();
                host.last_region_origin = None;
                host.sync_panel_geometry(false, None);
                host.refresh_backdrop_if_visible();
            }
        } else if is_wallpaper_change {
            host.schedule_wallpaper_change_sample();
            host.schedule_wallpaper_backdrop_refresh();
        }
        let reduced = query_system_reduce_motion();
        if reduced != host.app.system_reduce_motion {
            host.app.set_system_reduce_motion(reduced);
            host.sync_audio_loopback();
            if host.app.glass_style.reduce_motion {
                host.snap_palette_transition_to_target();
                if let Some(glass) = &mut host.glass {
                    glass.snap_backdrop_crossfade();
                }
            }
            logger::info(&format!(
                "检测到系统减少动态效果变化: reduce_motion={reduced}"
            ));
            if host.app.is_visible() {
                host.dirty = true;
                host.request_frame();
            }
        }
        if !is_wallpaper_change {
            host.request_wallpaper_sample();
        }
    }
    LRESULT(0)
}

pub(super) unsafe fn handle_size(hwnd: HWND, lparam: LPARAM) -> LRESULT {
    let (w, h) = (
        (lparam.0 & 0xFFFF) as u32,
        ((lparam.0 >> 16) & 0xFFFF) as u32,
    );
    if w > 0 && h > 0 {
        if let Some(mut host) = try_borrow_host(hwnd) {
            if !host.app.is_visible() {
                return LRESULT(0);
            }
            let dpi = (GetDpiForWindow(hwnd) as f32).max(96.0);
            if let Some(dev) = &mut host.device {
                match dev.resize(w, h, dpi) {
                    Ok(()) => {
                        let (wd, hd) = dev.size_dip();
                        let actual_dpi = dev.dpi().max(96.0);
                        host.last_known_dpi = actual_dpi;
                        host.app.on_resize(wd, hd);
                        if host.app.is_expanded {
                            host.dirty = true;
                            host.request_frame();
                        }
                    }
                    Err(err) if err.device_lost => {
                        logger::warn(&format!("WM_SIZE 捕获设备丢失 ({w}x{h}): {err}"));
                        if host.recover_from_device_lost("WM_SIZE 设备丢失") {
                            if let Some(rebuilt) = &mut host.device {
                                let _ = rebuilt.resize(w, h, dpi);
                                let (wd, hd) = rebuilt.size_dip();
                                host.last_known_dpi = rebuilt.dpi().max(96.0);
                                host.app.on_resize(wd, hd);
                                host.dirty = true;
                                host.request_frame();
                            }
                        }
                    }
                    Err(err) => {
                        logger::warn(&format!("WM_SIZE 调整后台缓冲失败 ({w}x{h}): {err}"));
                    }
                }
            } else {
                host.last_known_dpi = dpi;
                let scale = dpi / 96.0;
                host.app.on_resize(w as f32 / scale, h as f32 / scale);
            }
        }
    }
    LRESULT(0)
}

pub(super) unsafe fn handle_dpi_changed(hwnd: HWND) -> LRESULT {
    if let Some(mut host) = try_borrow_host(hwnd) {
        if host.app.close_context_menu() {
            host.watcher
                .set_pause_leave_timer(host.app.needs_interactive_top_bar());
            host.dirty = true;
            host.request_frame();
        }
        host.refresh_monitors();
        if host.app.is_visible() {
            host.last_region_rects.clear();
            host.last_interactive_rects.clear();
            host.last_region_origin = None;
            host.sync_panel_geometry(false, None);
            if host.app.effective_glass_density().allows_backdrop_capture() {
                if !host.backdrop_matches_current_signature() {
                    let _ = host.refresh_backdrop_if_visible_ex(true, true, false);
                } else {
                    host.dirty = true;
                    host.request_frame();
                }
            } else {
                if let Some(glass) = &mut host.glass {
                    glass.clear_backdrop();
                }
                host.dirty = true;
                host.request_frame();
            }
            host.sync_scrim_overlay();
        }
    }
    LRESULT(0)
}

pub(super) unsafe fn handle_timer(
    hwnd: HWND,
    slot: *const HostSlot<WindowHost>,
    wparam: WPARAM,
) -> LRESULT {
    if wparam.0 == TIMER_ANIM {
        if let Some(mut host) = try_borrow_host(hwnd) {
            host.on_anim_tick();
        }
    } else if wparam.0 == TIMER_FOLDER_HOVER {
        if let Some(mut host) = try_borrow_host(hwnd) {
            host.cancel_folder_hover_timer();
            if host.app.context_menu.is_none() {
                if let Some(fid) = host.app.pending_hover_folder.clone() {
                    host.open_folder_popover(&fid);
                }
            }
        }
    } else if wparam.0 == TIMER_RECORD_DONE_HIDE {
        let _ = KillTimer(hwnd, TIMER_RECORD_DONE_HIDE);
        if let Some(mut host) = try_borrow_host(hwnd) {
            if host.app.is_recording_hotkey() {
                host.hide_panel_ex(0, true);
                if let Some(win) = host.settings_window.as_ref().filter(|w| w.is_open()) {
                    win.focus();
                }
            }
        }
    } else if wparam.0 == TIMER_AMBIENT_CLOCK {
        if let Some(mut host) = try_borrow_host(hwnd) {
            if host.app.is_ambient {
                let (t_str, d_str) = host.current_ambient_clock_text();
                if host.app.update_ambient_clock(t_str, d_str) {
                    host.dirty = true;
                    host.request_frame();
                }
            }
        }
    } else if wparam.0 == TIMER_WALLPAPER_DEBOUNCE {
        let _ = KillTimer(hwnd, TIMER_WALLPAPER_DEBOUNCE);
        if let Some(mut host) = try_borrow_host(hwnd) {
            host.request_wallpaper_sample();
        }
    } else if wparam.0 == TIMER_WALLPAPER_POLL {
        if let Some(mut host) = try_borrow_host(hwnd) {
            host.on_wallpaper_poll_tick();
        }
    } else if wparam.0 == TIMER_WALLPAPER_BACKDROP {
        let _ = KillTimer(hwnd, TIMER_WALLPAPER_BACKDROP);
        if let Some(mut host) = try_borrow_host(hwnd) {
            if host.app.is_visible()
                && host.app.context_menu.is_none()
                && host.ensure_glass_ready()
            {
                host.refresh_backdrop_for_wallpaper_change();
            }
        }
    } else if wparam.0 == TIMER_LIVE_BACKDROP {
        if let Some(mut host) = try_borrow_host(hwnd) {
            host.on_live_backdrop_tick();
        }
    } else if wparam.0 == TIMER_TOAST_DISMISS {
        let _ = KillTimer(hwnd, TIMER_TOAST_DISMISS);
        if let Some(mut host) = try_borrow_host(hwnd) {
            if host.app.begin_toast_fade_out() {
                host.dirty = true;
                host.request_frame();
            } else if host.app.is_visible() {
                host.render();
            }
        }
    } else if wparam.0 == TIMER_LIST_SCROLL_CUE {
        let _ = KillTimer(hwnd, TIMER_LIST_SCROLL_CUE);
        if let Some(mut host) = try_borrow_host(hwnd) {
            if host.app.begin_list_scroll_cue_fade_out() {
                host.dirty = true;
                host.request_frame();
            } else if host.app.is_visible() {
                host.render();
            }
        }
    } else if wparam.0 == TIMER_WORKSPACE_LAUNCH {
        if let Some(mut host) = try_borrow_host(hwnd) {
            host.on_workspace_launch_tick();
        }
    } else if wparam.0 == TIMER_GPU_HIBERNATE {
        if let Some(mut host) = try_borrow_host(hwnd) {
            host.on_gpu_hibernate_timer();
        }
    } else if wparam.0 == TIMER_UPDATE_AUTO_CHECK {
        if let Some(mut host) = try_borrow_host(hwnd) {
            host.on_update_auto_check_timer();
        }
    } else if wparam.0 == TIMER_SMOKE_EXIT {
        let _ = KillTimer(hwnd, TIMER_SMOKE_EXIT);
        (*slot).request_exit();
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
    }
    LRESULT(0)
}
