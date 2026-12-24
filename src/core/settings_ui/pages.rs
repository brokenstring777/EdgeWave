//! 设置面板导航、底栏与 3 页卡片构建器（纯几何计算，零渲染依赖）。

use super::layout::{
    ButtonTone, FooterButtonLayout, InlineAction, NavItemLayout, SegmentOption,
    SettingsControlKind, SettingsRow, SettingsSection,
};
use super::state::{
    can_step_release_guard_down, can_step_release_guard_up, SettingsHitId, SettingsPage,
    SettingsSession, ThemeChoice,
};
use super::texts::{
    custom_hover_delay_note, custom_live_interval_note, custom_source_note,
    custom_trigger_zone_note, format_ms_value, hotkey_status_note, missing_paths_badge,
    settings_texts, SettingsTexts,
};
use crate::core::ambient_clock::AmbientClockFormat;
use crate::core::config::{
    custom_app_display_name, LiveBackdropIntervalPreset, SensitivityPreset, SourcePreset,
    TriggerZonePreset,
};
use crate::core::i18n::{LanguagePref, UiLang};
use crate::core::icon_normalize::IconStyle;
use crate::core::model::RectF;
use crate::core::qyin_glass::{GlassDensity, GlassReflection};

pub(super) fn build_nav_items(
    sidebar: RectF,
    active: SettingsPage,
    t: &SettingsTexts,
) -> Vec<NavItemLayout> {
    let pad = 12.0;
    let item_h = 38.0;
    let gap = 6.0;
    let w = (sidebar.w - pad * 2.0).max(0.0);
    let labels = [
        (SettingsPage::TriggerQuiet, t.nav_trigger_quiet),
        (SettingsPage::ContentShortcuts, t.nav_content_shortcuts),
        (SettingsPage::AppearanceBackup, t.nav_appearance_backup),
    ];
    labels
        .into_iter()
        .enumerate()
        .map(|(i, (page, label))| NavItemLayout {
            id: SettingsHitId::NavPage(page),
            label,
            rect: RectF {
                x: sidebar.x + pad,
                y: sidebar.y + 20.0 + (i as f32) * (item_h + gap),
                w,
                h: item_h,
            },
            active: page == active,
        })
        .collect()
}

pub(super) fn build_footer(
    footer: RectF,
    session: &SettingsSession,
    t: &SettingsTexts,
) -> (RectF, Vec<FooterButtonLayout>) {
    let pad = 16.0;
    let gap = 8.0;
    let btn_h = 34.0_f32.min((footer.h - 12.0).max(0.0));
    let btn_y = footer.y + (footer.h - btn_h) * 0.5;
    let w_apply = 124.0;
    let w_cancel = 82.0;
    let w_preview = 96.0;
    let right_x = footer.x + footer.w - pad;
    let x_apply = (right_x - w_apply).max(footer.x + pad);
    let x_cancel = (x_apply - gap - w_cancel).max(footer.x + pad);
    let x_preview = (x_cancel - gap - w_preview).max(footer.x + pad);
    let status_w = (x_preview - 12.0 - (footer.x + pad)).max(0.0);
    let status_rect = RectF { x: footer.x + pad, y: btn_y, w: status_w, h: btn_h };
    let buttons = vec![
        FooterButtonLayout {
            id: SettingsHitId::FooterPreview,
            label: t.footer_preview_btn,
            rect: RectF { x: x_preview, y: btn_y, w: w_preview.min((footer.w - pad).max(0.0)), h: btn_h },
            tone: ButtonTone::Secondary,
            enabled: session.can_preview(),
        },
        FooterButtonLayout {
            id: SettingsHitId::FooterCancel,
            label: t.footer_cancel_btn,
            rect: RectF { x: x_cancel, y: btn_y, w: w_cancel.min((footer.w - pad).max(0.0)), h: btn_h },
            tone: ButtonTone::Secondary,
            enabled: true,
        },
        FooterButtonLayout {
            id: SettingsHitId::FooterApply,
            label: t.footer_apply_btn,
            rect: RectF { x: x_apply, y: btn_y, w: w_apply.min((footer.w - pad).max(0.0)), h: btn_h },
            tone: ButtonTone::Primary,
            enabled: session.is_dirty(),
        },
    ];
    (status_rect, buttons)
}

