//! 设置配置全字段对比、可预览视觉差异判定与滚动夹紧辅助（纯逻辑，零 unsafe）。

use crate::core::config::{
    AppConfig, AppearanceConfig, CustomAppConfig, EdgeConfig, FavoritesConfig, FiltersConfig,
    FolderConfig, OverrideEntry,
};

/// 将滚动偏移夹紧到 `[0.0, max_scroll]`（对 NaN/Inf 安全回退 `0.0`）。
pub(super) fn clamp_scroll_value(scroll_y: f32, max_scroll: f32) -> f32 {
    let limit = if max_scroll.is_finite() {
        max_scroll.max(0.0)
    } else {
        0.0
    };
    if scroll_y.is_finite() {
        scroll_y.clamp(0.0, limit)
    } else {
        0.0
    }
}

#[inline]
fn f32_eq(a: f32, b: f32) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

#[inline]
fn pick_eq<T: Clone + PartialEq>(old_b: &T, old_d: &T, live: &T) -> T {
    if old_d != old_b && live == old_b {
        old_d.clone()
    } else {
        live.clone()
    }
}

#[inline]
fn pick_f32(old_b: f32, old_d: f32, live: f32) -> f32 {
    if !f32_eq(old_d, old_b) && f32_eq(live, old_b) {
        old_d
    } else {
        live
    }
}

#[inline]
fn pick_by<T: Clone>(old_b: &T, old_d: &T, live: &T, eq: fn(&T, &T) -> bool) -> T {
    if !eq(old_d, old_b) && eq(live, old_b) {
        old_d.clone()
    } else {
        live.clone()
    }
}

fn overrides_eq(
    a: &std::collections::BTreeMap<String, OverrideEntry>,
    b: &std::collections::BTreeMap<String, OverrideEntry>,
) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b.iter())
            .all(|((ka, va), (kb, vb))| ka == kb && override_eq(va, vb))
}

/// 基于 `baseline` 克隆，仅覆写 [`visual_config_diff`] 涵盖的 18 个纯视觉外观字段，
/// 确保「预览效果」绝不混入未保存的触发区、过滤、收藏、自定义快捷方式、省电或语言草稿。
pub fn build_visual_preview_config(baseline: &AppConfig, draft: &AppConfig) -> AppConfig {
    let mut out = baseline.clone();
    let (dst, src) = (&mut out.appearance, &draft.appearance);
    dst.theme = src.theme.clone();
    dst.scrim_max_opacity = src.scrim_max_opacity;
    dst.normalize_icons = src.normalize_icons;
    dst.icon_style = src.icon_style.clone();
    dst.list_density = src.list_density.clone();
    dst.glass_density = src.glass_density.clone();
    dst.glass_reflection = src.glass_reflection.clone();
    dst.reduce_motion = src.reduce_motion;
    dst.desktop_ambient = src.desktop_ambient;
    dst.ambient_clock_format = src.ambient_clock_format.clone();
    dst.ambient_clock_only = src.ambient_clock_only;
    dst.ambient_position = src.ambient_position.clone();
    dst.follow_wallpaper_accent = src.follow_wallpaper_accent;
    dst.live_backdrop_refresh = src.live_backdrop_refresh;
    dst.live_backdrop_interval_ms = src.live_backdrop_interval_ms;
    dst.rail_scrub_bubble = src.rail_scrub_bubble;
    dst.wave_max_offset_px = src.wave_max_offset_px;
    dst.wave_sigma_px = src.wave_sigma_px;
    out.music.enabled = draft.music.enabled;
    out.music.spectrum_enabled = draft.music.spectrum_enabled;
    out
}

