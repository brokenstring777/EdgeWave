//! 应用层真实目录弹出层 2.0 导航协调（原地子目录钻取、返回栈、滚动恢复与请求世代防串台）。

use super::AppState;
use crate::core::folder_reader;
use crate::core::layout::HitTarget;
use crate::core::model::{FolderItem, FolderKind, WorkerTask};

impl AppState {
    /// 返回当前真实目录弹出层正在浏览的目录路径（优先取导航栈顶，否则回退根文件夹路径）。
    pub fn current_popover_dir_path(&self) -> Option<String> {
        let spec = self.open_folder_spec()?;
        if spec.kind != FolderKind::Directory {
            return None;
        }
        self.popover_nav
            .current_path()
            .map(str::to_string)
            .or_else(|| spec.path.clone())
    }

    /// 返回当前弹出层标题（优先取导航栈顶目录名，否则回退当前文件夹/分组名称）。
    pub fn current_popover_title(&self) -> Option<&str> {
        self.popover_nav
            .current_title()
            .or_else(|| self.open_folder_spec().map(|f| f.name.as_str()))
    }

    /// 当前是否打开了可返回上级目录的真实目录弹出层。
    pub fn can_popover_go_back(&self) -> bool {
        self.open_folder_spec()
            .is_some_and(|spec| spec.kind == FolderKind::Directory)
            && self.popover_nav.can_go_back()
    }

    /// 返回当前鼠标悬停或键盘聚焦的弹出层条目（供真实目录底部详情微条渲染）。
    pub fn hovered_or_focused_popover_item(&self) -> Option<&FolderItem> {
        let idx = match (&self.hover, &self.keyboard_focus) {
            (HitTarget::PopoverFileRow(i), _) => Some(*i),
            (_, Some(HitTarget::PopoverFileRow(i))) => Some(*i),
            _ => None,
        }?;
        self.popover_items.get(idx)
    }

    pub(super) fn next_popover_request_id(&mut self) -> u64 {
        self.popover_request_id = self.popover_request_id.wrapping_add(1);
        self.popover_request_id
    }

    #[cfg(test)]
    pub(super) fn popover_request_id(&self) -> u64 {
        self.popover_request_id
    }

    /// 原地钻入真实目录弹出层中的子目录，并签发带新世代号 `request_id` 的后台读取任务。
    pub fn drill_into_popover_dir(&mut self, name: String, path: String) -> Option<WorkerTask> {
        if self.popover_anim.is_closing() {
            return None;
        }
        let spec = self.open_folder_spec()?.clone();
        if spec.kind != FolderKind::Directory {
            return None;
        }
        if self.popover_nav.is_empty() {
            let root_path = spec.path.clone()?;
            self.popover_nav.reset(spec.name.clone(), root_path);
        }
        if !self.popover_nav.push(name, path, self.popover_scroll.value()) {
            return None;
        }
        let target_path = self.popover_nav.current_path()?.to_string();
        let _ = self.exit_popover_filter();
        let request_id = self.next_popover_request_id();
        self.popover_pending_restore_scroll = None;
        self.snap_popover_scroll(0.0);
        self.popover_loading = true;
        self.popover_error = None;
        self.popover_items.clear();
        self.popover_row_motions.clear();
        if matches!(
            self.hover,
            HitTarget::PopoverFileRow(_)
                | HitTarget::PopoverFilterButton
                | HitTarget::PopoverFilterField
                | HitTarget::PopoverFilterClear
        ) {
            self.hover = HitTarget::None;
        }
        if matches!(self.keyboard_focus, Some(HitTarget::PopoverFileRow(_))) {
            self.keyboard_focus = Some(HitTarget::PopoverBackButton);
        }
        self.rebuild_layout();
        Some(WorkerTask::ReadFolder {
            folder_id: spec.id,
            request_id,
            path: target_path,
            max_items: folder_reader::effective_popover_max_items(spec.max_items),
            sort_by: spec.sort_by,
            icon_style: self.config.resolved_icon_style(),
        })
    }

