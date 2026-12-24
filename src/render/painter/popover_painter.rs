use super::helpers::{
    draw_focus_ring, draw_pill, draw_text_with_shadow, identity_matrix, inset_rect_f,
    popover_row_kinematics, rect_center, scale_around, shift_rect_xy, to_d2d_rect, SharedBrush,
};
use super::icons::{draw_icon_or_badge, draw_liquid_glass_folder_icon};
use super::surfaces::{
    draw_liquid_glass_pill, draw_liquid_glass_surface, draw_minimal_surface,
    draw_row_glass_by_density,
};
use crate::app::AppState;
use crate::core::drag_reorder::DragZone;
use crate::core::i18n;
use crate::core::layout::{HitTarget, PopoverLayout};
use crate::core::model::FolderKind;
use crate::core::qyin_glass::GlassDensity;
use crate::render::bitmap_cache::BitmapCache;
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_GRADIENT_STOP, D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1RenderTarget, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
};

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_popover(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    pop: &PopoverLayout,
    palette: Palette,
    text: &TextCache,
    bitmaps: &mut BitmapCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) -> usize {
    let t = i18n::texts(app.ui_lang);
    let mut drawn = 0usize;
    let card_rect = to_d2d_rect(pop.panel_rect);
    let reduced = app.glass_style.reduce_motion;

    if !use_d3d_glass {
        if app.glass_style.density == GlassDensity::Minimal {
            draw_minimal_surface(ctx, sb, card_rect, 14.0, palette.menu_top, palette, panel_alpha);
        } else {
            draw_liquid_glass_surface(
                ctx,
                sb,
                card_rect,
                14.0,
                palette.glass_top,
                palette.glass_bottom,
                palette,
                panel_alpha,
                true,
                app.cursor_dip,
            );
        }
    }

    let title = app
        .open_folder_spec()
        .map(|f| f.name.as_str())
        .unwrap_or(t.popover_fallback_title);
    draw_text_with_shadow(
        ctx,
        sb,
        title,
        &text.group_header,
        to_d2d_rect(pop.title_rect),
        with_alpha(palette.text_primary, panel_alpha),
        with_alpha(palette.text_shadow, panel_alpha),
    );

    let header_btn = pop
        .open_dir_btn
        .map(|btn| (btn, HitTarget::PopoverOpenDirButton, t.open_folder))
        .or_else(|| {
            pop.manage_group_btn
                .map(|btn| (btn, HitTarget::PopoverManageGroupButton, t.popover_manage_group))
        });
    if let Some((btn, target, label)) = header_btn {
        let m = &app.popover_btn_motion;
        let tx = if reduced { 0.0 } else { m.dx * 12.0 };
        let ty = if reduced { 0.0 } else { m.dy * 8.0 };
        let btn_rect = to_d2d_rect(shift_rect_xy(btn, tx, ty));
        let kb_focused = app.keyboard_focus == Some(target.clone());
        let hovered = kb_focused || app.hover == target;
        let show_full = hovered || m.pressure > 0.02;
        match app.glass_style.density {
            GlassDensity::Minimal => {
                let fill = if hovered {
                    palette.pill_fill_hover
                } else {
                    palette.pill_fill
                };
                draw_pill(
                    ctx,
                    sb,
                    btn_rect,
                    10.0,
                    with_alpha(fill, panel_alpha * if hovered { 0.90 } else { 0.55 }),
                    Some(with_alpha(
                        palette.pill_border,
                        panel_alpha * if hovered { 0.55 } else { 0.35 },
                    )),
                );
            }
            GlassDensity::Balanced => {
                if !show_full {
                    draw_pill(
                        ctx,
                        sb,
                        btn_rect,
                        10.0,
                        with_alpha(palette.pill_fill, panel_alpha * 0.55),
                        Some(with_alpha(palette.pill_border, panel_alpha * 0.35)),
                    );
                } else if !use_d3d_glass {
                    draw_liquid_glass_pill(ctx, sb, btn_rect, 10.0, palette, panel_alpha, app.cursor_dip);
                }
            }
            GlassDensity::Crystal => {
                if !use_d3d_glass {
                    if hovered {
                        draw_liquid_glass_pill(ctx, sb, btn_rect, 10.0, palette, panel_alpha, app.cursor_dip);
                    } else {
                        draw_pill(
                            ctx,
                            sb,
                            btn_rect,
                            10.0,
                            with_alpha(palette.pill_fill, panel_alpha),
                            Some(with_alpha(palette.pill_border, panel_alpha)),
                        );
                    }
                }
            }
        }
        if kb_focused {
            draw_focus_ring(ctx, sb, btn_rect, 10.0, palette, panel_alpha);
        }
        draw_text_with_shadow(
            ctx,
            sb,
            label,
            &text.badge,
            btn_rect,
            with_alpha(palette.text_primary, panel_alpha),
            with_alpha(palette.text_shadow, panel_alpha),
        );
    }

    sb.set(with_alpha(palette.divider, panel_alpha));
    ctx.FillRectangle(
        &D2D_RECT_F {
            left: card_rect.left + 12.0,
            top: pop.divider_y,
            right: card_rect.right - 12.0,
            bottom: pop.divider_y + 1.0,
        },
        &sb.as_brush,
    );

    if app.popover_loading {
        draw_text_with_shadow(
            ctx,
            sb,
            t.popover_loading,
            &text.subtitle,
            D2D_RECT_F {
                left: card_rect.left + 16.0,
                top: pop.divider_y + 12.0,
                right: card_rect.right - 16.0,
                bottom: pop.divider_y + 40.0,
            },
            with_alpha(palette.text_secondary, panel_alpha),
            with_alpha(palette.text_shadow, panel_alpha),
        );
        return 0;
    }

    if pop.rows.is_empty() {
        let is_group = app
            .open_folder_spec()
            .is_some_and(|f| f.kind == FolderKind::AppGroup);
        let empty_text = if is_group {
            t.popover_empty_group
        } else {
            t.popover_empty
        };
        draw_text_with_shadow(
            ctx,
            sb,
            empty_text,
            &text.subtitle,
            D2D_RECT_F {
                left: card_rect.left + 16.0,
                top: pop.divider_y + 12.0,
                right: card_rect.right - 16.0,
                bottom: pop.divider_y + 40.0,
            },
            with_alpha(palette.text_secondary, panel_alpha),
            with_alpha(palette.text_shadow, panel_alpha),
        );
        return 0;
    }

    let clip_f = pop.list_clip_rect;
    let clip = to_d2d_rect(clip_f);
    let is_app_group = app
        .open_folder_spec()
        .is_some_and(|f| f.kind == FolderKind::AppGroup);
    ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

    for row in &pop.rows {
        if row.rect.y + row.rect.h < clip_f.y || row.rect.y > clip_f.y + clip_f.h {
            continue;
        }
        let Some(item) = app.popover_items.get(row.index) else {
            continue;
        };
        let row_alpha = if app.is_popover_row_dragging(row.index) {
            (panel_alpha * 0.52).clamp(0.0, 1.0)
        } else {
            panel_alpha
        };
        let kb_focused = app.keyboard_focus == Some(HitTarget::PopoverFileRow(row.index));
        let hovered = kb_focused || app.hover == HitTarget::PopoverFileRow(row.index);
        let k = popover_row_kinematics(app, row.index, hovered);
        let pill_rect = to_d2d_rect(shift_rect_xy(inset_rect_f(row.rect, 0.0, 2.0), k.tx, k.ty));
        let icon_rect = to_d2d_rect(shift_rect_xy(row.icon_rect, k.tx, k.ty));
        let text_rect = to_d2d_rect(shift_rect_xy(row.text_rect, k.tx, k.ty));

        let show_full = hovered || k.power > 0.02;
        draw_row_glass_by_density(
            ctx,
            sb,
            app.glass_style.density,
            use_d3d_glass,
            pill_rect,
            10.0,
            show_full,
            palette,
            row_alpha,
            app.cursor_dip,
        );
        if kb_focused {
            draw_focus_ring(ctx, sb, pill_rect, 10.0, palette, row_alpha);
        }

        let icon_scale = if reduced {
            1.0
        } else {
            k.glyph * if hovered { 1.04 } else { 1.0 }
        };
        if (icon_scale - 1.0).abs() > 0.002 {
            let (icx, icy) = rect_center(icon_rect);
            let xform = scale_around(icx, icy, icon_scale);
            ctx.SetTransform(&xform);
        }
        if item.is_dir && item.icon_path.is_none() {
            draw_liquid_glass_folder_icon(ctx, sb, icon_rect, &item.name, palette, row_alpha);
        } else if draw_icon_or_badge(
            ctx,
            sb,
            bitmaps,
            item.icon_path.as_deref(),
            if item.is_dir { t.badge_folder } else { t.badge_file },
            icon_rect,
            row_alpha,
            palette,
            text,
        ) {
            drawn += 1;
        }
        if (icon_scale - 1.0).abs() > 0.002 {
            let id = identity_matrix();
            ctx.SetTransform(&id);
        }

        let show_running_dot = is_app_group && !item.is_dir && app.is_target_running(&item.path);
        let drawn_text_rect = if show_running_dot {
            D2D_RECT_F {
                right: (text_rect.right - 10.0).max(text_rect.left),
                ..text_rect
            }
        } else {
            text_rect
        };
        draw_text_with_shadow(
            ctx,
            sb,
            &item.name,
            &text.row_name,
            drawn_text_rect,
            with_alpha(palette.text_primary, row_alpha),
            with_alpha(palette.text_shadow, row_alpha),
        );
        if show_running_dot {
            let cx = pill_rect.right - 9.0;
            let cy = (pill_rect.top + pill_rect.bottom) * 0.5;
            sb.set(with_alpha(palette.accent, row_alpha * 0.90));
            ctx.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: 1.5,
                    radiusY: 1.5,
                },
                &sb.as_brush,
            );
        }
    }

    if let Some(active) = app.drag.active() {
        if active.is_effective_move() {
            if let DragZone::AppGroupItems { group_id } = &active.zone {
                if app.open_folder_id.as_deref() == Some(group_id.as_str()) {
                    super::list_painter::draw_drag_indicator_line(
                        ctx,
                        sb,
                        clip_f.x + 10.0,
                        clip_f.x + clip_f.w - 10.0,
                        active.indicator_y_dip,
                        palette,
                        panel_alpha,
                    );
                }
            }
        }
    }

    ctx.PopAxisAlignedClip();

    if pop.max_scroll > 0.5 {
        draw_popover_scroll_cues(ctx, sb, pop, palette, panel_alpha);
    }

    drawn
}

