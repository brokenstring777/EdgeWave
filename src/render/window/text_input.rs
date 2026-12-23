//! 顶部胶囊输入框（搜索 + 文件夹重命名）的键盘编辑分发、点击光标命中与 Win32 IME 锚点同步。

use super::WindowHost;
use crate::core::logger;
use crate::platform::{ime, launcher};
use crate::render::painter::{compute_editor_scroll_x, top_bar_input_bounds};
use windows::Win32::UI::Input::Ime::{GCS_COMPSTR, GCS_RESULTSTR};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, VK_BACK, VK_DELETE, VK_END, VK_HOME, VK_LEFT, VK_RIGHT,
};
use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;

const VK_A: u32 = 0x41;
const VK_C: u32 = 0x43;
const VK_V: u32 = 0x56;
const VK_X: u32 = 0x58;
const IME_LINE_HEIGHT_DIP: f32 = 20.0;

impl WindowHost {
    /// 根据当前活跃编辑器光标与滚动偏移同步 Win32 IME 组合窗与候选窗位置。
    pub(super) fn sync_ime_anchor(&self) {
        let (Some(bar), Some(editor)) = (self.app.layout.top_bar_rect, self.app.active_editor())
        else {
            return;
        };
        let (in_left, in_w) = top_bar_input_bounds(bar.x, bar.w);
        let (before, preedit, _) = editor.display_parts();
        let before_w = self
            .text
            .measure_text_width(before, &self.text.row_name, bar.h);
        let preedit_w = self
            .text
            .measure_text_width(preedit, &self.text.row_name, bar.h);
        let caret_x_rel = before_w + preedit_w;
        let scroll_x = compute_editor_scroll_x(caret_x_rel, in_w);
        let x_dip = (in_left + caret_x_rel - scroll_x).clamp(in_left, in_left + in_w);
        let y_dip = bar.y + (bar.h - IME_LINE_HEIGHT_DIP) * 0.5;
        let scale = (self.device.dpi() / 96.0).max(1.0);
        ime::set_ime_anchor(
            self.hwnd,
            (x_dip * scale).round() as i32,
            (y_dip * scale).round() as i32,
            (IME_LINE_HEIGHT_DIP * scale).round() as i32,
        );
    }

    /// 点击顶部胶囊输入区：恢复键盘焦点并按 DirectWrite 命中结果精准落光标。
    pub(super) fn handle_top_bar_click(&mut self, click_x_dip: f32) {
        if self.activatable_mode {
            // SAFETY: 仅恢复键盘与 IME 焦点到当前顶栏输入框，不清空草稿。
            unsafe {
                let _ = SetForegroundWindow(self.hwnd);
                let _ = SetFocus(self.hwnd);
            }
        }
        let Some(bar) = self.app.layout.top_bar_rect else {
            return;
        };
        let (in_left, in_w) = top_bar_input_bounds(bar.x, bar.w);
        let byte_idx = {
            let Some(ed) = self.app.active_editor() else {
                return;
            };
            let (before, preedit, _) = ed.display_parts();
            let caret_x_rel = self
                .text
                .measure_text_width(before, &self.text.row_name, bar.h)
                + self
                    .text
                    .measure_text_width(preedit, &self.text.row_name, bar.h);
            let scroll_x = compute_editor_scroll_x(caret_x_rel, in_w);
            let rel_x = (click_x_dip - in_left) + scroll_x;
            self.text
                .hit_test_byte_index(ed.text(), &self.text.row_name, bar.h, rel_x)
        };
        if let Some(ed) = self.app.active_editor_mut() {
            if ed.set_caret_byte(byte_idx) {
                self.dirty = true;
                self.request_frame();
            }
        }
        self.sync_ime_anchor();
    }

