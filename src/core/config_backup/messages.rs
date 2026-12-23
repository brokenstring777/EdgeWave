//! 配置备份与失效路径重定位的中英双语长文案格式化（保持 `src/core/i18n.rs` 精简低于 500 行）。

use super::{BackupImportPreview, BackupParseError, MissingPathItem, MissingPathKind};
use crate::core::i18n::UiLang;
use std::fmt::Write;

const MAX_LISTED_MISSING_PATHS: usize = 12;
const MAX_LISTED_UNKNOWN_KEYS: usize = 8;
/// 导入前预览中直接展开的失效路径条数（超出部分折叠计数）。
const MAX_LISTED_PREVIEW_MISSING_PATHS: usize = 5;

/// 失效路径条目的类型标签与名称（中英双语共用）。
fn missing_path_label(zh: bool, kind: &MissingPathKind) -> (&'static str, &str) {
    match kind {
        MissingPathKind::CustomApp { name, .. } => {
            (if zh { "应用" } else { "App" }, name.as_str())
        }
        MissingPathKind::DirectoryFolder { name, .. } => {
            (if zh { "文件夹" } else { "Folder" }, name.as_str())
        }
        MissingPathKind::CustomIcon { app_name } => {
            (if zh { "图标" } else { "Icon" }, app_name.as_str())
        }
    }
}

/// 生成默认导出文件名：`EdgeWave-backup-YYYYMMDD.toml`。
pub fn default_export_filename(year: u16, month: u16, day: u16) -> String {
    format!("EdgeWave-backup-{year:04}{month:02}{day:02}.toml")
}

pub fn backup_dialog_title(lang: UiLang) -> &'static str {
    match lang {
        UiLang::ZhCn => "EdgeWave - 配置备份与迁移",
        UiLang::EnUs => "EdgeWave - Config Backup & Migration",
    }
}

pub fn export_dialog_title(lang: UiLang) -> &'static str {
    match lang {
        UiLang::ZhCn => "导出 EdgeWave 配置备份",
        UiLang::EnUs => "Export EdgeWave Config Backup",
    }
}

pub fn import_dialog_title(lang: UiLang) -> &'static str {
    match lang {
        UiLang::ZhCn => "选择要导入的 EdgeWave 配置备份",
        UiLang::EnUs => "Select an EdgeWave Config Backup to Import",
    }
}

pub fn export_filter_label(lang: UiLang) -> &'static str {
    match lang {
        UiLang::ZhCn => "EdgeWave 配置备份 (*.toml)",
        UiLang::EnUs => "EdgeWave Config Backup (*.toml)",
    }
}

pub fn import_filter_label(lang: UiLang) -> &'static str {
    match lang {
        UiLang::ZhCn => "TOML 备份文件 (*.toml)",
        UiLang::EnUs => "TOML Backup Files (*.toml)",
    }
}

pub fn relocate_app_filter_label(lang: UiLang) -> &'static str {
    match lang {
        UiLang::ZhCn => "快捷方式与程序 (*.lnk;*.exe;*.url)",
        UiLang::EnUs => "Shortcuts & Programs (*.lnk;*.exe;*.url)",
    }
}

pub fn relocate_all_files_filter_label(lang: UiLang) -> &'static str {
    match lang {
        UiLang::ZhCn => "所有文件 (*.*)",
        UiLang::EnUs => "All Files (*.*)",
    }
}

pub fn relocate_icon_filter_label(lang: UiLang) -> &'static str {
    match lang {
        UiLang::ZhCn => "图标文件 (*.png;*.ico;*.exe)",
        UiLang::EnUs => "Icon Files (*.png;*.ico;*.exe)",
    }
}

pub fn relocate_app_dialog_title(lang: UiLang, name: &str) -> String {
    match lang {
        UiLang::ZhCn => format!("重定位应用：{name}"),
        UiLang::EnUs => format!("Relocate app: {name}"),
    }
}

pub fn relocate_folder_dialog_title(lang: UiLang, name: &str) -> String {
    match lang {
        UiLang::ZhCn => format!("重定位文件夹：{name}"),
        UiLang::EnUs => format!("Relocate folder: {name}"),
    }
}

pub fn relocate_icon_dialog_title(lang: UiLang, app_name: &str) -> String {
    match lang {
        UiLang::ZhCn => format!("重定位自选图标：{app_name}"),
        UiLang::EnUs => format!("Relocate custom icon: {app_name}"),
    }
}

