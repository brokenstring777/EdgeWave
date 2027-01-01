use super::{
    clean_launch_display_name, collect_desktop_dirs, localized_display_name,
    resolve_folders_with_known_paths,
};
use super::desktop::collect_desktop_items;
use super::sources::{collect_custom_items, collect_start_menu_dirs, collect_uwp_items, resolve_shortcut_target, walk_lnk_files};
use super::RawItem;
use crate::core::app_dedup::{deduplicate_entries, AppSource, DedupEntry};
use crate::core::config::AppConfig;
use crate::core::icon_normalize::decode_png_to_premul_bgra;
use crate::core::logger;
use crate::core::model::{
    app_entry_id, AppEntry, AppKind, DecodedIcon, LauncherSnapshot,
};
use crate::core::pinyin_index;
use crate::core::window_switch::normalize_exe_path_key;
use crate::platform::icon_cache::{
    extract_or_load_custom_icon, extract_or_load_icon, IconCacheStats,
};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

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
                let raw_display =
                    localized_display_name(&target).unwrap_or_else(|| raw_stem.clone());
                let display_name = clean_launch_display_name(&lnk, false, &raw_display);
                if display_name.is_empty() || config.is_excluded(&display_name) {
                    continue;
                }
                raw_entries.push(RawItem {
                    source: AppSource::StartMenu,
                    name: display_name,
                    target,
                    kind: AppKind::Shortcut,
                    is_custom: false,
                    custom_launch: None,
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

    collect_custom_items(config, &mut raw_entries);

    let mut candidates: Vec<DedupEntry<RawItem>> = Vec::with_capacity(raw_entries.len());
    for raw in raw_entries {
        if shutdown.load(Ordering::Acquire) {
            return None;
        }
        let ov = config
            .override_key_for_app(&raw.name)
            .and_then(|k| config.overrides.get(&k));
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
        let (resolved_target, mut resolved_args) =
            if !is_uwp && raw.target.to_ascii_lowercase().ends_with(".lnk") {
                resolve_shortcut_target(&raw.target)
            } else {
                (None, None)
            };
        if let Some(custom_args) = raw.custom_launch.as_ref().and_then(|o| o.args.as_ref()) {
            resolved_args = Some(custom_args.clone());
        }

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
    let mut raw_names = Vec::with_capacity(deduped.len());
    let mut switch_exe_keys = HashMap::new();
    let mut custom_launch_options = HashMap::new();
    let mut stats = IconCacheStats::default();
    let mut uwp_count = 0usize;

    for entry in deduped {
        if shutdown.load(Ordering::Acquire) {
            return None;
        }
        let display_name = entry.display_name;
        let raw = entry.payload;
        let ov = config
            .override_key_for_app(&raw.name)
            .and_then(|k| config.overrides.get(&k));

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
        let icon_path = if raw.kind == AppKind::Uri {
            // URI 项零联网、零 Shell 图标提取；仅允许使用本地自选图标覆盖。
            config
                .custom_icon_for_app_names(&raw.name, &display_name)
                .and_then(|custom_raw| {
                    let expanded = crate::core::config::expand_custom_icon_path(&custom_raw);
                    match extract_or_load_custom_icon(&expanded, icon_style, &mut stats) {
                        Ok(path) => Some(path),
                        Err(err) => {
                            stats.failed += 1;
                            logger::warn(&format!(
                                "自选图标加载失败，回退矢量占位图标 (icon={}, target={}): {err}",
                                logger::redact_path(&expanded),
                                crate::core::custom_target::redact_target_for_log(&raw.target)
                            ));
                            None
                        }
                    }
                })
        } else {
            match config.custom_icon_for_app_names(&raw.name, &display_name) {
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
            }
        };
        let aliases = config.aliases_for_app_names(&raw.name, &display_name);

        if raw.kind == AppKind::Uwp {
            uwp_count += 1;
        }

        let custom_args = raw.custom_launch.as_ref().and_then(|o| o.args.as_deref());
        let has_custom_args = custom_args.is_some();
        let custom_run_as_admin = raw.custom_launch.as_ref().is_some_and(|o| o.run_as_admin);
        let id = app_entry_id(&raw.target, custom_args);
        if let Some(opts) = raw.custom_launch {
            custom_launch_options.insert(id.clone(), opts);
        }
        if raw.kind != AppKind::Uwp
            && raw.kind != AppKind::Uri
            && !has_custom_args
            && !custom_run_as_admin
            && !Path::new(&raw.target).is_dir()
        {
            let exe_key = normalize_exe_path_key(&raw.target).or_else(|| {
                let is_lnk = raw.target.to_ascii_lowercase().ends_with(".lnk");
                let no_args = entry.resolved_args.as_deref().is_none_or(|a| a.trim().is_empty());
                (is_lnk && no_args)
                    .then_some(entry.resolved_target.as_deref())
                    .flatten()
                    .filter(|t| !Path::new(t).is_dir())
                    .and_then(normalize_exe_path_key)
            });
            if let Some(key) = exe_key {
                switch_exe_keys.insert(id.clone(), key);
            }
        }
        raw_names.push(raw.name);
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
        if let Some((entry, _)) = apps.iter().zip(raw_names.iter()).find(|(a, raw_name)| {
            a.name.eq_ignore_ascii_case(fav)
                || a.id.eq_ignore_ascii_case(fav)
                || raw_name.eq_ignore_ascii_case(fav)
        }) {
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
        switch_exe_keys,
        custom_launch_options,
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
