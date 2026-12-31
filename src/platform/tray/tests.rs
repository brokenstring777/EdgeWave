use super::commands::*;
use super::TrayAction;
use crate::core::config::{
    LiveBackdropIntervalPreset, SensitivityPreset, TriggerZonePreset,
};
use crate::core::i18n::LanguagePref;
use crate::core::layout::PanelSide;
use crate::core::qyin_glass::{GlassDensity, GlassReflection};

/// 经函数调用取命令 ID，避免常量折叠触发 clippy 的常量断言 lint。
fn tray_cmd_id(cmd: usize) -> usize {
    cmd
}

#[test]
fn map_command_covers_submenus_and_hidden_bounds() {
    assert_eq!(
        map_command(CMD_DENSITY_MINIMAL, 0, 0, 0),
        Some(TrayAction::SetGlassDensity(GlassDensity::Minimal))
    );
    assert_eq!(
        map_command(CMD_DENSITY_BALANCED, 0, 0, 0),
        Some(TrayAction::SetGlassDensity(GlassDensity::Balanced))
    );
    assert_eq!(
        map_command(CMD_DENSITY_CRYSTAL, 0, 0, 0),
        Some(TrayAction::SetGlassDensity(GlassDensity::Crystal))
    );
    assert_eq!(
        map_command(CMD_REFL_CRYSTAL, 0, 0, 0),
        Some(TrayAction::SetGlassReflection(GlassReflection::Crystal))
    );
    assert_eq!(
        map_command(CMD_REFL_SOFT, 0, 0, 0),
        Some(TrayAction::SetGlassReflection(GlassReflection::Soft))
    );
    assert_eq!(
        map_command(CMD_REFL_SUBTLE, 0, 0, 0),
        Some(TrayAction::SetGlassReflection(GlassReflection::Subtle))
    );
    assert_eq!(
        map_command(CMD_SIDE_LEFT, 0, 0, 0),
        Some(TrayAction::SetSide(PanelSide::Left))
    );
    assert_eq!(
        map_command(CMD_SIDE_RIGHT, 0, 0, 0),
        Some(TrayAction::SetSide(PanelSide::Right))
    );
    assert_eq!(
        map_command(CMD_MONITOR_ALL, 0, 0, 0),
        Some(TrayAction::SetPrimaryMonitorOnly(false))
    );
    assert_eq!(
        map_command(CMD_MONITOR_PRIMARY, 0, 0, 0),
        Some(TrayAction::SetPrimaryMonitorOnly(true))
    );
    assert_eq!(
        map_command(CMD_SENS_FAST, 0, 0, 0),
        Some(TrayAction::SetSensitivityPreset(SensitivityPreset::Fast))
    );
    assert_eq!(
        map_command(CMD_SENS_STANDARD, 0, 0, 0),
        Some(TrayAction::SetSensitivityPreset(SensitivityPreset::Standard))
    );
    assert_eq!(
        map_command(CMD_SENS_GUARDED, 0, 0, 0),
        Some(TrayAction::SetSensitivityPreset(SensitivityPreset::Guarded))
    );
    assert_eq!(
        map_command(CMD_TRIGGER_ZONE_STANDARD, 0, 0, 0),
        Some(TrayAction::SetTriggerZonePreset(TriggerZonePreset::Standard))
    );
    assert_eq!(
        map_command(CMD_TRIGGER_ZONE_CENTER, 0, 0, 0),
        Some(TrayAction::SetTriggerZonePreset(
            TriggerZonePreset::CenterGuarded
        ))
    );
    assert_eq!(
        map_command(CMD_TEMP_PAUSE, 0, 0, 0),
        Some(TrayAction::ToggleTemporaryPause)
    );
    assert_eq!(
        map_command(CMD_BLACKLIST_TOGGLE_FG, 0, 0, 0),
        Some(TrayAction::ToggleForegroundBlacklist)
    );
    assert_eq!(
        map_command(CMD_BLACKLIST_CLEAR, 0, 0, 0),
        Some(TrayAction::ClearBlacklist)
    );
    assert_eq!(
        map_command(CMD_THEME_AUTO, 0, 0, 0),
        Some(TrayAction::SetTheme("auto"))
    );
    assert_eq!(
        map_command(CMD_THEME_LIGHT, 0, 0, 0),
        Some(TrayAction::SetTheme("light"))
    );
    assert_eq!(
        map_command(CMD_THEME_DARK, 0, 0, 0),
        Some(TrayAction::SetTheme("dark"))
    );
    assert_eq!(
        map_command(CMD_TOGGLE_FULLSCREEN, 0, 0, 0),
        Some(TrayAction::ToggleIgnoreFullscreen)
    );
    assert_eq!(
        map_command(CMD_OPEN_LOGS_DIR, 0, 0, 0),
        Some(TrayAction::OpenLogsDir)
    );
    assert_eq!(
        map_command(CMD_LIVE_OFF, 0, 0, 0),
        Some(TrayAction::SetLiveBackdropMode(None))
    );
    assert_eq!(
        map_command(CMD_LIVE_INT_FAST, 0, 0, 0),
        Some(TrayAction::SetLiveBackdropMode(Some(
            LiveBackdropIntervalPreset::Fast
        )))
    );
    assert_eq!(
        map_command(CMD_LIVE_INT_ULTRA, 0, 0, 0),
        Some(TrayAction::SetLiveBackdropMode(Some(
            LiveBackdropIntervalPreset::Ultra
        )))
    );
    assert_eq!(tray_cmd_id(CMD_LIVE_INT_ULTRA), 1078);
    assert_eq!(
        map_command(CMD_LIVE_INT_STANDARD, 0, 0, 0),
        Some(TrayAction::SetLiveBackdropMode(Some(
            LiveBackdropIntervalPreset::Standard
        )))
    );
    assert_eq!(
        map_command(CMD_LIVE_INT_ECO, 0, 0, 0),
        Some(TrayAction::SetLiveBackdropMode(Some(
            LiveBackdropIntervalPreset::Eco
        )))
    );
    assert_eq!(
        map_command(CMD_TOGGLE_RAIL_BUBBLE, 0, 0, 0),
        Some(TrayAction::ToggleRailScrubBubble)
    );
    assert_eq!(
        map_command(CMD_LANG_AUTO, 0, 0, 0),
        Some(TrayAction::SetLanguage(LanguagePref::Auto))
    );
    assert_eq!(
        map_command(CMD_LANG_ZH, 0, 0, 0),
        Some(TrayAction::SetLanguage(LanguagePref::ZhCn))
    );
    assert_eq!(
        map_command(CMD_LANG_EN, 0, 0, 0),
        Some(TrayAction::SetLanguage(LanguagePref::EnUs))
    );
    assert_eq!(
        map_command(CMD_UNHIDE_BASE, 2, 0, 0),
        Some(TrayAction::UnhideApp(0))
    );
    assert_eq!(
        map_command(CMD_UNHIDE_BASE + 1, 2, 0, 0),
        Some(TrayAction::UnhideApp(1))
    );
    assert_eq!(map_command(CMD_UNHIDE_BASE + 2, 2, 0, 0), None);
    assert_eq!(
        map_command(CMD_UNHIDE_ALL, 2, 0, 0),
        Some(TrayAction::UnhideAllApps)
    );
}

