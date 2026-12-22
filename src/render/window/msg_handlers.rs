use super::host_lifecycle::{
    host_slot_ptr, try_borrow_host, HostSlot, DEFERRED_DISPLAY_CHANGE, DEFERRED_REPAINT,
    DEFERRED_SETTING_CHANGE, DEFERRED_WAKE,
};
use super::{
    format_local_clock_date, query_system_reduce_motion, WindowHost, HOTKEY_ID_SEARCH,
    TIMER_AMBIENT_CLOCK, TIMER_ANIM, TIMER_FOLDER_HOVER, TIMER_LIVE_BACKDROP,
    TIMER_RECORD_DONE_HIDE, TIMER_SMOKE_EXIT, TIMER_WALLPAPER_BACKDROP, TIMER_WALLPAPER_POLL,
    WM_APP_SHOW_EXISTING, WM_APP_TRAY, WM_APP_WAKE, WM_MOUSELEAVE,
};
use crate::app::ClickOutcome;
use crate::core::layout::{HitTarget, PanelSide};
use crate::core::logger;
use crate::core::search::HotkeySpec;
use crate::platform::monitor;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME,
    VK_LEFT, VK_LWIN, VK_MENU, VK_RETURN, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
    UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, KillTimer, PostMessageW, PostQuitMessage, SetTimer,
    SetWindowLongPtrW, SetWindowPos, GWLP_USERDATA, HWND_TOPMOST, SPI_SETDESKWALLPAPER,
    SPI_SETWORKAREA, SWP_NOACTIVATE, WA_INACTIVE, WM_ACTIVATE, WM_CAPTURECHANGED, WM_CHAR,
    WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_DWMCOLORIZATIONCOLORCHANGED,
    WM_ERASEBKGND, WM_HOTKEY, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_STARTCOMPOSITION,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_NULL,
    WM_PAINT, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_SIZE, WM_SYSCHAR, WM_SYSKEYDOWN, WM_TIMER,
};

