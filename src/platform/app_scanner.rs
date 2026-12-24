use crate::core::app_dedup::{deduplicate_entries, AppSource, DedupEntry};
use crate::core::config::{expand_env_vars, AppConfig};
use crate::core::icon_normalize::decode_png_to_premul_bgra;
use crate::core::logger;
use crate::core::model::{fnv1a64_hex, AppEntry, AppKind, DecodedIcon, LauncherSnapshot};
use crate::core::pinyin_index;
use crate::core::theme_luminance::is_uwp_aumid;
use crate::platform::icon_cache::{
    extract_or_load_custom_icon, extract_or_load_icon, IconCacheStats,
};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::{GUID, HSTRING, Interface};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Com::{
    CoCreateInstance, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ,
};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, FOLDERID_Desktop, FOLDERID_Documents,
    FOLDERID_Downloads, FOLDERID_Pictures, FOLDERID_PublicDesktop, IEnumShellItems, IShellItem,
    IShellLinkW, SHCreateItemFromParsingName, SHGetKnownFolderItem, SHGetKnownFolderPath,
    ShellLink, KF_FLAG_DEFAULT, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, SLGP_RAWPATH,
};

#[cfg(windows)]
use std::os::windows::fs::MetadataExt;

const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;

struct RawItem {
    source: AppSource,
    name: String,
    target: String,
    kind: AppKind,
    is_custom: bool,
}