#[test]
fn map_command_covers_remove_custom_and_blacklist_bounds_without_overlap() {
    const { assert!(CMD_UNHIDE_BASE + MAX_UNHIDE_MENU_ITEMS <= CMD_REMOVE_CUSTOM_BASE) };
    const { assert!(CMD_REMOVE_CUSTOM_BASE + MAX_CUSTOM_MENU_ITEMS <= CMD_BLACKLIST_REMOVE_BASE) };
    assert_eq!(map_command(CMD_REMOVE_CUSTOM_BASE, 0, 0, 0), None);
    assert_eq!(
        map_command(
            CMD_REMOVE_CUSTOM_BASE - 1,
            MAX_UNHIDE_MENU_ITEMS,
            MAX_CUSTOM_MENU_ITEMS,
            0
        ),
        None
    );
    assert_eq!(
        map_command(
            CMD_UNHIDE_BASE + MAX_UNHIDE_MENU_ITEMS - 1,
            MAX_UNHIDE_MENU_ITEMS,
            MAX_CUSTOM_MENU_ITEMS,
            0
        ),
        Some(TrayAction::UnhideApp(MAX_UNHIDE_MENU_ITEMS - 1))
    );
    assert_eq!(
        map_command(
            CMD_REMOVE_CUSTOM_BASE,
            MAX_UNHIDE_MENU_ITEMS,
            MAX_CUSTOM_MENU_ITEMS,
            0
        ),
        Some(TrayAction::RemoveCustomApp(0))
    );
    assert_eq!(
        map_command(CMD_REMOVE_CUSTOM_BASE + 1, 2, 2, 0),
        Some(TrayAction::RemoveCustomApp(1))
    );
    assert_eq!(map_command(CMD_REMOVE_CUSTOM_BASE + 2, 2, 2, 0), None);
    assert_eq!(
        map_command(
            CMD_REMOVE_CUSTOM_BASE + MAX_CUSTOM_MENU_ITEMS - 1,
            0,
            MAX_CUSTOM_MENU_ITEMS,
            0
        ),
        Some(TrayAction::RemoveCustomApp(MAX_CUSTOM_MENU_ITEMS - 1))
    );
    assert_eq!(
        map_command(
            CMD_REMOVE_CUSTOM_BASE + MAX_CUSTOM_MENU_ITEMS,
            0,
            MAX_CUSTOM_MENU_ITEMS,
            0
        ),
        None
    );
    assert_eq!(map_command(CMD_BLACKLIST_REMOVE_BASE, 0, 0, 0), None);
    assert_eq!(
        map_command(
            CMD_BLACKLIST_REMOVE_BASE - 1,
            0,
            MAX_CUSTOM_MENU_ITEMS,
            MAX_BLACKLIST_MENU_ITEMS
        ),
        None
    );
    assert_eq!(
        map_command(CMD_BLACKLIST_REMOVE_BASE, 0, 0, 2),
        Some(TrayAction::RemoveBlacklistItem(0))
    );
    assert_eq!(
        map_command(CMD_BLACKLIST_REMOVE_BASE + 1, 0, 0, 2),
        Some(TrayAction::RemoveBlacklistItem(1))
    );
    assert_eq!(map_command(CMD_BLACKLIST_REMOVE_BASE + 2, 0, 0, 2), None);
    assert_eq!(
        map_command(
            CMD_BLACKLIST_REMOVE_BASE + MAX_BLACKLIST_MENU_ITEMS - 1,
            0,
            0,
            MAX_BLACKLIST_MENU_ITEMS
        ),
        Some(TrayAction::RemoveBlacklistItem(
            MAX_BLACKLIST_MENU_ITEMS - 1
        ))
    );
    assert_eq!(
        map_command(
            CMD_BLACKLIST_REMOVE_BASE + MAX_BLACKLIST_MENU_ITEMS,
            0,
            0,
            MAX_BLACKLIST_MENU_ITEMS
        ),
        None
    );
}