/// 三方字段级合并：若某字段在 `old_draft` 相对 `old_baseline` 已修改且在 `live_cfg` 中未修改，
/// 则保留 `old_draft` 的值；若 `live_cfg` 相对 `old_baseline` 已修改该字段，则以最新 `live_cfg` 为准。
pub fn merge_external_config_preserving_draft(
    old_baseline: &AppConfig,
    old_draft: &AppConfig,
    live_cfg: &AppConfig,
) -> AppConfig {
    let custom_apps_eq = |a: &Vec<CustomAppConfig>, b: &Vec<CustomAppConfig>| {
        slice_eq(a, b, custom_app_eq)
    };
    let folders_eq = |a: &Vec<FolderConfig>, b: &Vec<FolderConfig>| slice_eq(a, b, folder_eq);
    let vr_eq = |a: &[f32; 2], b: &[f32; 2]| f32_eq(a[0], b[0]) && f32_eq(a[1], b[1]);
    let (eb, ed, el) = (&old_baseline.edge, &old_draft.edge, &live_cfg.edge);
    let (ab, ad, al) = (
        &old_baseline.appearance,
        &old_draft.appearance,
        &live_cfg.appearance,
    );
    let (fb, fd, fl) = (&old_baseline.filters, &old_draft.filters, &live_cfg.filters);

    AppConfig {
        config_version: pick_eq(
            &old_baseline.config_version,
            &old_draft.config_version,
            &live_cfg.config_version,
        ),
        onboarding_completed: pick_eq(
            &old_baseline.onboarding_completed,
            &old_draft.onboarding_completed,
            &live_cfg.onboarding_completed,
        ),
        diagnostic_logging: pick_eq(
            &old_baseline.diagnostic_logging,
            &old_draft.diagnostic_logging,
            &live_cfg.diagnostic_logging,
        ),
        edge: EdgeConfig {
            side: pick_eq(&eb.side, &ed.side, &el.side),
            primary_monitor_only: pick_eq(
                &eb.primary_monitor_only,
                &ed.primary_monitor_only,
                &el.primary_monitor_only,
            ),
            trigger_width_px: pick_eq(&eb.trigger_width_px, &ed.trigger_width_px, &el.trigger_width_px),
            vertical_range: pick_by(&eb.vertical_range, &ed.vertical_range, &el.vertical_range, vr_eq),
            release_guard_ms: pick_eq(&eb.release_guard_ms, &ed.release_guard_ms, &el.release_guard_ms),
            hover_delay_ms: pick_eq(&eb.hover_delay_ms, &ed.hover_delay_ms, &el.hover_delay_ms),
            auto_hide_delay_ms: pick_eq(&eb.auto_hide_delay_ms, &ed.auto_hide_delay_ms, &el.auto_hide_delay_ms),
            cooldown_after_launch_ms: pick_eq(
                &eb.cooldown_after_launch_ms,
                &ed.cooldown_after_launch_ms,
                &el.cooldown_after_launch_ms,
            ),
            ignore_fullscreen: pick_eq(&eb.ignore_fullscreen, &ed.ignore_fullscreen, &el.ignore_fullscreen),
            fullscreen_blacklist: pick_eq(
                &eb.fullscreen_blacklist,
                &ed.fullscreen_blacklist,
                &el.fullscreen_blacklist,
            ),
            hotkey: pick_eq(&eb.hotkey, &ed.hotkey, &el.hotkey),
            hotkey_enabled: pick_eq(&eb.hotkey_enabled, &ed.hotkey_enabled, &el.hotkey_enabled),
            switch_to_running: pick_eq(&eb.switch_to_running, &ed.switch_to_running, &el.switch_to_running),
        },
        appearance: AppearanceConfig {
            theme: pick_eq(&ab.theme, &ad.theme, &al.theme),
            language: pick_eq(&ab.language, &ad.language, &al.language),
            scrim_max_opacity: pick_f32(ab.scrim_max_opacity, ad.scrim_max_opacity, al.scrim_max_opacity),
            normalize_icons: pick_eq(&ab.normalize_icons, &ad.normalize_icons, &al.normalize_icons),
            icon_style: pick_eq(&ab.icon_style, &ad.icon_style, &al.icon_style),
            list_density: pick_eq(&ab.list_density, &ad.list_density, &al.list_density),
            glass_density: pick_eq(&ab.glass_density, &ad.glass_density, &al.glass_density),
            glass_reflection: pick_eq(&ab.glass_reflection, &ad.glass_reflection, &al.glass_reflection),
            reduce_motion: pick_eq(&ab.reduce_motion, &ad.reduce_motion, &al.reduce_motion),
            desktop_ambient: pick_eq(&ab.desktop_ambient, &ad.desktop_ambient, &al.desktop_ambient),
            ambient_clock_format: pick_eq(
                &ab.ambient_clock_format,
                &ad.ambient_clock_format,
                &al.ambient_clock_format,
            ),
            ambient_clock_only: pick_eq(&ab.ambient_clock_only, &ad.ambient_clock_only, &al.ambient_clock_only),
            ambient_position: pick_eq(&ab.ambient_position, &ad.ambient_position, &al.ambient_position),
            follow_wallpaper_accent: pick_eq(
                &ab.follow_wallpaper_accent,
                &ad.follow_wallpaper_accent,
                &al.follow_wallpaper_accent,
            ),
            live_backdrop_refresh: pick_eq(
                &ab.live_backdrop_refresh,
                &ad.live_backdrop_refresh,
                &al.live_backdrop_refresh,
            ),
            live_backdrop_interval_ms: pick_eq(
                &ab.live_backdrop_interval_ms,
                &ad.live_backdrop_interval_ms,
                &al.live_backdrop_interval_ms,
            ),
            auto_power_saver: pick_eq(&ab.auto_power_saver, &ad.auto_power_saver, &al.auto_power_saver),
            rail_scrub_bubble: pick_eq(&ab.rail_scrub_bubble, &ad.rail_scrub_bubble, &al.rail_scrub_bubble),
            wave_max_offset_px: pick_f32(ab.wave_max_offset_px, ad.wave_max_offset_px, al.wave_max_offset_px),
            wave_sigma_px: pick_f32(ab.wave_sigma_px, ad.wave_sigma_px, al.wave_sigma_px),
            folder_hover_delay_ms: pick_eq(
                &ab.folder_hover_delay_ms,
                &ad.folder_hover_delay_ms,
                &al.folder_hover_delay_ms,
            ),
            exit_lock_ms: pick_eq(&ab.exit_lock_ms, &ad.exit_lock_ms, &al.exit_lock_ms),
        },
        favorites: FavoritesConfig {
            apps: pick_eq(&old_baseline.favorites.apps, &old_draft.favorites.apps, &live_cfg.favorites.apps),
        },
        custom_apps: pick_by(&old_baseline.custom_apps, &old_draft.custom_apps, &live_cfg.custom_apps, custom_apps_eq),
        folders: pick_by(&old_baseline.folders, &old_draft.folders, &live_cfg.folders, folders_eq),
        filters: FiltersConfig {
            source: pick_eq(&fb.source, &fd.source, &fl.source),
            include_uwp: pick_eq(&fb.include_uwp, &fd.include_uwp, &fl.include_uwp),
            exclude_keywords: pick_eq(&fb.exclude_keywords, &fd.exclude_keywords, &fl.exclude_keywords),
            hidden_apps: pick_eq(&fb.hidden_apps, &fd.hidden_apps, &fl.hidden_apps),
        },
        overrides: pick_by(&old_baseline.overrides, &old_draft.overrides, &live_cfg.overrides, overrides_eq),
        music: pick_eq(&old_baseline.music, &old_draft.music, &live_cfg.music),
        updates: pick_eq(&old_baseline.updates, &old_draft.updates, &live_cfg.updates),
    }
}

