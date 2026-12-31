//! 设置面板纯色 Direct2D 绘制器（纯消费者，无业务逻辑分支）。

use super::surface::to_d2d_color;
use super::text::SettingsTextCache;
use crate::core::model::RectF;
use crate::core::settings_ui::{
    estimate_lines, ButtonTone, FooterStatus, InlineAction, RgbaColor, SettingsControlKind,
    SettingsHitId, SettingsLayoutFrame, SettingsRow, SettingsSection, SettingsSession,
    SettingsTheme, CARD_RADIUS_DIP, CONTROL_RADIUS_DIP, FOCUS_RING_STROKE_DIP,
    ROW_DESC_LINE_H_DIP, ROW_LABEL_LINE_H_DIP, ROW_TEXT_GAP_DIP, ROW_TEXT_PAD_Y_DIP,
    SETTINGS_TYPOGRAPHY,
};
use windows::Win32::Graphics::Direct2D::Common::{D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1RenderTarget, ID2D1SolidColorBrush, D2D1_ANTIALIAS_MODE_ALIASED,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::IDWriteTextFormat;

/// 绘制完整的一帧设置面板（侧栏、严格裁剪的内容滚动区、底部固定栏与焦点环）。
pub(super) fn paint_settings_frame(
    target: &ID2D1RenderTarget,
    brush: &ID2D1SolidColorBrush,
    text: &SettingsTextCache,
    frame: &SettingsLayoutFrame,
    theme: &SettingsTheme,
    session: &SettingsSession,
) {
    let hovered = session.hovered_id.as_ref();
    let focused = session.focused_id.as_ref();

    // SAFETY: target 与 brush 在 BeginDraw..EndDraw 期间有效且归属同一渲染目标。
    unsafe {
        target.Clear(Some(&to_d2d_color(theme.window_bg)));
        paint_sidebar(target, brush, text, frame, theme, hovered, focused);

        // 内容滚动区严格裁剪，绝不越界覆盖左侧导航栏或底部固定栏。
        let clip = to_d2d_rect(frame.content_clip_rect);
        target.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
        paint_content_body(target, brush, text, frame, theme, hovered, focused);
        paint_scrollbar(target, brush, frame, theme);
        target.PopAxisAlignedClip();

        paint_footer(target, brush, text, frame, theme, hovered, focused);
    }
}

unsafe fn paint_sidebar(
    t: &ID2D1RenderTarget,
    b: &ID2D1SolidColorBrush,
    tx: &SettingsTextCache,
    frame: &SettingsLayoutFrame,
    th: &SettingsTheme,
    hovered: Option<&SettingsHitId>,
    focused: Option<&SettingsHitId>,
) {
    fill_rect(t, b, frame.sidebar_rect, th.sidebar_bg);
    let border = RectF {
        x: (frame.sidebar_rect.x + frame.sidebar_rect.w - 1.0).max(0.0),
        y: frame.sidebar_rect.y,
        w: 1.0,
        h: frame.sidebar_rect.h,
    };
    fill_rect(t, b, border, th.sidebar_border);

    for nav in &frame.nav_items {
        let is_hover = hovered == Some(&nav.id);
        let is_focus = focused == Some(&nav.id);
        if nav.active {
            fill_rounded(t, b, nav.rect, CONTROL_RADIUS_DIP, th.nav_active);
            let pill = RectF {
                x: nav.rect.x + 2.0,
                y: nav.rect.y + 9.0,
                w: 3.0,
                h: (nav.rect.h - 18.0).max(0.0),
            };
            fill_rounded(t, b, pill, 1.5, th.nav_indicator);
        } else if is_hover {
            fill_rounded(t, b, nav.rect, CONTROL_RADIUS_DIP, th.nav_hover);
        }
        let label_rect = RectF { x: nav.rect.x + 12.0, y: nav.rect.y, w: (nav.rect.w - 16.0).max(0.0), h: nav.rect.h };
        let fmt = if nav.active { &tx.nav_item_active } else { &tx.nav_item };
        let color = if nav.active { th.text_primary } else { th.text_secondary };
        draw_text(t, b, nav.label, fmt, label_rect, color);
        if is_focus {
            stroke_focus_ring(t, b, nav.rect, CONTROL_RADIUS_DIP, th.focus_ring);
        }
    }
}

unsafe fn paint_content_body(
    t: &ID2D1RenderTarget,
    b: &ID2D1SolidColorBrush,
    tx: &SettingsTextCache,
    frame: &SettingsLayoutFrame,
    th: &SettingsTheme,
    hovered: Option<&SettingsHitId>,
    focused: Option<&SettingsHitId>,
) {
    let title_rect = RectF { x: frame.page_title_rect.x, y: frame.page_title_rect.y, w: frame.page_title_rect.w, h: 30.0 };
    draw_text(t, b, frame.page_title, &tx.page_title, title_rect, th.text_primary);
    let sub_rect = RectF { x: frame.page_title_rect.x, y: frame.page_title_rect.y + 30.0, w: frame.page_title_rect.w, h: (frame.page_title_rect.h - 30.0).max(0.0) };
    draw_text(t, b, frame.page_subtitle, &tx.control_desc, sub_rect, th.text_secondary);

    for sec in &frame.sections {
        paint_section(t, b, tx, sec, frame.content_clip_rect, th, hovered, focused);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_section(
    t: &ID2D1RenderTarget,
    b: &ID2D1SolidColorBrush,
    tx: &SettingsTextCache,
    sec: &SettingsSection,
    clip: RectF,
    th: &SettingsTheme,
    hovered: Option<&SettingsHitId>,
    focused: Option<&SettingsHitId>,
) {
    let hdr_bottom = sec.card_rect.y + sec.card_rect.h;
    if hdr_bottom < clip.y - 4.0 || sec.header_rect.y > clip.y + clip.h + 4.0 {
        return;
    }
    let title_w = sec
        .header_action
        .as_ref()
        .map(|a| (a.rect.x - sec.header_rect.x - 8.0).max(0.0))
        .unwrap_or(sec.header_rect.w);
    draw_text(t, b, sec.title, &tx.section_title, RectF { x: sec.header_rect.x, y: sec.header_rect.y, w: title_w, h: sec.header_rect.h }, th.text_primary);
    if let Some(act) = &sec.header_action {
        paint_button(t, b, tx, act, th, hovered, focused);
    }

    fill_rounded(t, b, sec.card_rect, CARD_RADIUS_DIP, th.card_bg);
    stroke_rounded(t, b, sec.card_rect, CARD_RADIUS_DIP, 1.0, th.card_border);

    for (idx, row) in sec.rows.iter().enumerate() {
        if idx > 0 {
            fill_rect(t, b, RectF { x: row.rect.x + 14.0, y: row.rect.y, w: (row.rect.w - 28.0).max(0.0), h: 1.0 }, th.divider);
        }
        paint_row(t, b, tx, row, th, hovered, focused);
    }
}

unsafe fn paint_row(
    t: &ID2D1RenderTarget,
    b: &ID2D1SolidColorBrush,
    tx: &SettingsTextCache,
    row: &SettingsRow,
    th: &SettingsTheme,
    hovered: Option<&SettingsHitId>,
    focused: Option<&SettingsHitId>,
) {
    let ix = row.rect.x + 14.0;
    let iw = (row.rect.w - 28.0).max(0.0);

    match &row.kind {
        SettingsControlKind::EmptyHint { text } => {
            draw_text(
                t,
                b,
                text,
                &tx.control_desc,
                RectF { x: ix, y: row.rect.y + 8.0, w: iw, h: (row.rect.h - 16.0).max(0.0) },
                th.text_secondary,
            );
            return;
        }
        SettingsControlKind::ListEntryRow {
            title,
            subtitle,
            badge,
            badge_warning,
            actions,
        } => {
            paint_list_entry(t, b, tx, row.rect, title, subtitle, badge.as_deref(), *badge_warning, actions, th, hovered, focused);
            return;
        }
        _ => {}
    }

    let text_w = match &row.kind {
        SettingsControlKind::ToggleSwitch { switch_rect, .. } => (switch_rect.x - ix - 14.0).max(40.0),
        SettingsControlKind::NumericStepper { dec_rect, .. } => (dec_rect.x - ix - 14.0).max(40.0),
        SettingsControlKind::ActionButton { button_rect, .. } => (button_rect.x - ix - 14.0).max(40.0),
        SettingsControlKind::SegmentedChoice { options, .. } => {
            if let Some(first) = options.first() {
                if first.rect.x > ix + 40.0 {
                    (first.rect.x - ix - 14.0).max(40.0)
                } else {
                    iw
                }
            } else {
                iw
            }
        }
        SettingsControlKind::ActionGroup { .. } => iw,
        _ => iw,
    };

    let mut ty = row.rect.y + ROW_TEXT_PAD_Y_DIP;
    let label_h = ROW_LABEL_LINE_H_DIP
        * (estimate_lines(row.label, text_w, SETTINGS_TYPOGRAPHY.control_title_dip) as f32);
    draw_text(
        t,
        b,
        row.label,
        &tx.control_title,
        RectF { x: ix, y: ty, w: text_w, h: label_h },
        if row.enabled { th.text_primary } else { th.text_disabled },
    );
    ty += label_h;
    if let Some(desc) = row.description {
        ty += ROW_TEXT_GAP_DIP;
        let desc_h = ROW_DESC_LINE_H_DIP
            * (estimate_lines(desc, text_w, SETTINGS_TYPOGRAPHY.control_desc_dip) as f32);
        draw_text(
            t,
            b,
            desc,
            &tx.control_desc,
            RectF { x: ix, y: ty, w: text_w, h: desc_h },
            th.text_secondary,
        );
        ty += desc_h;
    }
    if let Some(note) = &row.note {
        ty += ROW_TEXT_GAP_DIP;
        let note_h = ROW_DESC_LINE_H_DIP
            * (estimate_lines(note, text_w, SETTINGS_TYPOGRAPHY.control_desc_dip) as f32);
        let color = if row.note_warning { th.warning } else { th.accent };
        draw_text(
            t,
            b,
            note,
            &tx.control_desc,
            RectF { x: ix, y: ty, w: text_w, h: note_h },
            color,
        );
    }

    match &row.kind {
        SettingsControlKind::ToggleSwitch { id, checked, switch_rect } => {
            paint_toggle(t, b, *switch_rect, *checked, row.enabled, hovered == Some(id), focused == Some(id), th);
        }
        SettingsControlKind::SegmentedChoice { options, selected_index } => {
            for (i, opt) in options.iter().enumerate() {
                let selected = *selected_index == Some(i);
                let is_hover = hovered == Some(&opt.id);
                let is_focus = focused == Some(&opt.id);
                let (bg, border, fg) = if selected {
                    (if is_hover { th.accent_hover } else { th.accent }, th.accent, th.text_on_accent)
                } else {
                    (if is_hover { th.control_hover } else { th.control_bg }, th.control_border, th.text_primary)
                };
                fill_rounded(t, b, opt.rect, CONTROL_RADIUS_DIP, bg);
                stroke_rounded(t, b, opt.rect, CONTROL_RADIUS_DIP, 1.0, border);
                draw_text(t, b, opt.label, &tx.button, opt.rect, fg);
                if is_focus {
                    stroke_focus_ring(t, b, opt.rect, CONTROL_RADIUS_DIP, th.focus_ring);
                }
            }
        }
        SettingsControlKind::NumericStepper {
            value_text,
            dec_id,
            dec_rect,
            dec_enabled,
            value_rect,
            inc_id,
            inc_rect,
            inc_enabled,
        } => {
            paint_raw_button(t, b, tx, *dec_rect, "−", ButtonTone::Secondary, *dec_enabled, hovered == Some(dec_id), focused == Some(dec_id), th);
            fill_rounded(t, b, *value_rect, CONTROL_RADIUS_DIP, th.card_bg);
            stroke_rounded(t, b, *value_rect, CONTROL_RADIUS_DIP, 1.0, th.control_border);
            draw_text(t, b, value_text, &tx.badge, *value_rect, th.text_primary);
            paint_raw_button(t, b, tx, *inc_rect, "+", ButtonTone::Secondary, *inc_enabled, hovered == Some(inc_id), focused == Some(inc_id), th);
        }
        SettingsControlKind::ActionButton { id, label, button_rect, tone, enabled } => {
            paint_raw_button(t, b, tx, *button_rect, label, *tone, *enabled, hovered == Some(id), focused == Some(id), th);
        }
        SettingsControlKind::ActionGroup { buttons } => {
            for btn in buttons {
                paint_button(t, b, tx, btn, th, hovered, focused);
            }
        }
        SettingsControlKind::EmptyHint { .. } | SettingsControlKind::ListEntryRow { .. } => {}
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_list_entry(
    t: &ID2D1RenderTarget,
    b: &ID2D1SolidColorBrush,
    tx: &SettingsTextCache,
    row_rect: RectF,
    title: &str,
    subtitle: &str,
    badge: Option<&str>,
    badge_warning: bool,
    actions: &[InlineAction],
    th: &SettingsTheme,
    hovered: Option<&SettingsHitId>,
    focused: Option<&SettingsHitId>,
) {
    let ix = row_rect.x + 14.0;
    let stacked = actions.first().is_some_and(|a| a.rect.y >= row_rect.y + 34.0);
    let text_h = if !stacked { row_rect.h } else if subtitle.is_empty() { 34.0 } else { 50.0 };
    let right_limit = if stacked {
        row_rect.x + row_rect.w - 14.0
    } else {
        actions.first().map(|a| a.rect.x - 10.0).unwrap_or(row_rect.x + row_rect.w - 14.0)
    };
    let badge_w = if badge.is_some() { 64.0 } else { 0.0 };
    let text_w = (right_limit - ix - badge_w - if badge.is_some() { 8.0 } else { 0.0 }).max(40.0);

    if subtitle.is_empty() {
        draw_text(t, b, title, &tx.list_title, RectF { x: ix, y: row_rect.y, w: text_w, h: text_h }, th.text_primary);
    } else {
        draw_text(t, b, title, &tx.list_title, RectF { x: ix, y: row_rect.y + 6.0, w: text_w, h: 22.0 }, th.text_primary);
        draw_text(t, b, subtitle, &tx.list_subtitle, RectF { x: ix, y: row_rect.y + 28.0, w: text_w, h: 20.0 }, th.text_secondary);
    }
    if let Some(label) = badge {
        let br = RectF {
            x: (right_limit - badge_w).max(ix),
            y: row_rect.y + (text_h - 22.0) * 0.5,
            w: badge_w,
            h: 22.0,
        };
        let (bg, fg) = if badge_warning {
            (th.warning_soft, th.warning)
        } else {
            (th.accent_soft, th.accent)
        };
        fill_rounded(t, b, br, 11.0, bg);
        draw_text(t, b, label, &tx.badge, br, fg);
    }
    for act in actions {
        paint_button(t, b, tx, act, th, hovered, focused);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_toggle(
    t: &ID2D1RenderTarget,
    b: &ID2D1SolidColorBrush,
    rect: RectF,
    checked: bool,
    enabled: bool,
    is_hover: bool,
    is_focus: bool,
    th: &SettingsTheme,
) {
    let radius = rect.h * 0.5;
    if !enabled {
        fill_rounded(t, b, rect, radius, th.control_disabled_bg);
        stroke_rounded(t, b, rect, radius, 1.5, th.control_disabled_border);
    } else if checked {
        fill_rounded(t, b, rect, radius, if is_hover { th.accent_hover } else { th.toggle_on_track });
    } else {
        fill_rounded(t, b, rect, radius, if is_hover { th.control_hover } else { th.toggle_off_track });
        stroke_rounded(t, b, rect, radius, 1.5, th.toggle_off_border);
    }
    let knob_r = (rect.h - 8.0) * 0.5;
    let cx = if checked { rect.x + rect.w - radius } else { rect.x + radius };
    let knob_color = if !enabled { th.text_disabled } else if checked { th.toggle_on_knob } else { th.toggle_off_knob };
    b.SetColor(&to_d2d_color(knob_color));
    t.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: rect.y + radius }, radiusX: knob_r, radiusY: knob_r }, b);
    if is_focus && enabled { stroke_focus_ring(t, b, rect, radius, th.focus_ring); }
}

unsafe fn paint_button(
    t: &ID2D1RenderTarget,
    b: &ID2D1SolidColorBrush,
    tx: &SettingsTextCache,
    act: &InlineAction,
    th: &SettingsTheme,
    hovered: Option<&SettingsHitId>,
    focused: Option<&SettingsHitId>,
) {
    paint_raw_button(t, b, tx, act.rect, act.label, act.tone, act.enabled, hovered == Some(&act.id), focused == Some(&act.id), th);
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_raw_button(
    t: &ID2D1RenderTarget,
    b: &ID2D1SolidColorBrush,
    tx: &SettingsTextCache,
    rect: RectF,
    label: &str,
    tone: ButtonTone,
    enabled: bool,
    is_hover: bool,
    is_focus: bool,
    th: &SettingsTheme,
) {
    let (bg, border, fg) = if !enabled {
        (th.control_disabled_bg, th.control_disabled_border, th.text_disabled)
    } else {
        match tone {
            ButtonTone::Primary => (if is_hover { th.accent_hover } else { th.accent }, th.accent, th.text_on_accent),
            ButtonTone::Danger => (if is_hover { th.danger } else { th.danger_soft }, th.danger, if is_hover { th.text_on_danger } else { th.danger }),
            ButtonTone::Secondary => (if is_hover { th.control_hover } else { th.control_bg }, th.control_border, th.text_primary),
        }
    };
    fill_rounded(t, b, rect, CONTROL_RADIUS_DIP, bg);
    stroke_rounded(t, b, rect, CONTROL_RADIUS_DIP, 1.0, border);
    draw_text(t, b, label, &tx.button, rect, fg);
    if is_focus && enabled {
        stroke_focus_ring(t, b, rect, CONTROL_RADIUS_DIP, th.focus_ring);
    }
}

unsafe fn paint_scrollbar(t: &ID2D1RenderTarget, b: &ID2D1SolidColorBrush, frame: &SettingsLayoutFrame, th: &SettingsTheme) {
    if let Some(track) = frame.scrollbar_track_rect {
        fill_rounded(t, b, track, track.w * 0.5, th.scroll_track);
    }
    if let Some(thumb) = frame.scrollbar_thumb_rect {
        fill_rounded(t, b, thumb, thumb.w * 0.5, th.scroll_thumb);
    }
}

unsafe fn paint_footer(
    t: &ID2D1RenderTarget,
    b: &ID2D1SolidColorBrush,
    tx: &SettingsTextCache,
    frame: &SettingsLayoutFrame,
    th: &SettingsTheme,
    hovered: Option<&SettingsHitId>,
    focused: Option<&SettingsHitId>,
) {
    fill_rect(t, b, frame.footer_rect, th.footer_bg);
    fill_rect(t, b, RectF { x: frame.footer_rect.x, y: frame.footer_rect.y, w: frame.footer_rect.w, h: 1.0 }, th.footer_border);
    let status_color = match frame.footer_status {
        FooterStatus::Synced => th.text_secondary,
        FooterStatus::Dirty => th.text_primary,
        FooterStatus::Previewing => th.accent,
        FooterStatus::PreviewStale => th.warning,
    };
    draw_text(t, b, frame.footer_status_text, &tx.footer_status, frame.footer_status_rect, status_color);
    for btn in &frame.footer_buttons {
        paint_raw_button(t, b, tx, btn.rect, btn.label, btn.tone, btn.enabled, hovered == Some(&btn.id), focused == Some(&btn.id), th);
    }
}

#[inline]
const fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.x + r.w, bottom: r.y + r.h }
}

unsafe fn fill_rect(t: &ID2D1RenderTarget, b: &ID2D1SolidColorBrush, r: RectF, c: RgbaColor) {
    b.SetColor(&to_d2d_color(c));
    t.FillRectangle(&to_d2d_rect(r), b);
}

unsafe fn fill_rounded(t: &ID2D1RenderTarget, b: &ID2D1SolidColorBrush, r: RectF, rad: f32, c: RgbaColor) {
    b.SetColor(&to_d2d_color(c));
    t.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: to_d2d_rect(r), radiusX: rad, radiusY: rad }, b);
}

unsafe fn stroke_rounded(t: &ID2D1RenderTarget, b: &ID2D1SolidColorBrush, r: RectF, rad: f32, w: f32, c: RgbaColor) {
    b.SetColor(&to_d2d_color(c));
    let inset = w * 0.5;
    let rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F { left: r.x + inset, top: r.y + inset, right: r.x + r.w - inset, bottom: r.y + r.h - inset },
        radiusX: (rad - inset).max(0.0),
        radiusY: (rad - inset).max(0.0),
    };
    t.DrawRoundedRectangle(&rr, b, w, None);
}

unsafe fn stroke_focus_ring(t: &ID2D1RenderTarget, b: &ID2D1SolidColorBrush, r: RectF, rad: f32, c: RgbaColor) {
    stroke_rounded(
        t,
        b,
        RectF { x: r.x - 1.5, y: r.y - 1.5, w: r.w + 3.0, h: r.h + 3.0 },
        rad + 1.5,
        FOCUS_RING_STROKE_DIP,
        c,
    );
}

unsafe fn draw_text(t: &ID2D1RenderTarget, b: &ID2D1SolidColorBrush, text: &str, fmt: &IDWriteTextFormat, rect: RectF, c: RgbaColor) {
    if text.is_empty() || rect.w <= 1.0 || rect.h <= 1.0 {
        return;
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    b.SetColor(&to_d2d_color(c));
    t.DrawText(&wide, fmt, &to_d2d_rect(rect), b, D2D1_DRAW_TEXT_OPTIONS_CLIP, windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL);
}
