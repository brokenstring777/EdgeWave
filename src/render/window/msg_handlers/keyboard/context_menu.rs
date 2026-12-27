//! 面板自绘右键菜单的键盘状态机与 Shift+F10 / Apps 主动唤起路由。

use crate::render::window::WindowHost;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_RETURN, VK_SPACE, VK_UP,
};

const VK_APPS_CODE: u32 = 0x5D;
const VK_F10_CODE: u32 = 0x79;

fn mark_menu_dirty(host: &mut WindowHost) {
    host.dirty = true;
    host.request_frame();
}

/// 菜单打开期间统一接管全部 `WM_KEYDOWN` / `WM_SYSKEYDOWN`，非菜单导航键一律截断返回，绝不穿透。
pub(super) fn handle_menu_keydown(host: &mut WindowHost, vk: u32) {
    if vk == u32::from(VK_ESCAPE.0) {
        if host.app.close_context_menu() {
            host.watcher
                .set_pause_leave_timer(host.app.needs_interactive_top_bar());
        }
        mark_menu_dirty(host);
        return;
    }
    if vk == u32::from(VK_UP.0) {
        let _ = host.app.context_menu_move_selection(-1);
        mark_menu_dirty(host);
        return;
    }
    if vk == u32::from(VK_DOWN.0) {
        let _ = host.app.context_menu_move_selection(1);
        mark_menu_dirty(host);
        return;
    }
    if vk == u32::from(VK_HOME.0) {
        let _ = host.app.context_menu_select_edge(false);
        mark_menu_dirty(host);
        return;
    }
    if vk == u32::from(VK_END.0) {
        let _ = host.app.context_menu_select_edge(true);
        mark_menu_dirty(host);
        return;
    }
    if vk == u32::from(VK_RETURN.0) || vk == u32::from(VK_SPACE.0) {
        if let Some((target, action, app_id)) = host.app.context_menu_activate_or_select_first() {
            host.execute_context_menu_action(target, action, app_id);
        }
        mark_menu_dirty(host);
    }
}

/// 菜单未打开时的主动键盘唤起（VK_APPS 无修饰键，或 Shift+F10 仅 Shift）。
/// 返回 `true` 表示已消费该快捷键（不继续流入编辑器/搜索/快筛分支）。
pub(super) fn handle_invoke_shortcut(
    host: &mut WindowHost,
    vk: u32,
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
) -> bool {
    let is_apps = vk == VK_APPS_CODE && !ctrl && !alt && !shift && !win;
    let is_shift_f10 = vk == VK_F10_CODE && shift && !ctrl && !alt && !win;
    if !is_apps && !is_shift_f10 {
        return false;
    }
    if !host.app.can_invoke_context_menu_from_keyboard() {
        return false;
    }
    if let Some((ax, ay)) = host.app.context_menu_keyboard_anchor() {
        host.handle_right_click(ax, ay);
        if host.app.context_menu.is_some() {
            let _ = host.app.select_first_context_menu_item();
        }
        mark_menu_dirty(host);
    }
    true
}
