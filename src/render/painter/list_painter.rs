use super::helpers::{
    draw_focus_ring, draw_pill, draw_running_dot, draw_text_plain, draw_text_with_shadow,
    identity_matrix, inset_rect_f, list_row_pill_metrics, rect_center, row_spring_kinematics,
    scale_around, shift_rect, shift_rect_xy, to_d2d_rect, SharedBrush,
};
use super::icons::{
    draw_icon_or_badge, draw_liquid_glass_folder_icon, draw_uri_placeholder_icon,
};
use super::search_highlight_painter::{
    app_row_text_and_badge_rect, draw_search_slot_badge, draw_text_with_highlights,
    folder_row_text_and_badge_rect, HighlightBrush,
};
use super::surfaces::draw_row_glass_by_density;
use crate::app::AppState;
use crate::core::drag_reorder::DragZone;
use crate::core::i18n;
use crate::core::layout::{HitTarget, PanelSide};
use crate::core::model::AppKind;
use crate::render::bitmap_cache::BitmapCache;
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, D2D1_ELLIPSE, D2D1_ROUNDED_RECT,
};

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_list_area(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    palette: Palette,
    text: &TextCache,
    bitmaps: &mut BitmapCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) -> usize {
    let t = i18n::texts(app.ui_lang);
    let mut drawn_bitmaps = 0usize;
    let apps = app.visible_apps();
    let folders = app.visible_folders();
    let dir = app.side.dir();

    if app.scanning && apps.is_empty() {
        let msg_rect = D2D_RECT_F {
            left: app.layout.list_clip_rect.x + 20.0,
            top: app.height_dip * 0.46,
            right: app.layout.list_clip_rect.x + 240.0,
            bottom: app.height_dip * 0.46 + 28.0,
        };
        draw_text_with_shadow(
            ctx,
            sb,
            t.list_loading,
            &text.subtitle,
            msg_rect,
            with_alpha(palette.text_secondary, panel_alpha),
            with_alpha(palette.text_shadow, panel_alpha),
        );
        return 0;
    }

    if let Some(hdr) = app.layout.header_rect {
        let (row_a, slide) = app.entrance.row_motion(0, dir);
        let a = (row_a * panel_alpha).clamp(0.0, 1.0);
        let r = shift_rect(to_d2d_rect(hdr), slide);
        let is_preview = app.active_slot == 0 && !app.is_search_active() && app.snapshot.favorites.is_empty();
        let hdr_color = if is_preview {
            palette.text_secondary
        } else {
            palette.accent
        };
        draw_text_with_shadow(
            ctx,
            sb,
            app.home_header_label(),
            &text.group_header,
            r,
            with_alpha(hdr_color, a),
            with_alpha(palette.text_shadow, a),
        );
    }

    if let Some(div_y) = app.layout.divider_y {
        sb.set(with_alpha(palette.divider, panel_alpha));
        let line_x = app.layout.list_clip_rect.x + 24.0;
        ctx.FillRectangle(
            &D2D_RECT_F {
                left: line_x,
                top: div_y,
                right: line_x + 180.0,
                bottom: div_y + 1.0,
            },
            &sb.as_brush,
        );
    }

    if (app.is_search_active() || app.is_editing_app_group())
        && apps.is_empty()
        && folders.is_empty()
        && !app.search_query().is_empty()
    {
        let msg_rect = D2D_RECT_F {
            left: app.layout.list_clip_rect.x + 24.0,
            top: app.layout.list_clip_rect.y + 18.0,
            right: app.layout.list_clip_rect.x + 250.0,
            bottom: app.layout.list_clip_rect.y + 46.0,
        };
        draw_text_with_shadow(
            ctx,
            sb,
            t.list_search_empty,
            &text.subtitle,
            msg_rect,
            with_alpha(palette.text_secondary, panel_alpha),
            with_alpha(palette.text_shadow, panel_alpha),
        );
        return 0;
    }

    if !app.scanning && !app.is_search_active() && apps.is_empty() {
        if let Some(block) = app.layout.empty_state_rect {
            let msg_x = block.x;
            let msg_r = block.x + block.w;
            let base_y = block.y;
            draw_text_with_shadow(
                ctx,
                sb,
                t.list_empty_title,
                &text.row_name,
                D2D_RECT_F {
                    left: msg_x,
                    top: base_y,
                    right: msg_r,
                    bottom: base_y + 24.0,
                },
                with_alpha(palette.text_primary, panel_alpha * 0.90),
                with_alpha(palette.text_shadow, panel_alpha),
            );
            draw_text_with_shadow(
                ctx,
                sb,
                t.list_empty_hint_mode,
                &text.subtitle,
                D2D_RECT_F {
                    left: msg_x,
                    top: base_y + 26.0,
                    right: msg_r,
                    bottom: base_y + 46.0,
                },
                with_alpha(palette.text_secondary, panel_alpha),
                with_alpha(palette.text_shadow, panel_alpha),
            );
            draw_text_with_shadow(
                ctx,
                sb,
                t.list_empty_hint_add,
                &text.subtitle,
                D2D_RECT_F {
                    left: msg_x,
                    top: base_y + 46.0,
                    right: msg_r,
                    bottom: base_y + 66.0,
                },
                with_alpha(palette.text_secondary, panel_alpha),
                with_alpha(palette.text_shadow, panel_alpha),
            );
            if let Some(btn) = app.layout.empty_switch_apps_btn {
                let hovered = app.hover == HitTarget::EmptySwitchAppsMode;
                let btn_d2d = to_d2d_rect(btn);
                let fill = if hovered {
                    with_alpha(palette.pill_fill_hover, panel_alpha * 0.96)
                } else {
                    with_alpha(palette.pill_fill, panel_alpha * 0.78)
                };
                let border = if hovered {
                    with_alpha(palette.accent, panel_alpha * 0.85)
                } else {
                    with_alpha(palette.pill_border, panel_alpha * 0.55)
                };
                draw_pill(ctx, sb, btn_d2d, 11.0, fill, Some(border));
                let fg = if hovered {
                    palette.accent
                } else {
                    palette.text_primary
                };
                draw_text_plain(
                    ctx,
                    sb,
                    t.list_empty_btn_apps,
                    &text.badge,
                    btn_d2d,
                    with_alpha(fg, panel_alpha),
                );
            }
        }
        if app.layout.rows.is_empty() {
            return 0;
        }
    }

    let reduced = app.glass_style.reduce_motion;
    let highlight_active = (app.is_search_active() || app.is_editing_app_group())
        && !app.search_query().trim().is_empty();
    let highlight_brush = (highlight_active && !app.search_highlights.is_empty())
        .then(|| HighlightBrush::new(ctx))
        .flatten();
    for (idx, row) in app.layout.rows.iter().enumerate() {
        let (row_a, slide) = app.entrance.row_motion(idx, dir);
        let drag_dim = if app.is_list_row_dragging(row.is_folder, &row.id) {
            0.52
        } else {
            1.0
        };
        let alpha = (row_a * panel_alpha * drag_dim).clamp(0.0, 1.0);
        if alpha <= 0.01 {
            continue;
        }

        let is_active_folder =
            row.is_folder && app.open_folder_id.as_deref() == Some(row.id.as_str());
        let is_group_picker = app.is_editing_app_group();
        let show_slot_badge = app.is_search_active() && idx < 9;
        let is_search_sel =
            (app.is_search_active() || is_group_picker) && idx == app.search_selected;
        let is_kb_focused = match &app.keyboard_focus {
            Some(HitTarget::AppRow(id)) => !row.is_folder && id == &row.id,
            Some(HitTarget::FolderRow(id)) => row.is_folder && id == &row.id,
            _ => false,
        };
        let is_hovered = is_active_folder
            || is_search_sel
            || is_kb_focused
            || match &app.hover {
                HitTarget::AppRow(id) => !row.is_folder && id == &row.id,
                HitTarget::FolderRow(id) => row.is_folder && id == &row.id,
                _ => false,
            };

        let k = row_spring_kinematics(app, &row.id, is_hovered);
        let (pill_inset_y, pill_radius, bar_inset_y) = list_row_pill_metrics(row.rect.h);
        let pill_rect = to_d2d_rect(shift_rect_xy(
            inset_rect_f(row.rect, 0.0, pill_inset_y),
            slide + k.tx,
            k.ty,
        ));
        let row_rect = to_d2d_rect(shift_rect_xy(row.rect, slide + k.tx, k.ty));
        let icon_rect = to_d2d_rect(shift_rect_xy(row.icon_rect, slide + k.tx, k.ty));
        let text_rect = to_d2d_rect(shift_rect_xy(row.text_rect, slide + k.tx, k.ty));

        let show_full = is_hovered || k.power > 0.02;
        draw_row_glass_by_density(
            ctx,
            sb,
            app.glass_style.density,
            use_d3d_glass,
            pill_rect,
            pill_radius,
            show_full,
            palette,
            alpha,
            app.cursor_dip,
        );
        if is_search_sel {
            let bar = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: pill_rect.left + 3.0,
                    top: pill_rect.top + bar_inset_y,
                    right: pill_rect.left + 6.0,
                    bottom: pill_rect.bottom - bar_inset_y,
                },
                radiusX: 1.5,
                radiusY: 1.5,
            };
            sb.set(with_alpha(palette.accent, alpha));
            ctx.FillRoundedRectangle(&bar, &sb.as_brush);
        }
        if is_kb_focused {
            draw_focus_ring(ctx, sb, pill_rect, pill_radius, palette, alpha);
        }

        let icon_scale = if reduced {
            1.0
        } else {
            k.glyph * if is_hovered { 1.04 } else { 1.0 }
        };

        if row.is_folder {
            if let Some(folder) = folders.iter().find(|f| f.id == row.id) {
                if (icon_scale - 1.0).abs() > 0.002 {
                    let (icx, icy) = rect_center(icon_rect);
                    let xform = scale_around(icx, icy, icon_scale);
                    ctx.SetTransform(&xform);
                }
                draw_liquid_glass_folder_icon(ctx, sb, icon_rect, &folder.name, palette, alpha);
                if (icon_scale - 1.0).abs() > 0.002 {
                    let id = identity_matrix();
                    ctx.SetTransform(&id);
                }
                let (folder_text_rect, badge_rect) =
                    folder_row_text_and_badge_rect(row_rect, text_rect, show_slot_badge);
                let ranges = if highlight_active { app.highlight_ranges_for(&folder.id) } else { &[] };
                draw_text_with_highlights(
                    ctx, sb, highlight_brush.as_ref(), &folder.name, &text.row_name, text,
                    folder_text_rect, ranges, with_alpha(palette.text_primary, alpha),
                    with_alpha(palette.accent, alpha), with_alpha(palette.text_shadow, alpha),
                );
                if let Some(br) = badge_rect {
                    draw_search_slot_badge(ctx, sb, idx, br, is_search_sel, palette, text, alpha);
                }
                let chevron_rect = D2D_RECT_F {
                    left: row_rect.right - 22.0,
                    top: row_rect.top,
                    right: row_rect.right - 6.0,
                    bottom: row_rect.bottom,
                };
                draw_text_with_shadow(
                    ctx,
                    sb,
                    if app.side == PanelSide::Right { "◂" } else { "▸" },
                    &text.badge,
                    chevron_rect,
                    with_alpha(palette.text_secondary, alpha),
                    with_alpha(palette.text_shadow, alpha),
                );
            }
        } else if let Some(entry) = apps.iter().find(|a| a.id == row.id) {
            if (icon_scale - 1.0).abs() > 0.002 {
                let (icx, icy) = rect_center(icon_rect);
                let xform = scale_around(icx, icy, icon_scale);
                ctx.SetTransform(&xform);
            }
            if entry.kind == AppKind::Uri && entry.icon_path.is_none() {
                draw_uri_placeholder_icon(
                    ctx,
                    sb,
                    icon_rect,
                    alpha,
                    palette,
                    entry.target.to_ascii_lowercase().starts_with("ms-settings:"),
                );
            } else if draw_icon_or_badge(
                ctx,
                sb,
                bitmaps,
                entry.icon_path.as_deref(),
                &entry.letter,
                icon_rect,
                alpha,
                palette,
                text,
            ) {
                drawn_bitmaps += 1;
            }
            if (icon_scale - 1.0).abs() > 0.002 {
                let id = identity_matrix();
                ctx.SetTransform(&id);
            }
            let show_running_dot = !is_group_picker && app.is_app_running(&entry.id);
            let (drawn_text_rect, badge_rect) = app_row_text_and_badge_rect(
                row_rect, text_rect, is_group_picker, show_running_dot, show_slot_badge,
            );
            let ranges = if highlight_active { app.highlight_ranges_for(&entry.id) } else { &[] };
            let is_missing_member = is_group_picker && entry.target.is_empty();
            let display_name: std::borrow::Cow<'_, str> = if is_missing_member {
                std::borrow::Cow::Owned(format!("{}{}", entry.name, t.group_member_missing_suffix))
            } else {
                std::borrow::Cow::Borrowed(&entry.name)
            };
            let name_fg = if is_missing_member {
                with_alpha(palette.text_secondary, alpha * 0.85)
            } else {
                with_alpha(palette.text_primary, alpha)
            };
            draw_text_with_highlights(
                ctx, sb, highlight_brush.as_ref(), &display_name, &text.row_name, text,
                drawn_text_rect, ranges, name_fg,
                with_alpha(palette.accent, alpha), with_alpha(palette.text_shadow, alpha),
            );
            if let Some(br) = badge_rect {
                draw_search_slot_badge(ctx, sb, idx, br, is_search_sel, palette, text, alpha);
            }
            if show_running_dot {
                draw_running_dot(ctx, sb, row_rect.right - 10.0, (row_rect.top + row_rect.bottom) * 0.5, palette, alpha);
            }
            if is_group_picker {
                let checked = app.is_app_in_active_group(&entry.name);
                let cx = row_rect.right - 16.0;
                let cy = (row_rect.top + row_rect.bottom) * 0.5;
                let ellipse = D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: 7.5,
                    radiusY: 7.5,
                };
                if checked {
                    sb.set(with_alpha(palette.accent, alpha));
                    ctx.FillEllipse(&ellipse, &sb.as_brush);
                    let mark_color = if palette.is_light() {
                        D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: alpha }
                    } else {
                        D2D1_COLOR_F { r: 0.05, g: 0.06, b: 0.09, a: alpha }
                    };
                    sb.set(mark_color);
                    ctx.DrawLine(
                        D2D_POINT_2F { x: cx - 3.3, y: cy + 0.1 },
                        D2D_POINT_2F { x: cx - 0.8, y: cy + 2.7 },
                        &sb.as_brush,
                        1.6,
                        None,
                    );
                    ctx.DrawLine(
                        D2D_POINT_2F { x: cx - 0.8, y: cy + 2.7 },
                        D2D_POINT_2F { x: cx + 3.6, y: cy - 2.4 },
                        &sb.as_brush,
                        1.6,
                        None,
                    );
                } else {
                    sb.set(with_alpha(palette.text_secondary, alpha * 0.55));
                    ctx.DrawEllipse(&ellipse, &sb.as_brush, 1.3, None);
                }
            }
        }
    }

    if let Some(active) = app.drag.active() {
        if active.is_effective_move()
            && matches!(active.zone, DragZone::Favorites | DragZone::Folders)
        {
            let left = app.layout.list_clip_rect.x + 8.0;
            let right = app.layout.list_clip_rect.x + app.layout.list_clip_rect.w - 10.0;
            draw_drag_indicator_line(
                ctx,
                sb,
                left,
                right,
                active.indicator_y_dip,
                palette,
                panel_alpha,
            );
        }
    }

    drawn_bitmaps
}

