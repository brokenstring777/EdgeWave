use super::commands::*;
use super::TrayAction;
use crate::core::config::{LiveBackdropIntervalPreset, SensitivityPreset};
use crate::core::i18n::LanguagePref;
use crate::core::layout::PanelSide;
use crate::core::qyin_glass::{GlassDensity, GlassReflection};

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
        map_command(CMD_TOGGLE_LIVE_BACKDROP, 0, 0, 0),
        Some(TrayAction::ToggleLiveBackdrop)
    );
    assert_eq!(
        map_command(CMD_LIVE_INT_FAST, 0, 0, 0),
        Some(TrayAction::SetLiveBackdropInterval(
            LiveBackdropIntervalPreset::Fast
        ))
    );
    assert_eq!(
        map_command(CMD_LIVE_INT_STANDARD, 0, 0, 0),
        Some(TrayAction::SetLiveBackdropInterval(
            LiveBackdropIntervalPreset::Standard
        ))
    );
    assert_eq!(
        map_command(CMD_LIVE_INT_ECO, 0, 0, 0),
        Some(TrayAction::SetLiveBackdropInterval(
            LiveBackdropIntervalPreset::Eco
        ))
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
