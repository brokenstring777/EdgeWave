use super::AppState;
use crate::core::config::SourcePreset;
use crate::core::context_menu::{AppGroupMenuEntry, ContextMenuState, ContextMenuTarget};
use crate::core::folder_reader;
use crate::core::layout::HitTarget;
use crate::core::model::{AppKind, FolderItem, FolderKind, WorkerTask};

impl AppState {
    /// 根据右键坐标自动识别目标并弹出自绘磨砂右键菜单。
    pub fn open_context_menu_at(&mut self, x: f32, y: f32) -> bool {
        if self.dismiss_shortcut_help() {
            return false;
        }
        self.pending_hover_folder = None;
        if self.wave.is_scrubbing {
            self.wave.on_leave_rail();
        }
        let (target, context_app_id) = match self.hit_test_ignoring_closing_popover(x, y) {
            HitTarget::AppRow(id) => {
                let Some(entry) = self.find_app(&id).cloned() else {
                    return false;
                };
                let app_id = entry.id.clone();
                let fav_pos = self
                    .snapshot
                    .favorites
                    .iter()
                    .position(|f| f.id == entry.id || f.name.eq_ignore_ascii_case(&entry.name));
                let fav_len = self.snapshot.favorites.len();
                let (can_move_fav_up, can_move_fav_down, can_move_fav_top, can_move_fav_bottom) =
                    match fav_pos {
                        Some(pos) => (pos > 0, pos + 1 < fav_len, pos > 1, pos + 2 < fav_len),
                        None => (false, false, false, false),
                    };
                let can_run_as_admin = matches!(entry.kind, AppKind::Exe | AppKind::Shortcut)
                    && !entry.target.to_ascii_lowercase().ends_with(".url");
                let app_groups = self
                    .snapshot
                    .folders
                    .iter()
                    .filter(|f| f.kind == FolderKind::AppGroup)
                    .map(|f| AppGroupMenuEntry {
                        id: f.id.clone(),
                        name: f.name.clone(),
                        contains_app: f
                            .app_names
                            .iter()
                            .any(|n| n.trim().eq_ignore_ascii_case(&entry.name)),
                    })
                    .collect();
                let is_uwp = entry.kind == AppKind::Uwp;
                let has_working_dir = entry.is_custom
                    && !is_uwp
                    && self
                        .config
                        .find_custom_app_index_for_entry(&entry.id, &entry.name, &entry.target)
                        .and_then(|idx| self.config.custom_apps.get(idx))
                        .is_some_and(|c| c.trimmed_working_dir().is_some());
                (
                    ContextMenuTarget::App {
                        has_custom_icon: self.config.app_custom_icon(&entry.name).is_some(),
                        has_working_dir,
                        name: entry.name,
                        target: entry.target,
                        is_favorite: entry.is_favorite,
                        can_move_fav_up,
                        can_move_fav_down,
                        can_move_fav_top,
                        can_move_fav_bottom,
                        is_custom: entry.is_custom,
                        is_uwp,
                        can_run_as_admin,
                        show_open_new_instance: self.config.edge.switch_to_running
                            && can_run_as_admin,
                        app_groups,
                    },
                    Some(app_id),
                )
            }
            HitTarget::PopoverFileRow(idx) => {
                let Some(item) = self.popover_items.get(idx).cloned() else {
                    return false;
                };
                let is_favorite = self
                    .config
                    .favorites
                    .apps
                    .iter()
                    .any(|f| f.eq_ignore_ascii_case(&item.name));
                let parent_app_group_id = self
                    .open_folder_spec()
                    .filter(|spec| spec.kind == FolderKind::AppGroup)
                    .map(|spec| spec.id.clone());
                let app_id = parent_app_group_id
                    .as_ref()
                    .and_then(|_| self.resolve_app_id_for_name_target(&item.name, &item.path));
                let (can_run_as_admin, show_open_new_instance) =
                    self.popover_app_context_flags(&item, parent_app_group_id.as_deref());
                (
                    ContextMenuTarget::PopoverFile {
                        name: item.name,
                        path: item.path,
                        is_dir: item.is_dir,
                        is_favorite,
                        parent_app_group_id,
                        can_run_as_admin,
                        show_open_new_instance,
                    },
                    app_id,
                )
            }
            HitTarget::FolderRow(id) => {
                let total = self.snapshot.folders.len();
                let Some((idx, spec)) = self
                    .snapshot
                    .folders
                    .iter()
                    .enumerate()
                    .find(|(_, f)| f.id == id)
                else {
                    return false;
                };
                (
                    ContextMenuTarget::Folder {
                        id: spec.id.clone(),
                        name: spec.name.clone(),
                        path: spec.path.clone(),
                        sort_by: spec.sort_by,
                        can_move_up: idx > 0,
                        can_move_down: idx + 1 < total,
                        can_move_top: idx > 1,
                        can_move_bottom: idx + 2 < total,
                    },
                    None,
                )
            }
            _ => (
                ContextMenuTarget::Blank {
                    is_desktop_only: self.config.source_preset() == Some(SourcePreset::Desktop),
                    panel_pinned: self.panel_pinned,
                },
                None,
            ),
        };

        self.context_menu = Some(
            ContextMenuState::open_in_work_area(
                target,
                x,
                y,
                self.width_dip,
                self.height_dip,
                self.work_inset_top_dip,
                self.work_inset_bottom_dip,
                self.ui_lang,
            )
            .with_app_id(context_app_id),
        );
        true
    }

