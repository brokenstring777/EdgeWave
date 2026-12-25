//! 主面板快捷键速查浮层应用状态管理。

use super::AppState;
use crate::core::shortcut_help::{compute_shortcut_help_layout, shortcut_help_items};

impl AppState {
    pub fn is_shortcut_help_open(&self) -> bool {
        self.shortcut_help_layout.is_some()
    }

    /// 打开快捷键速查浮层：自动收起右键菜单与拖拽；欣赏态或欢迎引导态下拒绝打开。
    pub fn open_shortcut_help(&mut self) -> bool {
        if self.is_ambient || self.onboarding_active {
            return false;
        }
        self.close_context_menu();
        let _ = self.on_pointer_cancel();
        self.pending_hover_folder = None;
        let count = shortcut_help_items(self.ui_lang).len();
        self.shortcut_help_layout = Some(compute_shortcut_help_layout(
            self.width_dip,
            self.height_dip,
            self.side,
            self.effective_rail_list_gap_dip(),
            count,
        ));
        true
    }

    /// 关闭快捷键速查浮层；若原先处于打开态则返回 `true`。
    pub fn dismiss_shortcut_help(&mut self) -> bool {
        if self.shortcut_help_layout.take().is_none() {
            return false;
        }
        let _ = self.on_pointer_cancel();
        true
    }

    #[allow(dead_code)]
    pub fn toggle_shortcut_help(&mut self) -> bool {
        if self.is_shortcut_help_open() {
            self.dismiss_shortcut_help()
        } else {
            self.open_shortcut_help()
        }
    }

    /// 供 `rebuild_layout` 同步最新窗口尺寸/停靠侧边。
    pub(super) fn sync_shortcut_help_layout(&mut self) {
        if self.shortcut_help_layout.is_none() {
            return;
        }
        if self.is_ambient || self.onboarding_active {
            self.shortcut_help_layout = None;
            return;
        }
        let count = shortcut_help_items(self.ui_lang).len();
        self.shortcut_help_layout = Some(compute_shortcut_help_layout(
            self.width_dip,
            self.height_dip,
            self.side,
            self.effective_rail_list_gap_dip(),
            count,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::super::{AppState, ClickOutcome};
    use crate::core::config::AppConfig;
    use crate::core::i18n::UiLang;
    use crate::core::layout::PanelSide;

    #[test]
    fn open_toggle_dismiss_click_consume_and_lifecycle_reset() {
        let mut app = AppState::new(AppConfig::default(), 360.0, 900.0, UiLang::ZhCn);
        app.on_show();
        assert!(!app.is_shortcut_help_open());

        // 欢迎引导态与欣赏态拒绝打开
        app.show_onboarding();
        assert!(!app.open_shortcut_help());
        assert!(!app.is_shortcut_help_open());
        assert!(app.dismiss_onboarding());

        app.enter_ambient("09:30".to_string(), "12月25日".to_string());
        assert!(!app.open_shortcut_help());
        app.on_show();

        // 正常打开并关闭既有右键菜单
        assert!(app.open_context_menu_at(100.0, 120.0));
        assert!(app.context_menu.is_some());
        assert!(app.open_shortcut_help());
        assert!(app.is_shortcut_help_open());
        assert!(app.context_menu.is_none());

        // 窗口尺寸或停靠侧边变更后同步重算几何
        let before = app.shortcut_help_layout.clone().expect("help layout");
        app.side = PanelSide::Right;
        app.on_resize(620.0, 800.0);
        let after = app.shortcut_help_layout.clone().expect("help layout after resize");
        assert_ne!(before.card_rect.x, after.card_rect.x);
        assert!(after.card_rect.x + after.card_rect.w <= 620.0 - crate::core::layout::RAIL_WIDTH_DIP + 0.01);

        // 左键任意位置消费点击并关闭
        assert!(matches!(app.on_left_click(12.0, 12.0), ClickOutcome::NeedFrame));
        assert!(!app.is_shortcut_help_open());

        // 右键触发 open_context_menu_at 时仅关闭速查卡，不弹出底层菜单
        assert!(app.toggle_shortcut_help());
        assert!(app.is_shortcut_help_open());
        assert!(!app.open_context_menu_at(100.0, 120.0));
        assert!(!app.is_shortcut_help_open());
        assert!(app.context_menu.is_none());

        // on_hide 与 on_show 与 enter_ambient 均复位
        assert!(app.toggle_shortcut_help());
        assert!(app.is_shortcut_help_open());
        app.on_hide();
        assert!(!app.is_shortcut_help_open());

        app.on_show();
        assert!(app.open_shortcut_help());
        app.enter_ambient("09:31".to_string(), "12月25日".to_string());
        assert!(!app.is_shortcut_help_open());
    }
}