pub(super) fn build_page_trigger(
    x: f32,
    w: f32,
    cy: &mut f32,
    s: &SettingsSession,
    lang: UiLang,
) -> Vec<SettingsSection> {
    let t = settings_texts(lang);
    let e = &s.draft.edge;
    let is_right = e.side.eq_ignore_ascii_case("right");
    let sens_idx = s.draft.sensitivity_preset().map(|p| match p {
        SensitivityPreset::Fast => 0,
        SensitivityPreset::Standard => 1,
        SensitivityPreset::Guarded => 2,
    });
    let zone_idx = s.draft.trigger_zone_preset().map(|p| match p {
        TriggerZonePreset::Standard => 0,
        TriggerZonePreset::CenterGuarded => 1,
    });
    let zone_note = zone_idx
        .is_none()
        .then(|| custom_trigger_zone_note(e.vertical_range, lang));
    let sens_note = sens_idx
        .is_none()
        .then(|| custom_hover_delay_note(e.hover_delay_ms, lang));
    let rg = s.draft.resolved_release_guard_ms();

    let s1 = SectionBuilder::new(t.p1_sec_edge, x, w, *cy)
        .segmented(t.p1_side_title, Some(t.p1_side_desc), None, &[(SettingsHitId::SideLeft, t.p1_side_left), (SettingsHitId::SideRight, t.p1_side_right)], Some(usize::from(is_right)))
        .segmented(t.p1_monitor_title, Some(t.p1_monitor_desc), None, &[(SettingsHitId::MonitorAll, t.p1_monitor_all), (SettingsHitId::MonitorPrimary, t.p1_monitor_primary)], Some(usize::from(e.primary_monitor_only)))
        .segmented(t.p1_sens_title, Some(t.p1_sens_desc), sens_note, &[(SettingsHitId::Sensitivity(SensitivityPreset::Fast), t.p1_sens_fast), (SettingsHitId::Sensitivity(SensitivityPreset::Standard), t.p1_sens_standard), (SettingsHitId::Sensitivity(SensitivityPreset::Guarded), t.p1_sens_guarded)], sens_idx)
        .segmented(t.p1_zone_title, Some(t.p1_zone_desc), zone_note, &[(SettingsHitId::TriggerZone(TriggerZonePreset::Standard), t.p1_zone_standard), (SettingsHitId::TriggerZone(TriggerZonePreset::CenterGuarded), t.p1_zone_center)], zone_idx)
        .stepper(t.p1_release_guard_title, t.p1_release_guard_desc, format_ms_value(rg, lang), SettingsHitId::ReleaseGuardDec, can_step_release_guard_down(rg), SettingsHitId::ReleaseGuardInc, can_step_release_guard_up(rg))
        .finish(cy);

    let hk_note = hotkey_status_note(&s.external.hotkey_label, s.external.hotkey_conflict, lang);
    let s2 = SectionBuilder::new(t.p1_sec_hotkey, x, w, *cy)
        .toggle(t.p1_hotkey_title, t.p1_hotkey_desc, Some(hk_note), s.external.hotkey_conflict, SettingsHitId::HotkeyToggle, s.draft.is_hotkey_enabled())
        .action(t.p1_hotkey_record, None, None, false, SettingsHitId::HotkeyRecord, t.p1_hotkey_record, ButtonTone::Secondary, true)
        .toggle(t.p1_fullscreen_title, t.p1_fullscreen_desc, None, false, SettingsHitId::IgnoreFullscreenToggle, e.ignore_fullscreen)
        .finish(cy);

    let clear_act = (!e.fullscreen_blacklist.is_empty()).then_some((SettingsHitId::BlacklistClearAll, t.p1_clear_all, ButtonTone::Danger));
    let mut b3 = SectionBuilder::new_with_action(t.p1_sec_blacklist, x, w, *cy, clear_act);
    if e.fullscreen_blacklist.is_empty() {
        b3 = b3.empty(t.p1_blacklist_empty);
    } else {
        for (idx, proc_name) in e.fullscreen_blacklist.iter().enumerate() {
            b3 = b3.entry(proc_name.clone(), String::new(), None, false, vec![(SettingsHitId::BlacklistRemove(idx), t.p1_remove, ButtonTone::Danger, true)]);
        }
    }
    vec![s1, s2, b3.finish(cy)]
}

