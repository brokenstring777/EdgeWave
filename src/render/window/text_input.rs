//! 顶部胶囊输入框（搜索 + 文件夹重命名）的键盘编辑分发、点击光标命中与 Win32 IME 锚点同步。

use super::WindowHost;
use crate::app::ClickOutcome;
use crate::core::logger;
use crate::core::model::RectF;
use crate::platform::{ime, launcher};
use crate::render::painter::{
    compute_editor_scroll_x, popover_filter_input_bounds, top_bar_input_bounds,
};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, VK_BACK, VK_DELETE, VK_END, VK_HOME, VK_LEFT, VK_RIGHT,
};
use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;

const VK_A: u32 = 0x41;
const VK_C: u32 = 0x43;
const VK_V: u32 = 0x56;
const VK_X: u32 = 0x58;
const IME_LINE_HEIGHT_DIP: f32 = 20.0;
static SUPPRESS_NEXT_HELP_CHAR: AtomicBool = AtomicBool::new(false);

fn is_pure_modifier_vk(vk: u32) -> bool {
    matches!(
        vk,
        0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0 | 0xA1 | 0xA2 | 0xA3 | 0xA4 | 0xA5
    )
}

#[allow(clippy::too_many_arguments)]
fn should_block_shortcut_help(
    is_expanded: bool,
    is_ambient: bool,
    onboarding_active: bool,
    context_menu_open: bool,
    recording_hotkey: bool,
    renaming_folder: bool,
    creating_app_group: bool,
    editing_app_aliases: bool,
    editing_custom_args: bool,
    editing_custom_link: bool,
    editing_app_group: bool,
    popover_filter_active: bool,
    ime_composing: bool,
) -> bool {
    !is_expanded
        || is_ambient
        || onboarding_active
        || context_menu_open
        || recording_hotkey
        || renaming_folder
        || creating_app_group
        || editing_app_aliases
        || editing_custom_args
        || editing_custom_link
        || editing_app_group
        || popover_filter_active
        || ime_composing
}

fn should_ignore_editor_keydown_modifiers(alt: bool, win: bool) -> bool {
    alt || win
}

mod popover_filter;

impl WindowHost {
    pub(super) fn take_suppress_shortcut_help_char(&self) -> bool {
        SUPPRESS_NEXT_HELP_CHAR.swap(false, Ordering::Relaxed)
    }

    pub(super) fn open_shortcut_help_overlay(&mut self) {
        self.cancel_folder_hover_timer();
        if self.app.open_shortcut_help() {
            self.dirty = true;
            self.request_frame();
        }
    }

    pub(super) fn handle_shortcut_help_keydown(
        &mut self,
        vk: u32,
        ctrl: bool,
        alt: bool,
        shift: bool,
        win: bool,
    ) -> bool {
        SUPPRESS_NEXT_HELP_CHAR.store(false, Ordering::Relaxed);
        if self.app.is_shortcut_help_open() {
            if is_pure_modifier_vk(vk) {
                return false;
            }
            if self.app.dismiss_shortcut_help() {
                SUPPRESS_NEXT_HELP_CHAR.store(true, Ordering::Relaxed);
                self.dirty = true;
                self.request_frame();
            }
            return true;
        }
        let blocked = should_block_shortcut_help(
            self.app.is_expanded,
            self.app.is_ambient,
            self.app.onboarding_active,
            self.app.context_menu.is_some(),
            self.app.is_recording_hotkey(),
            self.app.is_renaming_folder(),
            self.app.is_creating_app_group(),
            self.app.is_editing_app_aliases(),
            self.app.is_editing_custom_args(),
            self.app.is_editing_custom_link(),
            self.app.is_editing_app_group(),
            self.app.is_popover_filter_active(),
            self.ime_composing(),
        );
        if blocked {
            return false;
        }
        let is_f1 = !ctrl && !alt && !shift && !win && vk == 0x70;
        let is_question = shift
            && !ctrl
            && !alt
            && !win
            && vk == 0xBF
            && (!self.app.is_search_active() || self.app.search_editor.is_empty_visual());
        if is_f1 || is_question {
            if is_question {
                SUPPRESS_NEXT_HELP_CHAR.store(true, Ordering::Relaxed);
            }
            self.open_shortcut_help_overlay();
            return true;
        }
        false
    }
    fn active_editor_bar_bounds(&self) -> Option<(RectF, f32, f32)> {
        if self.app.is_popover_filter_active() {
            let bar = self.app.layout.popover.as_ref()?.filter_bar_rect?;
            let (in_left, in_w) = popover_filter_input_bounds(bar.x, bar.w);
            Some((bar, in_left, in_w))
        } else {
            let bar = self.app.layout.top_bar_rect?;
            let (in_left, in_w) = top_bar_input_bounds(bar.x, bar.w);
            Some((bar, in_left, in_w))
        }
    }

