use super::super::AppState;
use crate::core::layout::HitTarget;
use crate::core::model::FolderKind;

impl AppState {
    /// 纯逻辑鼠标中键直启解析：命中可启动项时返回 `(target, app_id)` 供宿主强制新开实例。
    pub fn resolve_middle_click_launch(&self, x: f32, y: f32) -> Option<(String, Option<String>)> {
        if self.context_menu.is_some()
            || self.onboarding_active
            || self.is_shortcut_help_open()
            || self.is_editing_app_group()
            || self.popover_anim.is_closing()
        {
            return None;
        }
        match self.hit_test_ignoring_closing_popover(x, y) {
            HitTarget::AppRow(id) => self
                .find_app(&id)
                .map(|app| (app.target.clone(), Some(app.id.clone()))),
            HitTarget::PopoverFileRow(idx) => {
                let item = self.popover_items.get(idx)?;
                if item.path.trim().is_empty() {
                    return None;
                }
                let is_app_group = self
                    .open_folder_spec()
                    .is_some_and(|f| f.kind == FolderKind::AppGroup);
                let app_id = if is_app_group {
                    self.resolve_app_id_for_name_target(&item.name, &item.path)
                } else {
                    None
                };
                Some((item.path.clone(), app_id))
            }
            HitTarget::FolderRow(id) => self
                .snapshot
                .folders
                .iter()
                .find(|f| f.id == id && f.kind == FolderKind::Directory)
                .and_then(|f| f.path.as_deref())
                .filter(|p| !p.trim().is_empty())
                .map(|p| (p.to_string(), None)),
            _ => None,
        }
    }
}