    /// 处理搜索与文件夹重命名共用的光标移动、删除与剪贴板快捷键。
    pub(super) fn handle_editor_keydown(&mut self, vk: u32, ctrl: bool) -> bool {
        if self.app.active_editor().is_none() {
            return false;
        }
        let mut visual_changed = false;
        let mut content_changed = false;
        let mut handled = true;

        if ctrl {
            match vk {
                VK_A => {
                    if let Some(ed) = self.app.active_editor_mut() {
                        visual_changed = ed.select_all();
                    }
                }
                VK_C => {
                    if let Some(text) = self
                        .app
                        .active_editor()
                        .and_then(|ed| ed.selected_or_all_text())
                    {
                        if let Err(err) = launcher::copy_to_clipboard(self.hwnd, text) {
                            logger::warn(&err);
                        }
                    }
                }
                VK_X => {
                    let copied = self
                        .app
                        .active_editor()
                        .and_then(|ed| ed.selected_or_all_text())
                        .map(str::to_string);
                    if let Some(text) = copied {
                        if let Err(err) = launcher::copy_to_clipboard(self.hwnd, &text) {
                            logger::warn(&err);
                        } else if let Some(ed) = self.app.active_editor_mut() {
                            content_changed = ed.clear();
                            visual_changed = content_changed;
                        }
                    }
                }
                VK_V => {
                    if let Some(clip) = launcher::read_clipboard_text(self.hwnd) {
                        if let Some(ed) = self.app.active_editor_mut() {
                            content_changed = ed.insert_str(&clip);
                            visual_changed = content_changed;
                        }
                    }
                }
                v if v == u32::from(VK_BACK.0) => {
                    if let Some(ed) = self.app.active_editor_mut() {
                        content_changed = ed.delete_word_backward();
                        visual_changed = content_changed;
                    }
                }
                _ => {
                    handled = false;
                }
            }
        } else {
            match vk {
                v if v == u32::from(VK_LEFT.0) => {
                    if let Some(ed) = self.app.active_editor_mut() {
                        visual_changed = ed.move_left();
                    }
                }
                v if v == u32::from(VK_RIGHT.0) => {
                    if let Some(ed) = self.app.active_editor_mut() {
                        visual_changed = ed.move_right();
                    }
                }
                v if v == u32::from(VK_HOME.0) => {
                    if let Some(ed) = self.app.active_editor_mut() {
                        visual_changed = ed.move_home();
                    }
                }
                v if v == u32::from(VK_END.0) => {
                    if let Some(ed) = self.app.active_editor_mut() {
                        visual_changed = ed.move_end();
                    }
                }
                v if v == u32::from(VK_BACK.0) => {
                    if let Some(ed) = self.app.active_editor_mut() {
                        content_changed = ed.backspace();
                        visual_changed = content_changed;
                    }
                }
                v if v == u32::from(VK_DELETE.0) => {
                    if let Some(ed) = self.app.active_editor_mut() {
                        content_changed = ed.delete_forward();
                        visual_changed = content_changed;
                    }
                }
                _ => {
                    handled = false;
                }
            }
        }

        if content_changed
            && (self.app.is_search_active() || self.app.is_editing_app_group())
            && self.app.sync_search_after_edit()
        {
            self.sync_panel_geometry(false, None);
        }
        if visual_changed {
            self.sync_ime_anchor();
            self.dirty = true;
            self.request_frame();
        }
        handled
    }

    /// 处理 `WM_IME_COMPOSITION`：更新 preedit 或在结果提交时清空 preedit（仍由 `DefWindowProcW` 派发 `WM_CHAR`）。
    pub(super) fn handle_ime_composition(&mut self, lparam_bits: u32) {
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
        if content_cleared
            && (self.app.is_search_active() || self.app.is_editing_app_group())
            && self.app.sync_search_after_edit()
        {
            self.sync_panel_geometry(false, None);
        }
        if changed {
            self.sync_ime_anchor();
            self.dirty = true;
            self.request_frame();
        }
    }

    /// 处理 `WM_IME_ENDCOMPOSITION`：安全清空未提交预编辑文本。
    pub(super) fn handle_ime_end_composition(&mut self) {
        if let Some(ed) = self.app.active_editor_mut() {
            if ed.clear_ime_preedit() {
                self.dirty = true;
                self.request_frame();
            }
        }
    }
}
