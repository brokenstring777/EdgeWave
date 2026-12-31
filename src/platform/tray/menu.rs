use super::commands::*;
use super::{TrayAction, TrayMenuState};
use crate::core::config::{
    LiveBackdropIntervalPreset, SensitivityPreset, SourcePreset, TriggerZonePreset,
};
use crate::core::i18n::{self, LanguagePref, UiLang};
use crate::core::layout::PanelSide;
use crate::core::logger;
use crate::core::qyin_glass::{GlassDensity, GlassReflection};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, PostMessageW, SetForegroundWindow,
    TrackPopupMenuEx, HMENU, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING,
    MF_UNCHECKED, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_NULL,
};

struct MenuGuard(HMENU);

impl Drop for MenuGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 菜单句柄由当前结构体独占，析构时销毁。
            unsafe {
                let _ = DestroyMenu(self.0);
            }
        }
    }
}

pub(super) fn show_context_menu(hwnd: HWND, state: &TrayMenuState<'_>) -> Option<TrayAction> {
    let t = i18n::texts(state.ui_lang);
    // SAFETY: 严格遵循 Win32 规范：SetForegroundWindow -> TrackPopupMenuEx -> PostMessageW(WM_NULL)。
    unsafe {
        let hmenu = CreatePopupMenu().ok()?;
        let guard = MenuGuard(hmenu);

        append_item(guard.0, CMD_SHOW, t.tray_show);
        append_check(guard.0, CMD_PAUSE, t.tray_pause, state.paused);
        let temp_pause_label = state
            .ui_lang
            .tray_temp_pause(state.temp_pause_remaining_minutes);
        append_item(guard.0, CMD_TEMP_PAUSE, &temp_pause_label);
        let _ = AppendMenuW(guard.0, MF_SEPARATOR, 0, None);

        let hk_text = state.ui_lang.tray_toggle_hotkey(
            state.hotkey_label,
            state.hotkey_enabled && state.hotkey_conflict,
        );
        attach_submenu(guard.0, t.tray_hotkey_submenu, |sub| {
            append_check(sub, CMD_TOGGLE_HOTKEY, &hk_text, state.hotkey_enabled);
            append_item(sub, CMD_CHANGE_HOTKEY, t.tray_change_hotkey);
        });
        let shown_blacklist_count = state
            .fullscreen_blacklist
            .len()
            .min(MAX_BLACKLIST_MENU_ITEMS);
        let quiet_root = state
            .ui_lang
            .tray_quiet_list_root(state.fullscreen_blacklist.len());
        attach_submenu(guard.0, &quiet_root, |sub| {
            populate_fullscreen_quiet_submenu(sub, state, shown_blacklist_count);
        });
        let shown_custom_count = state.custom_apps.len().min(MAX_CUSTOM_MENU_ITEMS);
        let shown_hidden_count = state.hidden_apps.len().min(MAX_UNHIDE_MENU_ITEMS);
        attach_submenu(guard.0, t.tray_content_submenu, |sub| {
            populate_content_submenu(sub, state, shown_custom_count, shown_hidden_count);
        });
        let _ = AppendMenuW(guard.0, MF_SEPARATOR, 0, None);

        attach_submenu(guard.0, t.tray_source_submenu, |sub| {
            populate_source_submenu(sub, state);
        });
        attach_submenu(guard.0, t.tray_appearance_submenu, |sub| {
            populate_appearance_submenu(sub, state);
        });
        attach_submenu(guard.0, t.tray_edge_submenu, |sub| {
            populate_edge_submenu(sub, state);
        });
        attach_submenu(guard.0, t.tray_system_submenu, |sub| {
            populate_system_submenu(sub, state);
        });
        let _ = AppendMenuW(guard.0, MF_SEPARATOR, 0, None);
        append_item(guard.0, CMD_OPEN_SETTINGS, t.tray_settings);
        let _ = AppendMenuW(guard.0, MF_SEPARATOR, 0, None);
        append_item(guard.0, CMD_EXIT, t.tray_exit);

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);

        let flags = (TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_LEFTALIGN).0;
        let cmd = TrackPopupMenuEx(guard.0, flags, pt.x, pt.y, hwnd, None).0 as usize;
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        map_command(
            cmd,
            shown_hidden_count,
            shown_custom_count,
            shown_blacklist_count,
        )
    }
}