pub(super) fn build_page_content(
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
            let missing = s.external.is_custom_path_missing(&entry.path);
            let badge = Some(if missing { t.p2_path_missing } else { t.p2_path_ok }.to_string());
            b2 = b2.entry(custom_app_display_name(entry), entry.path.clone(), badge, missing, vec![(SettingsHitId::CustomShortcutRemove(idx), t.p1_remove, ButtonTone::Danger, true)]);
        }
    }
    let s2 = b2.finish(cy);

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
    let s5 = SectionBuilder::new(t.p2_sec_health, x, w, *cy)
        .action(t.p2_health_title, Some(t.p2_health_desc), Some(missing_paths_badge(miss, lang)), miss > 0, SettingsHitId::CheckMissingPaths, t.p2_health_btn, ButtonTone::Secondary, true)
        .finish(cy);
    vec![s1, s2, s3, s4, s5]
}

pub(super) fn build_page_appearance(
    x: f32,
    w: f32,
    cy: &mut f32,
    s: &SettingsSession,
    lang: UiLang,
) -> Vec<SettingsSection> {
    let t = settings_texts(lang);
    let ap = &s.draft.appearance;
    let theme_idx = match ThemeChoice::from_config(&ap.theme) { ThemeChoice::Auto => 0, ThemeChoice::Light => 1, ThemeChoice::Dark => 2 };
    let density_idx = match s.draft.resolved_glass_density() { GlassDensity::Minimal => 0, GlassDensity::Balanced => 1, GlassDensity::Crystal => 2 };
    let refl_idx = match s.draft.resolved_glass_reflection() { GlassReflection::Soft => 0, GlassReflection::Crystal => 1, GlassReflection::Subtle => 2 };
    let icon_idx = match s.draft.resolved_icon_style() { IconStyle::LiquidGlass => 0, IconStyle::Squircle => 1, IconStyle::Original => 2 };
    let fmt_idx = match s.draft.resolved_ambient_clock_format() { AmbientClockFormat::Auto => 0, AmbientClockFormat::H24 => 1, AmbientClockFormat::H12 => 2 };
    let lang_idx = match s.draft.resolved_language_pref() { LanguagePref::Auto => 0, LanguagePref::ZhCn => 1, LanguagePref::EnUs => 2 };
    let live_idx = if !ap.live_backdrop_refresh {
        Some(0)
    } else {
        s.draft.live_backdrop_interval_preset().map(|p| match p {
            LiveBackdropIntervalPreset::Eco => 1,
            LiveBackdropIntervalPreset::Standard => 2,
            LiveBackdropIntervalPreset::Fast => 3,
        })
    };
    let live_note = (ap.live_backdrop_refresh && live_idx.is_none())
        .then(|| custom_live_interval_note(s.draft.resolved_live_backdrop_interval_ms(), lang));

    let s1 = SectionBuilder::new(t.p3_sec_visual, x, w, *cy)
        .segmented(t.p3_theme_title, Some(t.p3_theme_desc), None, &[(SettingsHitId::Theme(ThemeChoice::Auto), t.p3_theme_auto), (SettingsHitId::Theme(ThemeChoice::Light), t.p3_theme_light), (SettingsHitId::Theme(ThemeChoice::Dark), t.p3_theme_dark)], Some(theme_idx))
        .segmented(t.p3_density_title, Some(t.p3_density_desc), None, &[(SettingsHitId::GlassDensity(GlassDensity::Minimal), t.p3_density_minimal), (SettingsHitId::GlassDensity(GlassDensity::Balanced), t.p3_density_balanced), (SettingsHitId::GlassDensity(GlassDensity::Crystal), t.p3_density_crystal)], Some(density_idx))
        .segmented(t.p3_reflection_title, Some(t.p3_reflection_desc), None, &[(SettingsHitId::GlassReflection(GlassReflection::Soft), t.p3_reflection_soft), (SettingsHitId::GlassReflection(GlassReflection::Crystal), t.p3_reflection_crystal), (SettingsHitId::GlassReflection(GlassReflection::Subtle), t.p3_reflection_subtle)], Some(refl_idx))
        .segmented(t.p3_icon_style_title, Some(t.p3_icon_style_desc), None, &[(SettingsHitId::IconStyle(IconStyle::LiquidGlass), t.p3_icon_liquid), (SettingsHitId::IconStyle(IconStyle::Squircle), t.p3_icon_squircle), (SettingsHitId::IconStyle(IconStyle::Original), t.p3_icon_original)], Some(icon_idx))
        .toggle(t.p3_bubble_title, t.p3_bubble_desc, None, false, SettingsHitId::RailScrubBubbleToggle, ap.rail_scrub_bubble)
        .toggle(t.p3_accent_title, t.p3_accent_desc, None, false, SettingsHitId::WallpaperAccentToggle, ap.follow_wallpaper_accent)
        .finish(cy);

    let s2 = SectionBuilder::new(t.p3_sec_ambient, x, w, *cy)
        .toggle(t.p3_ambient_title, t.p3_ambient_desc, None, false, SettingsHitId::DesktopAmbientToggle, ap.desktop_ambient)
        .toggle(t.p3_clock_only_title, t.p3_clock_only_desc, None, false, SettingsHitId::AmbientClockOnlyToggle, ap.ambient_clock_only)
        .segmented(t.p3_clock_fmt_title, Some(t.p3_clock_fmt_desc), None, &[(SettingsHitId::AmbientClockFormat(AmbientClockFormat::Auto), t.p3_clock_auto), (SettingsHitId::AmbientClockFormat(AmbientClockFormat::H24), t.p3_clock_24h), (SettingsHitId::AmbientClockFormat(AmbientClockFormat::H12), t.p3_clock_12h)], Some(fmt_idx))
        .finish(cy);

    let s3 = SectionBuilder::new(t.p3_sec_runtime, x, w, *cy)
        .segmented(t.p3_live_title, Some(t.p3_live_desc), live_note, &[(SettingsHitId::LiveBackdrop(None), t.p3_live_off), (SettingsHitId::LiveBackdrop(Some(LiveBackdropIntervalPreset::Eco)), t.p3_live_eco), (SettingsHitId::LiveBackdrop(Some(LiveBackdropIntervalPreset::Standard)), t.p3_live_standard), (SettingsHitId::LiveBackdrop(Some(LiveBackdropIntervalPreset::Fast)), t.p3_live_fast)], live_idx)
        .toggle(t.p3_power_title, t.p3_power_desc, None, false, SettingsHitId::AutoPowerSaverToggle, ap.auto_power_saver)
        .toggle(t.p3_autostart_title, t.p3_autostart_desc, None, false, SettingsHitId::AutostartToggle, s.external.autostart_enabled)
        .segmented(t.p3_lang_title, Some(t.p3_lang_desc), None, &[(SettingsHitId::Language(LanguagePref::Auto), t.p3_lang_auto), (SettingsHitId::Language(LanguagePref::ZhCn), t.p3_lang_zh), (SettingsHitId::Language(LanguagePref::EnUs), t.p3_lang_en)], Some(lang_idx))
        .finish(cy);

    let s4 = SectionBuilder::new(t.p3_sec_backup, x, w, *cy)
        .action_group(t.p3_sec_backup, t.p3_backup_desc, vec![
            (SettingsHitId::BackupExport, t.p3_backup_export, ButtonTone::Secondary, true),
            (SettingsHitId::BackupImport, t.p3_backup_import, ButtonTone::Secondary, true),
            (SettingsHitId::BackupRestore, t.p3_backup_restore, ButtonTone::Danger, s.external.has_pre_import_backup),
        ])
        .finish(cy);
    vec![s1, s2, s3, s4]
}