pub fn format_export_success(lang: UiLang, file_name: &str) -> String {
    match lang {
        UiLang::ZhCn => format!(
            "已导出配置备份：{file_name}\n\n注：备份默认不包含个人最近启动历史。"
        ),
        UiLang::EnUs => format!(
            "Config backup exported: {file_name}\n\nNote: Recent launch history is excluded by default."
        ),
    }
}

pub fn format_export_failed(lang: UiLang, err: &str) -> String {
    match lang {
        UiLang::ZhCn => format!("导出配置备份失败：\n\n{err}"),
        UiLang::EnUs => format!("Failed to export config backup:\n\n{err}"),
    }
}

pub fn format_read_backup_failed(lang: UiLang, err: &str) -> String {
    match lang {
        UiLang::ZhCn => format!("无法读取所选备份文件（未修改当前配置）：\n\n{err}"),
        UiLang::EnUs => format!(
            "Could not read the selected backup file (current config unchanged):\n\n{err}"
        ),
    }
}

pub fn format_parse_error(lang: UiLang, err: &BackupParseError) -> String {
    let zh = lang == UiLang::ZhCn;
    match err {
        BackupParseError::InvalidToml(e) if zh => format!("备份文件不是有效的 TOML 格式，已取消导入：\n{e}"),
        BackupParseError::InvalidToml(e) => format!("Backup file is not valid TOML. Import canceled:\n{e}"),
        BackupParseError::NotTable if zh => "备份文件顶层结构无效，已取消导入。".to_string(),
        BackupParseError::NotTable => "Backup file has an invalid top-level structure. Import canceled.".to_string(),
        BackupParseError::MissingFormatVersion if zh => {
            "缺少 backup_format_version 字段（这不是 EdgeWave 版本化备份文件），已拒绝导入。".to_string()
        }
        BackupParseError::MissingFormatVersion => {
            "Missing backup_format_version (this is not a versioned EdgeWave backup). Import rejected.".to_string()
        }
        BackupParseError::InvalidFormatVersionType if zh => {
            "backup_format_version 必须是正整数，已拒绝导入。".to_string()
        }
        BackupParseError::InvalidFormatVersionType => {
            "backup_format_version must be a positive integer. Import rejected.".to_string()
        }
        BackupParseError::UnsupportedFormatVersion { found, max } if zh => {
            format!("不支持的备份格式版本 {found}（当前支持 1..={max}），已拒绝导入。")
        }
        BackupParseError::UnsupportedFormatVersion { found, max } => {
            format!("Unsupported backup format version {found} (supported: 1..={max}). Import rejected.")
        }
        BackupParseError::MissingConfigSection if zh => {
            "备份文件缺少 [config] 配置段，已拒绝导入。".to_string()
        }
        BackupParseError::MissingConfigSection => {
            "Backup file is missing the [config] section. Import rejected.".to_string()
        }
        BackupParseError::InvalidConfigVersionType if zh => {
            "config.config_version 必须是非负整数，已拒绝导入。".to_string()
        }
        BackupParseError::InvalidConfigVersionType => {
            "config.config_version must be a non-negative integer. Import rejected.".to_string()
        }
        BackupParseError::UnsupportedConfigVersion { found, max } if zh => {
            format!("配置结构版本 {found} 高于当前应用支持上限 ({max})，请升级 EdgeWave 后再导入。")
        }
        BackupParseError::UnsupportedConfigVersion { found, max } => {
            format!("Config schema version {found} is newer than supported ({max}). Update EdgeWave before importing.")
        }
        BackupParseError::InvalidConfig(e) if zh => format!("备份中的配置内容无效，已拒绝导入：\n{e}"),
        BackupParseError::InvalidConfig(e) => format!("Invalid config content in backup. Import rejected:\n{e}"),
    }
}

