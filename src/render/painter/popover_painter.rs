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
use crate::core::i18n;
use crate::core::layout::{HitTarget, PopoverLayout};
use crate::core::qyin_glass::GlassDensity;
use crate::render::bitmap_cache::BitmapCache;
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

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

    if let Some(btn) = pop.open_dir_btn {
        let m = &app.popover_btn_motion;
        let tx = if reduced { 0.0 } else { m.dx * 12.0 };
        let ty = if reduced { 0.0 } else { m.dy * 8.0 };
        let btn_rect = to_d2d_rect(shift_rect_xy(btn, tx, ty));
        let kb_focused = app.keyboard_focus == Some(HitTarget::PopoverOpenDirButton);
        let hovered = kb_focused || app.hover == HitTarget::PopoverOpenDirButton;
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
            t.open_folder,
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
        draw_text_with_shadow(
            ctx,
            sb,
            t.popover_empty,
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

    for row in &pop.rows {
        let Some(item) = app.popover_items.get(row.index) else {
            continue;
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
            panel_alpha,
            app.cursor_dip,
        );
        if kb_focused {
            draw_focus_ring(ctx, sb, pill_rect, 10.0, palette, panel_alpha);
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
            draw_liquid_glass_folder_icon(ctx, sb, icon_rect, &item.name, palette, panel_alpha);
        } else if draw_icon_or_badge(
            ctx,
            sb,
            bitmaps,
            item.icon_path.as_deref(),
            if item.is_dir { t.badge_folder } else { t.badge_file },
            icon_rect,
            panel_alpha,
            palette,
            text,
        ) {
            drawn += 1;
        }
        if (icon_scale - 1.0).abs() > 0.002 {
            let id = identity_matrix();
            ctx.SetTransform(&id);
        }

        draw_text_with_shadow(
            ctx,
            sb,
            &item.name,
            &text.row_name,
            text_rect,
            with_alpha(palette.text_primary, panel_alpha),
            with_alpha(palette.text_shadow, panel_alpha),
        );
    }

    drawn
}