/// 判断两份配置在主面板可预览视觉项上是否存在差异（不含省电策略、触发区、热键、来源等）。
pub fn visual_config_diff(a: &AppConfig, b: &AppConfig) -> bool {
    let (xa, xb) = (&a.appearance, &b.appearance);
    !(xa.theme == xb.theme
        && f32_eq(xa.scrim_max_opacity, xb.scrim_max_opacity)
        && xa.normalize_icons == xb.normalize_icons
        && xa.icon_style == xb.icon_style
        && xa.list_density == xb.list_density
        && xa.glass_density == xb.glass_density
        && xa.glass_reflection == xb.glass_reflection
        && xa.reduce_motion == xb.reduce_motion
        && xa.desktop_ambient == xb.desktop_ambient
        && xa.ambient_clock_format == xb.ambient_clock_format
        && xa.ambient_clock_only == xb.ambient_clock_only
        && xa.ambient_position == xb.ambient_position
        && xa.follow_wallpaper_accent == xb.follow_wallpaper_accent
        && xa.live_backdrop_refresh == xb.live_backdrop_refresh
        && xa.live_backdrop_interval_ms == xb.live_backdrop_interval_ms
        && xa.rail_scrub_bubble == xb.rail_scrub_bubble
        && f32_eq(xa.wave_max_offset_px, xb.wave_max_offset_px)
        && f32_eq(xa.wave_sigma_px, xb.wave_sigma_px)
        && a.music.enabled == b.music.enabled
        && a.music.spectrum_enabled == b.music.spectrum_enabled)
}

