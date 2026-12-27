use crate::core::model::{FolderItem, FolderKind, FolderSort, FolderSpec, LauncherSnapshot};
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

#[cfg(windows)]
use std::os::windows::fs::MetadataExt;

const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;

/// 弹出文件夹滚动浏览默认读取上限（历史默认 `max_items = 15` 自动放宽至此值，避免硬截断）。
pub const POPOVER_SCROLL_READ_CAP: usize = 80;
/// 弹出文件夹硬上限，防止超大容量目录一次性提取海量图标导致卡顿。
pub const POPOVER_HARD_READ_CAP: usize = 200;

/// 计算弹出文件夹实际读取上限：历史默认值 `0` / `15` 自动放宽为 `POPOVER_SCROLL_READ_CAP`，
/// 显式自定义值保留并夹紧在 `1..=POPOVER_HARD_READ_CAP`。
pub fn effective_popover_max_items(configured: usize) -> usize {
    if configured == 0 || configured == 15 {
        POPOVER_SCROLL_READ_CAP
    } else {
        configured.clamp(1, POPOVER_HARD_READ_CAP)
    }
}

/// 读取真实目录内容：过滤 `desktop.ini`、隐藏/系统文件，按修改时间倒序返回前 `max_items` 项。
#[allow(dead_code)]
pub fn read_directory_items(dir: &Path, max_items: usize) -> Vec<FolderItem> {
    read_directory_items_sorted(dir, max_items, FolderSort::Modified)
}

/// 真实目录读取失败原因分类（用于弹出层与“空目录”区分错误态）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderReadError {
    NotFound,
    PermissionDenied,
    IoError,
}

/// 读取真实目录内容并按指定排序方式返回前 `max_items` 项。
pub fn read_directory_items_sorted(
    dir: &Path,
    max_items: usize,
    sort_by: FolderSort,
) -> Vec<FolderItem> {
    read_directory_items_sorted_result(dir, max_items, sort_by).unwrap_or_default()
}