/// # Safety
/// `menu` 必须是由 `CreatePopupMenu` 创建且仍有效的菜单句柄。
unsafe fn append_item(menu: HMENU, id: usize, label: &str) {
    let text = HSTRING::from(label);
    let _ = AppendMenuW(menu, MF_STRING, id, PCWSTR(text.as_ptr()));
}

/// # Safety
/// `menu` 必须是由 `CreatePopupMenu` 创建且仍有效的菜单句柄。
unsafe fn append_disabled(menu: HMENU, label: &str) {
    let text = HSTRING::from(label);
    let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, PCWSTR(text.as_ptr()));
}

/// # Safety
/// `menu` 必须是由 `CreatePopupMenu` 创建且仍有效的菜单句柄。
unsafe fn append_check(menu: HMENU, id: usize, label: &str, checked: bool) {
    let flag = MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED };
    let text = HSTRING::from(label);
    let _ = AppendMenuW(menu, flag, id, PCWSTR(text.as_ptr()));
}

/// 创建二级子菜单并挂载到父菜单；挂载失败或中途返回时由 `MenuGuard` 显式调用 `DestroyMenu`，零泄漏。
///
/// # Safety
/// `parent` 必须是由 `CreatePopupMenu` 创建且仍有效的父菜单句柄。
unsafe fn attach_submenu(parent: HMENU, label: &str, build: impl FnOnce(HMENU)) {
    let Ok(sub) = CreatePopupMenu() else {
        logger::warn(&format!("创建托盘子菜单失败: {label}"));
        return;
    };
    let sub_guard = MenuGuard(sub);
    build(sub_guard.0);
    let text = HSTRING::from(label);
    if AppendMenuW(parent, MF_POPUP, sub_guard.0 .0 as usize, PCWSTR(text.as_ptr())).is_ok() {
        // 挂载成功后子菜单所有权移交父菜单，由父菜单 DestroyMenu 时级联释放。
        std::mem::forget(sub_guard);
    } else {
        logger::warn(&format!("挂载托盘子菜单失败: {label}"));
    }
}

/// # Safety
/// `sub` 必须是由 `CreatePopupMenu` 创建且仍有效的子菜单句柄。
unsafe fn populate_source_submenu(sub: HMENU, state: &TrayMenuState<'_>) {
    let t = i18n::texts(state.ui_lang);
    append_check(
        sub,
        CMD_MODE_DESKTOP,
        t.tray_source_desktop,
        state.source_preset == Some(SourcePreset::Desktop),
    );
    append_check(
        sub,
        CMD_MODE_APPS,
        t.tray_source_apps,
        state.source_preset == Some(SourcePreset::Apps),
    );
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    append_check(
        sub,
        CMD_TOGGLE_UWP,
        t.tray_source_uwp,
        state.uwp_enabled,
    );
}

/// # Safety
/// `sub` 必须是由 `CreatePopupMenu` 创建且仍有效的子菜单句柄。
unsafe fn populate_content_submenu(
    sub: HMENU,
    state: &TrayMenuState<'_>,
    shown_custom_count: usize,
    shown_hidden_count: usize,
) {
    let t = i18n::texts(state.ui_lang);
    append_item(sub, CMD_ADD_FAV, t.tray_add_shortcut_favorites);
    append_item(sub, CMD_ADD_PANEL, t.tray_add_shortcut_panel);
    append_item(sub, CMD_ADD_FOLDER, t.tray_add_folder);
    if !state.custom_apps.is_empty() || !state.hidden_apps.is_empty() {
        let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    }
    if !state.custom_apps.is_empty() {
        let root_label = state.ui_lang.tray_remove_custom_root(state.custom_apps.len());
        attach_submenu(sub, &root_label, |child| {
            populate_custom_apps_submenu(
                child,
                state.custom_apps,
                shown_custom_count,
                state.ui_lang,
            );
        });
    }
    if !state.hidden_apps.is_empty() {
        let root_label = state.ui_lang.tray_restore_hidden_root(state.hidden_apps.len());
        attach_submenu(sub, &root_label, |child| {
            populate_hidden_submenu(
                child,
                state.hidden_apps,
                shown_hidden_count,
                state.ui_lang,
            );
        });
    }
}