/// 判断配置变更是否需要后台重新扫描应用与图标。
///
/// 仅在应用来源、图标风格、自定义快捷方式、收藏、文件夹或覆写（含别名/自选图标）变更时返回 `true`；
/// 单纯修改主题、玻璃三档、高光、气泡、触发区、松手缓冲、黑名单、空桌面时钟、省电或语言时返回 `false`。
pub fn needs_app_rescan(old: &AppConfig, new: &AppConfig) -> bool {
    let icon_changed = old.appearance.normalize_icons != new.appearance.normalize_icons
        || old.appearance.icon_style != new.appearance.icon_style;
    icon_changed
        || !filters_eq(&old.filters, &new.filters)
        || !slice_eq(&old.custom_apps, &new.custom_apps, custom_app_eq)
        || !favorites_eq(&old.favorites, &new.favorites)
        || !slice_eq(&old.folders, &new.folders, folder_eq)
        || old.overrides.len() != new.overrides.len()
        || old
            .overrides
            .iter()
            .zip(new.overrides.iter())
            .any(|((ka, va), (kb, vb))| ka != kb || !override_eq(va, vb))
}

/// 穷举解构对比 `AppConfig` 全字段，确保未来新增字段时由编译器强制同步校验。
pub fn config_eq(a: &AppConfig, b: &AppConfig) -> bool {
    let AppConfig {
        config_version: cv_a,
        onboarding_completed: ob_a,
        diagnostic_logging: dl_a,
        edge: e_a,
        appearance: ap_a,
        favorites: fav_a,
        custom_apps: ca_a,
        folders: fl_a,
        filters: fi_a,
        overrides: ov_a,
        music: mu_a,
        updates: up_a,
    } = a;
    let AppConfig {
        config_version: cv_b,
        onboarding_completed: ob_b,
        diagnostic_logging: dl_b,
        edge: e_b,
        appearance: ap_b,
        favorites: fav_b,
        custom_apps: ca_b,
        folders: fl_b,
        filters: fi_b,
        overrides: ov_b,
        music: mu_b,
        updates: up_b,
    } = b;
    cv_a == cv_b
        && ob_a == ob_b
        && dl_a == dl_b
        && edge_eq(e_a, e_b)
        && appearance_eq(ap_a, ap_b)
        && favorites_eq(fav_a, fav_b)
        && slice_eq(ca_a, ca_b, custom_app_eq)
        && slice_eq(fl_a, fl_b, folder_eq)
        && filters_eq(fi_a, fi_b)
        && mu_a == mu_b
        && up_a == up_b
        && ov_a.len() == ov_b.len()
        && ov_a
            .iter()
            .zip(ov_b.iter())
            .all(|((ka, va), (kb, vb))| ka == kb && override_eq(va, vb))
}

fn slice_eq<T>(a: &[T], b: &[T], eq: fn(&T, &T) -> bool) -> bool {
    a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| eq(x, y))
}

fn edge_eq(a: &EdgeConfig, b: &EdgeConfig) -> bool {
    let EdgeConfig {
        side: s_a, primary_monitor_only: p_a, trigger_width_px: w_a, vertical_range: vr_a,
        release_guard_ms: rg_a, hover_delay_ms: h_a, auto_hide_delay_ms: ah_a,
        cooldown_after_launch_ms: c_a, ignore_fullscreen: ig_a, fullscreen_blacklist: bl_a,
        hotkey: hk_a, hotkey_enabled: hke_a, switch_to_running: sr_a,
    } = a;
    let EdgeConfig {
        side: s_b, primary_monitor_only: p_b, trigger_width_px: w_b, vertical_range: vr_b,
        release_guard_ms: rg_b, hover_delay_ms: h_b, auto_hide_delay_ms: ah_b,
        cooldown_after_launch_ms: c_b, ignore_fullscreen: ig_b, fullscreen_blacklist: bl_b,
        hotkey: hk_b, hotkey_enabled: hke_b, switch_to_running: sr_b,
    } = b;
    s_a == s_b && p_a == p_b && w_a == w_b && f32_eq(vr_a[0], vr_b[0]) && f32_eq(vr_a[1], vr_b[1])
        && rg_a == rg_b && h_a == h_b && ah_a == ah_b && c_a == c_b && ig_a == ig_b
        && bl_a == bl_b && hk_a == hk_b && hke_a == hke_b && sr_a == sr_b
}