/// 读取真实目录内容并区分目录不存在、无权限与其他 I/O 错误。
pub fn read_directory_items_sorted_result(
    dir: &Path,
    max_items: usize,
    sort_by: FolderSort,
) -> Result<Vec<FolderItem>, FolderReadError> {
    let read_dir = fs::read_dir(dir).map_err(|err| match err.kind() {
        std::io::ErrorKind::NotFound => FolderReadError::NotFound,
        std::io::ErrorKind::PermissionDenied => FolderReadError::PermissionDenied,
        _ => FolderReadError::IoError,
    })?;

    let mut items = Vec::new();
    for entry in read_dir.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if should_skip_name(&name) {
            continue;
        }

        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if is_hidden_or_system(&meta) {
            continue;
        }

        let modified_ts = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        let is_dir = meta.is_dir();
        items.push(FolderItem {
            name,
            path: entry.path().to_string_lossy().into_owned(),
            is_dir,
            file_size: if is_dir { 0 } else { meta.len() },
            modified_ts,
            icon_path: None,
        });
    }

    match sort_by {
        FolderSort::Modified => {
            items.sort_by(|a, b| {
                b.modified_ts
                    .cmp(&a.modified_ts)
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
        }
        FolderSort::Name => {
            items.sort_by(|a, b| {
                b.is_dir
                    .cmp(&a.is_dir)
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
        }
    }
    items.truncate(max_items.max(1));
    Ok(items)
}

/// 将 `app_group` 虚拟文件夹解析为已扫描应用列表，支持精确名或忽略大小写匹配。
pub fn resolve_app_group_items(spec: &FolderSpec, snapshot: &LauncherSnapshot) -> Vec<FolderItem> {
    if spec.kind != FolderKind::AppGroup {
        return Vec::new();
    }

    let mut out = Vec::new();
    for want in &spec.app_names {
        let needle = want.trim();
        if needle.is_empty() {
            continue;
        }
        let found = snapshot
            .groups
            .values()
            .flat_map(|v| v.iter())
            .find(|app| app.name.eq_ignore_ascii_case(needle));
        if let Some(app) = found {
            if !out
                .iter()
                .any(|item: &FolderItem| item.path == app.target && item.name.eq_ignore_ascii_case(&app.name))
            {
                out.push(FolderItem {
                    name: app.name.clone(),
                    path: app.target.clone(),
                    is_dir: false,
                    file_size: 0,
                    modified_ts: 0,
                    icon_path: app.icon_path.clone(),
                });
            }
        }
    }
    out.truncate(effective_popover_max_items(spec.max_items));
    out
}

fn should_skip_name(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.starts_with('.') {
        return true;
    }
    trimmed.eq_ignore_ascii_case("desktop.ini")
        || trimmed.eq_ignore_ascii_case("thumbs.db")
        || trimmed.starts_with("~$")
}

#[cfg(windows)]
fn is_hidden_or_system(meta: &fs::Metadata) -> bool {
    let attrs = meta.file_attributes();
    (attrs & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM)) != 0
}

#[cfg(not(windows))]
fn is_hidden_or_system(_meta: &fs::Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{AppEntry, AppKind};
    use std::collections::BTreeMap;

    #[test]
    fn skips_desktop_ini_and_temp_files() {
        assert!(should_skip_name("desktop.ini"));
        assert!(should_skip_name("DESKTOP.INI"));
        assert!(should_skip_name("Thumbs.db"));
        assert!(should_skip_name("~$report.docx"));
        assert!(should_skip_name(".DS_Store"));
        assert!(!should_skip_name("病历模板.docx"));
    }

    #[test]
    fn reads_temp_dir_filters_and_respects_limit() {
        let dir = std::env::temp_dir().join("edgewave_folder_reader_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("desktop.ini"), "[.ShellClassInfo]").unwrap();
        fs::write(dir.join("a.txt"), "1").unwrap();
        fs::write(dir.join("b.txt"), "2").unwrap();
        fs::write(dir.join("c.txt"), "3").unwrap();

        let items = read_directory_items(&dir, 2);
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|i| !i.name.eq_ignore_ascii_case("desktop.ini")));
    }

    #[test]
    fn resolves_virtual_app_group_in_config_order() {
        let mut groups = BTreeMap::new();
        groups.insert(
            "W".to_string(),
            vec![AppEntry {
                id: "1".to_string(),
                name: "微信".to_string(),
                kind: AppKind::Shortcut,
                target: r"C:\WeChat.lnk".to_string(),
                letter: "W".to_string(),
                pinyin_full: "weixin".to_string(),
                pinyin_initials: "wx".to_string(),
                aliases: Vec::new(),
                icon_path: Some("wx.png".to_string()),
                is_favorite: false,
                is_custom: false,
            }],
        );
        let snap = LauncherSnapshot {
            groups,
            ..Default::default()
        };
        let spec = FolderSpec {
            id: "grp1".to_string(),
            name: "常用沟通".to_string(),
            kind: FolderKind::AppGroup,
            path: None,
            app_names: vec!["微信".to_string(), "不存在的应用".to_string()],
            max_items: 10,
            sort_by: FolderSort::Modified,
        };
        let items = resolve_app_group_items(&spec, &snap);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "微信");
        assert_eq!(items[0].icon_path.as_deref(), Some("wx.png"));
    }

    #[test]
    fn sorts_directories_first_then_case_insensitive_name() {
        let dir = std::env::temp_dir().join("edgewave_folder_sort_name_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("zeta_dir")).unwrap();
        fs::create_dir_all(dir.join("Alpha_dir")).unwrap();
        fs::write(dir.join("b.txt"), "1").unwrap();
        fs::write(dir.join("A.txt"), "2").unwrap();
        fs::write(dir.join("c.txt"), "3").unwrap();

        let items = read_directory_items_sorted(&dir, 10, FolderSort::Name);
        let _ = fs::remove_dir_all(&dir);

        let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["Alpha_dir", "zeta_dir", "A.txt", "b.txt", "c.txt"]);
        assert_eq!(items[0].file_size, 0);
        assert_eq!(items[1].file_size, 0);
        assert_eq!(items[2].file_size, 1);
        assert_eq!(items[3].file_size, 1);
    }

    #[test]
    fn effective_popover_max_items_lifts_legacy_default_and_clamps_custom() {
        assert_eq!(effective_popover_max_items(0), POPOVER_SCROLL_READ_CAP);
        assert_eq!(effective_popover_max_items(15), POPOVER_SCROLL_READ_CAP);
        assert_eq!(effective_popover_max_items(25), 25);
        assert_eq!(effective_popover_max_items(500), POPOVER_HARD_READ_CAP);
    }

    #[test]
    fn read_directory_items_sorted_result_reports_not_found() {
        let missing = std::env::temp_dir().join("edgewave_definitely_missing_dir_j3_15");
        let _ = fs::remove_dir_all(&missing);
        assert!(matches!(
            read_directory_items_sorted_result(&missing, 10, FolderSort::Name),
            Err(FolderReadError::NotFound)
        ));
        assert!(read_directory_items_sorted(&missing, 10, FolderSort::Name).is_empty());
    }
}
