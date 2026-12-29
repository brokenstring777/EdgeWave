use super::RawItem;
use crate::core::app_dedup::AppSource;
use crate::core::config::AppConfig;
use crate::core::model::AppKind;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::{GUID, HSTRING};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Pictures,
    FOLDERID_PublicDesktop, IShellItem, SHCreateItemFromParsingName, SHGetKnownFolderPath,
    KF_FLAG_DEFAULT, SIGDN_NORMALDISPLAY,
};
use super::sources::shell_item_display_name;

#[cfg(windows)]
use std::os::windows::fs::MetadataExt;

const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;

fn known_folder_path(folder_id: &GUID) -> Option<PathBuf> {
    // SAFETY: SHGetKnownFolderPath 返回的 PWSTR 通过 CoTaskMemFree 成对释放。
    unsafe {
        let pwstr = SHGetKnownFolderPath(folder_id, KF_FLAG_DEFAULT, HANDLE::default()).ok()?;
        let path = pwstr.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(pwstr.0.cast()));
        path.filter(|p| p.exists())
    }
}

/// 将默认常用目录占位路径（`%USERPROFILE%\Downloads|Documents|Pictures`，兼容斜杠与大小写）
/// 映射为 Windows KnownFolder 真实路径（兼容 OneDrive 与目录重定向）。
pub fn resolve_known_folder_placeholder(raw_path: &str) -> Option<PathBuf> {
    let norm = raw_path
        .trim()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    match norm.as_str() {
        "%userprofile%\\downloads" => known_folder_path(&FOLDERID_Downloads)
            .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Downloads"))),
        "%userprofile%\\documents" => known_folder_path(&FOLDERID_Documents)
            .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Documents"))),
        "%userprofile%\\pictures" => known_folder_path(&FOLDERID_Pictures)
            .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Pictures"))),
        _ => None,
    }
}

/// 将默认常用目录占位路径映射为 Windows KnownFolder 真实路径（兼容 OneDrive 与自定义目录迁移）。
pub(super) fn resolve_folders_with_known_paths(config: &AppConfig) -> Vec<crate::core::model::FolderSpec> {
    let mut folders = config.resolved_folders();
    for (spec, raw_cfg) in folders.iter_mut().zip(config.folders.iter()) {
        let Some(raw_path) = raw_cfg.path.as_deref() else {
            continue;
        };
        if let Some(p) = resolve_known_folder_placeholder(raw_path) {
            spec.path = Some(p.to_string_lossy().into_owned());
        }
    }
    folders
}


pub fn user_desktop_dir() -> Option<PathBuf> {
    known_folder_path(&FOLDERID_Desktop)
        .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Desktop")))
}

pub fn collect_desktop_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(user_desk) = user_desktop_dir() {
        if user_desk.exists() {
            dirs.push(user_desk);
        }
    }
    let pub_desk = known_folder_path(&FOLDERID_PublicDesktop)
        .or_else(|| std::env::var_os("PUBLIC").map(|p| PathBuf::from(p).join("Desktop")));
    if let Some(pub_desk) = pub_desk {
        if pub_desk.exists() && !dirs.iter().any(|d| d == &pub_desk) {
            dirs.push(pub_desk);
        }
    }
    dirs
}

pub(super) fn collect_desktop_items(dir: &Path, out: &mut Vec<RawItem>, shutdown: &AtomicBool) {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        if shutdown.load(Ordering::Acquire) {
            return;
        }
        let file_name = entry.file_name().to_string_lossy().into_owned();
        if is_ignored_desktop_name(&file_name) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if is_hidden_or_system(&meta) {
            continue;
        }
        let path = entry.path();
        let target = path.to_string_lossy().into_owned();
        let display_name =
            localized_display_name(&target).unwrap_or_else(|| strip_launch_ext(&path, &file_name));
        if display_name.trim().is_empty() {
            continue;
        }
        out.push(RawItem {
            source: AppSource::Desktop,
            name: display_name,
            target,
            kind: classify_path(&path),
            is_custom: false,
            custom_launch: None,
        });
    }
}

pub(in crate::platform::app_scanner) fn classify_path(path: &Path) -> AppKind {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("lnk" | "url") => AppKind::Shortcut,
        Some("exe") => AppKind::Exe,
        _ => AppKind::File,
    }
}

fn strip_launch_ext(path: &Path, fallback_name: &str) -> String {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    if matches!(ext.as_deref(), Some("lnk" | "url" | "exe")) {
        path.file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| fallback_name.to_string())
    } else {
        fallback_name.to_string()
    }
}

fn is_ignored_desktop_name(name: &str) -> bool {
    let trimmed = name.trim();
    trimmed.is_empty()
        || trimmed.starts_with('.')
        || trimmed.starts_with("~$")
        || trimmed.eq_ignore_ascii_case("desktop.ini")
        || trimmed.eq_ignore_ascii_case("thumbs.db")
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


pub fn localized_display_name(path: &str) -> Option<String> {
    // SAFETY: 在 STA 线程调用 Shell API，并使用 CoTaskMemFree 释放返回的 PWSTR。
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        shell_item_display_name(&item, SIGDN_NORMALDISPLAY)
    }
}
