use super::KeydownVerdict;
use crate::core::search::HotkeySpec;
use crate::core::layout::HitTarget;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_ESCAPE, VK_LWIN, VK_MENU, VK_RETURN, VK_RWIN, VK_SHIFT,
    VK_SPACE, VK_UP, VK_DOWN, VK_HOME, VK_END,
};
use windows::Win32::UI::WindowsAndMessaging::SetTimer;
use super::super::super::TIMER_RECORD_DONE_HIDE;
use crate::render::window::WindowHost;

pub(super) unsafe fn handle_hotkey_recording(host: &mut WindowHost, hwnd: HWND, vk: u32) -> bool {
    if !host.app.is_recording_hotkey() {
        return false;
    }
    if vk == u32::from(VK_ESCAPE.0) {
        host.hide_panel_ex(0, true);
        if let Some(win) = host.settings_window.as_ref().filter(|w| w.is_open()) {
            win.focus();
        }
        return true;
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
            host.cancel_record_done_timer();
            let ui_lang = host.app.ui_lang;
            host.app.set_hotkey_record_status(
                ui_lang.hotkey_in_use(&spec.display_label()),
                true,
            );
        }
        host.dirty = true;
        host.request_frame();
    }
    true
}

pub(super) unsafe fn handle_onboarding(
    host: &mut WindowHost,
    vk: u32,
    alt: bool,
    win: bool,
) -> bool {
    if host.app.onboarding_active {
        if vk == u32::from(VK_ESCAPE.0)
            || vk == u32::from(VK_RETURN.0)
            || vk == u32::from(VK_SPACE.0)
        {
            host.complete_onboarding();
            host.dirty = true;
            host.request_frame();
            return true;
        }
        return !(alt || win);
    }
    false
}

pub(super) unsafe fn handle_editor_modes(host: &mut WindowHost, vk: u32) -> KeydownVerdict {
let menu_open = host.app.context_menu.is_some();
if !menu_open && (host.app.is_renaming_folder()
    || host.app.is_creating_app_group()
            || host.app.is_editing_app_aliases()
            || host.app.is_editing_custom_args()
            || host.app.is_editing_custom_link())
{
    if vk == u32::from(VK_ESCAPE.0) {
        if host.app.exit_top_bar_mode() {
            host.sync_panel_geometry(false, None);
        }
        host.exit_interactive_focus(true);
        if let Some(win) = host.settings_window.as_ref().filter(|w| w.is_open()) {
            win.focus();
        }
        host.dirty = true;
        host.request_frame();
    } else if vk == u32::from(VK_RETURN.0) {
        if host.app.is_creating_app_group() {
            host.commit_create_app_group();
        } else if host.app.is_editing_app_aliases() {
            host.commit_app_aliases();
                } else if host.app.is_editing_custom_args() {
                    host.commit_custom_args();
                } else if host.app.is_editing_custom_link() {
                    host.commit_custom_link();
                } else {
            host.commit_folder_rename();
        }
    } else {
        let ctrl = GetKeyState(i32::from(VK_CONTROL.0)) < 0;
        let alt = GetKeyState(i32::from(VK_MENU.0)) < 0;
        let win =
            GetKeyState(i32::from(VK_LWIN.0)) < 0 || GetKeyState(i32::from(VK_RWIN.0)) < 0;
        if host.handle_editor_keydown(vk, ctrl, alt, win) {
            return KeydownVerdict::Handled;
        }
        return KeydownVerdict::DefWindowProc;
    }
    return KeydownVerdict::Handled;
}

if !menu_open && host.app.is_editing_app_group() {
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
        let alt = GetKeyState(i32::from(VK_MENU.0)) < 0;
        let win =
            GetKeyState(i32::from(VK_LWIN.0)) < 0 || GetKeyState(i32::from(VK_RWIN.0)) < 0;
        if host.handle_editor_keydown(vk, ctrl, alt, win) {
            return KeydownVerdict::Handled;
        }
        return KeydownVerdict::DefWindowProc;
    }
    return KeydownVerdict::Handled;
}

if !menu_open && host.app.is_popover_filter_active() {
    let ctrl = GetKeyState(i32::from(VK_CONTROL.0)) < 0;
    let alt = GetKeyState(i32::from(VK_MENU.0)) < 0;
    let shift = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
    let win =
        GetKeyState(i32::from(VK_LWIN.0)) < 0 || GetKeyState(i32::from(VK_RWIN.0)) < 0;
    if host.handle_popover_filter_keydown(vk, ctrl, alt, shift, win) {
        return KeydownVerdict::Handled;
    }
    return KeydownVerdict::DefWindowProc;
}
    KeydownVerdict::Continue
}