/// 在列表或弹出层裁剪区内绘制克制的主题色圆角插入指示线与端点小圆点。
pub(super) unsafe fn draw_drag_indicator_line(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    left: f32,
    right: f32,
    y_dip: f32,
    palette: Palette,
    alpha: f32,
) {
    let dot_r = 2.6_f32;
    let line_left = left + dot_r;
    let line_right = (right - dot_r).max(line_left + 1.0);
    sb.set(with_alpha(palette.accent, (alpha * 0.95).clamp(0.0, 1.0)));
    let bar = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: line_left,
            top: y_dip - 1.25,
            right: line_right,
            bottom: y_dip + 1.25,
        },
        radiusX: 1.25,
        radiusY: 1.25,
    };
    ctx.FillRoundedRectangle(&bar, &sb.as_brush);
    ctx.FillEllipse(
        &D2D1_ELLIPSE {
            point: D2D_POINT_2F {
                x: line_left,
                y: y_dip,
            },
            radiusX: dot_r,
            radiusY: dot_r,
        },
        &sb.as_brush,
    );
    ctx.FillEllipse(
        &D2D1_ELLIPSE {
            point: D2D_POINT_2F {
                x: line_right,
                y: y_dip,
            },
            radiusX: dot_r,
            radiusY: dot_r,
        },
        &sb.as_brush,
    );
}
