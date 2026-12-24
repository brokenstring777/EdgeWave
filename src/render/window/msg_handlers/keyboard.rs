use super::super::host_lifecycle::try_borrow_host;
use super::super::TIMER_RECORD_DONE_HIDE;
use crate::app::ClickOutcome;
use crate::core::layout::{HitTarget, PanelSide};
use crate::core::quick_actions::parse_quick_action;
use crate::core::search::HotkeySpec;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_LWIN, VK_MENU,
    VK_RETURN, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{DefWindowProcW, SetTimer, WM_CHAR, WM_SYSKEYDOWN};

pub(super) unsafe fn handle_keydown(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(mut host) = try_borrow_host(hwnd) {
        let vk = (wparam.0 & 0xFFFF) as u32;
        if vk == u32::from(VK_ESCAPE.0) && host.app.drag.is_active() {
            let _ = host.cancel_active_drag_and_unlock();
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

        if vk == u32::from(VK_ESCAPE.0) {
            if host.app.close_context_menu() {
                host.watcher
                    .set_pause_leave_timer(host.app.needs_interactive_top_bar());
                host.dirty = true;
                host.request_frame();
            } else if host.app.is_search_active() {
                if host.app.open_folder_id.is_some() {
                    // 搜索态 Esc 分层：先只收起文件夹弹出层，保留搜索态与当前关键词。
                    host.app.close_folder();
                    host.sync_panel_geometry(false, None);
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
                    host.hide_panel_ex(0, true);
                }
            } else if host.app.open_folder_id.is_some()
                && matches!(
                    host.app.keyboard_focus,
                    Some(
                        HitTarget::PopoverOpenDirButton
                            | HitTarget::PopoverManageGroupButton
                            | HitTarget::PopoverFileRow(_)
                    )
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
                } else if let Some(target) = host.app.selected_search_target() {
                    let force_new = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
                    host.launch_and_record_ex(&target, false, force_new);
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
                        host.app.keyboard_focus = Some(
                            if host
                                .app
                                .layout
                                .popover
                                .as_ref()
                                .is_some_and(|p| p.manage_group_btn.is_some())
                            {
                                HitTarget::PopoverManageGroupButton
                            } else {
                                HitTarget::PopoverOpenDirButton
                            },
                        );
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
                        let force_new = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
                        host.launch_and_record_ex(&target, false, force_new);
                        let cooldown = host.app.config.edge.cooldown_after_launch_ms;
                        host.hide_panel_ex(cooldown, false);
                    }
                    ClickOutcome::OpenFolder(fid) => {
                        host.open_folder_popover(&fid);
                        host.app.keyboard_focus = Some(
                            if host
                                .app
                                .layout
                                .popover
                                .as_ref()
                                .is_some_and(|p| p.manage_group_btn.is_some())
                            {
                                HitTarget::PopoverManageGroupButton
                            } else {
                                HitTarget::PopoverOpenDirButton
                            },
                        );
                        host.dirty = true;
                        host.request_frame();
                    }
                    ClickOutcome::ManageAppGroup(gid) => {
                        host.open_app_group_manage(&gid);
                    }
                    ClickOutcome::ToggleGroupMember(name) => {
                        host.toggle_group_picker_app(&name);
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

pub(super) unsafe fn handle_char(hwnd: HWND, msg: u32, wparam: WPARAM) -> LRESULT {
    if let Some(mut host) = try_borrow_host(hwnd) {
        if host.app.is_recording_hotkey() {
            return LRESULT(0);
        }
        if msg == WM_CHAR
            && (host.app.is_search_active()
                || host.app.is_renaming_folder()
                || host.app.is_creating_app_group()
                || host.app.is_editing_app_aliases()
                || host.app.is_editing_app_group())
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
                let had_popover = host.app.open_folder_id.is_some();
                let changed = if host.app.is_renaming_folder() {
                    host.app.on_rename_char(ch)
                } else if host.app.is_creating_app_group() {
                    host.app.on_create_group_char(ch)
                } else if host.app.is_editing_app_aliases() {
                    host.app.on_alias_char(ch)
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