/// 当弹出文件夹存在可滚动内容时，绘制顶部/底部柔和渐隐提示与极细滚动位置指示条。
unsafe fn draw_popover_scroll_cues(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    pop: &PopoverLayout,
    palette: Palette,
    panel_alpha: f32,
) {
    let clip = pop.list_clip_rect;
    let fade_h = 16.0_f32.min(clip.h * 0.25);
    let fade_left = clip.x + 4.0;
    let fade_right = (clip.x + clip.w - 4.0).max(fade_left + 1.0);

    if pop.scroll_offset > 0.5 && fade_h > 2.0 {
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: with_alpha(palette.glass_top, panel_alpha * 0.68),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: with_alpha(palette.glass_top, 0.0),
            },
        ];
        if let Ok(sc) = ID2D1RenderTarget::CreateGradientStopCollection(
            ctx,
            &stops,
            D2D1_GAMMA_2_2,
            D2D1_EXTEND_MODE_CLAMP,
        ) {
            if let Ok(brush) = ctx.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: D2D_POINT_2F { x: 0.0, y: clip.y },
                    endPoint: D2D_POINT_2F {
                        x: 0.0,
                        y: clip.y + fade_h,
                    },
                },
                None,
                &sc,
            ) {
                ctx.FillRectangle(
                    &D2D_RECT_F {
                        left: fade_left,
                        top: clip.y,
                        right: fade_right,
                        bottom: clip.y + fade_h,
                    },
                    &brush,
                );
            }
        }
    }

    if pop.scroll_offset < pop.max_scroll - 0.5 && fade_h > 2.0 {
        let bot = clip.y + clip.h;
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: with_alpha(palette.glass_bottom, 0.0),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: with_alpha(palette.glass_bottom, panel_alpha * 0.68),
            },
        ];
        if let Ok(sc) = ID2D1RenderTarget::CreateGradientStopCollection(
            ctx,
            &stops,
            D2D1_GAMMA_2_2,
            D2D1_EXTEND_MODE_CLAMP,
        ) {
            if let Ok(brush) = ctx.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: D2D_POINT_2F {
                        x: 0.0,
                        y: bot - fade_h,
                    },
                    endPoint: D2D_POINT_2F { x: 0.0, y: bot },
                },
                None,
                &sc,
            ) {
                ctx.FillRectangle(
                    &D2D_RECT_F {
                        left: fade_left,
                        top: bot - fade_h,
                        right: fade_right,
                        bottom: bot,
                    },
                    &brush,
                );
            }
        }
    }

    let track_top = clip.y + 4.0;
    let track_h = (clip.h - 8.0).max(16.0);
    let total_h = clip.h + pop.max_scroll;
    let thumb_h = ((clip.h / total_h) * track_h).clamp(18.0, track_h);
    let ratio = (pop.scroll_offset / pop.max_scroll).clamp(0.0, 1.0);
    let thumb_y = track_top + (track_h - thumb_h) * ratio;
    let thumb_rect = D2D_RECT_F {
        left: pop.panel_rect.x + pop.panel_rect.w - 5.5,
        top: thumb_y,
        right: pop.panel_rect.x + pop.panel_rect.w - 3.0,
        bottom: thumb_y + thumb_h,
    };
    draw_pill(
        ctx,
        sb,
        thumb_rect,
        1.25,
        with_alpha(palette.scroll_thumb, panel_alpha),
        None,
    );
}
