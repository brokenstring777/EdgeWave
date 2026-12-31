//! 设置面板第 3 页（外观与备份）卡片构建器。

use super::{ButtonTone, SectionBuilder, SettingsSection};
use crate::core::ambient_clock::{AmbientClockFormat, AmbientPosition};
use crate::core::config::{ListDensity, LiveBackdropIntervalPreset};
use crate::core::i18n::{LanguagePref, UiLang};
use crate::core::icon_normalize::IconStyle;
use crate::core::qyin_glass::{GlassDensity, GlassReflection};
use crate::core::settings_ui::state::{SettingsHitId, SettingsSession, ThemeChoice};
use crate::core::settings_ui::texts::{custom_live_interval_note, settings_texts, update_status_note};
use crate::core::updater::UpdateStatus;

pub(in crate::core::settings_ui) fn build_page_appearance(
    x: f32,
    w: f32,
    cy: &mut f32,
    s: &SettingsSession,
    lang: UiLang,
) -> Vec<SettingsSection> {
    let t = settings_texts(lang);
    let ap = &s.draft.appearance;
    let mu = &s.draft.music;
    let theme_idx = match ThemeChoice::from_config(&ap.theme) {
        ThemeChoice::Auto => 0,
        ThemeChoice::Light => 1,
        ThemeChoice::Dark => 2,
    };
    let density_idx = match s.draft.resolved_glass_density() {
        GlassDensity::Minimal => 0,
        GlassDensity::Balanced => 1,
        GlassDensity::Crystal => 2,
    };
    let refl_idx = match s.draft.resolved_glass_reflection() {
        GlassReflection::Soft => 0,
        GlassReflection::Crystal => 1,
        GlassReflection::Subtle => 2,
    };
    let icon_idx = match s.draft.resolved_icon_style() {
        IconStyle::LiquidGlass => 0,
        IconStyle::Squircle => 1,
        IconStyle::Original => 2,
    };
    let list_density_idx = match s.draft.resolved_list_density() {
        ListDensity::Cozy => 0,
        ListDensity::Compact => 1,
    };
    let pos_idx = match s.draft.resolved_ambient_position() {
        AmbientPosition::Edge => 0,
        AmbientPosition::Center => 1,
        AmbientPosition::Opposite => 2,
    };
    let fmt_idx = match s.draft.resolved_ambient_clock_format() {
        AmbientClockFormat::Auto => 0,
        AmbientClockFormat::H24 => 1,
        AmbientClockFormat::H12 => 2,
    };
    let lang_idx = match s.draft.resolved_language_pref() {
        LanguagePref::Auto => 0,
        LanguagePref::ZhCn => 1,
        LanguagePref::EnUs => 2,
    };
    let live_idx = if !ap.live_backdrop_refresh {
        Some(0)
    } else {
        s.draft.live_backdrop_interval_preset().map(|p| match p {
            LiveBackdropIntervalPreset::Eco => 1,
            LiveBackdropIntervalPreset::Standard => 2,
            LiveBackdropIntervalPreset::Fast => 3,
            LiveBackdropIntervalPreset::Ultra => 4,
        })
    };
    let live_note = (ap.live_backdrop_refresh && live_idx.is_none())
        .then(|| custom_live_interval_note(s.draft.resolved_live_backdrop_interval_ms(), lang));

    let s1 = SectionBuilder::new(t.p3_sec_visual, x, w, *cy)
        .segmented(t.p3_theme_title, Some(t.p3_theme_desc), None, &[(SettingsHitId::Theme(ThemeChoice::Auto), t.p3_theme_auto), (SettingsHitId::Theme(ThemeChoice::Light), t.p3_theme_light), (SettingsHitId::Theme(ThemeChoice::Dark), t.p3_theme_dark)], Some(theme_idx))
        .segmented(t.p3_density_title, Some(t.p3_density_desc), None, &[(SettingsHitId::GlassDensity(GlassDensity::Minimal), t.p3_density_minimal), (SettingsHitId::GlassDensity(GlassDensity::Balanced), t.p3_density_balanced), (SettingsHitId::GlassDensity(GlassDensity::Crystal), t.p3_density_crystal)], Some(density_idx))
        .segmented(t.p3_reflection_title, Some(t.p3_reflection_desc), None, &[(SettingsHitId::GlassReflection(GlassReflection::Soft), t.p3_reflection_soft), (SettingsHitId::GlassReflection(GlassReflection::Crystal), t.p3_reflection_crystal), (SettingsHitId::GlassReflection(GlassReflection::Subtle), t.p3_reflection_subtle)], Some(refl_idx))
        .segmented(t.p3_icon_style_title, Some(t.p3_icon_style_desc), None, &[(SettingsHitId::IconStyle(IconStyle::LiquidGlass), t.p3_icon_liquid), (SettingsHitId::IconStyle(IconStyle::Squircle), t.p3_icon_squircle), (SettingsHitId::IconStyle(IconStyle::Original), t.p3_icon_original)], Some(icon_idx))
        .segmented(t.p3_list_density_title, Some(t.p3_list_density_desc), None, &[(SettingsHitId::ListDensity(ListDensity::Cozy), t.p3_list_density_cozy), (SettingsHitId::ListDensity(ListDensity::Compact), t.p3_list_density_compact)], Some(list_density_idx))
        .toggle(t.p3_bubble_title, t.p3_bubble_desc, None, false, SettingsHitId::RailScrubBubbleToggle, ap.rail_scrub_bubble)
        .toggle(t.p3_accent_title, t.p3_accent_desc, None, false, SettingsHitId::WallpaperAccentToggle, ap.follow_wallpaper_accent)
        .toggle(t.p3_music_enabled_title, t.p3_music_enabled_desc, None, false, SettingsHitId::MusicEnabledToggle, mu.enabled)
        .toggle_with_enabled(t.p3_music_spectrum_title, t.p3_music_spectrum_desc, None, false, SettingsHitId::MusicSpectrumToggle, mu.spectrum_enabled, mu.enabled)
        .finish(cy);

    let s2 = SectionBuilder::new(t.p3_sec_ambient, x, w, *cy)
        .toggle(t.p3_ambient_title, t.p3_ambient_desc, None, false, SettingsHitId::DesktopAmbientToggle, ap.desktop_ambient)
        .segmented(t.p3_ambient_pos_title, Some(t.p3_ambient_pos_desc), None, &[(SettingsHitId::AmbientPosition(AmbientPosition::Edge), t.p3_ambient_pos_edge), (SettingsHitId::AmbientPosition(AmbientPosition::Center), t.p3_ambient_pos_center), (SettingsHitId::AmbientPosition(AmbientPosition::Opposite), t.p3_ambient_pos_opposite)], Some(pos_idx))
        .toggle(t.p3_clock_only_title, t.p3_clock_only_desc, None, false, SettingsHitId::AmbientClockOnlyToggle, ap.ambient_clock_only)
        .segmented(t.p3_clock_fmt_title, Some(t.p3_clock_fmt_desc), None, &[(SettingsHitId::AmbientClockFormat(AmbientClockFormat::Auto), t.p3_clock_auto), (SettingsHitId::AmbientClockFormat(AmbientClockFormat::H24), t.p3_clock_24h), (SettingsHitId::AmbientClockFormat(AmbientClockFormat::H12), t.p3_clock_12h)], Some(fmt_idx))
        .finish(cy);

    let s3 = SectionBuilder::new(t.p3_sec_runtime, x, w, *cy)
        .segmented(t.p3_live_title, Some(t.p3_live_desc), live_note, &[(SettingsHitId::LiveBackdrop(None), t.p3_live_off), (SettingsHitId::LiveBackdrop(Some(LiveBackdropIntervalPreset::Eco)), t.p3_live_eco), (SettingsHitId::LiveBackdrop(Some(LiveBackdropIntervalPreset::Standard)), t.p3_live_standard), (SettingsHitId::LiveBackdrop(Some(LiveBackdropIntervalPreset::Fast)), t.p3_live_fast), (SettingsHitId::LiveBackdrop(Some(LiveBackdropIntervalPreset::Ultra)), t.p3_live_ultra)], live_idx)
        .toggle(t.p3_power_title, t.p3_power_desc, None, false, SettingsHitId::AutoPowerSaverToggle, ap.auto_power_saver)
        .toggle(t.p3_autostart_title, t.p3_autostart_desc, None, false, SettingsHitId::AutostartToggle, s.external.autostart_enabled)
        .segmented(t.p3_lang_title, Some(t.p3_lang_desc), None, &[(SettingsHitId::Language(LanguagePref::Auto), t.p3_lang_auto), (SettingsHitId::Language(LanguagePref::ZhCn), t.p3_lang_zh), (SettingsHitId::Language(LanguagePref::EnUs), t.p3_lang_en)], Some(lang_idx))
        .finish(cy);

    let portable_note = s
        .external
        .portable_mode
        .then(|| t.p3_backup_portable_note.to_string());
    let s4 = SectionBuilder::new(t.p3_sec_backup, x, w, *cy)
        .action_group(t.p3_sec_backup, t.p3_backup_desc, portable_note, vec![
            (SettingsHitId::BackupExport, t.p3_backup_export, ButtonTone::Secondary, true),
            (SettingsHitId::BackupImport, t.p3_backup_import, ButtonTone::Secondary, true),
            (SettingsHitId::BackupRestore, t.p3_backup_restore, ButtonTone::Danger, s.external.has_pre_import_backup),
        ])
        .action_group(t.p3_dirs_title, t.p3_dirs_desc, None, vec![
            (SettingsHitId::OpenDataDir, t.p3_open_data_dir, ButtonTone::Secondary, true),
            (SettingsHitId::OpenLogsDir, t.p3_open_logs_dir, ButtonTone::Secondary, true),
        ])
        .finish(cy);

    let update_status = &s.external.update_status;
    let version_desc = match lang {
        UiLang::ZhCn => concat!("当前版本 v", env!("CARGO_PKG_VERSION")),
        UiLang::EnUs => concat!("Current version v", env!("CARGO_PKG_VERSION")),
    };
    let (upd_primary_id, upd_primary_label, upd_primary_enabled) = match update_status {
        UpdateStatus::Available { .. } => (
            SettingsHitId::ApplyUpdate,
            t.p3_updates_apply_btn,
            true,
        ),
        UpdateStatus::FallbackDownloaded { .. } => (
            SettingsHitId::RevealUpdateFile,
            t.p3_updates_reveal_btn,
            true,
        ),
        UpdateStatus::Checking { .. }
        | UpdateStatus::Downloading { .. }
        | UpdateStatus::Verifying { .. }
        | UpdateStatus::Restarting { .. } => (
            SettingsHitId::CheckUpdates,
            t.p3_updates_check_btn,
            false,
        ),
        _ => (
            SettingsHitId::CheckUpdates,
            t.p3_updates_check_btn,
            true,
        ),
    };
    let s5 = SectionBuilder::new(t.p3_sec_updates, x, w, *cy)
        .toggle(
            t.p3_updates_auto_title,
            t.p3_updates_auto_desc,
            None,
            false,
            SettingsHitId::UpdateAutoCheckToggle,
            s.draft.updates.auto_check,
        )
        .action_group(
            t.p3_updates_version_title,
            version_desc,
            Some(update_status_note(update_status, lang)),
            vec![
                (
                    upd_primary_id,
                    upd_primary_label,
                    ButtonTone::Primary,
                    upd_primary_enabled,
                ),
                (
                    SettingsHitId::OpenReleasesPage,
                    t.p3_updates_releases_btn,
                    ButtonTone::Secondary,
                    true,
                ),
            ],
        )
        .finish(cy);
    vec![s1, s2, s3, s4, s5]
}