    /// 从子目录返回上一级目录，记录待恢复的 `saved_scroll` 并签发新的读取任务。
    pub fn navigate_popover_back(&mut self) -> Option<WorkerTask> {
        if self.popover_anim.is_closing() || !self.can_popover_go_back() {
            return None;
        }
        let spec = self.open_folder_spec()?.clone();
        let saved_scroll = self.popover_nav.pop()?;
        let target_path = self.popover_nav.current_path()?.to_string();
        let _ = self.exit_popover_filter();
        let request_id = self.next_popover_request_id();
        self.popover_pending_restore_scroll = Some(saved_scroll);
        self.snap_popover_scroll(0.0);
        self.popover_loading = true;
        self.popover_error = None;
        self.popover_items.clear();
        self.popover_row_motions.clear();
        if matches!(
            self.hover,
            HitTarget::PopoverFileRow(_)
                | HitTarget::PopoverFilterButton
                | HitTarget::PopoverFilterField
                | HitTarget::PopoverFilterClear
        )
            || (self.hover == HitTarget::PopoverBackButton && !self.can_popover_go_back())
        {
            self.hover = HitTarget::None;
        }
        if matches!(
            self.keyboard_focus,
            Some(
                HitTarget::PopoverBackButton
                    | HitTarget::PopoverFilterButton
                    | HitTarget::PopoverFilterField
                    | HitTarget::PopoverFilterClear
                    | HitTarget::PopoverSortToggleButton
                    | HitTarget::PopoverOpenDirButton
                    | HitTarget::PopoverLaunchGroupButton
                    | HitTarget::PopoverManageGroupButton
                    | HitTarget::PopoverFileRow(_)
            )
        ) {
            self.keyboard_focus = Some(if self.can_popover_go_back() {
                HitTarget::PopoverBackButton
            } else {
                HitTarget::PopoverOpenDirButton
            });
        }
        self.rebuild_layout();
        Some(WorkerTask::ReadFolder {
            folder_id: spec.id,
            request_id,
            path: target_path,
            max_items: folder_reader::effective_popover_max_items(spec.max_items),
            sort_by: spec.sort_by,
            icon_style: self.config.resolved_icon_style(),
        })
    }

