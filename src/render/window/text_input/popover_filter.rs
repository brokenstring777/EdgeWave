use super::{WindowHost, VK_C};
use crate::core::quick_actions::QuickAction;
use crate::platform::ime;
use windows::Win32::UI::Input::Ime::{GCS_COMPSTR, GCS_RESULTSTR};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_ESCAPE, VK_RETURN, VK_UP};

impl WindowHost {
    pub(in crate::render::window) fn handle_popover_filter_keydown(
        &mut self,
        vk: u32,
        ctrl: bool,
        alt: bool,
        shift: bool,
        win: bool,
    ) -> bool {
        if vk == u32::from(VK_ESCAPE.0) {
            if self.app.close_context_menu() {
                self.dirty = true;
                self.request_frame();
            } else {
                self.clear_or_close_popover_filter();
            }
            return true;
        }
        if vk == u32::from(VK_UP.0) || vk == u32::from(VK_DOWN.0) {
            let delta = if vk == u32::from(VK_UP.0) { -1 } else { 1 };
            if self.app.on_popover_filter_move_selection(delta) {
                self.dirty = true;
                self.request_frame();
            }
            return true;
        }
        if vk == u32::from(VK_RETURN.0) {
            self.activate_popover_filter_enter(shift);
            return true;
        }
        // 仅快筛框显式全选时保留文本复制，其余情况 `Ctrl+C` 落在当前选中的真实目录弹出项；
        // IME 组合态不提前吞键。
        if ctrl
            && !alt
            && !shift
            && !win
            && vk == VK_C
            && !self.ime_composing()
            && !self.app.active_editor().is_some_and(|ed| {
                ed.is_select_all() && ed.selected_or_all_text().is_some()
            })
        {
            self.execute_quick_action(QuickAction::CopyFile);
            return true;
        }
        self.handle_editor_keydown(vk, ctrl, alt, win)
    }

    /// 检测弹出层快筛快捷键（`Ctrl+F` 或非搜索态 `/`）；命中并开启时返回 `Some(triggered_by_slash)`。
    pub(in crate::render::window) fn try_trigger_popover_filter_shortcut(
        &mut self,
        vk: u32,
        ctrl: bool,
        alt: bool,
        shift: bool,
        win: bool,
    ) -> Option<bool> {
        if self.app.open_folder_id.is_none()
            || self.app.popover_anim.is_closing()
            || self.app.context_menu.is_some()
            || self.app.onboarding_active
        {
            return None;
        }
        let trigger_ctrl_f = ctrl && !alt && !shift && !win && vk == 0x46;
        let trigger_slash =
            !self.app.is_search_active() && !ctrl && !alt && !shift && !win && vk == 0xBF;
        if (trigger_ctrl_f || trigger_slash) && self.app.enter_popover_filter() {
            self.enter_interactive_focus();
            self.dirty = true;
            self.request_frame();
            Some(trigger_slash)
        } else {
            None
        }
    }

    /// 根据当前活跃编辑器光标与滚动偏移同步 Win32 IME 组合窗与候选窗位置。
    pub(in crate::render::window) fn handle_ime_composition(&mut self, lparam_bits: u32) {
        self.sync_ime_anchor();
        let mut changed = false;
        let mut content_cleared = false;
        if (lparam_bits & GCS_COMPSTR.0) != 0 {
            let preedit = ime::read_ime_composition_string(self.hwnd).unwrap_or_default();
            if let Some(ed) = self.app.active_editor_mut() {
                let before_len = ed.text().len();
                changed |= ed.set_ime_preedit(preedit);
                if before_len > 0 && ed.text().is_empty() {
                    content_cleared = true;
                }
            }
        }
        if (lparam_bits & GCS_RESULTSTR.0) != 0 {
            if let Some(ed) = self.app.active_editor_mut() {
                changed |= ed.clear_ime_preedit();
            }
        }
        if content_cleared {
            if self.app.is_popover_filter_active() {
                self.app.refresh_popover_filter();
            } else if (self.app.is_search_active() || self.app.is_editing_app_group())
                && self.app.sync_search_after_edit()
            {
                self.sync_panel_geometry(false, None);
            }
        }
        if changed {
            self.sync_ime_anchor();
            self.dirty = true;
            self.request_frame();
        }
    }

    /// 处理 `WM_IME_ENDCOMPOSITION`：安全清空未提交预编辑文本。
    pub(in crate::render::window) fn handle_ime_end_composition(&mut self) {
        self.pending_high_surrogate = None;
        if let Some(ed) = self.app.active_editor_mut() {
            if ed.clear_ime_preedit() {
                self.dirty = true;
                self.request_frame();
            }
        }
    }
}