pub fn format_import_preview(lang: UiLang, p: &BackupImportPreview) -> String {
    let zh = lang == UiLang::ZhCn;
    let app_ver = if p.exported_app_version.is_empty() { "-" } else { p.exported_app_version.as_str() };
    let mut out = String::with_capacity(512);
    let _ = writeln!(
        out,
        "{}",
        if zh {
            format!("即将导入配置备份（格式 v{}，导出版本 {app_ver}）：", p.backup_format_version)
        } else {
            format!("Ready to import config backup (format v{}, app {app_ver}):", p.backup_format_version)
        }
    );
    let _ = writeln!(out);
    let counts = if zh {
        [
            ("常用收藏：", p.favorites), ("自定义应用：", p.custom_apps),
            ("真实文件夹：", p.directory_folders), ("虚拟分组：", p.app_groups),
            ("别名条目：", p.alias_entries), ("自选图标：", p.custom_icons),
            ("隐藏应用：", p.hidden_apps), ("静默名单：", p.fullscreen_blacklist),
        ]
    } else {
        [
            ("Favorites: ", p.favorites), ("Custom apps: ", p.custom_apps),
            ("Folders: ", p.directory_folders), ("App groups: ", p.app_groups),
            ("Alias entries: ", p.alias_entries), ("Custom icons: ", p.custom_icons),
            ("Hidden apps: ", p.hidden_apps), ("Quiet list: ", p.fullscreen_blacklist),
        ]
    };
    for (label, diff) in counts {
        let _ = writeln!(out, "- {label}{} -> {}", diff.old, diff.new);
    }
    let has_changes = p.side_change.is_some()
        || p.glass_density_change.is_some()
        || p.theme_change.is_some()
        || p.trigger_zone_change.is_some()
        || p.auto_power_saver_change.is_some();
    if has_changes {
        let _ = writeln!(out);
        let _ = writeln!(out, "{}", if zh { "关键设置变化：" } else { "Key setting changes:" });
        for (zh_lbl, en_lbl, val) in [
            ("屏幕侧边：", "Edge side: ", &p.side_change),
            ("玻璃档位：", "Glass density: ", &p.glass_density_change),
            ("主题模式：", "Theme: ", &p.theme_change),
            ("触发区范围：", "Trigger zone: ", &p.trigger_zone_change),
        ] {
            if let Some((a, b)) = val {
                let _ = writeln!(out, "- {}{a} -> {b}", if zh { zh_lbl } else { en_lbl });
            }
        }
        if let Some((a, b)) = p.auto_power_saver_change {
            let lbl = if zh { "自动省电：" } else { "Auto power saver: " };
            let _ = writeln!(out, "- {lbl}{a} -> {b}");
        }
    }
    if !p.unknown_config_keys.is_empty() {
        let _ = writeln!(out);
        let shown: Vec<&str> = p.unknown_config_keys.iter().take(MAX_LISTED_UNKNOWN_KEYS).map(String::as_str).collect();
        let count = p.unknown_config_keys.len();
        let joined = shown.join(", ");
        let _ = writeln!(
            out,
            "{}",
            if zh {
                format!("提示：检测到 {count} 个未知键（将忽略）：{joined}")
            } else {
                format!("Note: {count} unknown key(s) will be ignored: {joined}")
            }
        );
    }
    if !p.missing_paths.is_empty() {
        let _ = writeln!(out);
        let count = p.missing_paths.len();
        let _ = writeln!(
            out,
            "{}",
            if zh {
                format!("注意：检测到 {count} 个在本机不存在的路径，导入后不会删除任何条目。")
            } else {
                format!("Note: {count} path(s) were not found on this PC. No entries will be deleted.")
            }
        );
        for item in p.missing_paths.iter().take(MAX_LISTED_PREVIEW_MISSING_PATHS) {
            let (tag, name) = missing_path_label(zh, &item.kind);
            let _ = writeln!(out, "- [{tag}] {name}: {}", item.raw_path);
        }
        if count > MAX_LISTED_PREVIEW_MISSING_PATHS {
            let extra = count - MAX_LISTED_PREVIEW_MISSING_PATHS;
            let _ = writeln!(
                out,
                "{}",
                if zh { format!("... 另有 {extra} 项未展开") } else { format!("... and {extra} more") }
            );
        }
    }
    let _ = writeln!(out);
    let _ = write!(
        out,
        "{}",
        if zh {
            "导入前会自动留底当前配置。是否继续导入？"
        } else {
            "A pre-import backup will be saved first. Continue?"
        }
    );
    out
}

pub fn format_import_failed(lang: UiLang, err: &str) -> String {
    match lang {
        UiLang::ZhCn => format!("导入配置失败：\n\n{err}"),
        UiLang::EnUs => format!("Config import failed:\n\n{err}"),
    }
}

