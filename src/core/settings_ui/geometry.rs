//! 设置面板布局几何辅助：矩形交集、滚动条计算、位移、控件命中与焦点顺序收集。

use super::layout::{FooterButtonLayout, NavItemLayout, SettingsControlKind, SettingsSection};
use super::state::SettingsHitId;
use super::theme::{SCROLL_BAR_MARGIN_DIP, SCROLL_BAR_W_DIP};
use crate::core::model::RectF;

/// 返回两矩形严格正面积交集。
pub fn rect_intersect(a: RectF, b: RectF) -> Option<RectF> {
    let x1 = a.x.max(b.x);
    let y1 = a.y.max(b.y);
    let x2 = (a.x + a.w).min(b.x + b.w);
    let y2 = (a.y + a.h).min(b.y + b.h);
    (x2 > x1 && y2 > y1).then_some(RectF {
        x: x1,
        y: y1,
        w: x2 - x1,
        h: y2 - y1,
    })
}

pub(super) fn build_scrollbar(
    clip: RectF,
    content_height: f32,
    max_scroll: f32,
    scroll_y: f32,
) -> (Option<RectF>, Option<RectF>) {
    if max_scroll <= 0.5 || clip.h <= 24.0 {
        return (None, None);
    }
    let track_x = (clip.x + clip.w - SCROLL_BAR_W_DIP - SCROLL_BAR_MARGIN_DIP).max(clip.x);
    let track_y = clip.y + 8.0;
    let track_h = (clip.h - 16.0).max(0.0);
    let ratio = (clip.h / content_height.max(1.0)).clamp(0.10, 1.0);
    let thumb_h = (track_h * ratio).max(24.0).min(track_h);
    let thumb_y = track_y + (track_h - thumb_h) * (scroll_y / max_scroll);
    (
        Some(RectF {
            x: track_x,
            y: track_y,
            w: SCROLL_BAR_W_DIP,
            h: track_h,
        }),
        Some(RectF {
            x: track_x,
            y: thumb_y,
            w: SCROLL_BAR_W_DIP,
            h: thumb_h,
        }),
    )
}

fn shift_rect(r: &mut RectF, dy: f32) {
    r.y += dy;
}

pub(super) fn shift_sections(sections: &mut [SettingsSection], dy: f32) {
    for s in sections {
        shift_rect(&mut s.header_rect, dy);
        if let Some(a) = &mut s.header_action {
            shift_rect(&mut a.rect, dy);
        }
        shift_rect(&mut s.card_rect, dy);
        for row in &mut s.rows {
            shift_rect(&mut row.rect, dy);
            match &mut row.kind {
                SettingsControlKind::ToggleSwitch { switch_rect, .. } => {
                    shift_rect(switch_rect, dy);
                }
                SettingsControlKind::SegmentedChoice { options, .. } => {
                    options.iter_mut().for_each(|o| shift_rect(&mut o.rect, dy));
                }
                SettingsControlKind::NumericStepper {
                    dec_rect,
                    value_rect,
                    inc_rect,
                    ..
                } => {
                    shift_rect(dec_rect, dy);
                    shift_rect(value_rect, dy);
                    shift_rect(inc_rect, dy);
                }
                SettingsControlKind::ActionButton { button_rect, .. } => {
                    shift_rect(button_rect, dy);
                }
                SettingsControlKind::ActionGroup { buttons }
                | SettingsControlKind::ListEntryRow {
                    actions: buttons, ..
                } => {
                    buttons.iter_mut().for_each(|b| shift_rect(&mut b.rect, dy));
                }
                SettingsControlKind::EmptyHint { .. } => {}
            }
        }
    }
}

