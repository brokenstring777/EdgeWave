use super::TrayAction;
use crate::core::ambient_clock::AmbientClockFormat;
use crate::core::config::{
    LiveBackdropIntervalPreset, SensitivityPreset, TriggerZonePreset,
};
use crate::core::i18n::LanguagePref;
use crate::core::layout::PanelSide;
use crate::core::qyin_glass::{GlassDensity, GlassReflection};

pub(super) const CMD_SHOW: usize = 1001;
pub(super) const CMD_PAUSE: usize = 1002;
pub(super) const CMD_TEMP_PAUSE: usize = 1065;
pub(super) const CMD_TOGGLE_HOTKEY: usize = 1003;
pub(super) const CMD_CHANGE_HOTKEY: usize = 1004;
pub(super) const CMD_ADD_FAV: usize = 1005;
pub(super) const CMD_ADD_PANEL: usize = 1006;
pub(super) const CMD_ADD_FOLDER: usize = 1007;
pub(super) const CMD_TOGGLE_GLASS: usize = 1008;
pub(super) const CMD_TOGGLE_AMBIENT: usize = 1010;
pub(super) const CMD_TOGGLE_ACCENT: usize = 1011;
pub(super) const CMD_TOGGLE_UWP: usize = 1012;
pub(super) const CMD_MODE_DESKTOP: usize = 1017;
pub(super) const CMD_MODE_APPS: usize = 1018;
pub(super) const CMD_RESCAN: usize = 1013;
pub(super) const CMD_OPEN_CONFIG: usize = 1014;
pub(super) const CMD_AUTOSTART: usize = 1015;
pub(super) const CMD_EXIT: usize = 1016;
pub(super) const CMD_UNHIDE_ALL: usize = 1020;
pub(super) const CMD_DENSITY_MINIMAL: usize = 1030;
pub(super) const CMD_DENSITY_BALANCED: usize = 1031;
pub(super) const CMD_DENSITY_CRYSTAL: usize = 1032;
pub(super) const CMD_REFL_CRYSTAL: usize = 1035;
pub(super) const CMD_REFL_SOFT: usize = 1036;
pub(super) const CMD_REFL_SUBTLE: usize = 1037;
pub(super) const CMD_SIDE_LEFT: usize = 1040;
pub(super) const CMD_SIDE_RIGHT: usize = 1041;
pub(super) const CMD_THEME_AUTO: usize = 1045;
pub(super) const CMD_THEME_LIGHT: usize = 1046;
pub(super) const CMD_THEME_DARK: usize = 1047;
pub(super) const CMD_TOGGLE_FULLSCREEN: usize = 1048;
pub(super) const CMD_OPEN_LOGS_DIR: usize = 1049;
pub(super) const CMD_LIVE_OFF: usize = 1050;
pub(super) const CMD_LANG_AUTO: usize = 1051;
pub(super) const CMD_LANG_ZH: usize = 1052;
pub(super) const CMD_LANG_EN: usize = 1053;
pub(super) const CMD_MONITOR_ALL: usize = 1054;
pub(super) const CMD_MONITOR_PRIMARY: usize = 1055;
pub(super) const CMD_SENS_FAST: usize = 1056;
pub(super) const CMD_SENS_STANDARD: usize = 1057;
pub(super) const CMD_SENS_GUARDED: usize = 1058;
pub(super) const CMD_BLACKLIST_TOGGLE_FG: usize = 1059;
pub(super) const CMD_BLACKLIST_CLEAR: usize = 1060;
pub(super) const CMD_LIVE_INT_FAST: usize = 1061;
pub(super) const CMD_LIVE_INT_ULTRA: usize = 1078;
pub(super) const CMD_LIVE_INT_STANDARD: usize = 1062;
pub(super) const CMD_LIVE_INT_ECO: usize = 1063;
pub(super) const CMD_TOGGLE_RAIL_BUBBLE: usize = 1064;
pub(super) const CMD_TRIGGER_ZONE_STANDARD: usize = 1066;
pub(super) const CMD_TRIGGER_ZONE_CENTER: usize = 1067;
pub(super) const CMD_TOGGLE_AMBIENT_CLOCK_ONLY: usize = 1068;
pub(super) const CMD_AMBIENT_CLOCK_AUTO: usize = 1069;
pub(super) const CMD_AMBIENT_CLOCK_24H: usize = 1070;
pub(super) const CMD_AMBIENT_CLOCK_12H: usize = 1071;
pub(super) const CMD_TOGGLE_AUTO_POWER_SAVER: usize = 1072;
pub(super) const CMD_BACKUP_EXPORT: usize = 1073;
pub(super) const CMD_BACKUP_IMPORT: usize = 1074;
pub(super) const CMD_BACKUP_RESTORE: usize = 1075;
pub(super) const CMD_BACKUP_CHECK_PATHS: usize = 1076;
pub(super) const CMD_OPEN_SETTINGS: usize = 1077;
pub(super) const CMD_CHECK_UPDATES: usize = 1079;
pub(super) const CMD_UNHIDE_BASE: usize = 2000;
pub(super) const MAX_UNHIDE_MENU_ITEMS: usize = 200;
pub(super) const CMD_REMOVE_CUSTOM_BASE: usize = 2300;
pub(super) const MAX_CUSTOM_MENU_ITEMS: usize = 200;
pub(super) const CMD_BLACKLIST_REMOVE_BASE: usize = 2600;
pub(super) const MAX_BLACKLIST_MENU_ITEMS: usize = 100;

