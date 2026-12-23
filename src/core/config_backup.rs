//! 版本化配置备份与恢复、差异预览及失效路径检查与重定位（纯逻辑，零 `unsafe`、零 `windows::`）。

mod messages;
#[cfg(test)]
mod tests;
mod txn;

pub use self::messages::{
    backup_dialog_title, default_export_filename, export_dialog_title, export_filter_label,
    format_all_paths_valid, format_export_failed, format_export_success, format_import_failed,
    format_import_preview, format_import_success_no_missing, format_missing_paths_report,
    format_parse_error, format_read_backup_failed, format_relocate_result,
    format_relocate_save_failed, format_restore_confirm, format_restore_failed,
    format_restore_missing, format_restore_success, import_dialog_title, import_filter_label,
    relocate_all_files_filter_label, relocate_app_dialog_title, relocate_app_filter_label,
    relocate_folder_dialog_title, relocate_icon_dialog_title, relocate_icon_filter_label,
};
#[cfg(test)]
pub(crate) use self::txn::import_config_transactional_with;
pub use self::txn::{
    import_config_transactional, latest_pre_import_backup, pre_import_backup_dir,
    restore_from_pre_import_backup, write_backup_file_atomic,
};

use crate::core::config::{
    self, custom_app_display_name, expand_env_vars, find_unknown_config_keys,
    validate_custom_icon_path, AppConfig, CURRENT_CONFIG_VERSION,
};
use crate::core::layout::PanelSide;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// 当前备份文件格式版本号。
pub const CURRENT_BACKUP_FORMAT_VERSION: u32 = 1;

const ENVELOPE_KNOWN_KEYS: &[&str] = &[
    "backup_format_version",
    "exported_app_version",
    "exported_at_unix",
    "config",
];

/// 版本化配置备份信封（严格不包含 `RecentLaunches` 启动历史）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigBackupEnvelope {
    pub backup_format_version: u32,
    #[serde(default)]
    pub exported_app_version: String,
    #[serde(default)]
    pub exported_at_unix: u64,
    pub config: AppConfig,
}

/// 备份文件解析错误（供双语对话框格式化与日志记录共用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupParseError {
    InvalidToml(String),
    NotTable,
    MissingFormatVersion,
    InvalidFormatVersionType,
    UnsupportedFormatVersion { found: u64, max: u32 },
    MissingConfigSection,
    InvalidConfigVersionType,
    UnsupportedConfigVersion { found: u64, max: u32 },
    InvalidConfig(String),
}

/// 失效路径条目类型。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MissingPathKind {
    CustomApp { index: usize, name: String },
    DirectoryFolder { index: usize, name: String },
    CustomIcon { app_name: String },
}

/// 单条失效路径检查结果（绝不删除或改写原配置）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingPathItem {
    pub kind: MissingPathKind,
    pub raw_path: String,
    pub expanded_path: String,
}

/// 数值项变化摘要（`old -> new`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CountDiff {
    pub old: usize,
    pub new: usize,
}

/// 导入前差异预览摘要。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupImportPreview {
    pub backup_format_version: u32,
    pub exported_app_version: String,
    pub exported_at_unix: u64,
    pub favorites: CountDiff,
    pub custom_apps: CountDiff,
    pub directory_folders: CountDiff,
    pub app_groups: CountDiff,
    pub alias_entries: CountDiff,
    pub custom_icons: CountDiff,
    pub hidden_apps: CountDiff,
    pub fullscreen_blacklist: CountDiff,
    pub side_change: Option<(String, String)>,
    pub glass_density_change: Option<(String, String)>,
    pub theme_change: Option<(String, String)>,
    pub trigger_zone_change: Option<(String, String)>,
    pub auto_power_saver_change: Option<(bool, bool)>,
    pub unknown_config_keys: Vec<String>,
    pub missing_paths: Vec<MissingPathItem>,
}

/// 判断路径是否为 UWP `shell:AppsFolder\...` 协议路径（大小写无关）。
pub fn is_uwp_shell_path(path: &str) -> bool {
    path.trim()
        .to_ascii_lowercase()
        .starts_with("shell:appsfolder\\")
}

/// 序列化配置为版本化备份 TOML（不含最近启动历史）。
pub fn serialize_backup(
    cfg: &AppConfig,
    app_version: &str,
    exported_at_unix: u64,
) -> Result<String, String> {
    if cfg.config_version > CURRENT_CONFIG_VERSION {
        return Err(format!(
            "当前配置版本 ({}) 高于支持上限 ({CURRENT_CONFIG_VERSION})，已取消导出",
            cfg.config_version
        ));
    }
    let envelope = ConfigBackupEnvelope {
        backup_format_version: CURRENT_BACKUP_FORMAT_VERSION,
        exported_app_version: app_version.trim().to_string(),
        exported_at_unix,
        config: cfg.clone(),
    };
    toml::to_string_pretty(&envelope).map_err(|e| format!("序列化备份文件失败: {e}"))
}