pub(super) fn hit_control_kind(
    kind: &SettingsControlKind,
    x: f32,
    y: f32,
    clip: RectF,
) -> Option<(SettingsHitId, RectF)> {
    match kind {
        SettingsControlKind::ToggleSwitch {
            id, switch_rect, ..
        } => rect_intersect(*switch_rect, clip)
            .filter(|r| r.contains(x, y))
            .map(|r| (id.clone(), r)),
        SettingsControlKind::SegmentedChoice { options, .. } => options.iter().find_map(|o| {
            o.enabled
                .then(|| {
                    rect_intersect(o.rect, clip)
                        .filter(|r| r.contains(x, y))
                        .map(|r| (o.id.clone(), r))
                })
                .flatten()
        }),
        SettingsControlKind::NumericStepper {
            dec_id,
            dec_rect,
            dec_enabled,
            inc_id,
            inc_rect,
            inc_enabled,
            ..
        } => {
            if *dec_enabled {
                if let Some(r) = rect_intersect(*dec_rect, clip).filter(|r| r.contains(x, y)) {
                    return Some((dec_id.clone(), r));
                }
            }
            if *inc_enabled {
                if let Some(r) = rect_intersect(*inc_rect, clip).filter(|r| r.contains(x, y)) {
                    return Some((inc_id.clone(), r));
                }
            }
            None
        }
        SettingsControlKind::ActionButton {
            id,
            button_rect,
            enabled,
            ..
        } => (*enabled)
            .then(|| {
                rect_intersect(*button_rect, clip)
                    .filter(|r| r.contains(x, y))
                    .map(|r| (id.clone(), r))
            })
            .flatten(),
        SettingsControlKind::ActionGroup { buttons }
        | SettingsControlKind::ListEntryRow {
            actions: buttons, ..
        } => buttons.iter().find_map(|b| {
            b.enabled
                .then(|| {
                    rect_intersect(b.rect, clip)
                        .filter(|r| r.contains(x, y))
                        .map(|r| (b.id.clone(), r))
                })
                .flatten()
        }),
        SettingsControlKind::EmptyHint { .. } => None,
    }
}

pub(super) fn find_control_rect(
    kind: &SettingsControlKind,
    target: &SettingsHitId,
) -> Option<RectF> {
    match kind {
        SettingsControlKind::ToggleSwitch {
            id, switch_rect, ..
        } => (id == target).then_some(*switch_rect),
        SettingsControlKind::SegmentedChoice { options, .. } => {
            options.iter().find(|o| &o.id == target).map(|o| o.rect)
        }
        SettingsControlKind::NumericStepper {
            dec_id,
            dec_rect,
            inc_id,
            inc_rect,
            ..
        } => {
            if dec_id == target {
                Some(*dec_rect)
            } else if inc_id == target {
                Some(*inc_rect)
            } else {
                None
            }
        }
        SettingsControlKind::ActionButton {
            id, button_rect, ..
        } => (id == target).then_some(*button_rect),
        SettingsControlKind::ActionGroup { buttons }
        | SettingsControlKind::ListEntryRow {
            actions: buttons, ..
        } => buttons.iter().find(|b| &b.id == target).map(|b| b.rect),
        SettingsControlKind::EmptyHint { .. } => None,
    }
}

pub(super) fn collect_focus_order(
    nav: &[NavItemLayout],
    sections: &[SettingsSection],
    footer: &[FooterButtonLayout],
) -> Vec<SettingsHitId> {
    let mut order = Vec::new();
    for item in nav {
        order.push(item.id.clone());
    }
    for sec in sections {
        if let Some(a) = &sec.header_action {
            if a.enabled {
                order.push(a.id.clone());
            }
        }
        for row in &sec.rows {
            if !row.enabled {
                continue;
            }
            match &row.kind {
                SettingsControlKind::ToggleSwitch { id, .. } => order.push(id.clone()),
                SettingsControlKind::SegmentedChoice { options, .. } => {
                    options
                        .iter()
                        .filter(|o| o.enabled)
                        .for_each(|o| order.push(o.id.clone()));
                }
                SettingsControlKind::NumericStepper {
                    dec_id,
                    dec_enabled,
                    inc_id,
                    inc_enabled,
                    ..
                } => {
                    if *dec_enabled {
                        order.push(dec_id.clone());
                    }
                    if *inc_enabled {
                        order.push(inc_id.clone());
                    }
                }
                SettingsControlKind::ActionButton { id, enabled, .. } if *enabled => {
                    order.push(id.clone());
                }
                SettingsControlKind::ActionGroup { buttons }
                | SettingsControlKind::ListEntryRow {
                    actions: buttons, ..
                } => {
                    buttons
                        .iter()
                        .filter(|b| b.enabled)
                        .for_each(|b| order.push(b.id.clone()));
                }
                SettingsControlKind::ActionButton { .. } | SettingsControlKind::EmptyHint { .. } => {}
            }
        }
    }
    for btn in footer {
        if btn.enabled {
            order.push(btn.id.clone());
        }
    }
    order
}