/// 在已初始化 STA COM 套间的后台线程中扫描应用并预解码图标像素；支持退出期协作式取消。
/// 默认 `source = "desktop"`（桌面模式）；也支持 `"apps"` / `"all"`（应用模式）与兼容旧值 `"desktop+uwp"` / `"start_menu"` / `"both"` / `"uwp"`。
pub fn scan_apps_in_current_sta_cancellable(
    config: &AppConfig,
    shutdown: &AtomicBool,
) -> Option<LauncherSnapshot> {
    if shutdown.load(Ordering::Acquire) {
        return None;
    }
    let scan_desktop = config.should_scan_desktop();
    let scan_start_menu = config.should_scan_start_menu();
    let scan_uwp = config.should_scan_uwp();

    let mut raw_entries: Vec<RawItem> = Vec::new();

    if scan_desktop {
        for root in collect_desktop_dirs() {
            if shutdown.load(Ordering::Acquire) {
                return None;
            }
            collect_desktop_items(&root, &mut raw_entries, shutdown);
        }
    }

    if scan_start_menu {
        for root in collect_start_menu_dirs() {
            if shutdown.load(Ordering::Acquire) {
                return None;
            }
            let mut lnks = Vec::new();
            walk_lnk_files(&root, &mut lnks, 0);
            for lnk in lnks {
                if shutdown.load(Ordering::Acquire) {
                    return None;
                }
                let target = lnk.to_string_lossy().into_owned();
                let raw_stem = lnk
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if config.is_excluded(&raw_stem) {
                    continue;
                }
                let display_name =
                    localized_display_name(&target).unwrap_or_else(|| raw_stem.clone());
                if display_name.trim().is_empty() || config.is_excluded(&display_name) {
                    continue;
                }
                raw_entries.push(RawItem {
                    source: AppSource::StartMenu,
                    name: display_name,
                    target,
                    kind: AppKind::Shortcut,
                    is_custom: false,
                });
            }
        }
    }

    if scan_uwp {
        if shutdown.load(Ordering::Acquire) {
            return None;
        }
        collect_uwp_items(config, &mut raw_entries, shutdown);
    }

    for custom in &config.custom_apps {
        let expanded = expand_env_vars(&custom.path);
        let is_shell_uri = expanded.to_ascii_lowercase().starts_with("shell:appsfolder\\");
        let p = Path::new(&expanded);
        if !is_shell_uri && !p.exists() {
            continue;
        }
        let name = if custom.name.trim().is_empty() {
            localized_display_name(&expanded).unwrap_or_else(|| {
                p.file_stem()
                    .or_else(|| p.file_name())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default()
            })
        } else {
            custom.name.trim().to_string()
        };
        if !name.is_empty() {
            let kind = if is_shell_uri {
                AppKind::Uwp
            } else {
                classify_path(p)
            };
            raw_entries.push(RawItem {
                source: AppSource::Custom,
                name,
                target: expanded,
                kind,
                is_custom: true,
            });
        }
    }

    let mut candidates: Vec<DedupEntry<RawItem>> = Vec::with_capacity(raw_entries.len());
    for raw in raw_entries {
        if shutdown.load(Ordering::Acquire) {
            return None;
        }
        let ov = config.overrides.get(&raw.name);
        let display_name = ov
            .and_then(|o| o.display_name.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| raw.name.clone());

        if display_name.trim().is_empty() {
            continue;
        }
        if !raw.is_custom && (config.is_hidden(&display_name) || config.is_hidden(&raw.name)) {
            continue;
        }

        let is_uwp = raw.kind == AppKind::Uwp;
        let (resolved_target, resolved_args) =
            if !is_uwp && raw.target.to_ascii_lowercase().ends_with(".lnk") {
                resolve_shortcut_target(&raw.target)
            } else {
                (None, None)
            };

        candidates.push(DedupEntry {
            source: raw.source,
            display_name,
            target: raw.target.clone(),
            resolved_target,
            resolved_args,
            is_uwp,
            payload: raw,
        });
    }

    let deduped = deduplicate_entries(candidates);
    let mut apps = Vec::with_capacity(deduped.len());
    let mut stats = IconCacheStats::default();
    let mut uwp_count = 0usize;

    for entry in deduped {
        if shutdown.load(Ordering::Acquire) {
            return None;
        }
        let display_name = entry.display_name;
        let raw = entry.payload;
        let ov = config.overrides.get(&raw.name);

        let (auto_letter, pinyin_full, pinyin_initials) = pinyin_index::build_index(&display_name);
        let letter = ov
            .and_then(|o| o.letter.as_deref())
            .map(pinyin_index::normalize_letter)
            .unwrap_or(auto_letter);

        let is_favorite = config
            .favorites
            .apps
            .iter()
            .any(|fav| fav.eq_ignore_ascii_case(&display_name) || fav.eq_ignore_ascii_case(&raw.name));

        let icon_style = config.resolved_icon_style();
        let icon_path = match config.custom_icon_for_app_names(&raw.name, &display_name) {
            Some(custom_raw) => {
                let expanded = crate::core::config::expand_custom_icon_path(&custom_raw);
                match extract_or_load_custom_icon(&expanded, icon_style, &mut stats) {
                    Ok(path) => Some(path),
                    Err(err) => {
                        stats.failed += 1;
                        logger::warn(&format!(
                            "自选图标加载失败，回退原目标图标 (icon={}, target={}): {err}",
                            logger::redact_path(&expanded),
                            logger::redact_path(&raw.target)
                        ));
                        extract_or_load_icon(&raw.target, icon_style, &mut stats)
                    }
                }
            }
            None => extract_or_load_icon(&raw.target, icon_style, &mut stats),
        };
        let aliases = config.aliases_for_app_names(&raw.name, &display_name);

        if raw.kind == AppKind::Uwp {
            uwp_count += 1;
        }

        let id = fnv1a64_hex(&raw.target);
        apps.push(AppEntry {
            id,
            name: display_name,
            kind: raw.kind,
            target: raw.target,
            letter,
            pinyin_full,
            pinyin_initials,
            aliases,
            icon_path,
            is_favorite,
            is_custom: raw.is_custom,
        });
    }

    let mut favorites = Vec::new();
    for fav in &config.favorites.apps {
        if let Some(entry) = apps
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(fav) || a.id.eq_ignore_ascii_case(fav))
        {
            if !favorites.iter().any(|f: &AppEntry| f.id == entry.id) {
                favorites.push(entry.clone());
            }
        }
    }

    let total_apps = apps.len();
    let groups = pinyin_index::group_apps(apps);
    let folders = resolve_folders_with_known_paths(config);

    let mut snapshot = LauncherSnapshot {
        favorites,
        folders,
        groups,
        predecoded_icons: HashMap::new(),
        total_apps,
        uwp_count,
        icon_cache_hits: stats.cache_hits,
        icon_extracted: stats.extracted,
        icon_failed: stats.failed,
    };

    // 仅对首页立即要显示的图标（favorites 非空取 favorites，否则 preview_apps(6)）预解码，上限 16 张；
    // 其余字母组图标保留磁盘缓存路径，切组渲染时由 BitmapCache::get_or_load 懒加载。
    let preview_fallback;
    let home_items: &[AppEntry] = if !snapshot.favorites.is_empty() {
        &snapshot.favorites
    } else {
        preview_fallback = snapshot.preview_apps(6);
        &preview_fallback
    };
    let mut predecoded_icons: HashMap<String, DecodedIcon> = HashMap::new();
    for app in home_items {
        if shutdown.load(Ordering::Acquire) {
            return None;
        }
        if predecoded_icons.len() >= 16 {
            break;
        }
        if let Some(ref p) = app.icon_path {
            if !predecoded_icons.contains_key(p) {
                if let Ok((width, height, premul_bgra)) = decode_png_to_premul_bgra(Path::new(p)) {
                    predecoded_icons.insert(
                        p.clone(),
                        DecodedIcon {
                            width,
                            height,
                            premul_bgra,
                        },
                    );
                }
            }
        }
    }
    snapshot.predecoded_icons = predecoded_icons;

    let source_label = if config.filters.source.trim().is_empty() {
        "desktop"
    } else {
        config.filters.source.trim()
    };

    logger::info(&format!(
        "应用扫描完成 (source={source_label}, uwp={uwp_count}): 共 {total_apps} 项，★常用 {} 项，图标命中 {} / 新提取 {} / 失败 {}，已预解码 {} 张",
        snapshot.favorites.len(),
        stats.cache_hits,
        stats.extracted,
        stats.failed,
        snapshot.predecoded_icons.len()
    ));

    Some(snapshot)
}