/// # Safety
/// `sub` 必须是由 `CreatePopupMenu` 创建且仍有效的子菜单句柄。
unsafe fn populate_system_submenu(sub: HMENU, state: &TrayMenuState<'_>) {
    let t = i18n::texts(state.ui_lang);
    append_item(sub, CMD_RESCAN, t.tray_refresh);
    append_item(sub, CMD_CHECK_UPDATES, t.tray_check_updates);
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    append_item(sub, CMD_OPEN_CONFIG, t.tray_open_config);
    append_item(sub, CMD_OPEN_LOGS_DIR, t.tray_open_logs);
    attach_submenu(sub, t.tray_backup_submenu, |child| {
        populate_backup_submenu(child, state);
    });
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    append_check(
        sub,
        CMD_TOGGLE_AUTO_POWER_SAVER,
        t.tray_auto_power_saver,
        state.auto_power_saver,
    );
    attach_submenu(sub, t.tray_language_submenu, |child| {
        populate_language_submenu(child, state.language_pref, state.ui_lang);
    });
    append_check(
        sub,
        CMD_AUTOSTART,
        t.tray_autostart,
        state.autostart_enabled,
    );
}

/// # Safety
/// `sub` 必须是由 `CreatePopupMenu` 创建且仍有效的子菜单句柄。
unsafe fn populate_backup_submenu(sub: HMENU, state: &TrayMenuState<'_>) {
    let t = i18n::texts(state.ui_lang);
    append_item(sub, CMD_BACKUP_EXPORT, t.tray_backup_export);
    append_item(sub, CMD_BACKUP_IMPORT, t.tray_backup_import);
    if state.has_pre_import_backup {
        append_item(sub, CMD_BACKUP_RESTORE, t.tray_backup_restore);
    } else {
        append_disabled(sub, t.tray_backup_restore);
    }
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    append_item(sub, CMD_BACKUP_CHECK_PATHS, t.tray_backup_check_paths);
}