fn has_cjk_or_fullwidth(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            '\u{3000}'..='\u{303F}'
                | '\u{3400}'..='\u{4DBF}'
                | '\u{4E00}'..='\u{9FFF}'
                | '\u{F900}'..='\u{FAFF}'
                | '\u{FF00}'..='\u{FFEF}'
        )
    })
}

#[test]
fn english_tray_top_level_and_submenus_are_compact_and_cjk_clean() {
    use crate::core::i18n::{texts, UiLang};

    let t = texts(UiLang::EnUs);
    let top_level = [
        t.tray_show.to_string(),
        t.tray_pause.to_string(),
        t.tray_hotkey_submenu.to_string(),
        UiLang::EnUs.tray_quiet_list_root(99),
        t.tray_content_submenu.to_string(),
        t.tray_source_submenu.to_string(),
        t.tray_appearance_submenu.to_string(),
        t.tray_edge_submenu.to_string(),
        t.tray_system_submenu.to_string(),
        t.tray_exit.to_string(),
    ];
    assert_eq!(top_level.len(), 10);
    for label in &top_level {
        assert!(!label.trim().is_empty());
        assert!(!has_cjk_or_fullwidth(label), "unexpected CJK in {label:?}");
        assert!(
            label.chars().count() <= 32,
            "top-level tray label too wide: {label:?} ({} chars)",
            label.chars().count()
        );
    }

    let whitelist = [t.tray_language_submenu, t.tray_language_zh];
    let submenu_static = [
        t.tray_change_hotkey,
        t.tray_fullscreen_quiet,
        t.tray_quiet_list_empty_hint,
        t.tray_add_shortcut_favorites,
        t.tray_add_shortcut_panel,
        t.tray_add_folder,
        t.tray_source_desktop,
        t.tray_source_apps,
        t.tray_source_uwp,
        t.tray_theme_submenu,
        t.tray_theme_auto,
        t.tray_theme_light,
        t.tray_theme_dark,
        t.tray_density_submenu,
        t.tray_density_minimal,
        t.tray_density_balanced,
        t.tray_density_crystal,
        t.tray_reflection_submenu,
        t.tray_reflection_crystal,
        t.tray_reflection_soft,
        t.tray_reflection_subtle,
        t.tray_liquid_glass_icons,
        t.tray_rail_scrub_bubble,
        t.tray_wallpaper_accent,
        t.tray_ambient,
        t.tray_live_mode_submenu,
        t.tray_live_mode_off,
        t.tray_live_interval_fast,
        t.tray_live_interval_ultra,
        t.tray_live_interval_standard,
        t.tray_live_interval_eco,
        t.tray_side_left,
        t.tray_side_right,
        t.tray_monitor_all,
        t.tray_monitor_primary,
        t.tray_sens_fast,
        t.tray_sens_standard,
        t.tray_sens_guarded,
        t.tray_trigger_zone_standard,
        t.tray_trigger_zone_center,
        t.tray_temp_pause,
        t.tray_refresh,
        t.tray_open_config,
        t.tray_open_logs,
        t.tray_backup_submenu,
        t.tray_backup_export,
        t.tray_backup_import,
        t.tray_backup_restore,
        t.tray_backup_check_paths,
        t.tray_language_submenu,
        t.tray_language_auto,
        t.tray_language_zh,
        t.tray_language_en,
        t.tray_autostart,
    ];
    for label in submenu_static {
        assert!(!label.trim().is_empty());
        if !whitelist.contains(&label) {
            assert!(!has_cjk_or_fullwidth(label), "unexpected CJK in {label:?}");
        }
        assert!(
            label.chars().count() <= 48,
            "submenu tray label too wide: {label:?} ({} chars)",
            label.chars().count()
        );
    }

    let submenu_formatted = [
        UiLang::EnUs.tray_toggle_hotkey("Ctrl+Shift+Z", true),
        UiLang::EnUs.tray_toggle_hotkey("Alt+Z", false),
        UiLang::EnUs.tray_quiet_list_root(0),
        UiLang::EnUs.tray_quiet_add_fg("WindowsTerminal.exe"),
        UiLang::EnUs.tray_quiet_remove_fg("WindowsTerminal.exe"),
        UiLang::EnUs.tray_quiet_remove_item("WindowsTerminal.exe"),
        UiLang::EnUs.tray_quiet_clear_all(12),
        UiLang::EnUs.tray_remove_custom_root(1),
        UiLang::EnUs.tray_remove_custom_root(12),
        UiLang::EnUs.tray_remove_custom_item("PortableApp", true),
        UiLang::EnUs.tray_restore_hidden_root(12),
        UiLang::EnUs.tray_restore_item("Calculator"),
        UiLang::EnUs.tray_restore_all(12),
        UiLang::EnUs.tray_temp_pause(None),
        UiLang::EnUs.tray_temp_pause(Some(1)),
        UiLang::EnUs.tray_temp_pause(Some(24)),
    ];
    for label in submenu_formatted {
        assert!(!label.trim().is_empty());
        assert!(!has_cjk_or_fullwidth(&label), "unexpected CJK in {label:?}");
        assert!(
            label.chars().count() <= 56,
            "formatted tray label too wide: {label:?} ({} chars)",
            label.chars().count()
        );
    }
}