/// 严格校验并解析备份 TOML，返回信封与未知键提示列表（只含键名，不含值）。
pub fn parse_backup_detailed(
    raw: &str,
) -> Result<(ConfigBackupEnvelope, Vec<String>), BackupParseError> {
    let value: toml::Value = raw
        .parse()
        .map_err(|e: toml::de::Error| BackupParseError::InvalidToml(e.to_string()))?;
    let root = value.as_table().ok_or(BackupParseError::NotTable)?;

    let version_val = root
        .get("backup_format_version")
        .ok_or(BackupParseError::MissingFormatVersion)?;
    let raw_version = version_val
        .as_integer()
        .ok_or(BackupParseError::InvalidFormatVersionType)?;
    if raw_version < 0 {
        return Err(BackupParseError::InvalidFormatVersionType);
    }
    let version = raw_version as u64;
    if version == 0 || version > u64::from(CURRENT_BACKUP_FORMAT_VERSION) {
        return Err(BackupParseError::UnsupportedFormatVersion {
            found: version,
            max: CURRENT_BACKUP_FORMAT_VERSION,
        });
    }

    let config_table = root
        .get("config")
        .and_then(toml::Value::as_table)
        .ok_or(BackupParseError::MissingConfigSection)?;
    if let Some(cfg_ver_val) = config_table.get("config_version") {
        let raw_cfg_ver = cfg_ver_val
            .as_integer()
            .ok_or(BackupParseError::InvalidConfigVersionType)?;
        if raw_cfg_ver < 0 {
            return Err(BackupParseError::InvalidConfigVersionType);
        }
        let cfg_ver = raw_cfg_ver as u64;
        if cfg_ver > u64::from(CURRENT_CONFIG_VERSION) {
            return Err(BackupParseError::UnsupportedConfigVersion {
                found: cfg_ver,
                max: CURRENT_CONFIG_VERSION,
            });
        }
    }

    let mut unknown_keys = Vec::new();
    for key in root.keys() {
        if !ENVELOPE_KNOWN_KEYS.contains(&key.as_str()) {
            unknown_keys.push(key.clone());
        }
    }
    if let Ok(cfg_toml) = toml::to_string(config_table) {
        if let Some(cfg_unknown) = find_unknown_config_keys(&cfg_toml) {
            for key in cfg_unknown {
                unknown_keys.push(format!("config.{key}"));
            }
        }
    }

    let envelope: ConfigBackupEnvelope = toml::from_str(raw)
        .map_err(|e| BackupParseError::InvalidConfig(e.to_string()))?;
    if envelope.config.config_version > CURRENT_CONFIG_VERSION {
        return Err(BackupParseError::UnsupportedConfigVersion {
            found: u64::from(envelope.config.config_version),
            max: CURRENT_CONFIG_VERSION,
        });
    }
    Ok((envelope, unknown_keys))
}

/// 解析版本化备份 TOML（失败返回中文可读错误）。
#[cfg(test)]
pub fn parse_backup(raw: &str) -> Result<ConfigBackupEnvelope, String> {
    parse_backup_with_warnings(raw).map(|(env, _)| env)
}

/// 解析版本化备份 TOML 并同时返回未知键列表（只含键名）。
#[cfg(test)]
pub fn parse_backup_with_warnings(
    raw: &str,
) -> Result<(ConfigBackupEnvelope, Vec<String>), String> {
    parse_backup_detailed(raw).map_err(|err| format_parse_error(crate::core::i18n::UiLang::ZhCn, &err))
}

/// 扫描配置中的失效路径（使用真实文件系统检查，不修改或删除任何条目）。
pub fn find_missing_paths(cfg: &AppConfig) -> Vec<MissingPathItem> {
    find_missing_paths_with(cfg, |p| p.is_file(), |p| p.is_dir())
}