unsafe fn handle_reentrant_message(
    hwnd: HWND,
    slot: *const HostSlot<WindowHost>,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_APP_WAKE => {
            (*slot).mark_deferred(DEFERRED_WAKE);
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            (*slot).mark_deferred(DEFERRED_DISPLAY_CHANGE);
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            (*slot).mark_deferred(DEFERRED_SETTING_CHANGE);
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
        WM_APP_TRAY
        | WM_APP_SHOW_EXISTING
        | WM_HOTKEY
        | WM_SIZE
        | WM_MOUSEMOVE
        | WM_MOUSELEAVE
        | WM_MOUSEWHEEL
        | WM_LBUTTONDOWN
        | WM_RBUTTONUP
        | WM_CAPTURECHANGED
        | WM_CHAR
        | WM_SYSCHAR
        | WM_SYSKEYDOWN => LRESULT(0),
        WM_ACTIVATE
        | WM_IME_STARTCOMPOSITION
        | WM_IME_COMPOSITION
        | WM_IME_ENDCOMPOSITION => DefWindowProcW(hwnd, msg, wparam, lparam),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub(super) unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_DESTROY => {
            let _ = UnregisterHotKey(hwnd, HOTKEY_ID_SEARCH);
            if let Some(mut host) = try_borrow_host(hwnd) {
                host.stop_anim_timer();
                host.stop_ambient_clock_timer();
                host.cancel_folder_hover_timer();
                host.cancel_record_done_timer();
                host.cancel_wallpaper_backdrop_timer();
                if host.wallpaper_poll_running {
                    let _ = KillTimer(hwnd, TIMER_WALLPAPER_POLL);
                    host.wallpaper_poll_running = false;
                }
                if host.live_backdrop_running {
                    let _ = KillTimer(hwnd, TIMER_LIVE_BACKDROP);
                    host.live_backdrop_running = false;
                }
                if let Some(scrim) = &mut host.scrim {
                    scrim.hide();
                }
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
                    if host.app.is_expanded && host.app.is_search_active() {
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
                    if host.activatable_mode
                        && host.app.is_expanded
                        && !host.watcher.is_pause_auto_hide()
                    {
                        host.hide_panel_ex(0, false);
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DISPLAYCHANGE => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                host.refresh_monitors();
                if host.app.is_visible() {
                    host.last_region_rects.clear();
                    host.last_region_origin = None;
                    if let Some(glass) = &mut host.glass {
                        glass.clear_backdrop();
                    }
                    host.sync_panel_geometry(false, None);
                    if host
                        .app
                        .config
                        .resolved_glass_density()
                        .allows_backdrop_capture()
                    {
                        host.refresh_backdrop_if_visible();
                    } else {
                        host.dirty = true;
                        host.request_frame();
                    }
                }
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                if msg == WM_SETTINGCHANGE && wparam.0 == SPI_SETWORKAREA.0 as usize {
                    host.refresh_monitors();
                    if host.app.is_visible() {
                        host.last_region_rects.clear();
                        host.last_region_origin = None;
                        host.sync_panel_geometry(false, None);
                        host.refresh_backdrop_if_visible();
                    }
                } else if msg == WM_SETTINGCHANGE && wparam.0 == SPI_SETDESKWALLPAPER.0 as usize {
                    host.schedule_wallpaper_backdrop_refresh();
                }
                let reduced = query_system_reduce_motion();
                if reduced != host.app.system_reduce_motion {
                    host.app.set_system_reduce_motion(reduced);
                    logger::info(&format!("检测到系统减少动态效果变化: reduce_motion={reduced}"));
                    if host.app.is_visible() {
                        host.dirty = true;
                        host.request_frame();
                    }
                }
                host.request_wallpaper_sample();
            }
            LRESULT(0)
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
        WM_SIZE => {
            let (w, h) = ((lparam.0 & 0xFFFF) as u32, ((lparam.0 >> 16) & 0xFFFF) as u32);
            if w > 0 && h > 0 {
                if let Some(mut host) = try_borrow_host(hwnd) {
                    let dpi = (GetDpiForWindow(hwnd) as f32).max(96.0);
                    if let Err(err) = host.device.resize(w, h, dpi) {
                        logger::warn(&format!("WM_SIZE 调整后台缓冲失败 ({w}x{h}): {err}"));
                    } else {
                        let (wd, hd) = host.device.size_dip();
                        host.app.on_resize(wd, hd);
                        if host.app.is_expanded {
                            host.dirty = true;
                            host.request_frame();
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = ((wparam.0 & 0xFFFF) as f32).max(96.0);
            let s = *(lparam.0 as *const RECT);
            if let Some(mut host) = try_borrow_host(hwnd) {
                let nw = (host.app.desired_panel_width_dip() * (new_dpi / 96.0))
                    .round()
                    .max(1.0) as i32;
                let nh = (s.bottom - s.top).max(400);
                let _ = SetWindowPos(hwnd, HWND_TOPMOST, s.left, s.top, nw, nh, SWP_NOACTIVATE);
                if host.device.resize(nw as u32, nh as u32, new_dpi).is_ok() {
                    let (wd, hd) = host.device.size_dip();
                    host.app.on_resize(wd, hd);
                    if host.app.is_expanded {
                        host.dirty = true;
                        host.request_frame();
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                if host.app.is_visible() {
                    host.ensure_mouse_track();
                    let prev_width = host.app.desired_panel_width_dip();
                    let (x, y) = host.cursor_dip(lparam);
                    let now_ms = host.now_ms();
                    let (changed, arm_folder) = host.app.on_pointer_move(x, y, now_ms);
                    if arm_folder {
                        host.arm_folder_hover_timer();
                    } else if host.app.pending_hover_folder.is_none() {
                        host.cancel_folder_hover_timer();
                    }
                    if (host.app.desired_panel_width_dip() - prev_width).abs() > 1.0 {
                        host.sync_panel_geometry(false, None);
                    }
                    if changed {
                        host.dirty = true;
                        host.request_frame();
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                host.tracking_mouse = false;
                host.cancel_folder_hover_timer();
                if host.app.is_visible() && host.app.on_pointer_leave() {
                    host.dirty = true;
                    host.request_frame();
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                if host.app.is_expanded {
                    let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
                    if host.app.on_wheel(delta) {
                        host.dirty = true;
                        host.request_frame();
                    }
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                if host.app.is_visible() {
                    let (x, y) = host.cursor_dip(lparam);
                    if host.app.on_pointer_down(x, y) {
                        let _ = SetCapture(hwnd);
                        host.dirty = true;
                        host.request_frame();
                    }
                }
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                if host.app.on_pointer_cancel() {
                    host.dirty = true;
                    host.request_frame();
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            if let Some(mut host) = try_borrow_host(hwnd) {
                if host.app.is_visible() {
                    let prev_width = host.app.desired_panel_width_dip();
                    let (x, y) = host.cursor_dip(lparam);
                    match host.app.on_left_click(x, y) {
                        ClickOutcome::DismissOnboarding => {
                            host.complete_onboarding();
                            host.dirty = true;
                            host.request_frame();
                        }
                        ClickOutcome::EnterSearch => {
                            if host.app.onboarding_active {
                                host.complete_onboarding();
                            }
                            let mon_idx = host.active_monitor;
                            host.show_panel_interactive(mon_idx, false);
                        }
                        ClickOutcome::FocusTopBar(click_x_dip) => {
                            host.handle_top_bar_click(click_x_dip);
                        }
                        ClickOutcome::TopBarAction => {
                            if host.app.is_search_active() {
                                if !host.app.search_editor.is_empty_visual() {
                                    if host.app.clear_search_query() {
                                        host.sync_ime_anchor();
                                        host.dirty = true;
                                        host.request_frame();
                                    }
                                } else if host.app.search_entered_from_peek {
                                    host.app.exit_top_bar_mode();
                                    host.exit_interactive_focus(true);
                                    host.dirty = true;
                                    host.request_frame();
                                } else {
                                    host.hide_panel_ex(0, true);
                                }
                            } else if host.app.is_renaming_folder() {
                                host.commit_folder_rename();
                            } else if host.app.is_recording_hotkey() {
                                host.hide_panel_ex(0, true);
                            }
                        }
                        ClickOutcome::SwitchToAppsMode => {
                            host.switch_to_apps_mode();
                        }
                        ClickOutcome::LaunchAndHide(target) => {
                            if host.app.onboarding_active {
                                host.complete_onboarding();
                            }
                            host.launch_and_record(&target, false);
                            let cooldown = host.app.config.edge.cooldown_after_launch_ms;
                            host.hide_panel(cooldown);
                        }
                        ClickOutcome::OpenFolder(fid) => {
                            if host.app.onboarding_active {
                                host.complete_onboarding();
                            }
                            host.open_folder_popover(&fid);
                        }
                        ClickOutcome::ContextMenuExecuted { target, action } => {
                            host.execute_context_menu_action(target, action);
                        }
                        ClickOutcome::ContextMenuDismissed => {
                            host.watcher
                                .set_pause_leave_timer(host.app.needs_interactive_top_bar());
                            host.dirty = true;
                            host.request_frame();
                        }
                        ClickOutcome::NeedFrame => {
                            if host.activatable_mode && !host.app.needs_interactive_top_bar() {
                                host.exit_interactive_focus(true);
                            }
                            if (host.app.desired_panel_width_dip() - prev_width).abs() > 1.0 {
                                host.sync_panel_geometry(false, None);
                            }
                            host.dirty = true;
                            host.request_frame();
                        }
                        ClickOutcome::None => {}
                    }
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                let (x, y) = host.cursor_dip(lparam);
                host.handle_right_click(x, y);
            }
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                let vk = (wparam.0 & 0xFFFF) as u32;
                if host.app.is_recording_hotkey() {
                    if vk == u32::from(VK_ESCAPE.0) {
                        host.hide_panel_ex(0, true);
                        return LRESULT(0);
                    }
                    let ctrl = GetKeyState(i32::from(VK_CONTROL.0)) < 0;
                    let alt = GetKeyState(i32::from(VK_MENU.0)) < 0;
                    let shift = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
                    let win = GetKeyState(i32::from(VK_LWIN.0)) < 0
                        || GetKeyState(i32::from(VK_RWIN.0)) < 0;
                    if let Some(spec) = HotkeySpec::from_key_press(ctrl, alt, shift, win, vk) {
                        if host.try_apply_recorded_hotkey(&spec) {
                            let ui_lang = host.app.ui_lang;
                            host.app.set_hotkey_record_status(
                                ui_lang.hotkey_active(&spec.display_label()),
                                false,
                            );
                            let _ = SetTimer(hwnd, TIMER_RECORD_DONE_HIDE, 750, None);
                        } else {
                            let ui_lang = host.app.ui_lang;
                            host.app.set_hotkey_record_status(
                                ui_lang.hotkey_in_use(&spec.display_label()),
                                true,
                            );
                        }
                        host.dirty = true;
                        host.request_frame();
                    }
                    return LRESULT(0);
                }

                if host.app.onboarding_active
                    && (vk == u32::from(VK_ESCAPE.0)
                        || vk == u32::from(VK_RETURN.0)
                        || vk == u32::from(VK_SPACE.0))
                {
                    host.complete_onboarding();
                    host.dirty = true;
                    host.request_frame();
                    return LRESULT(0);
                }

                if host.app.is_renaming_folder() {
                    if vk == u32::from(VK_ESCAPE.0) {
                        host.app.exit_top_bar_mode();
                        host.exit_interactive_focus(true);
                        host.dirty = true;
                        host.request_frame();
                    } else if vk == u32::from(VK_RETURN.0) {
                        host.commit_folder_rename();
                    } else {
                        let ctrl = GetKeyState(i32::from(VK_CONTROL.0)) < 0;
                        if host.handle_editor_keydown(vk, ctrl) {
                            return LRESULT(0);
                        }
                        drop(host);
                        return if msg == WM_SYSKEYDOWN {
                            LRESULT(0)
                        } else {
                            DefWindowProcW(hwnd, msg, wparam, lparam)
                        };
                    }
                    return LRESULT(0);
                }

                if vk == u32::from(VK_ESCAPE.0) {
                    if host.app.close_context_menu() {
                        host.watcher
                            .set_pause_leave_timer(host.app.needs_interactive_top_bar());
                        host.dirty = true;
                        host.request_frame();
                    } else if host.app.is_search_active() {
                        if host.app.search_entered_from_peek {
                            host.app.exit_top_bar_mode();
                            host.exit_interactive_focus(true);
                            host.dirty = true;
                            host.request_frame();
                        } else {
                            host.hide_panel_ex(0, true);
                        }
                    } else if host.app.open_folder_id.is_some()
                        && matches!(
                            host.app.keyboard_focus,
                            Some(HitTarget::PopoverOpenDirButton | HitTarget::PopoverFileRow(_))
                        )
                    {
                        if let Some(fid) = host.app.open_folder_id.clone() {
                            host.app.close_folder();
                            host.app.keyboard_focus = Some(HitTarget::FolderRow(fid));
                            host.sync_panel_geometry(false, None);
                            host.dirty = true;
                            host.request_frame();
                        }
                    } else {
                        host.hide_panel_ex(0, true);
                    }
                    return LRESULT(0);
                }

                if host.app.is_search_active() {
                    if vk == u32::from(VK_RETURN.0) {
                        if let Some(target) = host.app.selected_search_target() {
                            host.launch_and_record(&target, false);
                            let cooldown = host.app.config.edge.cooldown_after_launch_ms;
                            host.hide_panel_ex(cooldown, false);
                        }
                        return LRESULT(0);
                    } else if vk == u32::from(VK_UP.0) {
                        if host.app.on_search_move_selection(-1) {
                            host.dirty = true;
                            host.request_frame();
                        }
                        return LRESULT(0);
                    } else if vk == u32::from(VK_DOWN.0) {
                        if host.app.on_search_move_selection(1) {
                            host.dirty = true;
                            host.request_frame();
                        }
                        return LRESULT(0);
                    } else {
                        let ctrl = GetKeyState(i32::from(VK_CONTROL.0)) < 0;
                        if host.handle_editor_keydown(vk, ctrl) {
                            return LRESULT(0);
                        }
                    }
                } else if host.app.is_visible() {
                    if vk == u32::from(VK_TAB.0) {
                        let shift = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
                        if host.app.on_keyboard_tab(shift) {
                            host.dirty = true;
                            host.request_frame();
                        }
                        return LRESULT(0);
                    } else if vk == u32::from(VK_UP.0) {
                        if host.app.on_keyboard_move_vertical(-1) {
                            host.dirty = true;
                            host.request_frame();
                        }
                        return LRESULT(0);
                    } else if vk == u32::from(VK_DOWN.0) {
                        if host.app.on_keyboard_move_vertical(1) {
                            host.dirty = true;
                            host.request_frame();
                        }
                        return LRESULT(0);
                    } else if vk == u32::from(VK_HOME.0) || vk == u32::from(VK_END.0) {
                        if host.app.on_keyboard_home_end(vk == u32::from(VK_END.0)) {
                            host.dirty = true;
                            host.request_frame();
                        }
                        return LRESULT(0);
                    } else if vk == u32::from(VK_LEFT.0) || vk == u32::from(VK_RIGHT.0) {
                        let towards_list = (host.app.side == PanelSide::Left && vk == u32::from(VK_RIGHT.0))
                            || (host.app.side == PanelSide::Right && vk == u32::from(VK_LEFT.0));
                        if towards_list {
                            if let Some(HitTarget::FolderRow(fid)) = host.app.keyboard_focus.clone() {
                                host.open_folder_popover(&fid);
                                host.app.keyboard_focus = Some(HitTarget::PopoverOpenDirButton);
                                host.dirty = true;
                                host.request_frame();
                            } else if host.app.on_keyboard_tab(false) {
                                host.dirty = true;
                                host.request_frame();
                            }
                        } else if host.app.on_keyboard_tab(true) {
                            host.dirty = true;
                            host.request_frame();
                        }
                        return LRESULT(0);
                    } else if vk == u32::from(VK_RETURN.0) || vk == u32::from(VK_SPACE.0) {
                        match host.app.on_keyboard_activate() {
                            ClickOutcome::LaunchAndHide(target) => {
                                host.launch_and_record(&target, false);
                                let cooldown = host.app.config.edge.cooldown_after_launch_ms;
                                host.hide_panel_ex(cooldown, false);
                            }
                            ClickOutcome::OpenFolder(fid) => {
                                host.open_folder_popover(&fid);
                                host.app.keyboard_focus = Some(HitTarget::PopoverOpenDirButton);
                                host.dirty = true;
                                host.request_frame();
                            }
                            ClickOutcome::NeedFrame => {
                                host.dirty = true;
                                host.request_frame();
                            }
                            _ => {}
                        }
                        return LRESULT(0);
                    }
                }
            }
            if msg == WM_SYSKEYDOWN {
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_CHAR | WM_SYSCHAR => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                if host.app.is_recording_hotkey() {
                    return LRESULT(0);
                }
                if msg == WM_CHAR && (host.app.is_search_active() || host.app.is_renaming_folder())
                {
                    let code = (wparam.0 & 0xFFFF) as u16;
                    let ch_opt = if (0xD800..=0xDBFF).contains(&code) {
                        host.pending_high_surrogate = Some(code);
                        None
                    } else if (0xDC00..=0xDFFF).contains(&code) {
                        host.pending_high_surrogate.take().and_then(|hi| {
                            let cp = 0x10000
                                + (((u32::from(hi) - 0xD800) << 10) | (u32::from(code) - 0xDC00));
                            char::from_u32(cp)
                        })
                    } else {
                        host.pending_high_surrogate = None;
                        char::from_u32(u32::from(code))
                    };
                    if let Some(ch) = ch_opt {
                        let changed = if host.app.is_renaming_folder() {
                            host.app.on_rename_char(ch)
                        } else {
                            host.app.on_search_char(ch)
                        };
                        if changed {
                            host.sync_ime_anchor();
                            host.dirty = true;
                            host.request_frame();
                        }
                    }
                    return LRESULT(0);
                }
            }
            LRESULT(0)
        }
        WM_IME_STARTCOMPOSITION => {
            if let Some(host) = try_borrow_host(hwnd) {
                host.sync_ime_anchor();
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_IME_COMPOSITION => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                host.handle_ime_composition(lparam.0 as u32);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_IME_ENDCOMPOSITION => {
            if let Some(mut host) = try_borrow_host(hwnd) {
                host.handle_ime_end_composition();
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_TIMER => {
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
                    host.hide_panel_ex(0, true);
                }
            } else if wparam.0 == TIMER_AMBIENT_CLOCK {
                if let Some(mut host) = try_borrow_host(hwnd) {
                    if host.app.is_ambient {
                        let (t_str, d_str) = format_local_clock_date(host.app.ui_lang);
                        if host.app.update_ambient_clock(t_str, d_str) {
                            host.dirty = true;
                            host.request_frame();
                        }
                    }
                }
            } else if wparam.0 == TIMER_WALLPAPER_POLL {
                if let Some(host) = try_borrow_host(hwnd) {
                    if host.app.is_visible() {
                        host.request_wallpaper_sample();
                    }
                }
            } else if wparam.0 == TIMER_WALLPAPER_BACKDROP {
                let _ = KillTimer(hwnd, TIMER_WALLPAPER_BACKDROP);
                if let Some(mut host) = try_borrow_host(hwnd) {
                    if host.app.is_visible()
                        && host.app.context_menu.is_none()
                        && host
                            .app
                            .config
                            .resolved_glass_density()
                            .allows_backdrop_capture()
                        && host.glass.is_some()
                    {
                        let _ = host.refresh_backdrop_if_visible_ex(true, true);
                    }
                }
            } else if wparam.0 == TIMER_LIVE_BACKDROP {
                if let Some(mut host) = try_borrow_host(hwnd) {
                    host.on_live_backdrop_tick();
                }
            } else if wparam.0 == TIMER_SMOKE_EXIT {
                let _ = KillTimer(hwnd, TIMER_SMOKE_EXIT);
                (*slot).request_exit();
                let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