#[test]
fn map_command_covers_ambient_clock_only_and_format_radios_without_id_overlap() {
    use crate::core::ambient_clock::AmbientClockFormat;
    assert_eq!(
        map_command(CMD_TOGGLE_AMBIENT_CLOCK_ONLY, 0, 0, 0),
        Some(TrayAction::ToggleAmbientClockOnly)
    );
    assert_eq!(
        map_command(CMD_AMBIENT_CLOCK_AUTO, 0, 0, 0),
        Some(TrayAction::SetAmbientClockFormat(AmbientClockFormat::Auto))
    );
    assert_eq!(
        map_command(CMD_AMBIENT_CLOCK_24H, 0, 0, 0),
        Some(TrayAction::SetAmbientClockFormat(AmbientClockFormat::H24))
    );
    assert_eq!(
        map_command(CMD_AMBIENT_CLOCK_12H, 0, 0, 0),
        Some(TrayAction::SetAmbientClockFormat(AmbientClockFormat::H12))
    );
    let mut ids = vec![
        CMD_TOGGLE_AMBIENT,
        CMD_TOGGLE_AMBIENT_CLOCK_ONLY,
        CMD_AMBIENT_CLOCK_AUTO,
        CMD_AMBIENT_CLOCK_24H,
        CMD_AMBIENT_CLOCK_12H,
        CMD_TEMP_PAUSE,
        CMD_TRIGGER_ZONE_STANDARD,
        CMD_TRIGGER_ZONE_CENTER,
        CMD_TOGGLE_AUTO_POWER_SAVER,
    ];
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 9, "tray command ids must stay unique");
}
#[test]
fn map_command_covers_auto_power_saver_toggle() {
    assert_eq!(
        map_command(CMD_TOGGLE_AUTO_POWER_SAVER, 0, 0, 0),
        Some(TrayAction::ToggleAutoPowerSaver)
    );
    // 命令 ID 固定为 1072（经函数调用避免常量折叠断言）。
    assert_eq!(tray_cmd_id(CMD_TOGGLE_AUTO_POWER_SAVER), 1072);
    // 不与其它子菜单命令冲突，且不会被动态区间（隐藏项 / 自定义项 / 黑名单）吞掉。
    assert_ne!(
        map_command(CMD_TOGGLE_AUTO_POWER_SAVER, 5, 5, 5),
        Some(TrayAction::UnhideApp(0))
    );
    assert_ne!(
        map_command(CMD_TOGGLE_AUTO_POWER_SAVER, 5, 5, 5),
        Some(TrayAction::RemoveCustomApp(0))
    );
    assert_ne!(
        map_command(CMD_TOGGLE_AUTO_POWER_SAVER, 5, 5, 5),
        Some(TrayAction::RemoveBlacklistItem(0))
    );
}

