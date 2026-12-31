//! 设置面板控件点击与键盘激活分派（只修改 `draft` 或返回宿主副作用）。

use super::state::{
    step_release_guard_down, step_release_guard_up, SettingsAction, SettingsEffect, SettingsHitId,
    SettingsSession, ThemeChoice,
};
use crate::core::config::AppConfig;
use crate::core::icon_normalize::IconStyle;

pub(super) fn activate_control(
    session: &mut SettingsSession,
    id: &SettingsHitId,
) -> Vec<SettingsEffect> {
    match id {
        SettingsHitId::NavPage(page) => session.dispatch(SettingsAction::SelectPage(*page)),
        SettingsHitId::FooterPreview => session.trigger_preview(),
        SettingsHitId::FooterCancel => session.cancel_and_close(),
        SettingsHitId::FooterApply => session.trigger_apply(),
        // 页面 1：呼出与屏蔽
        SettingsHitId::SideLeft => {
            set_edge_side(&mut session.draft, "left");
            Vec::new()
        }
        SettingsHitId::SideRight => {
            set_edge_side(&mut session.draft, "right");
            Vec::new()
        }
        SettingsHitId::MonitorAll => {
            session.draft.set_primary_monitor_only(false);
            Vec::new()
        }
        SettingsHitId::MonitorPrimary => {
            session.draft.set_primary_monitor_only(true);
            Vec::new()
        }
        SettingsHitId::Sensitivity(preset) => {
            session.draft.set_sensitivity_preset(*preset);
            Vec::new()
        }
        SettingsHitId::TriggerZone(preset) => {
            session.draft.set_trigger_zone_preset(*preset);
            Vec::new()
        }
        SettingsHitId::ReleaseGuardDec => {
            session.draft.edge.release_guard_ms =
                step_release_guard_down(session.draft.edge.release_guard_ms);
            Vec::new()
        }
        SettingsHitId::ReleaseGuardInc => {
            session.draft.edge.release_guard_ms =
                step_release_guard_up(session.draft.edge.release_guard_ms);
            Vec::new()
        }
        SettingsHitId::HotkeyToggle => {
            session.draft.toggle_hotkey_enabled();
            Vec::new()
        }
        SettingsHitId::HotkeyRecord => vec![SettingsEffect::RequestHotkeyRecorder],
        SettingsHitId::IgnoreFullscreenToggle => {
            session.draft.toggle_ignore_fullscreen();
            Vec::new()
        }
        SettingsHitId::BlacklistRemove(idx) => {
            session.draft.remove_fullscreen_blacklist_at(*idx);
            Vec::new()
        }
        SettingsHitId::BlacklistClearAll => {
            session.draft.clear_fullscreen_blacklist();
            Vec::new()
        }
        // 页面 2：内容与习惯
        SettingsHitId::SourcePreset(preset) => {
            if session.draft.source_preset() != Some(*preset) {
                session.draft.set_source_preset(*preset);
            }
            Vec::new()
        }
        SettingsHitId::IncludeUwpToggle => {
            session.draft.toggle_uwp_source();
            Vec::new()
        }
        SettingsHitId::SwitchToRunningToggle => {
            session.draft.edge.switch_to_running = !session.draft.edge.switch_to_running;
            Vec::new()
        }
        SettingsHitId::AddCustomShortcut => vec![SettingsEffect::RequestAddCustomShortcut],
        SettingsHitId::AddCustomLink => vec![SettingsEffect::RequestAddCustomLink],
        SettingsHitId::CustomShortcutEditLink(idx) => {
            if session
                .draft
                .custom_apps
                .get(*idx)
                .is_some_and(|c| c.allowed_uri_scheme().is_some())
            {
                vec![SettingsEffect::RequestEditCustomLink(*idx)]
            } else {
                Vec::new()
            }
        }
        SettingsHitId::CustomShortcutEditArgs(idx) => {
            if session
                .draft
                .custom_apps
                .get(*idx)
                .is_some_and(|c| !c.is_uwp_path())
            {
                vec![SettingsEffect::RequestEditCustomArgs(*idx)]
            } else {
                Vec::new()
            }
        }
        SettingsHitId::CustomShortcutSetWorkingDir(idx) => {
            if session
                .draft
                .custom_apps
                .get(*idx)
                .is_some_and(|c| !c.is_uwp_path())
            {
                vec![SettingsEffect::RequestPickCustomWorkingDir(*idx)]
            } else {
                Vec::new()
            }
        }
        SettingsHitId::CustomShortcutClearWorkingDir(idx) => {
            session.draft.set_custom_app_working_dir_at(*idx, None);
            Vec::new()
        }
        SettingsHitId::CustomShortcutToggleAdmin(idx) => {
            session.draft.toggle_custom_app_admin_at(*idx);
            Vec::new()
        }
        SettingsHitId::CustomShortcutRemove(idx) => {
            session.draft.remove_custom_app_at(*idx);
            Vec::new()
        }
        SettingsHitId::AddFolder => vec![SettingsEffect::RequestAddFolder],
        SettingsHitId::FolderRemove(idx) => {
            if *idx < session.draft.folders.len() {
                session.draft.folders.remove(*idx);
            }
            Vec::new()
        }
        SettingsHitId::HiddenAppRestore(idx) => {
            if *idx < session.draft.filters.hidden_apps.len() {
                session.draft.filters.hidden_apps.remove(*idx);
            }
            Vec::new()
        }
        SettingsHitId::HiddenAppRestoreAll => {
            session.draft.clear_hidden_apps();
            Vec::new()
        }
        SettingsHitId::AliasEdit(app_name) => {
            vec![SettingsEffect::RequestEditAliases(app_name.clone())]
        }
        SettingsHitId::AliasClear(app_name) => {
            session.draft.clear_app_aliases(app_name);
            Vec::new()
        }
        SettingsHitId::IconOverrideRestore(app_name) => {
            session.draft.clear_app_custom_icon(app_name);
            Vec::new()
        }
        SettingsHitId::CheckMissingPaths => vec![SettingsEffect::RequestCheckMissingPaths],
        SettingsHitId::ClearRecentLaunches => {
            if session.external.recent_launch_count > 0 {
                vec![SettingsEffect::RequestClearRecentLaunches]
            } else {
                Vec::new()
            }
        }
        // 页面 3：外观与备份
        SettingsHitId::Theme(choice) => {
            if ThemeChoice::from_config(&session.draft.appearance.theme) != *choice {
                session.draft.set_theme(choice.as_config_str());
            }
            Vec::new()
        }
        SettingsHitId::GlassDensity(density) => {
            if session.draft.resolved_glass_density() != *density {
                session.draft.set_glass_density(*density);
            }
            Vec::new()
        }
        SettingsHitId::GlassReflection(reflection) => {
            if session.draft.resolved_glass_reflection() != *reflection {
                session.draft.set_glass_reflection(*reflection);
            }
            Vec::new()
        }
        SettingsHitId::IconStyle(style) => {
            set_icon_style(&mut session.draft, *style);
            Vec::new()
        }
        SettingsHitId::ListDensity(density) => {
            if session.draft.resolved_list_density() != *density {
                session.draft.set_list_density(*density);
            }
            Vec::new()
        }
        SettingsHitId::RailScrubBubbleToggle => {
            session.draft.toggle_rail_scrub_bubble();
            Vec::new()
        }
        SettingsHitId::WallpaperAccentToggle => {
            session.draft.toggle_wallpaper_accent();
            Vec::new()
        }
        SettingsHitId::MusicEnabledToggle => {
            session.draft.music.enabled = !session.draft.music.enabled;
            Vec::new()
        }
        SettingsHitId::MusicSpectrumToggle => {
            if session.draft.music.enabled {
                session.draft.music.spectrum_enabled = !session.draft.music.spectrum_enabled;
            }
            Vec::new()
        }
        SettingsHitId::DesktopAmbientToggle => {
            session.draft.toggle_desktop_ambient();
            Vec::new()
        }
        SettingsHitId::AmbientPosition(pos) => {
            if session.draft.resolved_ambient_position() != *pos {
                session.draft.appearance.ambient_position = pos.as_config_str().to_string();
            }
            Vec::new()
        }
        SettingsHitId::AmbientClockOnlyToggle => {
            session.draft.appearance.ambient_clock_only =
                !session.draft.appearance.ambient_clock_only;
            Vec::new()
        }
        SettingsHitId::AmbientClockFormat(fmt) => {
            if session.draft.resolved_ambient_clock_format() != *fmt {
                session.draft.appearance.ambient_clock_format = fmt.as_config_str().to_string();
            }
            Vec::new()
        }
        SettingsHitId::LiveBackdrop(mode) => {
            session.draft.set_live_backdrop_mode(*mode);
            Vec::new()
        }
        SettingsHitId::AutoPowerSaverToggle => {
            session.draft.appearance.auto_power_saver = !session.draft.appearance.auto_power_saver;
            Vec::new()
        }
        SettingsHitId::AutostartToggle => {
            vec![SettingsEffect::RequestToggleAutostart(
                !session.external.autostart_enabled,
            )]
        }
        SettingsHitId::Language(pref) => {
            if session.draft.resolved_language_pref() != *pref {
                session.draft.set_language(*pref);
            }
            Vec::new()
        }
        SettingsHitId::BackupExport => vec![SettingsEffect::RequestExportBackup],
        SettingsHitId::BackupImport => vec![SettingsEffect::RequestImportBackup],
        SettingsHitId::BackupRestore => {
            if session.external.has_pre_import_backup {
                vec![SettingsEffect::RequestRestorePreImportBackup]
            } else {
                Vec::new()
            }
        }
        SettingsHitId::OpenDataDir => vec![SettingsEffect::RequestOpenDataDir],
        SettingsHitId::OpenLogsDir => vec![SettingsEffect::RequestOpenLogsDir],
        SettingsHitId::UpdateAutoCheckToggle => {
            session.draft.updates.auto_check = !session.draft.updates.auto_check;
            Vec::new()
        }
        SettingsHitId::CheckUpdates => {
            if session.external.update_status.is_busy()
                || matches!(
                    session.external.update_status,
                    crate::core::updater::UpdateStatus::Available { .. }
                        | crate::core::updater::UpdateStatus::FallbackDownloaded { .. }
                )
            {
                Vec::new()
            } else {
                vec![SettingsEffect::RequestCheckUpdates]
            }
        }
        SettingsHitId::ApplyUpdate => {
            if matches!(
                session.external.update_status,
                crate::core::updater::UpdateStatus::Available { .. }
            ) {
                vec![SettingsEffect::RequestApplyUpdate]
            } else {
                Vec::new()
            }
        }
        SettingsHitId::RevealUpdateFile => {
            if matches!(
                session.external.update_status,
                crate::core::updater::UpdateStatus::FallbackDownloaded { .. }
            ) {
                vec![SettingsEffect::RequestRevealUpdateFile]
            } else {
                Vec::new()
            }
        }
        SettingsHitId::OpenReleasesPage => vec![SettingsEffect::RequestOpenReleasesPage],
    }
}

fn set_edge_side(cfg: &mut AppConfig, side: &str) {
    let current = if cfg.edge.side.eq_ignore_ascii_case("right") {
        "right"
    } else {
        "left"
    };
    if current != side {
        cfg.edge.side = side.to_string();
    }
}

fn set_icon_style(cfg: &mut AppConfig, style: IconStyle) {
    if cfg.resolved_icon_style() == style {
        return;
    }
    match style {
        IconStyle::LiquidGlass => {
            cfg.appearance.normalize_icons = true;
            cfg.appearance.icon_style = "liquid_glass".to_string();
        }
        IconStyle::Squircle => {
            cfg.appearance.normalize_icons = true;
            cfg.appearance.icon_style = "squircle".to_string();
        }
        IconStyle::Original => {
            cfg.appearance.icon_style = "original".to_string();
        }
    }
}
