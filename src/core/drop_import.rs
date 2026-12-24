use crate::core::config::{custom_app_display_name, expand_env_vars, AppConfig};
use crate::core::i18n::UiLang;
use std::collections::HashSet;
use std::path::Path;

/// 单次外部拖放批处理上限，防止误拖入整个磁盘目录时阻塞 UI 或膨胀配置。
pub const MAX_DROP_BATCH_ITEMS: usize = 64;

const STRIP_EXT_LOWER: &[&str] = &["lnk", "exe", "url", "bat", "cmd", "msc", "appref-ms"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedPath {
    pub path: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropTargetZone {
    DrawerList { pin_to_favorites: bool },
    AppGroup { group_id: String, group_name: String },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DropImportSummary {
    pub changed: bool,
    pub folders_added: usize,
    pub apps_added: usize,
    pub group_added: usize,
    pub pinned_existing: usize,
    pub skipped_duplicates: usize,
    pub target_group_name: Option<String>,
    pub single_item_name: Option<String>,
}

fn normalize_path_key(raw: &str) -> String {
    let replaced = raw.trim().replace('/', "\\");
    let stripped = replaced.trim_end_matches('\\');
    if stripped.is_empty() {
        replaced.to_lowercase()
    } else {
        stripped.to_lowercase()
    }
}

fn expanded_path_key(raw: &str) -> String {
    normalize_path_key(&expand_env_vars(raw))
}

fn clean_dir_storage_path(trimmed: &str) -> String {
    let stripped = trimmed.trim_end_matches(['\\', '/']);
    if stripped.is_empty() || (stripped.len() == 2 && stripped.ends_with(':')) {
        trimmed.to_string()
    } else {
        stripped.to_string()
    }
}

/// 由拖入的本地文件或目录路径推导简洁展示名称。
pub fn derive_drop_display_name(path: &str, is_dir: bool) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if is_dir {
        let cleaned = trimmed.trim_end_matches(['\\', '/']);
        return Path::new(cleaned)
            .file_name()
            .map(|s| s.to_string_lossy().trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| trimmed.to_string());
    }
    let p = Path::new(trimmed);
    let strip_ext = p.extension().is_some_and(|ext| {
        STRIP_EXT_LOWER.contains(&ext.to_string_lossy().to_ascii_lowercase().as_str())
    });
    if strip_ext {
        if let Some(stem) = p.file_stem().map(|s| s.to_string_lossy().trim().to_string()).filter(|s| !s.is_empty()) {
            return stem;
        }
    }
    p.file_name()
        .map(|s| s.to_string_lossy().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| trimmed.to_string())
}

fn find_existing_app_name(cfg: &AppConfig, existing_apps: &[(String, String)], item_key: &str) -> Option<String> {
    if let Some((name, _)) = existing_apps.iter().find(|(_, target)| expanded_path_key(target) == item_key) {
        return Some(name.clone());
    }
    cfg.custom_apps
        .iter()
        .find(|c| expanded_path_key(&c.path) == item_key)
        .map(custom_app_display_name)
}

/// 将外部拖放的路径列表按目标落点规则幂等写入配置，并返回变更摘要。
pub fn apply_drop_import(
    cfg: &mut AppConfig,
    items: &[DroppedPath],
    existing_apps: &[(String, String)],
    zone: &DropTargetZone,
) -> DropImportSummary {
    let mut summary = DropImportSummary {
        target_group_name: match zone {
            DropTargetZone::AppGroup { group_name, .. } => Some(group_name.clone()),
            DropTargetZone::DrawerList { .. } => None,
        },
        ..DropImportSummary::default()
    };
    let mut seen_batch = HashSet::new();
    let mut action_items = 0usize;
    let mut candidate_single: Option<String> = None;
    let mut note_added = |name: String| {
        action_items += 1;
        if action_items == 1 {
            candidate_single = Some(name);
        }
    };

    for item in items.iter().take(MAX_DROP_BATCH_ITEMS) {
        let trimmed = item.path.trim();
        if trimmed.is_empty() || !seen_batch.insert(normalize_path_key(trimmed)) {
            continue;
        }
        if item.is_dir {
            let dir_name = derive_drop_display_name(trimmed, true);
            if cfg.add_custom_folder(dir_name.clone(), clean_dir_storage_path(trimmed)) {
                summary.folders_added += 1;
                summary.changed = true;
                note_added(dir_name);
            } else {
                summary.skipped_duplicates += 1;
            }
            continue;
        }

        let item_key = expanded_path_key(trimmed);
        if let Some(existing_name) = find_existing_app_name(cfg, existing_apps, &item_key) {
            let unhid = cfg.unhide_app(&existing_name);
            match zone {
                DropTargetZone::AppGroup { group_id, .. } => {
                    if cfg.add_app_to_group_by_id(group_id, &existing_name) {
                        summary.group_added += 1;
                        summary.changed = true;
                        note_added(existing_name);
                    } else {
                        summary.skipped_duplicates += 1;
                        summary.changed |= unhid;
                    }
                }
                DropTargetZone::DrawerList { pin_to_favorites: true } => {
                    let already_fav = cfg.favorites.apps.iter().any(|f| f.trim().eq_ignore_ascii_case(existing_name.trim()));
                    if !already_fav {
                        cfg.favorites.apps.push(existing_name.clone());
                        summary.pinned_existing += 1;
                        summary.changed = true;
                        note_added(existing_name);
                    } else {
                        summary.skipped_duplicates += 1;
                        summary.changed |= unhid;
                    }
                }
                DropTargetZone::DrawerList { pin_to_favorites: false } => {
                    if unhid {
                        summary.apps_added += 1;
                        summary.changed = true;
                        note_added(existing_name);
                    } else {
                        summary.skipped_duplicates += 1;
                    }
                }
            }
        } else {
            let name = derive_drop_display_name(trimmed, false);
            let _ = cfg.unhide_app(&name);
            let pin = matches!(zone, DropTargetZone::DrawerList { pin_to_favorites: true });
            cfg.add_custom_app(name.clone(), trimmed.to_string(), pin);
            summary.apps_added += 1;
            summary.changed = true;
            note_added(name.clone());
            if let DropTargetZone::AppGroup { group_id, .. } = zone {
                if cfg.add_app_to_group_by_id(group_id, &name) {
                    summary.group_added += 1;
                }
            }
        }
    }

    summary.single_item_name = if action_items == 1 { candidate_single } else { None };
    summary
}

/// 根据拖放导入摘要生成简洁中英双语 Toast 文案。
pub fn format_drop_toast(summary: &DropImportSummary, lang: UiLang) -> Option<String> {
    let primary_added = summary.folders_added + summary.apps_added + summary.pinned_existing;
    if summary.changed {
        if let Some(ref g) = summary.target_group_name {
            if primary_added == 0 && summary.group_added > 0 {
                return Some(match (lang, summary.group_added, summary.single_item_name.as_deref()) {
                    (UiLang::ZhCn, 1, Some(name)) => format!("已加入分组「{g}」: {name}"),
                    (UiLang::EnUs, 1, Some(name)) => format!("Added to \"{g}\": {name}"),
                    (UiLang::ZhCn, n, _) => format!("已加入分组「{g}」（{n} 项）"),
                    (UiLang::EnUs, 1, None) => format!("Added 1 item to \"{g}\""),
                    (UiLang::EnUs, n, _) => format!("Added {n} items to \"{g}\""),
                });
            }
        }
        if let Some(ref name) = summary.single_item_name {
            if summary.folders_added == 1 && summary.apps_added == 0 && summary.pinned_existing == 0 {
                return Some(match lang {
                    UiLang::ZhCn => format!("已添加文件夹: {name}"),
                    UiLang::EnUs => format!("Added folder: {name}"),
                });
            }
            if summary.pinned_existing == 1 && summary.folders_added == 0 && summary.apps_added == 0 {
                return Some(match lang {
                    UiLang::ZhCn => format!("已固定到 ★ 常用: {name}"),
                    UiLang::EnUs => format!("Pinned to ★: {name}"),
                });
            }
            if summary.apps_added == 1 && summary.folders_added == 0 && summary.pinned_existing == 0 {
                return Some(match lang {
                    UiLang::ZhCn => format!("已添加: {name}"),
                    UiLang::EnUs => format!("Added: {name}"),
                });
            }
        }
        let total = primary_added.max(summary.group_added);
        if total > 0 {
            return Some(match lang {
                UiLang::ZhCn => format!("已添加 {total} 项到面板"),
                UiLang::EnUs if total == 1 => "Added 1 item to panel".to_string(),
                UiLang::EnUs => format!("Added {total} items to panel"),
            });
        }
    }
    if summary.skipped_duplicates > 0 {
        return Some(match (summary.target_group_name.is_some(), lang) {
            (true, UiLang::ZhCn) => "项目已在该分组中".to_string(),
            (true, UiLang::EnUs) => "Already in this group".to_string(),
            (false, UiLang::ZhCn) => "项目已在面板中".to_string(),
            (false, UiLang::EnUs) => "Already in panel".to_string(),
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(path: &str, is_dir: bool) -> DroppedPath {
        DroppedPath { path: path.to_string(), is_dir }
    }

    #[test]
    fn derive_display_name_handles_dirs_shortcuts_and_documents() {
        assert_eq!(derive_drop_display_name(r"D:\Work\Tools", true), "Tools");
        assert_eq!(derive_drop_display_name(r"D:\Work\Tools\", true), "Tools");
        assert_eq!(derive_drop_display_name(r"C:\", true), r"C:\");
        assert_eq!(derive_drop_display_name(r"C:\Apps\WeChat.lnk", false), "WeChat");
        assert_eq!(derive_drop_display_name(r"C:\Apps\Reader.EXE", false), "Reader");
        assert_eq!(derive_drop_display_name(r"C:\Links\Docs.url", false), "Docs");
        assert_eq!(derive_drop_display_name(r"C:\Docs\Plan.pdf", false), "Plan.pdf");
    }

    #[test]
    fn drop_folder_creates_popover_folder_and_dedups_repeat() {
        let mut cfg = AppConfig::default();
        let zone = DropTargetZone::DrawerList { pin_to_favorites: true };
        let s1 = apply_drop_import(&mut cfg, &[item(r"D:\Projects\", true)], &[], &zone);
        assert!(s1.changed);
        assert_eq!(s1.folders_added, 1);
        assert_eq!(cfg.folders.len(), 1);
        assert_eq!(cfg.folders[0].name, "Projects");
        assert_eq!(format_drop_toast(&s1, UiLang::ZhCn).as_deref(), Some("已添加文件夹: Projects"));
        assert_eq!(format_drop_toast(&s1, UiLang::EnUs).as_deref(), Some("Added folder: Projects"));

        let s2 = apply_drop_import(&mut cfg, &[item(r"D:\Projects", true)], &[], &zone);
        assert!(!s2.changed);
        assert_eq!(s2.skipped_duplicates, 1);
        assert_eq!(cfg.folders.len(), 1);
        assert_eq!(format_drop_toast(&s2, UiLang::ZhCn).as_deref(), Some("项目已在面板中"));
        assert_eq!(format_drop_toast(&s2, UiLang::EnUs).as_deref(), Some("Already in panel"));
    }

    #[test]
    fn drop_new_app_pins_on_home_and_skips_pin_on_other_slots() {
        let mut cfg = AppConfig::default();
        let home = DropTargetZone::DrawerList { pin_to_favorites: true };
        let s1 = apply_drop_import(&mut cfg, &[item(r"C:\Apps\Foo.exe", false)], &[], &home);
        assert!(s1.changed);
        assert_eq!(s1.apps_added, 1);
        assert_eq!(cfg.custom_apps.len(), 1);
        assert_eq!(cfg.favorites.apps, vec!["Foo".to_string()]);
        assert_eq!(format_drop_toast(&s1, UiLang::ZhCn).as_deref(), Some("已添加: Foo"));

        let alpha = DropTargetZone::DrawerList { pin_to_favorites: false };
        let s2 = apply_drop_import(&mut cfg, &[item(r"C:\Apps\Bar.lnk", false)], &[], &alpha);
        assert!(s2.changed);
        assert_eq!(s2.apps_added, 1);
        assert_eq!(cfg.custom_apps.len(), 2);
        assert_eq!(cfg.favorites.apps, vec!["Foo".to_string()]);
        assert_eq!(format_drop_toast(&s2, UiLang::EnUs).as_deref(), Some("Added: Bar"));
    }

    #[test]
    fn drop_existing_app_on_home_pins_once_then_reports_duplicate() {
        let mut cfg = AppConfig::default();
        let existing = vec![("Notepad".to_string(), r"C:\Windows\notepad.exe".to_string())];
        let home = DropTargetZone::DrawerList { pin_to_favorites: true };
        let s1 = apply_drop_import(&mut cfg, &[item(r"c:/windows/notepad.exe", false)], &existing, &home);
        assert!(s1.changed);
        assert_eq!(s1.pinned_existing, 1);
        assert_eq!(s1.apps_added, 0);
        assert_eq!(cfg.favorites.apps, vec!["Notepad".to_string()]);
        assert_eq!(format_drop_toast(&s1, UiLang::ZhCn).as_deref(), Some("已固定到 ★ 常用: Notepad"));

        let s2 = apply_drop_import(&mut cfg, &[item(r"C:\Windows\Notepad.exe", false)], &existing, &home);
        assert!(!s2.changed);
        assert_eq!(s2.skipped_duplicates, 1);
        assert_eq!(cfg.favorites.apps.len(), 1);
    }

    #[test]
    fn drop_into_app_group_adds_existing_and_new_without_toggling_or_pinning() {
        let mut cfg = AppConfig::default();
        let gid = cfg.add_app_group("办公".to_string(), None).expect("新建分组应成功");
        let existing = vec![("Writer".to_string(), r"C:\Apps\Writer.exe".to_string())];
        let zone = DropTargetZone::AppGroup { group_id: gid, group_name: "办公".to_string() };
        let s1 = apply_drop_import(&mut cfg, &[item(r"C:\Apps\Writer.exe", false)], &existing, &zone);
        assert!(s1.changed);
        assert_eq!(s1.group_added, 1);
        assert!(cfg.favorites.apps.is_empty());
        assert_eq!(format_drop_toast(&s1, UiLang::ZhCn).as_deref(), Some("已加入分组「办公」: Writer"));

        let s2 = apply_drop_import(&mut cfg, &[item(r"C:\Apps\Writer.exe", false)], &existing, &zone);
        assert!(!s2.changed);
        assert_eq!(s2.skipped_duplicates, 1);
        assert_eq!(cfg.folders[0].app_names, vec!["Writer".to_string()]);
        assert_eq!(format_drop_toast(&s2, UiLang::EnUs).as_deref(), Some("Already in this group"));

        let s3 = apply_drop_import(&mut cfg, &[item(r"C:\Apps\Calc.exe", false)], &existing, &zone);
        assert!(s3.changed);
        assert_eq!(s3.apps_added, 1);
        assert_eq!(s3.group_added, 1);
        assert!(cfg.favorites.apps.is_empty());
        assert_eq!(cfg.folders[0].app_names, vec!["Writer".to_string(), "Calc".to_string()]);
    }

    #[test]
    fn drop_mixed_batch_dedups_and_caps_at_max_batch_items() {
        let mut cfg = AppConfig::default();
        let zone = DropTargetZone::DrawerList { pin_to_favorites: false };
        let mixed = vec![
            item(r"D:\Alpha", true),
            item(r"d:/alpha/", true),
            item(r"C:\Apps\One.exe", false),
            item(r"c:\apps\ONE.exe", false),
        ];
        let s = apply_drop_import(&mut cfg, &mixed, &[], &zone);
        assert!(s.changed);
        assert_eq!(s.folders_added, 1);
        assert_eq!(s.apps_added, 1);
        assert_eq!(s.single_item_name, None);
        assert_eq!(format_drop_toast(&s, UiLang::ZhCn).as_deref(), Some("已添加 2 项到面板"));
        assert_eq!(format_drop_toast(&s, UiLang::EnUs).as_deref(), Some("Added 2 items to panel"));

        let mut cfg2 = AppConfig::default();
        let many: Vec<DroppedPath> = (0..(MAX_DROP_BATCH_ITEMS + 12))
            .map(|i| item(&format!(r"C:\Apps\Tool{i}.exe"), false))
            .collect();
        let s_cap = apply_drop_import(&mut cfg2, &many, &[], &zone);
        assert_eq!(s_cap.apps_added, MAX_DROP_BATCH_ITEMS);
        assert_eq!(cfg2.custom_apps.len(), MAX_DROP_BATCH_ITEMS);
    }
}