    pub fn close_context_menu(&mut self) -> bool {
        self.context_menu.take().is_some()
    }

    pub fn open_folder(&mut self, folder_id: &str) -> Option<WorkerTask> {
        let spec = self.snapshot.folders.iter().find(|f| f.id == folder_id)?.clone();
        let same_folder = self.open_folder_id.as_deref() == Some(spec.id.as_str());
        self.open_folder_id = Some(spec.id.clone());
        self.popover_error = None;
        if !same_folder {
            let _ = self.exit_popover_filter();
            self.snap_popover_scroll(0.0);
            self.popover_pending_restore_scroll = None;
        }
        self.pending_hover_folder = None;
        self.popover_anim
            .interrupt_or_open(same_folder, self.glass_style.reduce_motion);

        match spec.kind {
            FolderKind::AppGroup => {
                self.popover_nav.clear();
                self.popover_pending_restore_scroll = None;
                let _ = self.next_popover_request_id();
                self.popover_loading = false;
                self.popover_items = folder_reader::resolve_app_group_items(&spec, &self.snapshot);
                self.rebuild_layout();
                None
            }
            FolderKind::Directory => {
                if !same_folder || self.popover_items.is_empty() {
                    self.popover_loading = true;
                    self.popover_items.clear();
                    self.popover_row_motions.clear();
                }
                let read_path = match spec.path {
                    Some(path) => {
                        if !same_folder || self.popover_nav.is_empty() {
                            self.popover_nav.reset(spec.name.clone(), path.clone());
                        }
                        self.popover_nav
                            .current_path()
                            .map(str::to_string)
                            .unwrap_or(path)
                    }
                    None => {
                        self.popover_nav.clear();
                        self.popover_loading = false;
                        self.rebuild_layout();
                        return None;
                    }
                };
                let request_id = self.next_popover_request_id();
                self.rebuild_layout();
                Some(WorkerTask::ReadFolder {
                    folder_id: spec.id,
                    request_id,
                    path: read_path,
                    max_items: folder_reader::effective_popover_max_items(spec.max_items),
                    sort_by: spec.sort_by,
                    icon_style: self.config.resolved_icon_style(),
                })
            }
        }
    }

    /// 发起弹出层平滑关闭；`reduce_motion` 或未处于可见态时立即同步收口。
    pub fn begin_close_folder(&mut self) -> bool {
        if self.open_folder_id.is_none() {
            return false;
        }
        let _ = self.exit_popover_filter();
        self.popover_error = None;
        self.pending_hover_folder = None;
        if matches!(
            self.hover,
            HitTarget::PopoverBackButton
                | HitTarget::PopoverFilterButton
                | HitTarget::PopoverFilterField
                | HitTarget::PopoverFilterClear
                | HitTarget::PopoverSortToggleButton
                | HitTarget::PopoverOpenDirButton
                | HitTarget::PopoverLaunchGroupButton
                | HitTarget::PopoverManageGroupButton
                | HitTarget::PopoverFileRow(_)
        ) {
            self.hover = HitTarget::None;
        }
        if self.popover_anim.start_close(self.glass_style.reduce_motion) {
            true
        } else {
            self.close_folder();
            true
        }
    }

    pub fn close_folder(&mut self) -> bool {
        let was_open = self.open_folder_id.take().is_some();
        let _ = self.exit_popover_filter();
        self.popover_items.clear();
        self.popover_error = None;
        self.popover_row_motions.clear();
        self.popover_loading = false;
        self.pending_hover_folder = None;
        self.popover_nav.clear();
        self.popover_pending_restore_scroll = None;
        let _ = self.next_popover_request_id();
        self.popover_anim.reset_hidden();
        self.snap_popover_scroll(0.0);
        if was_open {
            self.rebuild_layout();
        }
        was_open
    }

    pub fn on_folder_items_ready(
        &mut self,
        folder_id: &str,
        request_id: u64,
        items: Vec<FolderItem>,
        read_error: Option<folder_reader::FolderReadError>,
    ) -> bool {
        if self.open_folder_id.as_deref() != Some(folder_id)
            || self.popover_request_id != request_id
        {
            return false;
        }
        self.popover_loading = false;
        self.popover_items = items;
        self.popover_error = read_error;
        if self.popover_filter_active {
            self.popover_pending_restore_scroll = None;
            self.refresh_popover_filter();
        } else {
            self.rebuild_layout();
            if let Some(saved_scroll) = self.popover_pending_restore_scroll.take() {
                self.snap_popover_scroll(saved_scroll);
                self.rebuild_layout();
            }
        }
        true
    }
}