struct SectionBuilder {
    title: &'static str, header_rect: RectF, header_action: Option<InlineAction>,
    card_x: f32, card_w: f32, card_top: f32, row_y: f32, rows: Vec<SettingsRow>,
}

impl SectionBuilder {
    fn new(title: &'static str, x: f32, w: f32, start_y: f32) -> Self { Self::new_with_action(title, x, w, start_y, None) }
    fn new_with_action(title: &'static str, x: f32, w: f32, start_y: f32, act: Option<(SettingsHitId, &'static str, ButtonTone)>) -> Self {
        let header_rect = RectF { x, y: start_y, w, h: 28.0 };
        let header_action = act.map(|(id, label, tone)| {
            let bw = btn_width_for(label).min(w);
            InlineAction { id, label, rect: RectF { x: x + w - bw, y: start_y, w: bw, h: 26.0 }, tone, enabled: true }
        });
        Self { title, header_rect, header_action, card_x: x, card_w: w, card_top: start_y + 32.0, row_y: start_y + 32.0, rows: Vec::new() }
    }
    fn inner(&self) -> (f32, f32) { (self.card_x + 14.0, (self.card_w - 28.0).max(0.0)) }
    fn push_row(&mut self, row: SettingsRow) {
        self.row_y = row.rect.y + row.rect.h;
        self.rows.push(row);
    }

