use super::{custom_app_display_name, is_uwp_shell_path, validate_custom_icon_path, MissingPathItem, MissingPathKind};
use crate::core::config::{self, AppConfig, expand_env_vars};
use std::path::{Path, PathBuf};

/// 扫描配置中的失效路径（使用真实文件系统检查，不修改或删除任何条目）。
#[allow(dead_code)]
pub fn find_missing_paths(cfg: &AppConfig) -> Vec<MissingPathItem> {
    find_missing_paths_with_folder_resolver(cfg, |p| p.exists(), |p| p.is_dir(), |_| None)
}

/// 扫描配置中的失效路径（可注入存在性判断回调，便于离线单测）。
#[allow(dead_code)]
pub fn find_missing_paths_with(
    cfg: &AppConfig,
    path_exists: impl Fn(&Path) -> bool,
    dir_exists: impl Fn(&Path) -> bool,
) -> Vec<MissingPathItem> {
    find_missing_paths_with_folder_resolver(cfg, path_exists, dir_exists, |_| None)
}

/// 扫描配置中的失效路径，并允许宿主注入 KnownFolder 占位符解析器（兼容 OneDrive / 目录重定向）。
pub fn find_missing_paths_with_folder_resolver(
    cfg: &AppConfig,
    path_exists: impl Fn(&Path) -> bool,
    dir_exists: impl Fn(&Path) -> bool,
    resolve_folder: impl Fn(&str) -> Option<PathBuf>,
) -> Vec<MissingPathItem> {
    let mut missing = Vec::new();

    for (index, entry) in cfg.custom_apps.iter().enumerate() {
        let raw = entry.path.trim();
        if entry.is_external_uri() {
            continue;
        }
        let expanded = expand_env_vars(crate::core::custom_target::strip_outer_quotes(raw));
        if is_uwp_shell_path(raw) || is_uwp_shell_path(&expanded) {
            continue;
        }
        if !path_exists(Path::new(&expanded)) {
            missing.push(MissingPathItem {
                kind: MissingPathKind::CustomApp {
                    index,
                    name: custom_app_display_name(entry),
                },
                raw_path: raw.to_string(),
                expanded_path: expanded,
            });
        }
    }

    for (index, folder) in cfg.folders.iter().enumerate() {
        if folder.kind.eq_ignore_ascii_case("app_group") {
            continue;
        }
        let Some(raw) = folder.path.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let resolved = resolve_folder(raw);
        let expanded = match resolved {
            Some(ref p) => p.to_string_lossy().into_owned(),
            None => expand_env_vars(raw),
        };
        if !dir_exists(Path::new(&expanded)) {
            missing.push(MissingPathItem {
                kind: MissingPathKind::DirectoryFolder {
                    index,
                    name: folder.name.clone(),
                },
                raw_path: raw.to_string(),
                expanded_path: expanded,
            });
        }
    }

    for (app_name, entry) in &cfg.overrides {
        let Some(raw) = entry
            .custom_icon
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let expanded = expand_env_vars(raw);
        if !path_exists(Path::new(&expanded)) {
            missing.push(MissingPathItem {
                kind: MissingPathKind::CustomIcon {
                    app_name: app_name.clone(),
                },
                raw_path: raw.to_string(),
                expanded_path: expanded,
            });
        }
    }

    missing
}

/// 将用户重定位后的新路径精准写回配置（保留名称、收藏、别名、排序与顺序）。
/// 对自选图标通过 `validate_custom_icon_path` 严格校验 `.png/.ico/.exe`。
pub fn apply_relocated_path(cfg: &mut AppConfig, item: &MissingPathItem, new_path: &str) -> bool {
    let trimmed = new_path.trim();
    if trimmed.is_empty() {
        return false;
    }
    match &item.kind {
        MissingPathKind::CustomApp { index, .. } => {
            let Some(entry) = cfg.custom_apps.get_mut(*index) else {
                return false;
            };
            entry.path = trimmed.to_string();
            true
        }
        MissingPathKind::DirectoryFolder { index, .. } => {
            let Some(folder) = cfg.folders.get_mut(*index) else {
                return false;
            };
            if folder.kind.eq_ignore_ascii_case("app_group") {
                return false;
            }
            folder.path = Some(trimmed.to_string());
            true
        }
        MissingPathKind::CustomIcon { app_name } => {
            if validate_custom_icon_path(trimmed).is_none() {
                return false;
            }
            cfg.set_app_custom_icon(app_name, trimmed)
        }
    }
}

/// 收集配置中所有非空自选图标的展开后路径（供导入/恢复前失效旧 GPU 图标缓存）。
pub fn custom_icon_expanded_paths(cfg: &AppConfig) -> Vec<String> {
    cfg.overrides
        .values()
        .filter_map(|e| e.custom_icon.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(config::expand_env_vars)
        .collect()
}
