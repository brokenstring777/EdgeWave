use super::AppState;
use crate::core::config::SourcePreset;
use crate::core::context_menu::{AppGroupMenuEntry, ContextMenuState, ContextMenuTarget};
use crate::core::folder_reader;
use crate::core::layout::HitTarget;
use crate::core::model::{AppKind, FolderItem, FolderKind, WorkerTask};

impl AppState {
    /// 根据右键坐标自动识别目标并弹出自绘磨砂右键菜单。
    pub fn open_context_menu_at(&mut self, x: f32, y: f32) -> bool {
        self.pending_hover_folder = None;
        if self.wave.is_scrubbing {
            self.wave.on_leave_rail();
        }
        let target = match self.layout.hit_test(x, y) {
            HitTarget::AppRow(id) => {
                let Some(entry) = self.find_app(&id).cloned() else {
                    return false;
                };
                let fav_pos = self
                    .snapshot
                    .favorites
                    .iter()
                    .position(|f| f.id == entry.id || f.name.eq_ignore_ascii_case(&entry.name));
                let fav_len = self.snapshot.favorites.len();
                let (can_move_fav_up, can_move_fav_down) = match fav_pos {
                    Some(pos) => (pos > 0, pos + 1 < fav_len),
                    None => (false, false),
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
                ContextMenuTarget::App {
                    has_custom_icon: self.config.app_custom_icon(&entry.name).is_some(),
                    name: entry.name,
                    target: entry.target,
                    is_favorite: entry.is_favorite,
                    can_move_fav_up,
                    can_move_fav_down,
                    is_custom: entry.is_custom,
                    is_uwp,
                    can_run_as_admin,
                    show_open_new_instance: self.config.edge.switch_to_running && can_run_as_admin,
                    app_groups,
                }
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
                ContextMenuTarget::PopoverFile {
                    name: item.name,
                    path: item.path,
                    is_dir: item.is_dir,
                    is_favorite,
                    parent_app_group_id,
                }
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
                ContextMenuTarget::Folder {
                    id: spec.id.clone(),
                    name: spec.name.clone(),
                    path: spec.path.clone(),
                    sort_by: spec.sort_by,
                    can_move_up: idx > 0,
                    can_move_down: idx + 1 < total,
                }
            }
            _ => ContextMenuTarget::Blank {
                is_desktop_only: self.config.source_preset() == Some(SourcePreset::Desktop),
            },
        };

        self.context_menu = Some(ContextMenuState::open(
            target,
            x,
            y,
            self.width_dip,
            self.height_dip,
            self.ui_lang,
        ));
        true
    }

    pub fn close_context_menu(&mut self) -> bool {
        self.context_menu.take().is_some()
    }

    pub fn open_folder(&mut self, folder_id: &str) -> Option<WorkerTask> {
        let spec = self.snapshot.folders.iter().find(|f| f.id == folder_id)?.clone();
        self.open_folder_id = Some(spec.id.clone());
        self.popover_scroll_offset = 0.0;
        self.pending_hover_folder = None;

        match spec.kind {
            FolderKind::AppGroup => {
                self.popover_loading = false;
                self.popover_items = folder_reader::resolve_app_group_items(&spec, &self.snapshot);
                self.rebuild_layout();
                None
            }
            FolderKind::Directory => {
                self.popover_loading = true;
                self.popover_items.clear();
                self.rebuild_layout();
                spec.path.map(|path| WorkerTask::ReadFolder {
                    folder_id: spec.id,
                    path,
                    max_items: folder_reader::effective_popover_max_items(spec.max_items),
                    sort_by: spec.sort_by,
                    icon_style: self.config.resolved_icon_style(),
                })
            }
        }
    }

    pub fn close_folder(&mut self) -> bool {
        let was_open = self.open_folder_id.take().is_some();
        self.popover_items.clear();
        self.popover_loading = false;
        self.popover_scroll_offset = 0.0;
        self.pending_hover_folder = None;
        if was_open {
            self.rebuild_layout();
        }
        was_open
    }

    pub fn on_folder_items_ready(&mut self, folder_id: &str, items: Vec<FolderItem>) -> bool {
        if self.open_folder_id.as_deref() != Some(folder_id) {
            return false;
        }
        self.popover_loading = false;
        self.popover_items = items;
        self.rebuild_layout();
        true
    }
}