    /// 弹出层仍展开时退出快筛：保持当前窗口可接收键盘消息（不归还前台焦点），仅恢复离开计时器并对齐弹出层焦点。
    pub(super) fn keep_popover_keyboard_focus_and_sync_leave_timer(&mut self) {
        self.watcher.set_pause_leave_timer(
            self.app.needs_interactive_top_bar() || self.app.context_menu.is_some(),
        );
        if self.app.open_folder_id.is_some()
            && !self.app.popover_anim.is_closing()
            && !self.app.is_popover_keyboard_focused()
        {
            self.app.keyboard_focus = Some(self.app.default_popover_keyboard_focus());
        }
    }

    /// 切换弹出层原地快筛（含交互焦点进出与重绘调度），供鼠标点击与键盘激活共用。
    pub(super) fn toggle_popover_filter(&mut self) {
        self.pending_high_surrogate = None;
        if self.app.is_popover_filter_active() {
            if self.app.exit_popover_filter() {
                if self.app.open_folder_id.is_some() && !self.app.popover_anim.is_closing() {
                    self.keep_popover_keyboard_focus_and_sync_leave_timer();
                } else {
                    self.exit_interactive_focus(true);
                }
                self.dirty = true;
                self.request_frame();
            }
        } else if self.app.enter_popover_filter() {
            self.enter_interactive_focus();
            self.dirty = true;
            self.request_frame();
        }
    }

    /// 清除弹出层快筛词或退出快筛态（弹出层仍展开时保留窗口键盘焦点，避免把焦点弹回后台窗口）。
    pub(super) fn clear_or_close_popover_filter(&mut self) {
        self.pending_high_surrogate = None;
        if self.app.clear_popover_filter_or_exit() {
            self.sync_ime_anchor();
        } else if self.app.open_folder_id.is_some() && !self.app.popover_anim.is_closing() {
            self.keep_popover_keyboard_focus_and_sync_leave_timer();
        } else {
            self.exit_interactive_focus(true);
        }
        self.dirty = true;
        self.request_frame();
    }

    /// 执行弹出层快筛态回车选中的条目（支持 Shift 强制新开 / 外部打开目录，启动后遵循 panel_pinned）。
    pub(super) fn activate_popover_filter_enter(&mut self, force_new: bool) {
        match self.app.activate_popover_filter_selection() {
            outcome @ (ClickOutcome::LaunchAndHide(_) | ClickOutcome::LaunchApp { .. }) => {
                if let Some((target, app_id)) = outcome.into_launch_parts() {
                    self.launch_app_and_hide(&target, app_id.as_deref(), force_new, false);
                }
            }
            ClickOutcome::DrillIntoPopoverDir { name, path } => {
                self.activate_popover_dir_entry(name, path, force_new);
            }
            _ => {}
        }
    }

    /// 当弹出层导航/切换已退出快筛且不再需要顶栏交互焦点时，归还焦点并恢复离开计时器。
    pub(super) fn release_interactive_focus_if_idle(&mut self) {
        if self.activatable_mode && !self.app.needs_interactive_top_bar() {
            self.exit_interactive_focus(true);
        }
    }

