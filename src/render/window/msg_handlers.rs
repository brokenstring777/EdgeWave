mod keyboard;
mod pointer;
mod system;

use super::host_lifecycle::{
    host_slot_ptr, try_borrow_host, HostSlot, DEFERRED_DISPLAY_CHANGE, DEFERRED_POWER_RESUME,
    DEFERRED_POWER_STATUS, DEFERRED_POWER_SUSPEND, DEFERRED_REPAINT, DEFERRED_SESSION_LOCK,
    DEFERRED_SESSION_UNLOCK, DEFERRED_SETTING_CHANGE, DEFERRED_TASKBAR_CREATED, DEFERRED_WAKE,
    DEFERRED_WALLPAPER_CHANGE, DEFERRED_WORKAREA_CHANGE,
};
use super::{
    WindowHost, HOTKEY_ID_SEARCH, TIMER_LIVE_BACKDROP, TIMER_SMOKE_EXIT, TIMER_WALLPAPER_POLL,
    TIMER_UPDATE_AUTO_CHECK, WM_APP_SHOW_EXISTING, WM_APP_TRAY, WM_APP_WAKE, WM_MOUSELEAVE,
};
use crate::platform::monitor;
use crate::platform::session_watch::{
    PBT_APMPOWERSTATUSCHANGE, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND,
    WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, UnregisterHotKey};
use windows::Win32::UI::Shell::DragAcceptFiles;
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, KillTimer, PostMessageW, PostQuitMessage, SetWindowLongPtrW,
    GWLP_USERDATA, SPI_SETDESKWALLPAPER, SPI_SETWORKAREA, WA_INACTIVE, WM_ACTIVATE,
    WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_DRAWITEM, WM_DROPFILES, WM_DWMCOLORIZATIONCOLORCHANGED, WM_ERASEBKGND, WM_HOTKEY,
    WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_STARTCOMPOSITION, WM_INITMENUPOPUP,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_MEASUREITEM, WM_MENUCHAR,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_NULL, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SETTINGCHANGE, WM_SIZE, WM_SYSCHAR, WM_SYSKEYDOWN, WM_TIMER,
};