/// # Safety
/// `sub` 必须是由 `CreatePopupMenu` 创建且仍有效的子菜单句柄。
unsafe fn populate_appearance_submenu(sub: HMENU, state: &TrayMenuState<'_>) {
    let t = i18n::texts(state.ui_lang);
    let theme_norm = match state.theme_mode.trim().to_ascii_lowercase().as_str() {
        "light" => "light",
        "dark" => "dark",
        _ => "auto",
    };
    attach_submenu(sub, t.tray_theme_submenu, |child| {
        append_check(child, CMD_THEME_AUTO, t.tray_theme_auto, theme_norm == "auto");
        append_check(child, CMD_THEME_LIGHT, t.tray_theme_light, theme_norm == "light");
        append_check(child, CMD_THEME_DARK, t.tray_theme_dark, theme_norm == "dark");
    });
    attach_submenu(sub, t.tray_density_submenu, |child| {
        append_check(child, CMD_DENSITY_MINIMAL, t.tray_density_minimal, state.glass_density == GlassDensity::Minimal);
        append_check(child, CMD_DENSITY_BALANCED, t.tray_density_balanced, state.glass_density == GlassDensity::Balanced);
        append_check(child, CMD_DENSITY_CRYSTAL, t.tray_density_crystal, state.glass_density == GlassDensity::Crystal);
    });
    attach_submenu(sub, t.tray_reflection_submenu, |child| {
        append_check(child, CMD_REFL_SUBTLE, t.tray_reflection_subtle, state.glass_reflection == GlassReflection::Subtle);
        append_check(child, CMD_REFL_SOFT, t.tray_reflection_soft, state.glass_reflection == GlassReflection::Soft);
        append_check(child, CMD_REFL_CRYSTAL, t.tray_reflection_crystal, state.glass_reflection == GlassReflection::Crystal);
    });
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    append_check(sub, CMD_TOGGLE_GLASS, t.tray_liquid_glass_icons, state.liquid_glass_icons);
    append_check(sub, CMD_TOGGLE_RAIL_BUBBLE, t.tray_rail_scrub_bubble, state.rail_scrub_bubble);
    append_check(sub, CMD_TOGGLE_ACCENT, t.tray_wallpaper_accent, state.wallpaper_accent);
    attach_submenu(sub, t.tray_ambient_submenu, |child| {
        append_check(child, CMD_TOGGLE_AMBIENT, t.tray_ambient, state.desktop_ambient);
        let _ = AppendMenuW(child, MF_SEPARATOR, 0, None);
        append_check(
            child,
            CMD_TOGGLE_AMBIENT_CLOCK_ONLY,
            t.tray_ambient_clock_only,
            state.ambient_clock_only,
        );
        let _ = AppendMenuW(child, MF_SEPARATOR, 0, None);
        append_check(
            child,
            CMD_AMBIENT_CLOCK_AUTO,
            t.tray_ambient_clock_format_auto,
            state.ambient_clock_format == crate::core::ambient_clock::AmbientClockFormat::Auto,
        );
        append_check(
            child,
            CMD_AMBIENT_CLOCK_24H,
            t.tray_ambient_clock_format_24h,
            state.ambient_clock_format
                == crate::core::ambient_clock::AmbientClockFormat::H24,
        );
        append_check(
            child,
            CMD_AMBIENT_CLOCK_12H,
            t.tray_ambient_clock_format_12h,
            state.ambient_clock_format
                == crate::core::ambient_clock::AmbientClockFormat::H12,
        );
    });
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    let live_on = state.live_backdrop_refresh;
    let live_preset = state.live_backdrop_interval_preset;
    attach_submenu(sub, t.tray_live_mode_submenu, |child| {
        append_check(child, CMD_LIVE_OFF, t.tray_live_mode_off, !live_on);
        append_check(child, CMD_LIVE_INT_ECO, t.tray_live_interval_eco, live_on && live_preset == Some(LiveBackdropIntervalPreset::Eco));
        append_check(child, CMD_LIVE_INT_STANDARD, t.tray_live_interval_standard, live_on && live_preset == Some(LiveBackdropIntervalPreset::Standard));
        append_check(child, CMD_LIVE_INT_FAST, t.tray_live_interval_fast, live_on && live_preset == Some(LiveBackdropIntervalPreset::Fast));
        append_check(child, CMD_LIVE_INT_ULTRA, t.tray_live_interval_ultra, live_on && live_preset == Some(LiveBackdropIntervalPreset::Ultra));
    });
}

/// # Safety
/// `sub` 必须是由 `CreatePopupMenu` 创建且仍有效的子菜单句柄。
unsafe fn populate_edge_submenu(sub: HMENU, state: &TrayMenuState<'_>) {
    let t = i18n::texts(state.ui_lang);
    append_check(
        sub,
        CMD_SIDE_LEFT,
        t.tray_side_left,
        state.panel_side == PanelSide::Left,
    );
    append_check(
        sub,
        CMD_SIDE_RIGHT,
        t.tray_side_right,
        state.panel_side == PanelSide::Right,
    );
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    append_check(
        sub,
        CMD_MONITOR_ALL,
        t.tray_monitor_all,
        !state.primary_monitor_only,
    );
    append_check(
        sub,
        CMD_MONITOR_PRIMARY,
        t.tray_monitor_primary,
        state.primary_monitor_only,
    );
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    append_check(
        sub,
        CMD_SENS_FAST,
        t.tray_sens_fast,
        state.sensitivity_preset == Some(SensitivityPreset::Fast),
    );
    append_check(
        sub,
        CMD_SENS_STANDARD,
        t.tray_sens_standard,
        state.sensitivity_preset == Some(SensitivityPreset::Standard),
    );
    append_check(
        sub,
        CMD_SENS_GUARDED,
        t.tray_sens_guarded,
        state.sensitivity_preset == Some(SensitivityPreset::Guarded),
    );
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    append_check(
        sub,
        CMD_TRIGGER_ZONE_STANDARD,
        t.tray_trigger_zone_standard,
        state.trigger_zone_preset == Some(TriggerZonePreset::Standard),
    );
    append_check(
        sub,
        CMD_TRIGGER_ZONE_CENTER,
        t.tray_trigger_zone_center,
        state.trigger_zone_preset == Some(TriggerZonePreset::CenterGuarded),
    );
}

