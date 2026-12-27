use super::expand_env_vars;
use super::schema::{AppConfig, FolderConfig};
use crate::core::model::{fnv1a64_hex, FolderKind, FolderSort, FolderSpec};
use std::path::Path;

impl AppConfig {
    pub fn add_custom_folder(&mut self, name: String, path: String) -> bool {
        let normalized_path = normalize_folder_path(&path);
        if normalized_path.is_empty() {
            return false;
        }
        let target_expanded = normalize_folder_path(&expand_env_vars(&normalized_path));
        let exists = self.folders.iter().any(|f| {
            f.path.as_deref().is_some_and(|p| {
                normalize_folder_path(&expand_env_vars(p)).eq_ignore_ascii_case(&target_expanded)
                    || normalize_folder_path(p).eq_ignore_ascii_case(&normalized_path)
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
            path: Some(normalized_path),
            app_names: Vec::new(),
            max_items: 15,
            sort_by: String::new(),
        });
        true
    }

    /// 新建虚拟应用分组（`kind = "app_group"`），可选附带首个应用名；重名时返回 `None`。
    pub fn add_app_group(&mut self, name: String, initial_app: Option<&str>) -> Option<String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return None;
        }
        let exists = self.folders.iter().any(|f| {
            f.kind.eq_ignore_ascii_case("app_group") && f.name.trim().eq_ignore_ascii_case(trimmed)
        });
        if exists {
            return None;
        }
        let mut app_names = Vec::new();
        if let Some(app) = initial_app.map(str::trim).filter(|s| !s.is_empty()) {
            app_names.push(app.to_string());
        }
        self.folders.push(FolderConfig {
            name: trimmed.to_string(),
            kind: "app_group".to_string(),
            path: None,
            app_names,
            max_items: 15,
            sort_by: String::new(),
        });
        self.folders.last().map(folder_config_id)
    }

    /// 将应用加入或移出指定虚拟应用分组；返回 `Some(true)` 表示已加入、`Some(false)` 表示已移出。
    pub fn toggle_app_in_group_by_id(&mut self, group_id: &str, app_name: &str) -> Option<bool> {
        let trimmed = app_name.trim();
        if trimmed.is_empty() {
            return None;
        }
        let folder = self.folders.iter_mut().find(|f| {
            f.kind.eq_ignore_ascii_case("app_group") && folder_config_id(f) == group_id
        })?;
        if let Some(pos) = folder
            .app_names
            .iter()
            .position(|a| a.trim().eq_ignore_ascii_case(trimmed))
        {
            folder.app_names.remove(pos);
            Some(false)
        } else {
            folder.app_names.push(trimmed.to_string());
            Some(true)
        }
    }

    /// 从指定虚拟应用分组中移除应用名；实际移除时返回 `true`。
    pub fn remove_app_from_group_by_id(&mut self, group_id: &str, app_name: &str) -> bool {
        let trimmed = app_name.trim();
        if trimmed.is_empty() {
            return false;
        }
        let Some(folder) = self.folders.iter_mut().find(|f| {
            f.kind.eq_ignore_ascii_case("app_group") && folder_config_id(f) == group_id
        }) else {
            return false;
        };
        let before = folder.app_names.len();
        folder
            .app_names
            .retain(|a| !a.trim().eq_ignore_ascii_case(trimmed));
        folder.app_names.len() != before
    }

    /// 幂等地将应用加入指定虚拟应用分组；仅在目标分组存在且尚不包含该应用（去空白、ASCII 大小写无关）时追加并返回 `true`。
    pub fn add_app_to_group_by_id(&mut self, group_id: &str, app_name: &str) -> bool {
        let trimmed = app_name.trim();
        if trimmed.is_empty() {
            return false;
        }
        let Some(folder) = self.folders.iter_mut().find(|f| {
            f.kind.eq_ignore_ascii_case("app_group") && folder_config_id(f) == group_id
        }) else {
            return false;
        };
        if folder
            .app_names
            .iter()
            .any(|a| a.trim().eq_ignore_ascii_case(trimmed))
        {
            return false;
        }
        folder.app_names.push(trimmed.to_string());
        true
    }

    pub fn rename_folder_by_id(&mut self, folder_id: &str, new_name: &str) -> Option<String> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return None;
        }
        let pos = self
            .folders
            .iter()
            .position(|f| folder_config_id(f) == folder_id)?;
        if self.folders[pos].kind.eq_ignore_ascii_case("app_group") {
            let duplicate = self.folders.iter().enumerate().any(|(i, f)| {
                i != pos
                    && f.kind.eq_ignore_ascii_case("app_group")
                    && f.name.trim().eq_ignore_ascii_case(trimmed)
            });
            if duplicate {
                return None;
            }
        }
        self.folders[pos].name = trimmed.to_string();
        Some(folder_config_id(&self.folders[pos]))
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

    pub fn move_folder_to_top_by_id(&mut self, folder_id: &str) -> bool {
        let Some(pos) = self
            .folders
            .iter()
            .position(|f| folder_config_id(f) == folder_id)
        else {
            return false;
        };
        if pos == 0 {
            return false;
        }
        let item = self.folders.remove(pos);
        self.folders.insert(0, item);
        true
    }

    pub fn move_folder_to_bottom_by_id(&mut self, folder_id: &str) -> bool {
        let Some(pos) = self
            .folders
            .iter()
            .position(|f| folder_config_id(f) == folder_id)
        else {
            return false;
        };
        if pos + 1 >= self.folders.len() {
            return false;
        }
        let item = self.folders.remove(pos);
        self.folders.push(item);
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

pub(super) fn normalize_folder_path(raw: &str) -> String {
    let mut s = raw.trim().replace('/', "\\");
    while s.ends_with('\\') {
        let b = s.as_bytes();
        let is_drive_root = b.len() == 3 && b[0].is_ascii_alphabetic() && b[1] == b':';
        let is_unc_prefix = s == "\\\\";
        let is_unc_root = s.starts_with("\\\\")
            && s[2..s.len() - 1].matches('\\').count() == 1
            && !s[2..s.len() - 1].ends_with('\\');
        if is_drive_root || is_unc_prefix || is_unc_root {
            break;
        }
        s.pop();
    }
    s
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