/// 枚举 `FOLDERID_AppsFolder` 中的 Microsoft Store / UWP 应用（仅保留真实 AUMID，不混入传统开始菜单项）。
fn collect_uwp_items(config: &AppConfig, out: &mut Vec<RawItem>, shutdown: &AtomicBool) {
    // SAFETY: 在 STA 线程调用 Shell KnownFolder 与 IEnumShellItems，所有 PWSTR 均通过 CoTaskMemFree 释放。
    unsafe {
        let Ok(folder): windows::core::Result<IShellItem> =
            SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, HANDLE::default())
        else {
            logger::warn("无法打开 FOLDERID_AppsFolder，跳过 UWP 扫描");
            return;
        };

        let Ok(enum_items): windows::core::Result<IEnumShellItems> =
            folder.BindToHandler(None, &BHID_EnumItems)
        else {
            logger::warn("无法绑定 AppsFolder 枚举器，跳过 UWP 扫描");
            return;
        };

        let mut batch: [Option<IShellItem>; 16] = Default::default();
        loop {
            if shutdown.load(Ordering::Acquire) {
                return;
            }
            let mut fetched = 0u32;
            let _ = enum_items.Next(&mut batch, Some(&mut fetched));
            if fetched == 0 {
                break;
            }
            for slot in batch.iter_mut().take(fetched as usize) {
                if shutdown.load(Ordering::Acquire) {
                    return;
                }
                let Some(item) = slot.take() else {
                    continue;
                };
                let Some(aumid) = shell_item_display_name(&item, SIGDN_PARENTRELATIVEPARSING)
                else {
                    continue;
                };
                if !is_uwp_aumid(&aumid) {
                    continue;
                }
                let Some(display_name) = shell_item_display_name(&item, SIGDN_NORMALDISPLAY) else {
                    continue;
                };
                if display_name.is_empty() || config.is_excluded(&display_name) {
                    continue;
                }
                out.push(RawItem {
                    source: AppSource::Uwp,
                    name: display_name,
                    target: format!(r"shell:AppsFolder\{aumid}"),
                    kind: AppKind::Uwp,
                    is_custom: false,
                });
            }
        }
    }
}

