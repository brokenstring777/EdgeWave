use crate::core::ambient_clock::{AmbientClockFormat, AmbientPosition};
use super::{SettingsPage, ThemeChoice};
use crate::core::config::{
    AppConfig, ListDensity, LiveBackdropIntervalPreset, SensitivityPreset, SourcePreset,
    TriggerZonePreset,
};
use crate::core::i18n::LanguagePref;
use crate::core::icon_normalize::IconStyle;
use crate::core::qyin_glass::{GlassDensity, GlassReflection};

/// 设置面板所有可命中/可聚焦控件的强类型标识。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsHitId {
    NavPage(SettingsPage),
    SideLeft,
    SideRight,
    MonitorAll,
    MonitorPrimary,
    Sensitivity(SensitivityPreset),
    TriggerZone(TriggerZonePreset),
    ReleaseGuardDec,
    ReleaseGuardInc,
    HotkeyToggle,
    HotkeyRecord,
    IgnoreFullscreenToggle,
    BlacklistRemove(usize),
    BlacklistClearAll,
    SourcePreset(SourcePreset),
    IncludeUwpToggle,
    SwitchToRunningToggle,
    AddCustomShortcut,
    AddCustomLink,
    CustomShortcutEditArgs(usize),
    CustomShortcutEditLink(usize),
    CustomShortcutSetWorkingDir(usize),
    CustomShortcutClearWorkingDir(usize),
    CustomShortcutToggleAdmin(usize),
    CustomShortcutRemove(usize),
    AddFolder,
    FolderRemove(usize),
    HiddenAppRestore(usize),
    HiddenAppRestoreAll,
    AliasEdit(String),
    AliasClear(String),
    IconOverrideRestore(String),
    CheckMissingPaths,
    ClearRecentLaunches,
    Theme(ThemeChoice),
    GlassDensity(GlassDensity),
    GlassReflection(GlassReflection),
    IconStyle(IconStyle),
    ListDensity(ListDensity),
    RailScrubBubbleToggle,
    WallpaperAccentToggle,
    MusicEnabledToggle,
    MusicSpectrumToggle,
    DesktopAmbientToggle,
    AmbientPosition(AmbientPosition),
    AmbientClockOnlyToggle,
    AmbientClockFormat(AmbientClockFormat),
    LiveBackdrop(Option<LiveBackdropIntervalPreset>),
    AutoPowerSaverToggle,
    AutostartToggle,
    Language(LanguagePref),
    BackupExport,
    BackupImport,
    BackupRestore,
    OpenDataDir,
    OpenLogsDir,
    UpdateAutoCheckToggle,
    CheckUpdates,
    ApplyUpdate,
    RevealUpdateFile,
    OpenReleasesPage,
    FooterPreview,
    FooterCancel,
    FooterApply,
}

/// 显式分发给设置状态机的用户动作。
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsAction {
    SelectPage(SettingsPage),
    ClickControl(SettingsHitId),
    SetHover(Option<SettingsHitId>),
    SetFocus(Option<SettingsHitId>),
    SetScrollY { scroll_y: f32, max_scroll: f32 },
    ScrollBy { delta_y: f32, max_scroll: f32 },
    #[cfg(test)]
    ClickPreview,
    #[cfg(test)]
    ClickCancel,
    #[cfg(test)]
    ClickApply,
    RequestClose,
}

/// 状态机输出的副作用指令，由 F2/F3 宿主层执行。
#[derive(Debug, Clone)]
pub enum SettingsEffect {
    PreviewConfig(Box<AppConfig>),
    RevertPreview(Box<AppConfig>),
    CommitConfig(Box<AppConfig>),
    CloseWindow,
    RequestHotkeyRecorder,
    RequestAddCustomShortcut,
    RequestAddCustomLink,
    RequestEditCustomArgs(usize),
    RequestEditCustomLink(usize),
    RequestPickCustomWorkingDir(usize),
    RequestAddFolder,
    RequestEditAliases(String),
    RequestCheckMissingPaths,
    RequestClearRecentLaunches,
    RequestExportBackup,
    RequestImportBackup,
    RequestRestorePreImportBackup,
    RequestOpenDataDir,
    RequestOpenLogsDir,
    RequestToggleAutostart(bool),
    RequestCheckUpdates,
    RequestApplyUpdate,
    RequestRevealUpdateFile,
    RequestOpenReleasesPage,
}
