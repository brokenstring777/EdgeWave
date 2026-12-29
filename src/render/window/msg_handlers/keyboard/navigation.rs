use crate::app::SearchSlotTarget;
use crate::core::layout::{HitTarget, PanelSide};
use crate::core::quick_actions::{parse_quick_action, parse_search_quick_slot, QuickAction};
use std::sync::atomic::Ordering;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_BACK, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_LWIN,
    VK_MENU, VK_RETURN, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use crate::render::window::WindowHost;

pub(super) unsafe fn handle_escape(host: &mut WindowHost, vk: u32) -> bool {
if vk == u32::from(VK_ESCAPE.0) {
    if host.app.close_context_menu() {
        host.watcher
            .set_pause_leave_timer(host.app.needs_interactive_top_bar());
        host.dirty = true;
        host.request_frame();
    } else if host.app.is_search_active() {
        if host.app.open_folder_id.is_some() && !host.app.popover_anim.is_closing() {
            // 搜索态 Esc 分层：先只收起文件夹弹出层，保留搜索态与当前关键词，焦点回落搜索列表。
            host.app.begin_close_folder();
            if host.app.is_popover_keyboard_focused() {
                host.app.keyboard_focus = None;
            }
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
    return true;
}
    false
}

pub(super) unsafe fn handle_popover_filter_shortcut(
    host: &mut WindowHost,
    vk: u32,
    suppress: &std::sync::atomic::AtomicBool,
) -> bool {
if host.app.open_folder_id.is_some() {
    let ctrl = GetKeyState(i32::from(VK_CONTROL.0)) < 0;
    let alt = GetKeyState(i32::from(VK_MENU.0)) < 0;
    let shift = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
    let win =
        GetKeyState(i32::from(VK_LWIN.0)) < 0 || GetKeyState(i32::from(VK_RWIN.0)) < 0;
    if let Some(by_slash) =
        host.try_trigger_popover_filter_shortcut(vk, ctrl, alt, shift, win)
    {
        suppress.store(by_slash, Ordering::Relaxed);
        return true;
    }
}
    false
}

pub(super) unsafe fn handle_quick_action(host: &mut WindowHost, vk: u32) -> bool {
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
        if host.app.is_search_active() && action == QuickAction::CopyFile {
            return false;
        }
        host.execute_quick_action(action);
        return true;
    }
}
    false
}

pub(super) unsafe fn handle_search_navigation(host: &mut WindowHost, vk: u32) -> bool {
    let popover_kb_active = host.app.open_folder_id.is_some()
        && !host.app.popover_anim.is_closing()
        && host.app.is_popover_keyboard_focused();
    let ctrl = GetKeyState(i32::from(VK_CONTROL.0)) < 0;
    let alt = GetKeyState(i32::from(VK_MENU.0)) < 0;
    let shift = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
    let win =
        GetKeyState(i32::from(VK_LWIN.0)) < 0 || GetKeyState(i32::from(VK_RWIN.0)) < 0;

    if popover_kb_active {
        if !host.ime_composing()
            && (vk == u32::from(VK_HOME.0) || vk == u32::from(VK_END.0))
        {
            host.app.on_keyboard_home_end(vk == u32::from(VK_END.0));
            host.dirty = true;
            host.request_frame();
            return true;
        }
        if vk == u32::from(VK_UP.0) || vk == u32::from(VK_DOWN.0) {
            let delta = if vk == u32::from(VK_UP.0) { -1 } else { 1 };
            if host.app.on_keyboard_move_vertical(delta) {
                host.dirty = true;
                host.request_frame();
            }
            return true;
        }
        if vk == u32::from(VK_RETURN.0) {
            host.execute_keyboard_activate(shift);
            return true;
        }
        let search_not_editing_back = host.app.search_editor.is_empty_visual()
            || (!host.app.search_editor.is_select_all()
                && host.app.search_editor.caret_byte() == 0);
        let is_alt_left = alt && !ctrl && !shift && !win && vk == u32::from(VK_LEFT.0);
        let is_plain_back = !alt
            && !ctrl
            && !shift
            && !win
            && vk == u32::from(VK_BACK.0)
            && search_not_editing_back;
        if host.app.can_popover_go_back()
            && !host.ime_composing()
            && (is_alt_left || is_plain_back)
        {
            host.navigate_popover_back();
            return true;
        }
    }

    if vk == u32::from(VK_RETURN.0) {
        if let Some(fid) = host.app.selected_search_folder_id() {
            host.open_folder_popover(&fid);
            host.app.keyboard_focus = Some(host.app.default_popover_keyboard_focus());
            host.dirty = true;
            host.request_frame();
        } else if let Some((app_id, target)) = host.app.selected_search_app_launch() {
            host.launch_app_and_hide(&target, Some(&app_id), shift, false);
        }
        return true;
    } else if vk == u32::from(VK_UP.0) {
        if host.app.on_search_move_selection(-1) {
            host.dirty = true;
            host.request_frame();
        }
        return true;
    } else if vk == u32::from(VK_DOWN.0) {
        if host.app.on_search_move_selection(1) {
            host.dirty = true;
            host.request_frame();
        }
        return true;
    } else {
        if let Some(index) =
            parse_search_quick_slot(ctrl, alt, win, vk, host.ime_composing())
        {
            match host.app.search_slot_target(index) {
                Some(SearchSlotTarget::Folder(fid)) => {
                    host.app.search_selected = index;
                    host.open_folder_popover(&fid);
                    host.app.keyboard_focus = Some(host.app.default_popover_keyboard_focus());
                    host.dirty = true;
                    host.request_frame();
                }
                Some(SearchSlotTarget::App { app_id, target }) => {
                    host.launch_app_and_hide(&target, Some(&app_id), shift, false);
                }
                None => {}
            }
            return true;
        }
        if host.handle_editor_keydown(vk, ctrl, alt, win) {
            return true;
        }
    }
    false
}

pub(super) unsafe fn handle_visible_navigation(host: &mut WindowHost, vk: u32) -> bool {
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
        return true;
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
        return true;
    }
    if vk == u32::from(VK_TAB.0) {
        let shift = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
        if host.app.on_keyboard_tab(shift) {
            host.dirty = true;
            host.request_frame();
        }
        return true;
    } else if vk == u32::from(VK_UP.0) {
        if host.app.on_keyboard_move_vertical(-1) {
            host.dirty = true;
            host.request_frame();
        }
        return true;
    } else if vk == u32::from(VK_DOWN.0) {
        if host.app.on_keyboard_move_vertical(1) {
            host.dirty = true;
            host.request_frame();
        }
        return true;
    } else if vk == u32::from(VK_HOME.0) || vk == u32::from(VK_END.0) {
        if host.app.on_keyboard_home_end(vk == u32::from(VK_END.0)) {
            host.dirty = true;
            host.request_frame();
        }
        return true;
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
        return true;
    } else if vk == u32::from(VK_RETURN.0) || vk == u32::from(VK_SPACE.0) {
        let force_new = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
        host.execute_keyboard_activate(force_new);
        return true;
    }
    false
}