unsafe fn handle_reentrant_message(
    hwnd: HWND,
    slot: *const HostSlot<WindowHost>,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let taskbar_created = super::host_lifecycle::taskbar_created_msg();
    match msg {
        WM_APP_WAKE => {
            (*slot).mark_deferred(DEFERRED_WAKE);
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            (*slot).mark_deferred(DEFERRED_DISPLAY_CHANGE);
            LRESULT(0)
        }
        WM_SETTINGCHANGE if wparam.0 == SPI_SETWORKAREA.0 as usize => {
            (*slot).mark_deferred(DEFERRED_WORKAREA_CHANGE);
            LRESULT(0)
        }
        WM_SETTINGCHANGE if wparam.0 == SPI_SETDESKWALLPAPER.0 as usize => {
            (*slot).mark_deferred(DEFERRED_WALLPAPER_CHANGE);
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            (*slot).mark_deferred(DEFERRED_SETTING_CHANGE);
            LRESULT(0)
        }
        WM_POWERBROADCAST => match wparam.0 {
            PBT_APMPOWERSTATUSCHANGE => {
                (*slot).mark_deferred(DEFERRED_POWER_STATUS);
                LRESULT(1)
            }
            PBT_APMSUSPEND => {
                (*slot).mark_deferred_power(DEFERRED_POWER_SUSPEND);
                LRESULT(1)
            }
            PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => {
                (*slot).mark_deferred_power(DEFERRED_POWER_RESUME);
                LRESULT(1)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        },
        WM_WTSSESSION_CHANGE => {
            match wparam.0 {
                WTS_SESSION_LOCK => (*slot).mark_deferred_session(DEFERRED_SESSION_LOCK),
                WTS_SESSION_UNLOCK => (*slot).mark_deferred_session(DEFERRED_SESSION_UNLOCK),
                _ => {}
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            // 重入期间原 lparam 指针在返回后可能失效，延后刷新显示器/DPI 并在下次渲染时对齐。
            (*slot).mark_deferred(DEFERRED_DISPLAY_CHANGE);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_PAINT => {
            // 必须验证更新区域，否则 Windows 会持续重发 WM_PAINT 形成死循环。
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            let _ = EndPaint(hwnd, &ps);
            (*slot).mark_deferred(DEFERRED_REPAINT);
            LRESULT(0)
        }
        WM_CLOSE => {
            (*slot).request_exit();
            let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_SMOKE_EXIT {
                let _ = KillTimer(hwnd, TIMER_SMOKE_EXIT);
                (*slot).request_exit();
                let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            LRESULT(0)
        }
        WM_DROPFILES => {
            super::drop_files::finish_drop_handle(wparam);
            LRESULT(0)
        }
        WM_APP_TRAY
        | WM_APP_SHOW_EXISTING
        | WM_HOTKEY
        | WM_SIZE
        | WM_MOUSEMOVE
        | WM_MOUSELEAVE
        | WM_MOUSEWHEEL
        | WM_LBUTTONDOWN
        | WM_MBUTTONUP
        | WM_RBUTTONDOWN
        | WM_RBUTTONUP
        | WM_CAPTURECHANGED
        | WM_CHAR
        | WM_SYSCHAR
        | WM_SYSKEYDOWN => LRESULT(0),
        WM_ACTIVATE
        | WM_IME_STARTCOMPOSITION
        | WM_IME_COMPOSITION
        | WM_IME_ENDCOMPOSITION => DefWindowProcW(hwnd, msg, wparam, lparam),
        WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR => {
            if let Some(res) =
                crate::platform::shell_menu::handle_shell_menu_message(msg, wparam, lparam)
            {
                res
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        _ if taskbar_created != 0 && msg == taskbar_created => {
            (*slot).mark_deferred(DEFERRED_TASKBAR_CREATED);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub(super) unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let taskbar_created = super::host_lifecycle::taskbar_created_msg();
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_DESTROY => {
            DragAcceptFiles(hwnd, false);
            let _ = UnregisterHotKey(hwnd, HOTKEY_ID_SEARCH);
            if let Some(mut host) = try_borrow_host(hwnd) {
                host.stop_anim_timer();
                host.stop_ambient_clock_timer();
                host.cancel_folder_hover_timer();
                host.cancel_record_done_timer();
                host.cancel_wallpaper_backdrop_timer();
                host.cancel_toast_dismiss_timer();
                host.cancel_list_scroll_cue_timer();
                host.cancel_workspace_launch_timer();
                host.cancel_gpu_hibernate_timer();
                let _ = KillTimer(hwnd, TIMER_UPDATE_AUTO_CHECK);
                host.updater.shutdown();
                host.stop_music_service();
                host.session_watch = None;
                host.unlock_drag_auto_hide();
                if host.wallpaper_poll_running {
                    let _ = KillTimer(hwnd, TIMER_WALLPAPER_POLL);
                    host.wallpaper_poll_running = false;
                }
                if host.live_backdrop_interval_ms.is_some() {
                    let _ = KillTimer(hwnd, TIMER_LIVE_BACKDROP);
                    host.live_backdrop_interval_ms = None;
                }
                crate::platform::wallpaper::release_live_strip_cache();
                if let Some(scrim) = &mut host.scrim {
                    scrim.hide();
                }
                host.revert_settings_preview_on_destroy();
                host.settings_window = None;
            }
            PostQuitMessage(0);
            return LRESULT(0);
        }
        WM_NCDESTROY => {
            // 仅摘除 GWLP_USERDATA，绝不在消息处理栈帧中 drop 宿主；统一由 run_app 退出循环后释放。
            let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            return LRESULT(0);
        }
        _ => {}
    }

    let slot = host_slot_ptr(hwnd);
    if slot.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    if (*slot).is_borrowed() {
        return handle_reentrant_message(hwnd, slot, msg, wparam, lparam);
    }

    match msg {
        WM_APP_WAKE => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                host.drain_events();
            }
            LRESULT(0)
        }
        WM_APP_TRAY => {
            let should_exit = if let Some(mut host) = try_borrow_host(hwnd) {
                host.handle_tray_message((lparam.0 & 0xFFFF) as u32);
                std::mem::take(&mut host.exit_requested)
            } else {
                false
            };
            if should_exit {
                (*slot).request_exit();
            }
            LRESULT(0)
        }
        WM_APP_SHOW_EXISTING => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                let primary = monitor::primary_index(&host.monitors);
                host.show_panel_on_monitor(primary, true);
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            if wparam.0 == HOTKEY_ID_SEARCH as usize {
                if let Some(mut host) = try_borrow_host(hwnd) {
                    if host.app.is_expanded && host.app.is_search_active() && host.pending_hide.is_none() {
                        host.hide_panel_ex(0, true);
                    } else {
                        let mon_idx = host.monitor_under_cursor();
                        host.show_panel_interactive(mon_idx, false);
                    }
                }
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            let state = (wparam.0 & 0xFFFF) as u32;
            if state == WA_INACTIVE {
                if let Some(mut host) = try_borrow_host(hwnd) {
                    host.pending_high_surrogate = None;
                    if host.activatable_mode
                        && host.app.is_expanded
                        && !host.watcher.is_pause_auto_hide()
                    {
                        if host.app.panel_pinned {
                            if host.app.is_recording_hotkey() {
                                let had_popover = host.app.exit_top_bar_mode();
                                host.cancel_record_done_timer();
                                if had_popover {
                                    host.sync_panel_geometry(false, None);
                                }
                            }
                            host.exit_interactive_focus(false);
                            host.dirty = true;
                            host.request_frame();
                        } else {
                            host.hide_panel_ex(0, false);
                        }
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DISPLAYCHANGE => system::handle_display_change(hwnd),
        WM_POWERBROADCAST => match wparam.0 {
            PBT_APMPOWERSTATUSCHANGE => {
                if let Some(mut host) = try_borrow_host(hwnd) {
                    host.refresh_power_status();
                }
                // Win32 规范：处理完电源广播子事件必须返回 TRUE。
                LRESULT(1)
            }
            PBT_APMSUSPEND => {
                if let Some(mut host) = try_borrow_host(hwnd) {
                    host.on_session_lock_or_suspend("系统挂起");
                }
                LRESULT(1)
            }
            PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => {
                if let Some(mut host) = try_borrow_host(hwnd) {
                    host.on_power_resume();
                }
                LRESULT(1)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        },
        WM_WTSSESSION_CHANGE => {
            match wparam.0 {
                WTS_SESSION_LOCK => {
                    if let Some(mut host) = try_borrow_host(hwnd) {
                        host.on_session_lock_or_suspend("系统锁屏");
                    }
                }
                WTS_SESSION_UNLOCK => {
                    if let Some(mut host) = try_borrow_host(hwnd) {
                        host.on_session_unlock();
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            system::handle_setting_change(hwnd, msg, wparam)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            if let Some(mut host) = try_borrow_host(hwnd) {
                if host.app.is_visible() {
                    host.render();
                }
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SIZE => system::handle_size(hwnd, lparam),
        WM_DPICHANGED => system::handle_dpi_changed(hwnd),
        WM_DROPFILES => super::drop_files::handle_drop_files(hwnd, wparam),
        WM_MOUSEMOVE => pointer::handle_mouse_move(hwnd, lparam),
        WM_MOUSELEAVE => pointer::handle_mouse_leave(hwnd),
        WM_MOUSEWHEEL => pointer::handle_mouse_wheel(hwnd, wparam),
        WM_LBUTTONDOWN => pointer::handle_lbutton_down(hwnd, lparam),
        WM_CAPTURECHANGED => pointer::handle_capture_changed(hwnd),
        WM_LBUTTONUP => pointer::handle_lbutton_up(hwnd, lparam),
        WM_MBUTTONUP => pointer::handle_mbutton_up(hwnd, lparam),
        WM_RBUTTONDOWN => pointer::handle_rbutton_down(hwnd),
        WM_RBUTTONUP => pointer::handle_rbutton_up(hwnd, lparam),
        WM_KEYDOWN | WM_SYSKEYDOWN => keyboard::handle_keydown(hwnd, msg, wparam, lparam),
        WM_CHAR | WM_SYSCHAR => keyboard::handle_char(hwnd, msg, wparam),
        WM_IME_STARTCOMPOSITION => keyboard::handle_ime_start(hwnd, msg, wparam, lparam),
        WM_IME_COMPOSITION => keyboard::handle_ime_composition(hwnd, msg, wparam, lparam),
        WM_IME_ENDCOMPOSITION => keyboard::handle_ime_end(hwnd, msg, wparam, lparam),
        WM_TIMER => system::handle_timer(hwnd, slot, wparam),
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR => {
            if let Some(res) =
                crate::platform::shell_menu::handle_shell_menu_message(msg, wparam, lparam)
            {
                res
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        _ if taskbar_created != 0 && msg == taskbar_created => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                let ui_lang = host.app.ui_lang;
                let _ = host.tray.re_register(ui_lang);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
