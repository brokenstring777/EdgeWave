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
        && f32_eq(xa.wave_sigma_px, xb.wave_sigma_px))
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
