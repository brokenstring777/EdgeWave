use super::super::host_lifecycle::try_borrow_host;
use super::super::TIMER_RECORD_DONE_HIDE;
use crate::app::SearchSlotTarget;
use crate::core::layout::{HitTarget, PanelSide};
use crate::core::quick_actions::{parse_quick_action, parse_search_quick_slot};
use crate::core::search::HotkeySpec;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_BACK, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_LWIN,
    VK_MENU, VK_RETURN, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{DefWindowProcW, SetTimer, WM_CHAR, WM_SYSKEYDOWN};

static SUPPRESS_NEXT_FILTER_SLASH: AtomicBool = AtomicBool::new(false);

pub(super) unsafe fn handle_keydown(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(mut host) = try_borrow_host(hwnd) {
        SUPPRESS_NEXT_FILTER_SLASH.store(false, Ordering::Relaxed);
        let vk = (wparam.0 & 0xFFFF) as u32;
        if vk == u32::from(VK_ESCAPE.0) && host.app.drag.is_active() {
            let _ = host.cancel_active_drag_and_unlock();
            return LRESULT(0);
        }
        let (c, a, s, w) = (GetKeyState(i32::from(VK_CONTROL.0)) < 0, GetKeyState(i32::from(VK_MENU.0)) < 0, GetKeyState(i32::from(VK_SHIFT.0)) < 0, GetKeyState(i32::from(VK_LWIN.0)) < 0 || GetKeyState(i32::from(VK_RWIN.0)) < 0);
        if host.handle_shortcut_help_keydown(vk, c, a, s, w) {
            return LRESULT(0);
        }
        if host.app.is_recording_hotkey() {
            if vk == u32::from(VK_ESCAPE.0) {
                host.hide_panel_ex(0, true);
                return LRESULT(0);
            }
            let ctrl = GetKeyState(i32::from(VK_CONTROL.0)) < 0;
            let alt = GetKeyState(i32::from(VK_MENU.0)) < 0;
            let shift = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
            let win =
                GetKeyState(i32::from(VK_LWIN.0)) < 0 || GetKeyState(i32::from(VK_RWIN.0)) < 0;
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

        if host.app.is_renaming_folder()
            || host.app.is_creating_app_group()
            || host.app.is_editing_app_aliases()
            || host.app.is_editing_custom_args()
        {
            if vk == u32::from(VK_ESCAPE.0) {
                if host.app.exit_top_bar_mode() {
                    host.sync_panel_geometry(false, None);
                }
                host.exit_interactive_focus(true);
                host.dirty = true;
                host.request_frame();
            } else if vk == u32::from(VK_RETURN.0) {
                if host.app.is_creating_app_group() {
                    host.commit_create_app_group();
                } else if host.app.is_editing_app_aliases() {
                    host.commit_app_aliases();
                } else if host.app.is_editing_custom_args() {
                    host.commit_custom_args();
                } else {
                    host.commit_folder_rename();
                }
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

        if host.app.is_editing_app_group() {
            if vk == u32::from(VK_ESCAPE.0) {
                if host.app.clear_group_picker_filter_if_non_empty() {
                    host.sync_ime_anchor();
                    host.dirty = true;
                    host.request_frame();
                } else {
                    host.exit_group_picker(true);
                }
            } else if vk == u32::from(VK_RETURN.0)
                || (vk == u32::from(VK_SPACE.0)
                    && (host.app.search_editor.text().is_empty()
                        || matches!(host.app.keyboard_focus, Some(HitTarget::AppRow(_)))))
            {
                if let Some(name) = host.app.selected_group_picker_app_name() {
                    host.toggle_group_picker_app(&name);
                }
            } else if vk == u32::from(VK_UP.0) {
                if host.app.on_search_move_selection(-1) {
                    host.dirty = true;
                    host.request_frame();
                }
            } else if vk == u32::from(VK_DOWN.0) {
                if host.app.on_search_move_selection(1) {
                    host.dirty = true;
                    host.request_frame();
                }
            } else if (vk == u32::from(VK_HOME.0) || vk == u32::from(VK_END.0))
                && host.app.search_editor.text().is_empty()
            {
                if host.app.on_keyboard_home_end(vk == u32::from(VK_END.0)) {
                    host.dirty = true;
                    host.request_frame();
                }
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

        if host.app.is_popover_filter_active() {
            let ctrl = GetKeyState(i32::from(VK_CONTROL.0)) < 0;
            let shift = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
            if host.handle_popover_filter_keydown(vk, ctrl, shift) {
                return LRESULT(0);
            }
            drop(host);
            return if msg == WM_SYSKEYDOWN {
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            };
        }

        if vk == u32::from(VK_ESCAPE.0) {
            if host.app.close_context_menu() {
                host.watcher
                    .set_pause_leave_timer(host.app.needs_interactive_top_bar());
                host.dirty = true;
                host.request_frame();
            } else if host.app.is_search_active() {
                if host.app.open_folder_id.is_some() && !host.app.popover_anim.is_closing() {
                    // 搜索态 Esc 分层：先只收起文件夹弹出层，保留搜索态与当前关键词。
                    host.app.begin_close_folder();
                    if host.app.open_folder_id.is_none() {
                        host.sync_panel_geometry(false, None);
                    }
                    host.dirty = true;
                    host.request_frame();
                } else if host.app.search_entered_from_peek {
                    if host.app.exit_top_bar_mode() {
                        host.sync_panel_geometry(false, None);
                    }
                    host.exit_interactive_focus(true);
                    host.dirty = true;
                    host.request_frame();
                } else {
                    if host.app.panel_pinned { host.set_panel_pinned(false, false); }
                    host.hide_panel_ex(0, true);
                }
            } else if host.app.open_folder_id.is_some()
                && !host.app.popover_anim.is_closing()
                && matches!(
                    host.app.keyboard_focus,
                    Some(
                        HitTarget::PopoverBackButton
                            | HitTarget::PopoverFilterButton
                            | HitTarget::PopoverSortToggleButton
                            | HitTarget::PopoverOpenDirButton
                            | HitTarget::PopoverLaunchGroupButton
                            | HitTarget::PopoverManageGroupButton
                            | HitTarget::PopoverFileRow(_)
                    )
                )
            {
                if let Some(fid) = host.app.open_folder_id.clone() {
                    host.app.begin_close_folder();
                    host.app.keyboard_focus = Some(HitTarget::FolderRow(fid));
                    if host.app.open_folder_id.is_none() {
                        host.sync_panel_geometry(false, None);
                    }
                    host.dirty = true;
                    host.request_frame();
                }
            } else {
                if host.app.panel_pinned { host.set_panel_pinned(false, false); }
                host.hide_panel_ex(0, true);
            }
            return LRESULT(0);
        }

        if host.app.open_folder_id.is_some() {
            let ctrl = GetKeyState(i32::from(VK_CONTROL.0)) < 0;
            let alt = GetKeyState(i32::from(VK_MENU.0)) < 0;
            let shift = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
            let win =
                GetKeyState(i32::from(VK_LWIN.0)) < 0 || GetKeyState(i32::from(VK_RWIN.0)) < 0;
            if let Some(by_slash) =
                host.try_trigger_popover_filter_shortcut(vk, ctrl, alt, shift, win)
            {
                SUPPRESS_NEXT_FILTER_SLASH.store(by_slash, Ordering::Relaxed);
                return LRESULT(0);
            }
        }

        let quick_scope =
            host.app.is_search_active() || (host.app.is_expanded && host.app.is_visible());
        if quick_scope {
            let ctrl = GetKeyState(i32::from(VK_CONTROL.0)) < 0;
            let shift = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
            let alt = GetKeyState(i32::from(VK_MENU.0)) < 0;
            let win =
                GetKeyState(i32::from(VK_LWIN.0)) < 0 || GetKeyState(i32::from(VK_RWIN.0)) < 0;
            if let Some(action) =
                parse_quick_action(ctrl, shift, alt, win, vk, host.ime_composing())
            {
                host.execute_quick_action(action);
                return LRESULT(0);
            }
        }

        if host.app.is_search_active() {
            if vk == u32::from(VK_RETURN.0) {
                if let Some(fid) = host.app.selected_search_folder_id() {
                    host.open_folder_popover(&fid);
                } else if let Some((app_id, target)) = host.app.selected_search_app_launch() {
                    let force_new = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
                    host.launch_app_and_hide(&target, Some(&app_id), force_new, false);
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
                let alt = GetKeyState(i32::from(VK_MENU.0)) < 0;
                let win =
                    GetKeyState(i32::from(VK_LWIN.0)) < 0 || GetKeyState(i32::from(VK_RWIN.0)) < 0;
                if let Some(index) =
                    parse_search_quick_slot(ctrl, alt, win, vk, host.ime_composing())
                {
                    match host.app.search_slot_target(index) {
                        Some(SearchSlotTarget::Folder(fid)) => {
                            host.app.search_selected = index;
                            host.open_folder_popover(&fid);
                        }
                        Some(SearchSlotTarget::App { app_id, target }) => {
                            let force_new = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
                            host.launch_app_and_hide(&target, Some(&app_id), force_new, false);
                        }
                        None => {}
                    }
                    return LRESULT(0);
                }
                if host.handle_editor_keydown(vk, ctrl) {
                    return LRESULT(0);
                }
            }
        } else if host.app.is_visible() {
            let alt = GetKeyState(i32::from(VK_MENU.0)) < 0;
            let ctrl = GetKeyState(i32::from(VK_CONTROL.0)) < 0;
            let shift = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
            let win =
                GetKeyState(i32::from(VK_LWIN.0)) < 0 || GetKeyState(i32::from(VK_RWIN.0)) < 0;
            if alt
                && !ctrl
                && !shift
                && !win
                && (vk == u32::from(VK_UP.0) || vk == u32::from(VK_DOWN.0))
            {
                let _ = host.handle_keyboard_reorder(if vk == u32::from(VK_UP.0) { -1 } else { 1 });
                return LRESULT(0);
            }
            if host.app.context_menu.is_none()
                && host.app.can_popover_go_back()
                && !host.app.popover_anim.is_closing()
                && !ctrl
                && !shift
                && !win
                && ((!alt && vk == u32::from(VK_BACK.0)) || (alt && vk == u32::from(VK_LEFT.0)))
            {
                host.navigate_popover_back();
                return LRESULT(0);
            }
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
                        host.app.keyboard_focus = Some(host.app.default_popover_keyboard_focus());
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
                let force_new = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
                host.execute_keyboard_activate(force_new);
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

pub(super) unsafe fn handle_char(hwnd: HWND, msg: u32, wparam: WPARAM) -> LRESULT {
    if let Some(mut host) = try_borrow_host(hwnd) {
        if host.app.is_recording_hotkey() || host.take_suppress_shortcut_help_char() {
            return LRESULT(0);
        }
        if msg == WM_CHAR
            && (host.app.is_search_active()
                || host.app.is_renaming_folder()
                || host.app.is_creating_app_group()
                || host.app.is_editing_app_aliases()
                || host.app.is_editing_custom_args()
                || host.app.is_editing_app_group()
                || host.app.is_popover_filter_active())
        {
            let code = (wparam.0 & 0xFFFF) as u16;
            let ch_opt = if (0xD800..=0xDBFF).contains(&code) {
                host.pending_high_surrogate = Some(code);
                None
            } else if (0xDC00..=0xDFFF).contains(&code) {
                host.pending_high_surrogate.take().and_then(|hi| {
                    let cp =
                        0x10000 + (((u32::from(hi) - 0xD800) << 10) | (u32::from(code) - 0xDC00));
                    char::from_u32(cp)
                })
            } else {
                host.pending_high_surrogate = None;
                char::from_u32(u32::from(code))
            };
            if let Some(ch) = ch_opt {
                if SUPPRESS_NEXT_FILTER_SLASH.swap(false, Ordering::Relaxed)
                    && matches!(ch, '/' | '、')
                {
                    return LRESULT(0);
                }
                let had_popover = host.app.open_folder_id.is_some();
                let changed = if host.app.is_popover_filter_active() {
                    host.app.on_popover_filter_char(ch)
                } else if host.app.is_renaming_folder() {
                    host.app.on_rename_char(ch)
                } else if host.app.is_creating_app_group() {
                    host.app.on_create_group_char(ch)
                } else if host.app.is_editing_app_aliases() {
                    host.app.on_alias_char(ch)
                } else if host.app.is_editing_custom_args() {
                    host.app.on_custom_args_char(ch)
                } else {
                    host.app.on_search_char(ch)
                };
                if changed {
                    if had_popover && host.app.open_folder_id.is_none() {
                        host.sync_panel_geometry(false, None);
                    }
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

pub(super) unsafe fn handle_ime_start(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(host) = try_borrow_host(hwnd) {
        host.sync_ime_anchor();
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub(super) unsafe fn handle_ime_composition(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(mut host) = try_borrow_host(hwnd) {
        host.handle_ime_composition(lparam.0 as u32);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub(super) unsafe fn handle_ime_end(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(mut host) = try_borrow_host(hwnd) {
        host.handle_ime_end_composition();
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