fn appearance_eq(a: &AppearanceConfig, b: &AppearanceConfig) -> bool {
    let AppearanceConfig {
        theme: t_a, language: l_a, scrim_max_opacity: so_a, normalize_icons: ni_a,
        icon_style: is_a, list_density: ld_a, glass_density: gd_a, glass_reflection: gr_a,
        reduce_motion: rm_a, desktop_ambient: da_a, ambient_clock_format: cf_a,
        ambient_clock_only: co_a, ambient_position: ap_a, follow_wallpaper_accent: wa_a,
        live_backdrop_refresh: lr_a, live_backdrop_interval_ms: li_a, auto_power_saver: ps_a,
        rail_scrub_bubble: rb_a, wave_max_offset_px: wm_a, wave_sigma_px: ws_a,
        folder_hover_delay_ms: fh_a, exit_lock_ms: el_a,
    } = a;
    let AppearanceConfig {
        theme: t_b, language: l_b, scrim_max_opacity: so_b, normalize_icons: ni_b,
        icon_style: is_b, list_density: ld_b, glass_density: gd_b, glass_reflection: gr_b,
        reduce_motion: rm_b, desktop_ambient: da_b, ambient_clock_format: cf_b,
        ambient_clock_only: co_b, ambient_position: ap_b, follow_wallpaper_accent: wa_b,
        live_backdrop_refresh: lr_b, live_backdrop_interval_ms: li_b, auto_power_saver: ps_b,
        rail_scrub_bubble: rb_b, wave_max_offset_px: wm_b, wave_sigma_px: ws_b,
        folder_hover_delay_ms: fh_b, exit_lock_ms: el_b,
    } = b;
    t_a == t_b && l_a == l_b && f32_eq(*so_a, *so_b) && ni_a == ni_b && is_a == is_b
        && ld_a == ld_b && gd_a == gd_b && gr_a == gr_b && rm_a == rm_b && da_a == da_b
        && cf_a == cf_b && co_a == co_b && ap_a == ap_b && wa_a == wa_b && lr_a == lr_b
        && li_a == li_b && ps_a == ps_b && rb_a == rb_b && f32_eq(*wm_a, *wm_b)
        && f32_eq(*ws_a, *ws_b) && fh_a == fh_b && el_a == el_b
}

fn favorites_eq(a: &FavoritesConfig, b: &FavoritesConfig) -> bool {
    let FavoritesConfig { apps: a_apps } = a;
    let FavoritesConfig { apps: b_apps } = b;
    a_apps == b_apps
}

fn custom_app_eq(a: &CustomAppConfig, b: &CustomAppConfig) -> bool {
    let CustomAppConfig {
        name: na,
        path: pa,
        args: aa,
        working_dir: wa,
        run_as_admin: ra,
    } = a;
    let CustomAppConfig {
        name: nb,
        path: pb,
        args: ab,
        working_dir: wb,
        run_as_admin: rb,
    } = b;
    na == nb && pa == pb && aa == ab && wa == wb && ra == rb
}

fn folder_eq(a: &FolderConfig, b: &FolderConfig) -> bool {
    let FolderConfig {
        name: na, kind: ka, path: pa, app_names: aa, max_items: ma, sort_by: sa,
    } = a;
    let FolderConfig {
        name: nb, kind: kb, path: pb, app_names: ab, max_items: mb, sort_by: sb,
    } = b;
    na == nb && ka == kb && pa == pb && aa == ab && ma == mb && sa == sb
}

fn filters_eq(a: &FiltersConfig, b: &FiltersConfig) -> bool {
    let FiltersConfig {
        source: sa, include_uwp: ia, exclude_keywords: ea, hidden_apps: ha,
    } = a;
    let FiltersConfig {
        source: sb, include_uwp: ib, exclude_keywords: eb, hidden_apps: hb,
    } = b;
    sa == sb && ia == ib && ea == eb && ha == hb
}

fn override_eq(a: &OverrideEntry, b: &OverrideEntry) -> bool {
    let OverrideEntry {
        display_name: da, letter: la, aliases: aa, custom_icon: ca,
    } = a;
    let OverrideEntry {
        display_name: db, letter: lb, aliases: ab, custom_icon: cb,
    } = b;
    da == db && la == lb && aa == ab && ca == cb
}
