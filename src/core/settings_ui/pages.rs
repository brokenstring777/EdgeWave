//! 设置面板导航、底栏与 3 页卡片构建器（纯几何计算，零渲染依赖）。

mod appearance_page;
mod content_page;

pub(super) use self::appearance_page::build_page_appearance;
pub(super) use self::content_page::build_page_content;

use super::layout::{
    ButtonTone, FooterButtonLayout, InlineAction, NavItemLayout, SegmentOption,
    SettingsControlKind, SettingsRow, SettingsSection,
};
use super::state::{
    can_step_release_guard_down, can_step_release_guard_up, SettingsHitId, SettingsPage,
    SettingsSession,
};
use super::texts::{
    custom_hover_delay_note, custom_trigger_zone_note, format_ms_value, hotkey_status_note,
    settings_texts, SettingsTexts,
};
use crate::core::config::{SensitivityPreset, TriggerZonePreset};
use crate::core::i18n::UiLang;
use crate::core::model::RectF;

pub(super) fn build_nav_items(
    sidebar: RectF,
    active: SettingsPage,
    t: &SettingsTexts,
) -> Vec<NavItemLayout> {
    let pad = 10.0;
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

pub(super) struct SectionBuilder {
    title: &'static str, header_rect: RectF, header_action: Option<InlineAction>,
    card_x: f32, card_w: f32, card_top: f32, row_y: f32, rows: Vec<SettingsRow>,
}

impl SectionBuilder {
    pub(super) fn new(title: &'static str, x: f32, w: f32, start_y: f32) -> Self { Self::new_with_action(title, x, w, start_y, None) }
    pub(super) fn new_with_action(title: &'static str, x: f32, w: f32, start_y: f32, act: Option<(SettingsHitId, &'static str, ButtonTone)>) -> Self {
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

    pub(super) fn toggle(self, label: &'static str, desc: &'static str, note: Option<String>, warn: bool, id: SettingsHitId, checked: bool) -> Self {
        self.toggle_with_enabled(label, desc, note, warn, id, checked, true)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn toggle_with_enabled(mut self, label: &'static str, desc: &'static str, note: Option<String>, warn: bool, id: SettingsHitId, checked: bool, enabled: bool) -> Self {
        let (ix, iw) = self.inner();
        let sw_w = 44.0_f32.min(iw);
        let text_w = (iw - sw_w - 14.0).max(40.0);
        let h = text_block_h(label, Some(desc), note.as_deref(), text_w).max(52.0);
        let sr = RectF { x: ix + iw - sw_w, y: self.row_y + (h - 24.0) * 0.5, w: sw_w, h: 24.0 };
        let rect = RectF { x: self.card_x, y: self.row_y, w: self.card_w, h };
        self.push_row(SettingsRow {
            rect, label, description: Some(desc),
            note, note_warning: warn, enabled, kind: SettingsControlKind::ToggleSwitch { id, checked, switch_rect: sr },
        });
        self
    }

    pub(super) fn segmented(mut self, label: &'static str, desc: Option<&'static str>, note: Option<String>, items: &[(SettingsHitId, &'static str)], selected_index: Option<usize>) -> Self {
        let (ix, iw) = self.inner();
        let count = items.len().max(1);
        let gap = 6.0;
        let max_opt_w = items.iter().map(|(_, lbl)| btn_width_for(lbl)).fold(0.0_f32, f32::max);
        let need_seg_w = max_opt_w * 2.0 + gap;
        let inline = count == 2 && iw >= 460.0 && (iw - need_seg_w - 14.0 >= 170.0);
        let (h, options) = if inline {
            let seg_w = need_seg_w.max(216.0);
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
    pub(super) fn action(mut self, label: &'static str, desc: Option<&'static str>, note: Option<String>, warn: bool, id: SettingsHitId, btn_label: &'static str, tone: ButtonTone, en: bool) -> Self {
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

    fn action_group(
        mut self,
        label: &'static str,
        desc: &'static str,
        note: Option<String>,
        defs: Vec<(SettingsHitId, &'static str, ButtonTone, bool)>,
    ) -> Self {
        let (ix, iw) = self.inner();
        let th = text_block_h(label, Some(desc), note.as_deref(), iw);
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
            label, description: Some(desc), note, note_warning: false, enabled: true, kind: SettingsControlKind::ActionGroup { buttons },
        });
        self
    }

    pub(super) fn entry(mut self, title: String, subtitle: String, badge: Option<String>, badge_warning: bool, defs: Vec<(SettingsHitId, &'static str, ButtonTone, bool)>) -> Self {
        let (ix, iw) = self.inner();
        let gap = 6.0;
        let total_gap = gap * (defs.len().saturating_sub(1) as f32);
        let raw_btn_sum: f32 = defs.iter().map(|(_, lbl, _, _)| btn_width_for(lbl)).sum();
        let total_bw = raw_btn_sum + total_gap;
        let badge_w = if badge.is_some() { 72.0 } else { 0.0 };
        let min_title_w = 140.0;
        let stacked = !defs.is_empty() && total_bw + badge_w + min_title_w > iw;
        let (h, actions) = if stacked {
            let text_h = if subtitle.is_empty() { 34.0 } else { 50.0 };
            let by = self.row_y + text_h + 4.0;
            let scale = if total_bw > iw && raw_btn_sum > 0.0 {
                (iw - total_gap).max(0.0) / raw_btn_sum
            } else {
                1.0
            };
            let mut bx = ix;
            let acts = defs.into_iter().map(|(id, lbl, tone, enabled)| {
                let bw = (btn_width_for(lbl) * scale).max(0.0);
                let r = RectF { x: bx, y: by, w: bw, h: 26.0 };
                bx += bw + gap;
                InlineAction { id, label: lbl, rect: r, tone, enabled }
            }).collect();
            (text_h + 4.0 + 26.0 + 10.0, acts)
        } else {
            let rh = if subtitle.is_empty() { 44.0 } else { 54.0 };
            let mut bx = ix + iw - total_bw.min(iw);
            let acts = defs.into_iter().map(|(id, lbl, tone, enabled)| {
                let bw = btn_width_for(lbl).min(iw);
                let r = RectF { x: bx.max(ix), y: self.row_y + (rh - 26.0) * 0.5, w: bw, h: 26.0 };
                bx += bw + gap;
                InlineAction { id, label: lbl, rect: r, tone, enabled }
            }).collect();
            (rh, acts)
        };
        let rect = RectF { x: self.card_x, y: self.row_y, w: self.card_w, h };
        self.push_row(SettingsRow {
            rect, label: "", description: None, note: None, note_warning: false, enabled: true,
            kind: SettingsControlKind::ListEntryRow { title, subtitle, badge, badge_warning, actions },
        });
        self
    }

    pub(super) fn empty(mut self, text: &'static str) -> Self {
        let (_, iw) = self.inner();
        let h = 16.0 + 16.0 * (estimate_lines(text, iw, 12.0) as f32);
        let rect = RectF { x: self.card_x, y: self.row_y, w: self.card_w, h: h.max(42.0) };
        self.push_row(SettingsRow {
            rect, label: text, description: None, note: None, note_warning: false, enabled: false, kind: SettingsControlKind::EmptyHint { text },
        });
        self
    }

    pub(super) fn finish(self, cursor_y: &mut f32) -> SettingsSection {
        let card_h = (self.row_y - self.card_top).max(0.0);
        *cursor_y = self.card_top + card_h + 18.0;
        SettingsSection { title: self.title, header_rect: self.header_rect, header_action: self.header_action, card_rect: RectF { x: self.card_x, y: self.card_top, w: self.card_w, h: card_h }, rows: self.rows }
    }
}

pub(super) fn btn_width_for(label: &str) -> f32 {
    let text_w: f32 = label.chars().map(|c| if c.is_ascii() { 7.0 } else { 13.0 }).sum();
    (text_w + 20.0).clamp(46.0, 180.0)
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
