use super::super::host_lifecycle::try_borrow_host;
use super::super::WindowHost;
use crate::app::ClickOutcome;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture, VK_SHIFT};

fn guard_pending_hide(host: &mut WindowHost) -> bool {
    if host.pending_hide.is_some_and(|p| p.cancelable_by_pointer_move) {
        host.cancel_pending_hide();
        false
    } else {
        host.pending_hide.is_some()
    }
}

pub(super) unsafe fn handle_mouse_move(hwnd: HWND, lparam: LPARAM) -> LRESULT {
    if let Some(mut host) = try_borrow_host(hwnd) {
        if host.app.is_visible() {
            if guard_pending_hide(&mut host) {
                return LRESULT(0);
            }
            host.ensure_mouse_track();
            let prev_width = host.app.desired_panel_width_dip();
            let (x, y) = host.cursor_dip(lparam);
            let now_ms = host.now_ms();
            let (changed, arm_folder) = host.app.on_pointer_move(x, y, now_ms);
            host.sync_drag_auto_hide_lock();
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

pub(super) unsafe fn handle_mouse_leave(hwnd: HWND) -> LRESULT {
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

pub(super) unsafe fn handle_mouse_wheel(hwnd: HWND, wparam: WPARAM) -> LRESULT {
    if let Some(mut host) = try_borrow_host(hwnd) {
        if guard_pending_hide(&mut host) {
            return LRESULT(0);
        }
        if host.app.is_expanded {
            let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
            if host.app.on_wheel(delta) {
                host.sync_drag_auto_hide_lock();
                host.dirty = true;
                host.request_frame();
            }
        }
    }
    LRESULT(0)
}

pub(super) unsafe fn handle_lbutton_down(hwnd: HWND, lparam: LPARAM) -> LRESULT {
    if let Some(mut host) = try_borrow_host(hwnd) {
        if guard_pending_hide(&mut host) {
            return LRESULT(0);
        }
        host.suppress_next_rbutton_up = false;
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

pub(super) unsafe fn handle_capture_changed(hwnd: HWND) -> LRESULT {
    if let Some(mut host) = try_borrow_host(hwnd) {
        let canceled = host.app.on_pointer_cancel();
        host.unlock_drag_auto_hide();
        if canceled {
            host.dirty = true;
            host.request_frame();
        }
    }
    LRESULT(0)
}

pub(super) unsafe fn handle_lbutton_up(hwnd: HWND, lparam: LPARAM) -> LRESULT {
    let _ = ReleaseCapture();
    if let Some(mut host) = try_borrow_host(hwnd) {
        host.unlock_drag_auto_hide();
        if guard_pending_hide(&mut host) {
            return LRESULT(0);
        }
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
                            let had_popover = host.app.open_folder_id.is_some();
                            if host.app.clear_search_query() {
                                if had_popover && host.app.open_folder_id.is_none() {
                                    host.sync_panel_geometry(false, None);
                                }
                                host.sync_ime_anchor();
                                host.dirty = true;
                                host.request_frame();
                            }
                        } else if host.app.search_entered_from_peek {
                            if host.app.exit_top_bar_mode() {
                                host.sync_panel_geometry(false, None);
                            }
                            host.exit_interactive_focus(true);
                            host.dirty = true;
                            host.request_frame();
                        } else {
                            host.hide_panel_ex(0, true);
                        }
                    } else if host.app.is_renaming_folder() {
                        host.commit_folder_rename();
                    } else if host.app.is_creating_app_group() {
                        host.commit_create_app_group();
                    } else if host.app.is_editing_app_aliases() {
                        host.commit_app_aliases();
                    } else if host.app.is_editing_app_group() {
                        host.exit_group_picker(true);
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
                    let force_new = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
                    host.launch_and_record_ex(&target, false, force_new);
                    let cooldown = host.app.config.edge.cooldown_after_launch_ms;
                    host.hide_panel(cooldown);
                }
                ClickOutcome::OpenFolder(fid) => {
                    if host.app.onboarding_active {
                        host.complete_onboarding();
                    }
                    host.open_folder_popover(&fid);
                }
                ClickOutcome::ManageAppGroup(gid) => {
                    if host.app.onboarding_active {
                        host.complete_onboarding();
                    }
                    host.open_app_group_manage(&gid);
                }
                ClickOutcome::ToggleGroupMember(app_name) => {
                    host.toggle_group_picker_app(&app_name);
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
                ClickOutcome::ReorderCommitted(cmd) => {
                    let _ = host.execute_reorder_command(cmd, "拖拽排序");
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

pub(super) unsafe fn handle_rbutton_down(hwnd: HWND) -> LRESULT {
    if let Some(mut host) = try_borrow_host(hwnd) {
        if guard_pending_hide(&mut host) {
            return LRESULT(0);
        }
        host.suppress_next_rbutton_up = host.cancel_active_drag_and_unlock();
    }
    LRESULT(0)
}

pub(super) unsafe fn handle_rbutton_up(hwnd: HWND, lparam: LPARAM) -> LRESULT {
    if let Some(mut host) = try_borrow_host(hwnd) {
        if guard_pending_hide(&mut host) {
            return LRESULT(0);
        }
        if std::mem::take(&mut host.suppress_next_rbutton_up)
            || host.cancel_active_drag_and_unlock()
        {
            return LRESULT(0);
        }
        let (x, y) = host.cursor_dip(lparam);
        host.handle_right_click(x, y);
    }
    LRESULT(0)
}