    /// 原地刷新当前弹出层（供桌面变更等事件使用）：若已钻入子目录则保留当前路径与滚动位置不退回根。
    pub fn reload_current_popover(&mut self) -> Option<WorkerTask> {
        if self.popover_anim.is_closing() {
            return None;
        }
        let spec = self.open_folder_spec()?.clone();
        match spec.kind {
            FolderKind::AppGroup => {
                self.popover_loading = false;
                self.popover_items =
                    folder_reader::resolve_app_group_items(&spec, &self.snapshot);
                if self.popover_filter_active {
                    self.refresh_popover_filter();
                } else {
                    self.rebuild_layout();
                }
                None
            }
            FolderKind::Directory => {
                let target_path = self.current_popover_dir_path()?;
                if self.popover_nav.is_empty() {
                    self.popover_nav.reset(spec.name.clone(), target_path.clone());
                }
                self.popover_pending_restore_scroll = Some(self.popover_scroll.value());
                let request_id = self.next_popover_request_id();
                self.popover_error = None;
                if self.popover_items.is_empty() {
                    self.popover_loading = true;
                }
                self.rebuild_layout();
                Some(WorkerTask::ReadFolder {
                    folder_id: spec.id,
                    request_id,
                    path: target_path,
                    max_items: folder_reader::effective_popover_max_items(spec.max_items),
                    sort_by: spec.sort_by,
                    icon_style: self.config.resolved_icon_style(),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::ClickOutcome;
    use crate::core::config::AppConfig;
    use crate::core::i18n::UiLang;
    use crate::core::model::{FolderItem, FolderSort, FolderSpec, LauncherSnapshot};

    fn make_nav_app() -> AppState {
        let mut app = AppState::new(AppConfig::default(), 620.0, 640.0, UiLang::ZhCn);
        app.glass_style.reduce_motion = true;
        let snap = LauncherSnapshot {
            folders: vec![
                FolderSpec {
                    id: "dir1".to_string(),
                    name: "Docs".to_string(),
                    kind: FolderKind::Directory,
                    path: Some(r"C:\Docs".to_string()),
                    app_names: Vec::new(),
                    max_items: 50,
                    sort_by: FolderSort::Name,
                },
                FolderSpec {
                    id: "dir2".to_string(),
                    name: "Downloads".to_string(),
                    kind: FolderKind::Directory,
                    path: Some(r"C:\Downloads".to_string()),
                    app_names: Vec::new(),
                    max_items: 50,
                    sort_by: FolderSort::Modified,
                },
            ],
            ..LauncherSnapshot::default()
        };
        app.on_snapshot(snap);
        app.on_show();
        app
    }

    fn make_items(prefix: &str, count: usize, include_dir_at: Option<usize>) -> Vec<FolderItem> {
        (0..count)
            .map(|i| {
                let is_dir = include_dir_at == Some(i);
                FolderItem {
                    name: if is_dir {
                        format!("Sub{i}")
                    } else {
                        format!("file_{i:02}.txt")
                    },
                    path: if is_dir {
                        format!(r"{prefix}\Sub{i}")
                    } else {
                        format!(r"{prefix}\file_{i:02}.txt")
                    },
                    is_dir,
                    file_size: if is_dir { 0 } else { (i as u64 + 1) * 512 },
                    modified_ts: 1000 - i as i64,
                    icon_path: None,
                }
            })
            .collect()
    }

    fn unpack_read_task(task: Option<WorkerTask>) -> (String, u64, String) {
        match task.expect("expected WorkerTask::ReadFolder") {
            WorkerTask::ReadFolder {
                folder_id,
                request_id,
                path,
                ..
            } => (folder_id, request_id, path),
            other => panic!("unexpected task: {other:?}"),
        }
    }

    #[test]
    fn drill_and_back_flow_restores_title_path_and_saved_scroll() {
        let mut app = make_nav_app();
        let (fid, req_root, path) = unpack_read_task(app.open_folder("dir1"));
        assert_eq!(fid, "dir1");
        assert_eq!(path, r"C:\Docs");
        assert_eq!(app.current_popover_title(), Some("Docs"));
        assert_eq!(app.current_popover_dir_path().as_deref(), Some(r"C:\Docs"));
        assert!(!app.can_popover_go_back());

        assert!(app.on_folder_items_ready("dir1", req_root, make_items(r"C:\Docs", 30, Some(0)), None));
        let max_scroll = app.layout.popover.as_ref().unwrap().max_scroll;
        assert!(max_scroll > 120.0);
        app.snap_popover_scroll(116.0);
        app.rebuild_layout();
        assert!((app.popover_scroll.value() - 116.0).abs() < 0.01);

        // 点击真实目录行返回 DrillIntoPopoverDir；激活钻取后切换到子目录
        app.keyboard_focus = Some(HitTarget::PopoverFileRow(0));
        assert!(matches!(
            app.on_keyboard_activate(),
            ClickOutcome::DrillIntoPopoverDir { ref name, ref path }
                if name == "Sub0" && path == r"C:\Docs\Sub0"
        ));
        let (_, req_sub, sub_path) =
            unpack_read_task(app.drill_into_popover_dir("Sub0".into(), r"C:\Docs\Sub0".into()));
        assert!(req_sub > req_root);
        assert_eq!(sub_path, r"C:\Docs\Sub0");
        assert_eq!(app.current_popover_title(), Some("Sub0"));
        assert_eq!(
            app.current_popover_dir_path().as_deref(),
            Some(r"C:\Docs\Sub0")
        );
        assert!(app.can_popover_go_back());
        assert!(app.layout.popover.as_ref().unwrap().back_btn.is_some());
        assert_eq!(app.keyboard_focus, Some(HitTarget::PopoverBackButton));
        assert_eq!(app.popover_scroll.value(), 0.0);

        // 子目录返回按钮触发 PopoverNavigateBack
        assert!(matches!(
            app.on_keyboard_activate(),
            ClickOutcome::PopoverNavigateBack
        ));

        // 到达子目录内容后执行返回上级
        assert!(app.on_folder_items_ready("dir1", req_sub, make_items(r"C:\Docs\Sub0", 4, None), None));
        assert_eq!(app.popover_items.len(), 4);

        let (_, req_back, back_path) = unpack_read_task(app.navigate_popover_back());
        assert!(req_back > req_sub);
        assert_eq!(back_path, r"C:\Docs");
        assert_eq!(app.current_popover_title(), Some("Docs"));
        assert!(!app.can_popover_go_back());
        assert_eq!(app.keyboard_focus, Some(HitTarget::PopoverOpenDirButton));

        // 新 request_id 到达后恢复上级 saved_scroll 并同步行布局
        assert!(app.on_folder_items_ready("dir1", req_back, make_items(r"C:\Docs", 30, Some(0)), None));
        assert!((app.popover_scroll_offset - 116.0).abs() < 0.01);
        assert!((app.layout.popover.as_ref().unwrap().scroll_offset - 116.0).abs() < 0.01);
    }

    #[test]
    fn stale_request_id_results_are_discarded_without_corrupting_current_view() {
        let mut app = make_nav_app();
        let (_, req1, _) = unpack_read_task(app.open_folder("dir1"));
        assert!(app.on_folder_items_ready("dir1", req1, make_items(r"C:\Docs", 25, Some(0)), None));
        app.snap_popover_scroll(80.0);
        app.rebuild_layout();

        let (_, req2, _) =
            unpack_read_task(app.drill_into_popover_dir("Sub0".into(), r"C:\Docs\Sub0".into()));
        let (_, req3, _) = unpack_read_task(app.navigate_popover_back());

        // 陈旧 req1 / req2 结果到达时必须被丢弃，且不消耗待恢复滚动位置
        assert!(!app.on_folder_items_ready("dir1", req1, make_items(r"C:\Stale1", 2, None), None));
        assert!(!app.on_folder_items_ready("dir1", req2, make_items(r"C:\Stale2", 2, None), None));
        assert!(app.popover_loading);
        assert!(app.popover_items.is_empty());

        // 仅当最新 req3 到达时才填充并恢复 80.0 DIP 滚动位置
        assert!(app.on_folder_items_ready("dir1", req3, make_items(r"C:\Docs", 25, Some(0)), None));
        assert!(!app.popover_loading);
        assert_eq!(app.popover_items.len(), 25);
        assert!((app.popover_scroll_offset - 80.0).abs() < 0.01);
    }

    #[test]
    fn reload_preserves_subdir_while_switch_or_close_clears_nav_and_bumps_request_id() {
        let mut app = make_nav_app();
        let (_, req1, _) = unpack_read_task(app.open_folder("dir1"));
        assert!(app.on_folder_items_ready("dir1", req1, make_items(r"C:\Docs", 25, Some(0)), None));

        let (_, req_sub, _) =
            unpack_read_task(app.drill_into_popover_dir("Sub0".into(), r"C:\Docs\Sub0".into()));
        assert!(app.on_folder_items_ready("dir1", req_sub, make_items(r"C:\Docs\Sub0", 25, None), None));
        app.snap_popover_scroll(64.0);
        app.rebuild_layout();

        // reload_current_popover 留在当前子目录并恢复原滚动位置
        let (_, req_reload, reload_path) = unpack_read_task(app.reload_current_popover());
        assert!(req_reload > req_sub);
        assert_eq!(reload_path, r"C:\Docs\Sub0");
        assert!(app.can_popover_go_back());
        assert!(app.on_folder_items_ready(
            "dir1",
            req_reload,
            make_items(r"C:\Docs\Sub0", 25, None),
            None,
        ));
        assert!((app.popover_scroll_offset - 64.0).abs() < 0.01);

        // 切换到其他根文件夹清空原导航栈并递增 request_id
        let (_, req_dir2, dir2_path) = unpack_read_task(app.open_folder("dir2"));
        assert!(req_dir2 > req_reload);
        assert_eq!(dir2_path, r"C:\Downloads");
        assert!(!app.can_popover_go_back());
        assert_eq!(app.popover_nav.depth(), 1);
        assert_eq!(app.current_popover_title(), Some("Downloads"));
        assert!(!app.on_folder_items_ready("dir1", req_reload, Vec::new(), None));

        // close_folder 清空导航栈并递增 request_id 使在途任务作废
        let before_close_id = app.popover_request_id();
        assert!(app.close_folder());
        assert!(app.popover_nav.is_empty());
        assert!(app.popover_request_id() > before_close_id);
        assert!(!app.on_folder_items_ready("dir2", req_dir2, Vec::new(), None));
    }
}