/// # Safety
/// `sub` 必须是由 `CreatePopupMenu` 创建且仍有效的子菜单句柄。
unsafe fn populate_fullscreen_quiet_submenu(
    sub: HMENU,
    state: &TrayMenuState<'_>,
    shown_blacklist_count: usize,
) {
    let t = i18n::texts(state.ui_lang);
    append_check(
        sub,
        CMD_TOGGLE_FULLSCREEN,
        t.tray_fullscreen_quiet,
        state.ignore_fullscreen,
    );
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    if state.foreground_app_exe.is_none() && state.fullscreen_blacklist.is_empty() {
        append_disabled(sub, t.tray_quiet_list_empty_hint);
        return;
    }
    if let Some(fg) = state.foreground_app_exe {
        let silenced = state
            .fullscreen_blacklist
            .iter()
            .any(|e| e.trim().eq_ignore_ascii_case(fg.trim()));
        let label = if silenced {
            state.ui_lang.tray_quiet_remove_fg(fg)
        } else {
            state.ui_lang.tray_quiet_add_fg(fg)
        };
        append_item(sub, CMD_BLACKLIST_TOGGLE_FG, &label);
    }
    if state.foreground_app_exe.is_some() && !state.fullscreen_blacklist.is_empty() {
        let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    }
    for (idx, exe) in state
        .fullscreen_blacklist
        .iter()
        .take(shown_blacklist_count)
        .enumerate()
    {
        let label = state.ui_lang.tray_quiet_remove_item(exe);
        append_item(sub, CMD_BLACKLIST_REMOVE_BASE + idx, &label);
    }
    if !state.fullscreen_blacklist.is_empty() {
        let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
        let clear_label = state
            .ui_lang
            .tray_quiet_clear_all(state.fullscreen_blacklist.len());
        append_item(sub, CMD_BLACKLIST_CLEAR, &clear_label);
    }
}

/// # Safety
/// `sub` 必须是由 `CreatePopupMenu` 创建且仍有效的子菜单句柄。
unsafe fn populate_language_submenu(sub: HMENU, pref: LanguagePref, ui_lang: UiLang) {
    let t = i18n::texts(ui_lang);
    append_check(
        sub,
        CMD_LANG_AUTO,
        t.tray_language_auto,
        pref == LanguagePref::Auto,
    );
    append_check(
        sub,
        CMD_LANG_ZH,
        t.tray_language_zh,
        pref == LanguagePref::ZhCn,
    );
    append_check(
        sub,
        CMD_LANG_EN,
        t.tray_language_en,
        pref == LanguagePref::EnUs,
    );
}

/// # Safety
/// `sub` 必须是由 `CreatePopupMenu` 创建且仍有效的子菜单句柄。
unsafe fn populate_hidden_submenu(
    sub: HMENU,
    hidden_apps: &[String],
    shown_count: usize,
    lang: UiLang,
) {
    for (idx, name) in hidden_apps.iter().take(shown_count).enumerate() {
        let label = lang.tray_restore_item(name);
        append_item(sub, CMD_UNHIDE_BASE + idx, &label);
    }
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    let all_label = lang.tray_restore_all(hidden_apps.len());
    append_item(sub, CMD_UNHIDE_ALL, &all_label);
}

/// # Safety
/// `sub` 必须是由 `CreatePopupMenu` 创建且仍有效的子菜单句柄。
unsafe fn populate_custom_apps_submenu(
    sub: HMENU,
    custom_apps: &[(String, bool)],
    shown_count: usize,
    lang: UiLang,
) {
    for (idx, (name, is_missing)) in custom_apps.iter().take(shown_count).enumerate() {
        let label = lang.tray_remove_custom_item(name, *is_missing);
        append_item(sub, CMD_REMOVE_CUSTOM_BASE + idx, &label);
    }
}
