use super::expand_env_vars;
use super::schema::{AppConfig, FolderConfig};
use crate::core::model::{fnv1a64_hex, FolderKind, FolderSort, FolderSpec};
use std::path::Path;

impl AppConfig {
    pub fn add_custom_folder(&mut self, name: String, path: String) -> bool {
        let trimmed_path = path.trim();
        if trimmed_path.is_empty() {
            return false;
        }
        let target_expanded = expand_env_vars(trimmed_path);
        let exists = self.folders.iter().any(|f| {
            f.path.as_deref().is_some_and(|p| {
                expand_env_vars(p).eq_ignore_ascii_case(&target_expanded)
                    || p.eq_ignore_ascii_case(trimmed_path)
            })
        });
        if exists {
            return false;
        }
        let final_name = if name.trim().is_empty() {
            Path::new(&target_expanded)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| target_expanded.clone())
        } else {
            name.trim().to_string()
        };
        self.folders.push(FolderConfig {
            name: final_name,
            kind: "directory".to_string(),
            path: Some(trimmed_path.to_string()),
            app_names: Vec::new(),
            max_items: 15,
            sort_by: String::new(),
        });
        true
    }

    pub fn rename_folder_by_id(&mut self, folder_id: &str, new_name: &str) -> Option<String> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return None;
        }
        let folder = self
            .folders
            .iter_mut()
            .find(|f| folder_config_id(f) == folder_id)?;
        folder.name = trimmed.to_string();
        Some(folder_config_id(folder))
    }

    pub fn toggle_folder_sort_by_id(&mut self, folder_id: &str) -> Option<FolderSort> {
        let folder = self
            .folders
            .iter_mut()
            .find(|f| folder_config_id(f) == folder_id)?;
        let next = FolderSort::parse(&folder.sort_by).toggle();
        folder.sort_by = next.as_config_str().to_string();
        Some(next)
    }

    pub fn remove_folder_by_id(&mut self, folder_id: &str) -> bool {
        if let Some(pos) = self
            .folders
            .iter()
            .position(|f| folder_config_id(f) == folder_id)
        {
            self.folders.remove(pos);
            true
        } else {
            false
        }
    }

    pub fn move_folder_by_id(&mut self, folder_id: &str, delta: isize) -> bool {
        let Some(pos) = self
            .folders
            .iter()
            .position(|f| folder_config_id(f) == folder_id)
        else {
            return false;
        };
        let target = pos as isize + delta;
        if target < 0 || (target as usize) >= self.folders.len() {
            return false;
        }
        self.folders.swap(pos, target as usize);
        true
    }

    pub fn resolved_folders(&self) -> Vec<FolderSpec> {
        self.folders
            .iter()
            .map(|f| {
                let kind = if f.kind.eq_ignore_ascii_case("app_group") {
                    FolderKind::AppGroup
                } else {
                    FolderKind::Directory
                };
                let expanded_path = f.path.as_deref().map(expand_env_vars);
                FolderSpec {
                    id: folder_config_id(f),
                    name: f.name.clone(),
                    kind,
                    path: expanded_path,
                    app_names: f.app_names.clone(),
                    max_items: if f.max_items == 0 { 15 } else { f.max_items },
                    sort_by: FolderSort::parse(&f.sort_by),
                }
            })
            .collect()
    }
}

pub(super) fn folder_config_id(f: &FolderConfig) -> String {
    let expanded_path = f.path.as_deref().map(expand_env_vars);
    let id_src = format!(
        "{}|{}|{}",
        f.name,
        f.kind,
        expanded_path.as_deref().unwrap_or("")
    );
    fnv1a64_hex(&id_src)
}
