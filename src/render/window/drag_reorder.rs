//! 宿主层拖拽排序闭环：防收起锁对称管理、全路径取消与无闪烁原位落盘。

use super::WindowHost;
use crate::core::drag_reorder::ReorderCommand;
use crate::core::logger;
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;

impl WindowHost {
    pub(super) fn lock_drag_auto_hide(&mut self) {
        if !self.drag_auto_hide_locked {
            self.drag_auto_hide_locked = true;
            self.watcher.set_pause_auto_hide(true);
            self.watcher.set_drag_active(true);
        }
    }

    pub(super) fn unlock_drag_auto_hide(&mut self) {
        if self.drag_auto_hide_locked {
            self.drag_auto_hide_locked = false;
            self.watcher.set_drag_active(false);
            self.watcher.set_pause_auto_hide(false);
        }
    }

    pub(super) fn sync_drag_auto_hide_lock(&mut self) {
        if self.app.drag.is_active() {
            self.lock_drag_auto_hide();
        } else {
            self.unlock_drag_auto_hide();
        }
    }

    /// 取消活跃拖拽并对称释放鼠标捕获与防自动收起锁（供 Esc / 右键取消使用）。
    pub(super) fn cancel_active_drag_and_unlock(&mut self) -> bool {
        let canceled = self.app.cancel_active_drag();
        if canceled {
            // SAFETY: 仅在取消活跃拖拽时释放本窗口的鼠标捕获。
            unsafe {
                let _ = ReleaseCapture();
            }
            self.unlock_drag_auto_hide();
            self.dirty = true;
            self.request_frame();
        } else {
            self.unlock_drag_auto_hide();
        }
        canceled
    }

    /// 执行锚点式重排命令：原子落盘 + 同步 edge watcher + 原位更新内存快照与布局（无全盘重扫闪烁）。
    pub(super) fn execute_reorder_command(&mut self, cmd: ReorderCommand, source_tag: &str) -> bool {
        let mut cfg = self.app.config.clone();
        let (changed, desc) = match &cmd {
            ReorderCommand::Favorite {
                source_name,
                before_name,
            } => (
                cfg.reorder_favorite_relative(source_name, before_name.as_deref()),
                format!(
                    "{source_tag}常用应用: {source_name} -> before={:?}",
                    before_name
                ),
            ),
            ReorderCommand::Folder {
                source_id,
                before_id,
            } => (
                cfg.reorder_folder_by_id(source_id, before_id.as_deref()),
                format!(
                    "{source_tag}文件夹/分组: {source_id} -> before={:?}",
                    before_id
                ),
            ),
            ReorderCommand::AppGroupMember {
                group_id,
                source_name,
                before_name,
            } => (
                cfg.reorder_app_group_member_relative(
                    group_id,
                    source_name,
                    before_name.as_deref(),
                ),
                format!(
                    "{source_tag}虚拟分组成员 (id={group_id}): {source_name} -> before={:?}",
                    before_name
                ),
            ),
        };
        if !changed {
            return false;
        }
        logger::info(&desc);
        self.save_config_noted(&cfg, source_tag);
        self.app.config = cfg.clone();
        self.watcher
            .update_config_and_monitors(cfg, self.monitors.clone());
        let _ = self.app.apply_reorder_in_memory(&cmd);
        self.dirty = true;
        self.request_frame();
        true
    }

    /// 键盘 `Alt+↑/↓` 后备重排入口，复用同一套门禁与原位落盘通道。
    pub(super) fn handle_keyboard_reorder(&mut self, delta: isize) -> bool {
        let Some(cmd) = self.app.plan_keyboard_reorder(delta) else {
            return false;
        };
        self.execute_reorder_command(cmd, "键盘排序")
    }
}