/// 扫描配置中的失效路径（可注入存在性判断回调，便于离线单测）。
pub fn find_missing_paths_with(
    cfg: &AppConfig,
    file_exists: impl Fn(&Path) -> bool,
    dir_exists: impl Fn(&Path) -> bool,
) -> Vec<MissingPathItem> {
    let mut missing = Vec::new();

    for (index, entry) in cfg.custom_apps.iter().enumerate() {
        let raw = entry.path.trim();
        let expanded = expand_env_vars(raw);
        if is_uwp_shell_path(raw) || is_uwp_shell_path(&expanded) {
            continue;
        }
        if !file_exists(Path::new(&expanded)) {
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
        let expanded = expand_env_vars(raw);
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
        if !file_exists(Path::new(&expanded)) {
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

fn normalize_theme_label(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "light" => "light",
        "dark" => "dark",
        _ => "auto",
    }
}

fn count_directory_and_group_folders(cfg: &AppConfig) -> (usize, usize) {
    let mut dirs = 0usize;
    let mut groups = 0usize;
    for folder in &cfg.folders {
        if folder.kind.eq_ignore_ascii_case("app_group") {
            groups += 1;
        } else {
            dirs += 1;
        }
    }
    (dirs, groups)
}

fn format_range_label(range: [f32; 2]) -> String {
    format!("{:.0}%-{:.0}%", range[0] * 100.0, range[1] * 100.0)
}

impl BackupImportPreview {
    /// 构建导入差异预览（`missing_paths` 由调用方按真实或模拟文件系统预先计算）。
    pub fn build(
        current: &AppConfig,
        envelope: &ConfigBackupEnvelope,
        unknown_config_keys: Vec<String>,
        missing_paths: Vec<MissingPathItem>,
    ) -> Self {
        let incoming = &envelope.config;
        let (cur_dirs, cur_groups) = count_directory_and_group_folders(current);
        let (new_dirs, new_groups) = count_directory_and_group_folders(incoming);

        let cur_aliases = current
            .overrides
            .values()
            .filter(|e| !e.aliases.is_empty())
            .count();
        let new_aliases = incoming
            .overrides
            .values()
            .filter(|e| !e.aliases.is_empty())
            .count();

        let cur_icons = current
            .overrides
            .values()
            .filter(|e| e.custom_icon.as_deref().is_some_and(|s| !s.trim().is_empty()))
            .count();
        let new_icons = incoming
            .overrides
            .values()
            .filter(|e| e.custom_icon.as_deref().is_some_and(|s| !s.trim().is_empty()))
            .count();

        let cur_side = PanelSide::from_config(&current.edge.side).as_config_str();
        let new_side = PanelSide::from_config(&incoming.edge.side).as_config_str();
        let side_change = (cur_side != new_side).then(|| (cur_side.to_string(), new_side.to_string()));

        let cur_density = current.resolved_glass_density().as_config_str();
        let new_density = incoming.resolved_glass_density().as_config_str();
        let glass_density_change = (cur_density != new_density)
            .then(|| (cur_density.to_string(), new_density.to_string()));

        let cur_theme = normalize_theme_label(&current.appearance.theme);
        let new_theme = normalize_theme_label(&incoming.appearance.theme);
        let theme_change =
            (cur_theme != new_theme).then(|| (cur_theme.to_string(), new_theme.to_string()));

        let r_cur = current.edge.vertical_range;
        let r_new = incoming.edge.vertical_range;
        let trigger_zone_change = ((r_cur[0] - r_new[0]).abs() > 1e-4
            || (r_cur[1] - r_new[1]).abs() > 1e-4)
            .then(|| (format_range_label(r_cur), format_range_label(r_new)));

        let auto_power_saver_change =
            (current.appearance.auto_power_saver != incoming.appearance.auto_power_saver)
                .then_some((
                    current.appearance.auto_power_saver,
                    incoming.appearance.auto_power_saver,
                ));

        Self {
            backup_format_version: envelope.backup_format_version,
            exported_app_version: envelope.exported_app_version.clone(),
            exported_at_unix: envelope.exported_at_unix,
            favorites: CountDiff {
                old: current.favorites.apps.len(),
                new: incoming.favorites.apps.len(),
            },
            custom_apps: CountDiff {
                old: current.custom_apps.len(),
                new: incoming.custom_apps.len(),
            },
            directory_folders: CountDiff {
                old: cur_dirs,
                new: new_dirs,
            },
            app_groups: CountDiff {
                old: cur_groups,
                new: new_groups,
            },
            alias_entries: CountDiff {
                old: cur_aliases,
                new: new_aliases,
            },
            custom_icons: CountDiff {
                old: cur_icons,
                new: new_icons,
            },
            hidden_apps: CountDiff {
                old: current.filters.hidden_apps.len(),
                new: incoming.filters.hidden_apps.len(),
            },
            fullscreen_blacklist: CountDiff {
                old: current.edge.fullscreen_blacklist.len(),
                new: incoming.edge.fullscreen_blacklist.len(),
            },
            side_change,
            glass_density_change,
            theme_change,
            trigger_zone_change,
            auto_power_saver_change,
            unknown_config_keys,
            missing_paths,
        }
    }
}
