mod context_menu;
mod editor_modes;
mod navigation;


use super::super::host_lifecycle::try_borrow_host;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_ESCAPE, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{DefWindowProcW, WM_CHAR, WM_SYSKEYDOWN};

static SUPPRESS_NEXT_FILTER_SLASH: AtomicBool = AtomicBool::new(false);

pub(super) unsafe fn handle_keydown(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(mut host) = try_borrow_host(hwnd) {
        if host.pending_hide.is_some() {
            return LRESULT(0);
        }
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
        if editor_modes::handle_hotkey_recording(&mut host, hwnd, vk) {
            return LRESULT(0);
        }
        if host.app.context_menu.is_some() {
            context_menu::handle_menu_keydown(&mut host, vk);
            return LRESULT(0);
        }
        if editor_modes::handle_onboarding(&mut host, vk, a, w) {
            return LRESULT(0);
        }
        if context_menu::handle_invoke_shortcut(&mut host, vk, c, a, s, w) {
            return LRESULT(0);
        }
        match editor_modes::handle_editor_modes(&mut host, vk) {
            KeydownVerdict::Handled => return LRESULT(0),
            KeydownVerdict::DefWindowProc => {
                drop(host);
                return if msg == WM_SYSKEYDOWN {
                    LRESULT(0)
                } else {
                    DefWindowProcW(hwnd, msg, wparam, lparam)
                };
            }
            KeydownVerdict::Continue => {}
        }
        if vk == u32::from(VK_ESCAPE.0) && navigation::handle_escape(&mut host, vk) {
            return LRESULT(0);
        }
        if host.app.open_folder_id.is_some()
            && navigation::handle_popover_filter_shortcut(&mut host, vk, &SUPPRESS_NEXT_FILTER_SLASH)
        {
            return LRESULT(0);
        }
        let quick_scope = host.app.is_search_active() || (host.app.is_expanded && host.app.is_visible());
        if quick_scope && navigation::handle_quick_action(&mut host, vk) {
            return LRESULT(0);
        }
        if host.app.is_search_active() {
            if navigation::handle_search_navigation(&mut host, vk) {
                return LRESULT(0);
            }
        } else if host.app.is_visible() && navigation::handle_visible_navigation(&mut host, vk) {
            return LRESULT(0);
        }
    }
    if msg == WM_SYSKEYDOWN {
        LRESULT(0)
    } else {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

pub(in crate::render::window::msg_handlers) enum KeydownVerdict {
    Handled,
    DefWindowProc,
    Continue,
}

pub(super) unsafe fn handle_char(hwnd: HWND, msg: u32, wparam: WPARAM) -> LRESULT {
    if let Some(mut host) = try_borrow_host(hwnd) {
        if host.pending_hide.is_some() {
            host.pending_high_surrogate = None;
            return LRESULT(0);
        }
        if host.app.context_menu.is_some() {
            host.pending_high_surrogate = None;
            return LRESULT(0);
        }
        if host.app.is_recording_hotkey() || host.take_suppress_shortcut_help_char() {
            host.pending_high_surrogate = None;
            return LRESULT(0);
        }
        if msg == WM_CHAR
            && (host.app.is_search_active()
                || host.app.is_renaming_folder()
                || host.app.is_creating_app_group()
                || host.app.is_editing_app_aliases()
                || host.app.is_editing_custom_args()
                || host.app.is_editing_custom_link()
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
                } else if host.app.is_editing_custom_link() {
                    host.app.on_custom_link_char(ch)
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
        host.pending_high_surrogate = None;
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
        if host.app.context_menu.is_none() {
            host.handle_ime_composition(lparam.0 as u32);
        }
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
