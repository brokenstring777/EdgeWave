//! 面板自绘右键菜单动作分发，以及文件夹重命名 / 应用分组（`app_group`）原位轻量管理。

mod dispatch;
mod group_ops;

use super::WindowHost;
use crate::core::context_menu::{ContextMenuAction, ContextMenuTarget};

impl WindowHost {
    pub(super) fn execute_context_menu_action(
        &mut self,
        target: ContextMenuTarget,
        action: ContextMenuAction,
        app_id: Option<String>,
    ) {
        self.watcher
            .set_pause_leave_timer(self.app.needs_interactive_top_bar());
        let cooldown = self.app.config.edge.cooldown_after_launch_ms;
        dispatch::dispatch_context_menu_action(self, target, action, app_id.as_deref(), cooldown);
    }
}