#[test]
fn map_command_covers_backup_migration_submenu_without_id_overlap() {
    assert_eq!(
        map_command(CMD_BACKUP_EXPORT, 0, 0, 0),
        Some(TrayAction::ExportConfigBackup)
    );
    assert_eq!(
        map_command(CMD_BACKUP_IMPORT, 0, 0, 0),
        Some(TrayAction::ImportConfigBackup)
    );
    assert_eq!(
        map_command(CMD_BACKUP_RESTORE, 0, 0, 0),
        Some(TrayAction::RestorePreImportBackup)
    );
    assert_eq!(
        map_command(CMD_BACKUP_CHECK_PATHS, 0, 0, 0),
        Some(TrayAction::CheckMissingPaths)
    );
    assert_eq!(tray_cmd_id(CMD_BACKUP_EXPORT), 1073);
    assert_eq!(tray_cmd_id(CMD_BACKUP_IMPORT), 1074);
    assert_eq!(tray_cmd_id(CMD_BACKUP_RESTORE), 1075);
    assert_eq!(tray_cmd_id(CMD_BACKUP_CHECK_PATHS), 1076);
    let mut ids = vec![
        CMD_TOGGLE_AUTO_POWER_SAVER,
        CMD_BACKUP_EXPORT,
        CMD_BACKUP_IMPORT,
        CMD_BACKUP_RESTORE,
        CMD_BACKUP_CHECK_PATHS,
        CMD_UNHIDE_BASE,
        CMD_REMOVE_CUSTOM_BASE,
        CMD_BLACKLIST_REMOVE_BASE,
    ];
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 8, "backup tray command ids must stay unique");
}