    /// 弹出层快筛态按键分发：返回 `true` 表示已处理（调用方返回 `LRESULT(0)`），`false` 交由 `DefWindowProcW` 派发 `WM_CHAR`/IME。
    pub(super) fn sync_ime_anchor(&self) {
        let (Some((bar, in_left, in_w)), Some(editor), Some(tc)) = (
            self.active_editor_bar_bounds(),
            self.app.active_editor(),
            self.text.as_ref(),
        ) else {
            return;
        };
        let (before, preedit, _) = editor.display_parts();
        let before_w = tc.measure_text_width(before, &tc.row_name, bar.h);
        let preedit_w = tc.measure_text_width(preedit, &tc.row_name, bar.h);
        let caret_x_rel = before_w + preedit_w;
        let scroll_x = compute_editor_scroll_x(caret_x_rel, in_w);
        let x_dip = (in_left + caret_x_rel - scroll_x).clamp(in_left, in_left + in_w);
        let y_dip = bar.y + (bar.h - IME_LINE_HEIGHT_DIP) * 0.5;
        let scale = (self.current_dpi() / 96.0).max(1.0);
        ime::set_ime_anchor(
            self.hwnd,
            (x_dip * scale).round() as i32,
            (y_dip * scale).round() as i32,
            (IME_LINE_HEIGHT_DIP * scale).round() as i32,
        );
    }

    /// 点击顶部胶囊输入区或弹出层快筛条：恢复键盘焦点并按 DirectWrite 命中结果精准落光标。
    pub(super) fn handle_top_bar_click(&mut self, click_x_dip: f32) {
        self.pending_high_surrogate = None;
        if self.activatable_mode {
            // SAFETY: 仅恢复键盘与 IME 焦点到当前输入框，不清空草稿。
            unsafe {
                let _ = SetForegroundWindow(self.hwnd);
                let _ = SetFocus(self.hwnd);
            }
        } else if self.app.needs_interactive_top_bar() {
            self.enter_interactive_focus();
        }
        let Some((bar, in_left, in_w)) = self.active_editor_bar_bounds() else {
            return;
        };
        if self.ime_composing() {
            return;
        }
        let byte_idx = {
            let (Some(ed), Some(tc)) = (self.app.active_editor(), self.text.as_ref()) else {
                return;
            };
            let (before, preedit, _) = ed.display_parts();
            let caret_x_rel = tc.measure_text_width(before, &tc.row_name, bar.h)
                + tc.measure_text_width(preedit, &tc.row_name, bar.h);
            let scroll_x = compute_editor_scroll_x(caret_x_rel, in_w);
            let rel_x = (click_x_dip - in_left) + scroll_x;
            tc.hit_test_byte_index(ed.text(), &tc.row_name, bar.h, rel_x)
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
    pub(super) fn handle_editor_keydown(&mut self, vk: u32, ctrl: bool, alt: bool, win: bool) -> bool {
        if should_ignore_editor_keydown_modifiers(alt, win) || self.app.active_editor().is_none() {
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

        if handled {
            self.pending_high_surrogate = None;
        }
        if content_changed {
            if self.app.is_popover_filter_active() {
                self.app.refresh_popover_filter();
            } else if (self.app.is_search_active() || self.app.is_editing_app_group())
                && self.app.sync_search_after_edit()
            {
                self.sync_panel_geometry(false, None);
            }
        }
        if visual_changed {
            self.sync_ime_anchor();
            self.dirty = true;
            self.request_frame();
        }
        handled
    }

}

#[cfg(test)]
mod tests {
    use super::{should_block_shortcut_help, should_ignore_editor_keydown_modifiers};

    #[test]
    fn shortcut_help_is_blocked_while_editing_custom_link() {
        // 正常展开且无编辑态时允许唤起快捷键速查
        assert!(!should_block_shortcut_help(
            true, false, false, false, false, false, false, false, false, false, false, false,
            false
        ));
        // 自定义链接编辑态必须屏蔽 `?` 快捷键速查（允许输入 URL 查询参数）
        assert!(should_block_shortcut_help(
            true, false, false, false, false, false, false, false, false, true, false, false,
            false
        ));
        // 未展开 / 欣赏态 / IME 组合态同样屏蔽
        assert!(should_block_shortcut_help(
            false, false, false, false, false, false, false, false, false, false, false, false,
            false
        ));
        assert!(should_block_shortcut_help(
            true, true, false, false, false, false, false, false, false, false, false, false,
            false
        ));
        assert!(should_block_shortcut_help(
            true, false, false, false, false, false, false, false, false, false, false, false,
            true
        ));
    }

    #[test]
    fn editor_keydown_ignores_alt_and_win_modifiers() {
        assert!(!should_ignore_editor_keydown_modifiers(false, false));
        assert!(should_ignore_editor_keydown_modifiers(true, false));
        assert!(should_ignore_editor_keydown_modifiers(false, true));
        assert!(should_ignore_editor_keydown_modifiers(true, true));
    }
}