pub(super) fn map_command(
    cmd: usize,
    shown_hidden_count: usize,
    shown_custom_count: usize,
    shown_blacklist_count: usize,
) -> Option<TrayAction> {
    match cmd {
        CMD_SHOW => Some(TrayAction::ShowPanel),
        CMD_PAUSE => Some(TrayAction::TogglePause),
        CMD_TEMP_PAUSE => Some(TrayAction::ToggleTemporaryPause),
        CMD_TOGGLE_FULLSCREEN => Some(TrayAction::ToggleIgnoreFullscreen),
        CMD_TOGGLE_HOTKEY => Some(TrayAction::ToggleHotkey),
        CMD_CHANGE_HOTKEY => Some(TrayAction::ChangeHotkey),
        CMD_ADD_FAV => Some(TrayAction::AddShortcutToFavorites),
        CMD_ADD_PANEL => Some(TrayAction::AddShortcutToPanel),
        CMD_ADD_FOLDER => Some(TrayAction::AddFolder),
        CMD_THEME_AUTO => Some(TrayAction::SetTheme("auto")),
        CMD_THEME_LIGHT => Some(TrayAction::SetTheme("light")),
        CMD_THEME_DARK => Some(TrayAction::SetTheme("dark")),
        CMD_DENSITY_MINIMAL => Some(TrayAction::SetGlassDensity(GlassDensity::Minimal)),
        CMD_DENSITY_BALANCED => Some(TrayAction::SetGlassDensity(GlassDensity::Balanced)),
        CMD_DENSITY_CRYSTAL => Some(TrayAction::SetGlassDensity(GlassDensity::Crystal)),
        CMD_REFL_CRYSTAL => Some(TrayAction::SetGlassReflection(GlassReflection::Crystal)),
        CMD_REFL_SOFT => Some(TrayAction::SetGlassReflection(GlassReflection::Soft)),
        CMD_REFL_SUBTLE => Some(TrayAction::SetGlassReflection(GlassReflection::Subtle)),
        CMD_TOGGLE_GLASS => Some(TrayAction::ToggleLiquidGlassIcons),
        CMD_TOGGLE_RAIL_BUBBLE => Some(TrayAction::ToggleRailScrubBubble),
        CMD_TOGGLE_AUTO_POWER_SAVER => Some(TrayAction::ToggleAutoPowerSaver),
        CMD_TOGGLE_AMBIENT => Some(TrayAction::ToggleDesktopAmbient),
        CMD_TOGGLE_AMBIENT_CLOCK_ONLY => Some(TrayAction::ToggleAmbientClockOnly),
        CMD_AMBIENT_CLOCK_AUTO => Some(TrayAction::SetAmbientClockFormat(
            AmbientClockFormat::Auto,
        )),
        CMD_AMBIENT_CLOCK_24H => Some(TrayAction::SetAmbientClockFormat(
            AmbientClockFormat::H24,
        )),
        CMD_AMBIENT_CLOCK_12H => Some(TrayAction::SetAmbientClockFormat(
            AmbientClockFormat::H12,
        )),
        CMD_TOGGLE_ACCENT => Some(TrayAction::ToggleWallpaperAccent),
        CMD_LIVE_OFF => Some(TrayAction::SetLiveBackdropMode(None)),
        CMD_LIVE_INT_FAST => Some(TrayAction::SetLiveBackdropMode(Some(
            LiveBackdropIntervalPreset::Fast,
        ))),
        CMD_LIVE_INT_ULTRA => Some(TrayAction::SetLiveBackdropMode(Some(
            LiveBackdropIntervalPreset::Ultra,
        ))),
        CMD_LIVE_INT_STANDARD => Some(TrayAction::SetLiveBackdropMode(Some(
            LiveBackdropIntervalPreset::Standard,
        ))),
        CMD_LIVE_INT_ECO => Some(TrayAction::SetLiveBackdropMode(Some(
            LiveBackdropIntervalPreset::Eco,
        ))),
        CMD_MODE_DESKTOP => Some(TrayAction::SetDesktopMode),
        CMD_MODE_APPS => Some(TrayAction::SetAppsMode),
        CMD_TOGGLE_UWP => Some(TrayAction::ToggleUwp),
        CMD_SIDE_LEFT => Some(TrayAction::SetSide(PanelSide::Left)),
        CMD_SIDE_RIGHT => Some(TrayAction::SetSide(PanelSide::Right)),
        CMD_MONITOR_ALL => Some(TrayAction::SetPrimaryMonitorOnly(false)),
        CMD_MONITOR_PRIMARY => Some(TrayAction::SetPrimaryMonitorOnly(true)),
        CMD_SENS_FAST => Some(TrayAction::SetSensitivityPreset(SensitivityPreset::Fast)),
        CMD_SENS_STANDARD => Some(TrayAction::SetSensitivityPreset(SensitivityPreset::Standard)),
        CMD_SENS_GUARDED => Some(TrayAction::SetSensitivityPreset(SensitivityPreset::Guarded)),
        CMD_TRIGGER_ZONE_STANDARD => Some(TrayAction::SetTriggerZonePreset(
            TriggerZonePreset::Standard,
        )),
        CMD_TRIGGER_ZONE_CENTER => Some(TrayAction::SetTriggerZonePreset(
            TriggerZonePreset::CenterGuarded,
        )),
        CMD_BLACKLIST_TOGGLE_FG => Some(TrayAction::ToggleForegroundBlacklist),
        CMD_BLACKLIST_CLEAR => Some(TrayAction::ClearBlacklist),
        CMD_LANG_AUTO => Some(TrayAction::SetLanguage(LanguagePref::Auto)),
        CMD_LANG_ZH => Some(TrayAction::SetLanguage(LanguagePref::ZhCn)),
        CMD_LANG_EN => Some(TrayAction::SetLanguage(LanguagePref::EnUs)),
        CMD_RESCAN => Some(TrayAction::Rescan),
        CMD_OPEN_CONFIG => Some(TrayAction::OpenConfig),
        CMD_OPEN_LOGS_DIR => Some(TrayAction::OpenLogsDir),
        CMD_BACKUP_EXPORT => Some(TrayAction::ExportConfigBackup),
        CMD_BACKUP_IMPORT => Some(TrayAction::ImportConfigBackup),
        CMD_BACKUP_RESTORE => Some(TrayAction::RestorePreImportBackup),
        CMD_BACKUP_CHECK_PATHS => Some(TrayAction::CheckMissingPaths),
        CMD_UNHIDE_ALL => Some(TrayAction::UnhideAllApps),
        c if (CMD_UNHIDE_BASE..CMD_UNHIDE_BASE + shown_hidden_count).contains(&c) => {
            Some(TrayAction::UnhideApp(c - CMD_UNHIDE_BASE))
        }
        c if (CMD_REMOVE_CUSTOM_BASE..CMD_REMOVE_CUSTOM_BASE + shown_custom_count).contains(&c) => {
            Some(TrayAction::RemoveCustomApp(c - CMD_REMOVE_CUSTOM_BASE))
        }
        c if (CMD_BLACKLIST_REMOVE_BASE..CMD_BLACKLIST_REMOVE_BASE + shown_blacklist_count)
            .contains(&c) =>
        {
            Some(TrayAction::RemoveBlacklistItem(c - CMD_BLACKLIST_REMOVE_BASE))
        }
        CMD_AUTOSTART => Some(TrayAction::ToggleAutostart),
        CMD_OPEN_SETTINGS => Some(TrayAction::OpenSettings),
        CMD_CHECK_UPDATES => Some(TrayAction::CheckUpdates),
        CMD_EXIT => Some(TrayAction::Exit),
        _ => None,
    }
}