    fn toggle(mut self, label: &'static str, desc: &'static str, note: Option<String>, warn: bool, id: SettingsHitId, checked: bool) -> Self {
        let (ix, iw) = self.inner();
        let sw_w = 44.0_f32.min(iw);
        let text_w = (iw - sw_w - 14.0).max(40.0);
        let h = text_block_h(label, Some(desc), note.as_deref(), text_w).max(52.0);
        let sr = RectF { x: ix + iw - sw_w, y: self.row_y + (h - 24.0) * 0.5, w: sw_w, h: 24.0 };
        let rect = RectF { x: self.card_x, y: self.row_y, w: self.card_w, h };
        self.push_row(SettingsRow {
            rect, label, description: Some(desc),
            note, note_warning: warn, enabled: true, kind: SettingsControlKind::ToggleSwitch { id, checked, switch_rect: sr },
        });
        self
    }

    fn segmented(mut self, label: &'static str, desc: Option<&'static str>, note: Option<String>, items: &[(SettingsHitId, &'static str)], selected_index: Option<usize>) -> Self {
        let (ix, iw) = self.inner();
        let count = items.len().max(1);
        let inline = count == 2 && iw >= 460.0;
        let gap = 6.0;
        let (h, options) = if inline {
            let seg_w = 216.0_f32.min(iw * 0.5);
            let text_w = (iw - seg_w - 14.0).max(40.0);
            let rh = text_block_h(label, desc, note.as_deref(), text_w).max(52.0);
            let oy = self.row_y + (rh - 30.0) * 0.5;
            let opt_w = ((seg_w - gap) * 0.5).max(0.0);
            let ox = ix + iw - seg_w;
            (rh, items.iter().enumerate().map(|(i, (id, lbl))| SegmentOption { id: id.clone(), label: lbl, rect: RectF { x: ox + (i as f32) * (opt_w + gap), y: oy, w: opt_w, h: 30.0 }, enabled: true }).collect())
        } else {
            let th = text_block_h(label, desc, note.as_deref(), iw);
            let oy = self.row_y + th + 6.0;
            let opt_w = ((iw - gap * ((count - 1) as f32)) / (count as f32)).max(0.0);
            (th + 6.0 + 30.0 + 10.0, items.iter().enumerate().map(|(i, (id, lbl))| SegmentOption { id: id.clone(), label: lbl, rect: RectF { x: ix + (i as f32) * (opt_w + gap), y: oy, w: opt_w, h: 30.0 }, enabled: true }).collect())
        };
        let rect = RectF { x: self.card_x, y: self.row_y, w: self.card_w, h };
        self.push_row(SettingsRow {
            rect, label, description: desc,
            note, note_warning: false, enabled: true, kind: SettingsControlKind::SegmentedChoice { options, selected_index },
        });
        self
    }

    #[allow(clippy::too_many_arguments)]
    fn stepper(mut self, label: &'static str, desc: &'static str, value_text: String, dec_id: SettingsHitId, dec_en: bool, inc_id: SettingsHitId, inc_en: bool) -> Self {
        let (ix, iw) = self.inner();
        let ctrl_w = 166.0_f32.min(iw);
        let btn_w = 30.0_f32.min(ctrl_w * 0.25);
        let val_w = (ctrl_w - btn_w * 2.0 - 8.0).max(0.0);
        let text_w = (iw - ctrl_w - 14.0).max(40.0);
        let h = text_block_h(label, Some(desc), None, text_w).max(52.0);
        let cy = self.row_y + (h - 30.0) * 0.5;
        let sx = ix + iw - ctrl_w;
        let rect = RectF { x: self.card_x, y: self.row_y, w: self.card_w, h };
        self.push_row(SettingsRow {
            rect, label, description: Some(desc), note: None, note_warning: false, enabled: true,
            kind: SettingsControlKind::NumericStepper {
                value_text, dec_id, dec_rect: RectF { x: sx, y: cy, w: btn_w, h: 30.0 }, dec_enabled: dec_en,
                value_rect: RectF { x: sx + btn_w + 4.0, y: cy, w: val_w, h: 30.0 },
                inc_id, inc_rect: RectF { x: sx + btn_w + 4.0 + val_w + 4.0, y: cy, w: btn_w, h: 30.0 }, inc_enabled: inc_en,
            },
        });
        self
    }

    #[allow(clippy::too_many_arguments)]
    fn action(mut self, label: &'static str, desc: Option<&'static str>, note: Option<String>, warn: bool, id: SettingsHitId, btn_label: &'static str, tone: ButtonTone, en: bool) -> Self {
        let (ix, iw) = self.inner();
        let bw = btn_width_for(btn_label).min(iw * 0.55);
        let text_w = (iw - bw - 14.0).max(40.0);
        let h = text_block_h(label, desc, note.as_deref(), text_w).max(50.0);
        let br = RectF { x: ix + iw - bw, y: self.row_y + (h - 30.0) * 0.5, w: bw, h: 30.0 };
        let rect = RectF { x: self.card_x, y: self.row_y, w: self.card_w, h };
        self.push_row(SettingsRow {
            rect, label, description: desc, note, note_warning: warn, enabled: true,
            kind: SettingsControlKind::ActionButton { id, label: btn_label, button_rect: br, tone, enabled: en },
        });
        self
    }

    fn action_group(mut self, label: &'static str, desc: &'static str, defs: Vec<(SettingsHitId, &'static str, ButtonTone, bool)>) -> Self {
        let (ix, iw) = self.inner();
        let th = text_block_h(label, Some(desc), None, iw);
        let n = defs.len().max(1);
        let gap = 8.0;
        let bw = ((iw - gap * ((n - 1) as f32)) / (n as f32)).max(0.0);
        let by = self.row_y + th + 6.0;
        let buttons = defs.into_iter().enumerate().map(|(i, (id, lbl, tone, enabled))| InlineAction {
            id, label: lbl, rect: RectF { x: ix + (i as f32) * (bw + gap), y: by, w: bw, h: 32.0 }, tone, enabled,
        }).collect();
        let rect = RectF { x: self.card_x, y: self.row_y, w: self.card_w, h: th + 6.0 + 32.0 + 12.0 };
        self.push_row(SettingsRow {
            rect,
            label, description: Some(desc), note: None, note_warning: false, enabled: true, kind: SettingsControlKind::ActionGroup { buttons },
        });
        self
    }

    fn entry(mut self, title: String, subtitle: String, badge: Option<String>, badge_warning: bool, defs: Vec<(SettingsHitId, &'static str, ButtonTone, bool)>) -> Self {
        let (ix, iw) = self.inner();
        let gap = 6.0;
        let total_bw: f32 = defs.iter().map(|(_, lbl, _, _)| btn_width_for(lbl)).sum::<f32>() + gap * (defs.len().saturating_sub(1) as f32);
        let h = if subtitle.is_empty() { 44.0 } else { 54.0 };
        let mut bx = ix + iw - total_bw.min(iw);
        let actions = defs.into_iter().map(|(id, lbl, tone, enabled)| {
            let bw = btn_width_for(lbl).min(iw);
            let r = RectF { x: bx.max(ix), y: self.row_y + (h - 26.0) * 0.5, w: bw, h: 26.0 };
            bx += bw + gap;
            InlineAction { id, label: lbl, rect: r, tone, enabled }
        }).collect();
        let rect = RectF { x: self.card_x, y: self.row_y, w: self.card_w, h };
        self.push_row(SettingsRow {
            rect, label: "", description: None, note: None, note_warning: false, enabled: true,
            kind: SettingsControlKind::ListEntryRow { title, subtitle, badge, badge_warning, actions },
        });
        self
    }

    fn empty(mut self, text: &'static str) -> Self {
        let (_, iw) = self.inner();
        let h = 16.0 + 16.0 * (estimate_lines(text, iw, 12.0) as f32);
        let rect = RectF { x: self.card_x, y: self.row_y, w: self.card_w, h: h.max(42.0) };
        self.push_row(SettingsRow {
            rect, label: text, description: None, note: None, note_warning: false, enabled: false, kind: SettingsControlKind::EmptyHint { text },
        });
        self
    }

    fn finish(self, cursor_y: &mut f32) -> SettingsSection {
        let card_h = (self.row_y - self.card_top).max(0.0);
        *cursor_y = self.card_top + card_h + 18.0;
        SettingsSection { title: self.title, header_rect: self.header_rect, header_action: self.header_action, card_rect: RectF { x: self.card_x, y: self.card_top, w: self.card_w, h: card_h }, rows: self.rows }
    }
}

fn btn_width_for(label: &str) -> f32 {
    let text_w: f32 = label.chars().map(|c| if c.is_ascii() { 7.0 } else { 13.0 }).sum();
    (text_w + 22.0).clamp(58.0, 180.0)
}

pub(crate) const ROW_TEXT_PAD_Y_DIP: f32 = 10.0;
pub(crate) const ROW_TEXT_GAP_DIP: f32 = 2.0;
pub(crate) const ROW_LABEL_LINE_H_DIP: f32 = 18.0;
pub(crate) const ROW_DESC_LINE_H_DIP: f32 = 15.5;

pub(crate) fn estimate_lines(text: &str, max_w: f32, font_dip: f32) -> usize {
    if text.is_empty() || max_w <= font_dip {
        return 1;
    }
    let total: f32 = text
        .chars()
        .map(|c| if c.is_ascii() { font_dip * 0.56 } else { font_dip * 1.05 })
        .sum();
    (total / max_w).ceil().clamp(1.0, 4.0) as usize
}

fn text_block_h(label: &str, desc: Option<&str>, note: Option<&str>, max_w: f32) -> f32 {
    let mut h = ROW_TEXT_PAD_Y_DIP
        + ROW_LABEL_LINE_H_DIP * (estimate_lines(label, max_w, 13.5) as f32);
    if let Some(d) = desc {
        h += ROW_TEXT_GAP_DIP + ROW_DESC_LINE_H_DIP * (estimate_lines(d, max_w, 12.0) as f32);
    }
    if let Some(n) = note {
        h += ROW_TEXT_GAP_DIP + ROW_DESC_LINE_H_DIP * (estimate_lines(n, max_w, 12.0) as f32);
    }
    h + ROW_TEXT_PAD_Y_DIP
}
