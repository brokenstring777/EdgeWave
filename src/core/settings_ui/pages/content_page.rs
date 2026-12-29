//! 设置面板第 2 页（内容与习惯）卡片构建器。

use super::{ButtonTone, SectionBuilder, SettingsSection};
use crate::core::config::{custom_app_display_name, SourcePreset};
use crate::core::i18n::UiLang;
use crate::core::settings_ui::state::{SettingsHitId, SettingsSession};
use crate::core::settings_ui::texts::{
    app_group_member_count_note, custom_shortcut_subtitle, custom_source_note,
    missing_paths_badge, recent_launches_badge, settings_texts,
};

pub(in crate::core::settings_ui) fn build_page_content(
    x: f32,
    w: f32,
    cy: &mut f32,
    s: &SettingsSession,
    lang: UiLang,
) -> Vec<SettingsSection> {
    let t = settings_texts(lang);
    let src_idx = s.draft.source_preset().map(|p| usize::from(p == SourcePreset::Apps));
    let src_note = src_idx.is_none().then(|| custom_source_note(&s.draft.filters.source, lang));
    let s1 = SectionBuilder::new(t.p2_sec_sources, x, w, *cy)
        .segmented(t.p2_source_title, Some(t.p2_source_desc), src_note, &[(SettingsHitId::SourcePreset(SourcePreset::Desktop), t.p2_source_desktop), (SettingsHitId::SourcePreset(SourcePreset::Apps), t.p2_source_apps)], src_idx)
        .toggle(t.p2_uwp_title, t.p2_uwp_desc, None, false, SettingsHitId::IncludeUwpToggle, s.draft.should_scan_uwp())
        .toggle(t.p2_switch_running_title, t.p2_switch_running_desc, None, false, SettingsHitId::SwitchToRunningToggle, s.draft.edge.switch_to_running)
        .finish(cy);

    let mut b2 = SectionBuilder::new_with_action(t.p2_sec_custom, x, w, *cy, Some((SettingsHitId::AddCustomShortcut, t.p2_add_shortcut, ButtonTone::Secondary)));
    if s.draft.custom_apps.is_empty() {
        b2 = b2.empty(t.p2_custom_empty);
    } else {
        for (idx, entry) in s.draft.custom_apps.iter().enumerate() {
            let is_uri = entry.allowed_uri_scheme().is_some();
            let invalid_uri = !is_uri && entry.is_external_uri();
            let missing = !is_uri && s.external.is_custom_path_missing(&entry.path);
            let badge = Some(if is_uri {
                t.p2_badge_link
            } else if missing || invalid_uri {
                t.p2_path_missing
            } else if entry.run_as_admin {
                t.p2_badge_admin
            } else {
                t.p2_path_ok
            }
            .to_string());
            let subtitle = custom_shortcut_subtitle(
                &entry.path,
                entry.trimmed_args(),
                entry.trimmed_working_dir(),
                lang,
            );
            let mut actions = Vec::with_capacity(5);
            if is_uri {
                actions.push((
                    SettingsHitId::CustomShortcutEditLink(idx),
                    t.p2_custom_edit_link,
                    ButtonTone::Secondary,
                    true,
                ));
            } else if !entry.is_uwp_path() && !entry.is_external_uri() {
                actions.push((
                    SettingsHitId::CustomShortcutEditArgs(idx),
                    t.p2_custom_args,
                    ButtonTone::Secondary,
                    true,
                ));
                actions.push((
                    SettingsHitId::CustomShortcutSetWorkingDir(idx),
                    t.p2_custom_dir,
                    ButtonTone::Secondary,
                    true,
                ));
                if entry.trimmed_working_dir().is_some() {
                    actions.push((
                        SettingsHitId::CustomShortcutClearWorkingDir(idx),
                        t.p2_custom_clear_dir,
                        ButtonTone::Secondary,
                        true,
                    ));
                }
            }
            if entry.supports_run_as_admin() {
                let admin_label = if entry.run_as_admin {
                    t.p2_run_as_admin_on
                } else {
                    t.p2_run_as_admin_off
                };
                actions.push((
                    SettingsHitId::CustomShortcutToggleAdmin(idx),
                    admin_label,
                    ButtonTone::Secondary,
                    true,
                ));
            }
            actions.push((
                SettingsHitId::CustomShortcutRemove(idx),
                t.p1_remove,
                ButtonTone::Danger,
                true,
            ));
            b2 = b2.entry(
                custom_app_display_name(entry),
                subtitle,
                badge,
                missing || invalid_uri,
                actions,
            );
        }
    }
    b2 = b2.action(t.p2_add_link, None, None, false, SettingsHitId::AddCustomLink, t.p2_add_link, ButtonTone::Secondary, true);
    let s2 = b2.finish(cy);

    let mut b_folders = SectionBuilder::new_with_action(
        t.p2_sec_folders,
        x,
        w,
        *cy,
        Some((SettingsHitId::AddFolder, t.p2_add_folder, ButtonTone::Secondary)),
    );
    if s.draft.folders.is_empty() {
        b_folders = b_folders.empty(t.p2_folders_empty);
    } else {
        for (idx, folder) in s.draft.folders.iter().enumerate() {
            let (subtitle, badge, badge_warning) = if folder.kind.eq_ignore_ascii_case("app_group") {
                (app_group_member_count_note(folder.app_names.len(), lang), None, false)
            } else {
                let raw_path = folder.path.as_deref().unwrap_or("").trim();
                let missing = s.external.is_folder_path_missing(raw_path);
                let badge = missing.then(|| t.p2_folder_missing.to_string());
                (raw_path.to_string(), badge, missing)
            };
            b_folders = b_folders.entry(
                folder.name.clone(),
                subtitle,
                badge,
                badge_warning,
                vec![(SettingsHitId::FolderRemove(idx), t.p1_remove, ButtonTone::Danger, true)],
            );
        }
    }
    let s_folders = b_folders.finish(cy);

    let restore_all = (!s.draft.filters.hidden_apps.is_empty())
        .then_some((SettingsHitId::HiddenAppRestoreAll, t.p2_restore_all, ButtonTone::Secondary));
    let mut b_hidden = SectionBuilder::new_with_action(t.p2_sec_hidden, x, w, *cy, restore_all);
    if s.draft.filters.hidden_apps.is_empty() {
        b_hidden = b_hidden.empty(t.p2_hidden_empty);
    } else {
        for (idx, app_name) in s.draft.filters.hidden_apps.iter().enumerate() {
            b_hidden = b_hidden.entry(
                app_name.clone(),
                String::new(),
                None,
                false,
                vec![(SettingsHitId::HiddenAppRestore(idx), t.p2_restore, ButtonTone::Secondary, true)],
            );
        }
    }
    let s_hidden = b_hidden.finish(cy);

    let aliases = s.alias_entries();
    let mut b3 = SectionBuilder::new(t.p2_sec_aliases, x, w, *cy);
    if aliases.is_empty() {
        b3 = b3.empty(t.p2_aliases_empty);
    } else {
        for (app_name, preview) in aliases {
            b3 = b3.entry(app_name.clone(), preview, None, false, vec![
                (SettingsHitId::AliasEdit(app_name.clone()), t.p2_edit, ButtonTone::Secondary, true),
                (SettingsHitId::AliasClear(app_name), t.p2_clear, ButtonTone::Danger, true),
            ]);
        }
    }
    let s3 = b3.finish(cy);

    let icons = s.icon_override_entries();
    let mut b4 = SectionBuilder::new(t.p2_sec_icons, x, w, *cy);
    if icons.is_empty() {
        b4 = b4.empty(t.p2_icons_empty);
    } else {
        for (app_name, path) in icons {
            b4 = b4.entry(app_name.clone(), path, None, false, vec![(SettingsHitId::IconOverrideRestore(app_name), t.p2_restore_default, ButtonTone::Secondary, true)]);
        }
    }
    let s4 = b4.finish(cy);

    let miss = s.external.missing_path_count;
    let recent_cnt = s.external.recent_launch_count;
    let s5 = SectionBuilder::new(t.p2_sec_health, x, w, *cy)
        .action(t.p2_health_title, Some(t.p2_health_desc), Some(missing_paths_badge(miss, lang)), miss > 0, SettingsHitId::CheckMissingPaths, t.p2_health_btn, ButtonTone::Secondary, true)
        .action(t.p2_recent_title, Some(t.p2_recent_desc), Some(recent_launches_badge(recent_cnt, lang)), false, SettingsHitId::ClearRecentLaunches, t.p2_recent_btn, ButtonTone::Danger, recent_cnt > 0)
        .finish(cy);
    vec![s1, s2, s_folders, s_hidden, s3, s4, s5]
}
