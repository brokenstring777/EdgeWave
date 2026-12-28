//! 场景工作区「一键齐发」宿主执行器（120ms 错峰 Win32 定时器队列与键盘激活分发）。

use super::{WindowHost, TIMER_WORKSPACE_LAUNCH};
use crate::app::ClickOutcome;
use crate::core::logger;
use crate::core::workspace_launch::{
    build_workspace_launch_plan, format_workspace_done_toast, format_workspace_empty_toast,
    format_workspace_start_toast, WORKSPACE_LAUNCH_STAGGER_MS,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

impl WindowHost {
    /// 回收工作区齐发定时器并清空待执行队列。
    ///
    /// 仅在窗口销毁（`WM_DESTROY`）或新一轮齐发覆盖前调用；
    /// 绝不在 `finish_hide_panel_now` 中调用，以确保非钉住态收起后余项继续在后台错峰拉起。
    pub(super) fn cancel_workspace_launch_timer(&mut self) {
        // SAFETY: KillTimer 仅取消本窗口持有的 TIMER_WORKSPACE_LAUNCH，未挂载时安全忽略。
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_WORKSPACE_LAUNCH);
        }
        self.workspace_launch.clear();
    }

    /// 响应右键菜单「一键启动全部应用」：支持按住 Shift 点击强制全开新实例。
    pub(super) fn launch_workspace_from_context_menu(&mut self, group_id: &str) {
        // SAFETY: GetKeyState 为只读键盘状态查询，读取点击瞬间的 Shift 修饰键。
        let force_new = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) < 0 };
        self.start_workspace_launch(group_id, force_new);
    }

    /// 启动场景工作区齐发批次：立即执行首项，余项按 `WORKSPACE_LAUNCH_STAGGER_MS` 错峰拉起。
    pub(super) fn start_workspace_launch(&mut self, group_id: &str, force_new_instance: bool) {
        let Some(spec) = self
            .app
            .snapshot
            .folders
            .iter()
            .find(|f| f.id == group_id)
            .cloned()
        else {
            return;
        };

        let plan = build_workspace_launch_plan(&spec, &self.app.snapshot);
        if plan.items.is_empty() {
            if self.app.is_expanded {
                let msg = format_workspace_empty_toast(&plan.group_name, self.app.ui_lang);
                self.show_toast(&msg);
            }
            return;
        }

        let group_name = plan.group_name.clone();
        let planned_count = plan.items.len();
        let truncated_count = plan.truncated_count;

        // 覆盖旧的在途齐发批次前先回收可能残留的旧定时器。
        // SAFETY: 取消旧批次的 TIMER_WORKSPACE_LAUNCH，避免新旧两批混跑。
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_WORKSPACE_LAUNCH);
        }
        if !self.workspace_launch.start(plan, force_new_instance) {
            return;
        }

        logger::info(&format!(
            "开始工作区一键齐发: 分组=「{group_name}」, 计划={planned_count} 项, 截断={truncated_count} 项, force_new={force_new_instance}"
        ));

        // 零延迟立即执行首项
        if let Some(first) = self.workspace_launch.pop_next() {
            let outcome = self.launch_app_and_record_outcome(
                &first.target,
                Some(&first.app_id),
                false,
                force_new_instance,
                false,
            );
            self.workspace_launch.record_step(outcome);
        }

        if self.workspace_launch.is_active() {
            // SAFETY: 挂载错峰定时器，非钉住态隐藏后窗口消息循环仍存活并继续拉起余项。
            unsafe {
                let _ = SetTimer(
                    self.hwnd,
                    TIMER_WORKSPACE_LAUNCH,
                    WORKSPACE_LAUNCH_STAGGER_MS,
                    None,
                );
            }
            if self.app.panel_pinned {
                let msg = format_workspace_start_toast(
                    &group_name,
                    planned_count,
                    truncated_count,
                    self.app.ui_lang,
                );
                self.show_toast(&msg);
            } else {
                let cooldown = self.app.config.edge.cooldown_after_launch_ms;
                self.hide_panel(cooldown);
            }
        } else {
            self.finish_workspace_launch_batch(true);
        }
    }

    /// 消费一个错峰定时器节拍：执行下一项，队列清空后立即回收定时器并完成汇总。
    pub(super) fn on_workspace_launch_tick(&mut self) {
        let Some(item) = self.workspace_launch.pop_next() else {
            // SAFETY: 队列已空时确保定时器被回收，防止后台空转。
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_WORKSPACE_LAUNCH);
            }
            return;
        };

        let force_new = self.workspace_launch.force_new_instance();
        let outcome = self.launch_app_and_record_outcome(
            &item.target,
            Some(&item.app_id),
            false,
            force_new,
            true,
        );
        self.workspace_launch.record_step(outcome);

        if !self.workspace_launch.is_active() {
            // SAFETY: 全部工作区项目已执行完毕，立即停掉错峰定时器。
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_WORKSPACE_LAUNCH);
            }
            self.finish_workspace_launch_batch(false);
        }
    }

    fn finish_workspace_launch_batch(&mut self, hide_if_unpinned: bool) {
        let summary = self.workspace_launch.finish_summary();
        self.workspace_launch.clear();
        logger::info(&format!(
            "工作区一键齐发完成: 分组=「{}」, 计划={} 项, 启动={} 项, 切回={} 项, 失败={} 项, 截断={} 项",
            summary.group_name,
            summary.total_planned,
            summary.launched_count,
            summary.switched_count,
            summary.failed_count,
            summary.truncated_count,
        ));
        let toast = format_workspace_done_toast(&summary, self.app.ui_lang);
        if hide_if_unpinned && !self.app.panel_pinned {
            self.pending_workspace_toast = Some(toast);
            let cooldown = self.app.config.edge.cooldown_after_launch_ms;
            self.hide_panel(cooldown);
            return;
        }
        if self.app.is_expanded {
            self.sync_running_apps_snapshot();
            self.show_toast(&toast);
            self.dirty = true;
            self.request_frame();
        } else {
            self.pending_workspace_toast = Some(toast);
        }
    }

    pub(super) fn flush_pending_workspace_toast(&mut self) {
        if !self.app.is_expanded {
            return;
        }
        if let Some(msg) = self.pending_workspace_toast.take() {
            self.show_toast(&msg);
        }
    }

    /// 统一分发键盘回车 / 空格激活结果（从 `msg_handlers/keyboard.rs` 提炼以保持模块精简）。
    pub(super) fn execute_keyboard_activate(&mut self, force_new: bool) {
        let prev_width = self.app.desired_panel_width_dip();
        match self.app.on_keyboard_activate() {
            outcome @ (ClickOutcome::LaunchAndHide(_) | ClickOutcome::LaunchApp { .. }) => {
                if let Some((target, app_id)) = outcome.into_launch_parts() {
                    self.launch_app_and_hide(&target, app_id.as_deref(), force_new, false);
                }
            }
            ClickOutcome::OpenFolder(fid) => {
                self.open_folder_popover(&fid);
                self.app.keyboard_focus = Some(self.app.default_popover_keyboard_focus());
                self.dirty = true;
                self.request_frame();
            }
            ClickOutcome::DrillIntoPopoverDir { name, path } => {
                self.activate_popover_dir_entry(name, path, force_new);
            }
            ClickOutcome::PopoverNavigateBack => {
                self.navigate_popover_back();
            }
            ClickOutcome::TogglePopoverSort => {
                self.toggle_active_popover_sort();
            }
            ClickOutcome::TogglePopoverFilter => {
                self.toggle_popover_filter();
            }
            ClickOutcome::LaunchAppGroup(gid) => {
                self.start_workspace_launch(&gid, force_new);
            }
            ClickOutcome::ManageAppGroup(gid) => {
                self.open_app_group_manage(&gid);
            }
            ClickOutcome::ToggleGroupMember(name) => {
                self.toggle_group_picker_app(&name);
            }
            ClickOutcome::TogglePinPanel => {
                let next = !self.app.panel_pinned;
                self.set_panel_pinned(next, true);
            }
            ClickOutcome::NeedFrame => {
                if (self.app.desired_panel_width_dip() - prev_width).abs() > 1.0 {
                    self.sync_panel_geometry(false, None);
                }
                self.dirty = true;
                self.request_frame();
            }
            _ => {}
        }
    }
}