unsafe fn shell_item_display_name(
    item: &IShellItem,
    sigdn: windows::Win32::UI::Shell::SIGDN,
) -> Option<String> {
    let pwstr = item.GetDisplayName(sigdn).ok()?;
    let result = pwstr.to_string().ok();
    CoTaskMemFree(Some(pwstr.0.cast()));
    result.map(|s| s.trim().to_string())
}

fn known_folder_path(folder_id: &GUID) -> Option<PathBuf> {
    // SAFETY: SHGetKnownFolderPath 返回的 PWSTR 通过 CoTaskMemFree 成对释放。
    unsafe {
        let pwstr = SHGetKnownFolderPath(folder_id, KF_FLAG_DEFAULT, HANDLE::default()).ok()?;
        let path = pwstr.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(pwstr.0.cast()));
        path.filter(|p| p.exists())
    }
}

/// 将默认常用目录占位路径映射为 Windows KnownFolder 真实路径（兼容 OneDrive 与自定义目录迁移）。
fn resolve_folders_with_known_paths(config: &AppConfig) -> Vec<crate::core::model::FolderSpec> {
    let mut folders = config.resolved_folders();
    for (spec, raw_cfg) in folders.iter_mut().zip(config.folders.iter()) {
        let Some(raw_path) = raw_cfg.path.as_deref() else {
            continue;
        };
        let norm = raw_path.trim().replace('/', "\\").to_ascii_lowercase();
        let real = match norm.as_str() {
            "%userprofile%\\downloads" => known_folder_path(&FOLDERID_Downloads)
                .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Downloads"))),
            "%userprofile%\\documents" => known_folder_path(&FOLDERID_Documents)
                .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Documents"))),
            "%userprofile%\\pictures" => known_folder_path(&FOLDERID_Pictures)
                .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Pictures"))),
            _ => None,
        };
        if let Some(p) = real {
            spec.path = Some(p.to_string_lossy().into_owned());
        }
    }
    folders
}

/// 使用 COM `IShellLinkW` 解析 `.lnk` 的真实目标路径与参数（供跨来源去重）；失败时安全返回 `(None, None)`。
pub(super) fn resolve_shortcut_target(lnk_path: &str) -> (Option<String>, Option<String>) {
    // SAFETY: 在已初始化 STA COM 的后台线程中创建 ShellLink 对象并按只读模式读取目标路径与参数。
    unsafe {
        let Ok(link): windows::core::Result<IShellLinkW> =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
        else {
            return (None, None);
        };
        let Ok(persist): windows::core::Result<IPersistFile> = link.cast() else {
            return (None, None);
        };
        if persist.Load(&HSTRING::from(lnk_path), STGM_READ).is_err() {
            return (None, None);
        }

        let mut path_buf = [0u16; 1024];
        let target = link
            .GetPath(&mut path_buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
            .ok()
            .and_then(|_| wide_buf_to_nonempty(&path_buf))
            .map(|s| expand_env_vars(&s));

        let mut args_buf = [0u16; 1024];
        let args = link
            .GetArguments(&mut args_buf)
            .ok()
            .and_then(|_| wide_buf_to_nonempty(&args_buf));

        (target, args)
    }
}

fn wide_buf_to_nonempty(buf: &[u16]) -> Option<String> {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    if end == 0 {
        return None;
    }
    let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
    (!s.is_empty()).then_some(s)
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

fn collect_desktop_items(dir: &Path, out: &mut Vec<RawItem>, shutdown: &AtomicBool) {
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
        });
    }
}

fn classify_path(path: &Path) -> AppKind {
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

fn collect_start_menu_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let p = PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs");
        if p.exists() {
            dirs.push(p);
        }
    }
    if let Some(program_data) = std::env::var_os("ProgramData") {
        let p = PathBuf::from(program_data).join(r"Microsoft\Windows\Start Menu\Programs");
        if p.exists() {
            dirs.push(p);
        }
    }
    dirs
}

fn walk_lnk_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_lnk_files(&path, out, depth + 1);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
        {
            out.push(path);
        }
    }
}

pub fn localized_display_name(path: &str) -> Option<String> {
    // SAFETY: 在 STA 线程调用 Shell API，并使用 CoTaskMemFree 释放返回的 PWSTR。
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        shell_item_display_name(&item, SIGDN_NORMALDISPLAY)
    }
}