#[test]
fn map_command_covers_open_settings_without_id_overlap() {
    use crate::core::i18n::{texts, UiLang};
    assert_eq!(
        map_command(CMD_OPEN_SETTINGS, 0, 0, 0),
        Some(TrayAction::OpenSettings)
    );
    assert_eq!(tray_cmd_id(CMD_OPEN_SETTINGS), 1077);
    assert_eq!(
        map_command(CMD_OPEN_SETTINGS, 10, 10, 10),
        Some(TrayAction::OpenSettings)
    );
    let mut ids = vec![
        CMD_BACKUP_CHECK_PATHS,
        CMD_OPEN_SETTINGS,
        CMD_LIVE_INT_ULTRA,
        CMD_AUTOSTART,
        CMD_EXIT,
        CMD_UNHIDE_BASE,
        CMD_REMOVE_CUSTOM_BASE,
        CMD_BLACKLIST_REMOVE_BASE,
    ];
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 8, "open settings command id must stay unique");
    let zh = texts(UiLang::ZhCn).tray_settings;
    let en = texts(UiLang::EnUs).tray_settings;
    assert_eq!(zh, "设置...");
    assert_eq!(en, "Settings...");
    assert!(!has_cjk_or_fullwidth(en));
}

#[test]
fn map_command_covers_check_updates_with_unique_1079() {
    use crate::core::i18n::{texts, UiLang};
    assert_eq!(
        map_command(CMD_CHECK_UPDATES, 0, 0, 0),
        Some(TrayAction::CheckUpdates)
    );
    assert_eq!(tray_cmd_id(CMD_CHECK_UPDATES), 1079);
    assert_eq!(
        map_command(CMD_CHECK_UPDATES, 10, 10, 10),
        Some(TrayAction::CheckUpdates)
    );
    let mut ids = vec![
        CMD_OPEN_SETTINGS,
        CMD_CHECK_UPDATES,
        CMD_LIVE_INT_ULTRA,
        CMD_AUTOSTART,
        CMD_EXIT,
        CMD_UNHIDE_BASE,
        CMD_REMOVE_CUSTOM_BASE,
        CMD_BLACKLIST_REMOVE_BASE,
    ];
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 8, "check updates command id must stay unique");
    let zh = texts(UiLang::ZhCn).tray_check_updates;
    let en = texts(UiLang::EnUs).tray_check_updates;
    assert_eq!(zh, "检查更新...");
    assert_eq!(en, "Check for Updates...");
    assert!(!has_cjk_or_fullwidth(en));
}