pub fn format_import_success_no_missing(lang: UiLang) -> String {
    match lang {
        UiLang::ZhCn => {
            "配置备份已导入并立即生效，所有路径均有效。\n\n如需撤销，可随时使用「恢复导入前备份」。"
                .to_string()
        }
        UiLang::EnUs => {
            "Config backup imported and applied. All paths are valid.\n\nUse \"Restore Pre-Import Backup\" anytime to revert."
                .to_string()
        }
    }
}

pub fn format_missing_paths_report(
    lang: UiLang,
    items: &[MissingPathItem],
    after_import: bool,
) -> String {
    let zh = lang == UiLang::ZhCn;
    let count = items.len();
    let mut out = String::with_capacity(512);
    let header = match (zh, after_import) {
        (true, true) => format!("配置已导入，但检测到 {count} 个在本机找不到的路径（未删除任何条目）："),
        (true, false) => format!("检测到 {count} 个在本机找不到的路径（未删除任何条目）："),
        (false, true) => format!("Config imported, but {count} missing path(s) were found (no entries were deleted):"),
        (false, false) => format!("Found {count} missing path(s) on this PC (no entries were deleted):"),
    };
    let _ = writeln!(out, "{header}\n");
    for item in items.iter().take(MAX_LISTED_MISSING_PATHS) {
        let (tag, name) = missing_path_label(zh, &item.kind);
        let _ = writeln!(out, "- [{tag}] {name}: {}", item.raw_path);
    }
    if count > MAX_LISTED_MISSING_PATHS {
        let extra = count - MAX_LISTED_MISSING_PATHS;
        let _ = writeln!(
            out,
            "{}",
            if zh { format!("... 另有 {extra} 项未展开") } else { format!("... and {extra} more") }
        );
    }
    let _ = write!(
        out,
        "\n{}",
        if zh {
            "是否立即逐项重定位这些失效路径？"
        } else {
            "Relocate these missing paths one by one now?"
        }
    );
    out
}

pub fn format_all_paths_valid(lang: UiLang) -> String {
    match lang {
        UiLang::ZhCn => "检查完成：当前所有自定义应用、真实文件夹与自选图标路径均有效。".to_string(),
        UiLang::EnUs => "All custom app, folder, and custom icon paths are valid.".to_string(),
    }
}

pub fn format_restore_confirm(lang: UiLang, backup_name: &str) -> String {
    match lang {
        UiLang::ZhCn => {
            format!("确定要恢复最近一次导入前的留底配置吗？\n\n备份文件：{backup_name}\n\n当前 config.toml 将被该备份替换并立即生效。")
        }
        UiLang::EnUs => {
            format!("Restore the latest pre-import backup?\n\nBackup file: {backup_name}\n\nYour current config.toml will be replaced and reloaded immediately.")
        }
    }
}

pub fn format_restore_missing(lang: UiLang) -> String {
    match lang {
        UiLang::ZhCn => "未找到可用的导入前留底备份。".to_string(),
        UiLang::EnUs => "No pre-import backup was found.".to_string(),
    }
}

pub fn format_restore_failed(lang: UiLang, err: &str) -> String {
    match lang {
        UiLang::ZhCn => format!("恢复导入前备份失败：\n\n{err}"),
        UiLang::EnUs => format!("Failed to restore pre-import backup:\n\n{err}"),
    }
}

pub fn format_restore_success(lang: UiLang) -> String {
    match lang {
        UiLang::ZhCn => "已恢复导入前备份并重新应用配置。".to_string(),
        UiLang::EnUs => "Pre-import backup restored and applied.".to_string(),
    }
}

pub fn format_relocate_result(lang: UiLang, fixed: usize, kept_missing: usize) -> String {
    match lang {
        UiLang::ZhCn => {
            format!("失效路径处理完成：已修复 {fixed} 项，保留未修复 {kept_missing} 项。")
        }
        UiLang::EnUs => {
            format!("Relocation finished: {fixed} fixed, {kept_missing} kept as-is.")
        }
    }
}

pub fn format_relocate_save_failed(lang: UiLang, err: &str) -> String {
    match lang {
        UiLang::ZhCn => format!("保存重定位后的配置失败（未改变内存状态）：\n\n{err}"),
        UiLang::EnUs => format!("Failed to save relocated config (in-memory state unchanged):\n\n{err}"),
    }
}
