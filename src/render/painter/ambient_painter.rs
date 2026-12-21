use super::helpers::{
    draw_focus_ring, draw_text_with_shadow, identity_matrix, inset_rect_f, rect_center,
    row_spring_kinematics, scale_around, shift_rect_xy, to_d2d_rect, SharedBrush,
};
use super::icons::draw_icon_or_badge;
use super::surfaces::draw_row_glass_by_density;
use crate::app::AppState;
use crate::core::layout::{AmbientLayout, HitTarget};
use crate::render::bitmap_cache::BitmapCache;
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

/// 绘制壁纸欣赏模式：极简细体时钟、日期与置顶 ★ 常用软件（零背景遮罩，悬浮呈现轻盈液态玻璃胶囊）。
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_ambient_view(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    amb: &AmbientLayout,
    palette: Palette,
    text: &TextCache,
    bitmaps: &mut BitmapCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) -> usize {
    let mut drawn = 0usize;

    draw_text_with_shadow(
        ctx,
        sb,
        &app.ambient_time,
        &text.ambient_clock,
        to_d2d_rect(amb.clock_rect),
        with_alpha(palette.text_primary, panel_alpha),
        with_alpha(palette.text_shadow, panel_alpha),
    );

    draw_text_with_shadow(
        ctx,
        sb,
        &app.ambient_date,
        &text.ambient_date,
        to_d2d_rect(amb.date_rect),
        with_alpha(palette.text_secondary, panel_alpha),
        with_alpha(palette.text_shadow, panel_alpha),
    );

    if amb.rows.is_empty() {
        return 0;
    }

    sb.set(with_alpha(palette.accent, 0.55 * panel_alpha));
    ctx.FillRectangle(
        &D2D_RECT_F {
            left: amb.date_rect.x,
            top: amb.divider_y,
            right: amb.date_rect.x + 42.0,
            bottom: amb.divider_y + 1.5,
        },
        &sb.as_brush,
    );

    let apps = app.visible_apps();
    let dir = app.side.dir();
    let reduced = app.glass_style.reduce_motion;
    for (idx, row) in amb.rows.iter().enumerate() {
        let (row_a, slide) = app.entrance.row_motion(idx, dir);
        let alpha = (row_a * panel_alpha).clamp(0.0, 1.0);
        if alpha <= 0.01 {
            continue;
        }
        let Some(entry) = apps.iter().find(|a| a.id == row.id) else {
            continue;
        };

        let is_kb_focused = matches!(&app.keyboard_focus, Some(HitTarget::AppRow(id)) if id == &row.id);
        let is_hovered = is_kb_focused || matches!(&app.hover, HitTarget::AppRow(id) if id == &row.id);
        let k = row_spring_kinematics(app, &row.id, is_hovered);

        let pill_rect = to_d2d_rect(shift_rect_xy(inset_rect_f(row.rect, 0.0, 2.5), slide + k.tx, k.ty));
        let icon_rect = to_d2d_rect(shift_rect_xy(row.icon_rect, slide + k.tx, k.ty));
        let text_rect = to_d2d_rect(shift_rect_xy(row.text_rect, slide + k.tx, k.ty));

        let show_full = is_hovered || k.power > 0.02;
        draw_row_glass_by_density(
            ctx,
            sb,
            app.glass_style.density,
            use_d3d_glass,
            pill_rect,
            13.0,
            show_full,
            palette,
            alpha,
            app.cursor_dip,
        );
        if is_kb_focused {
            draw_focus_ring(ctx, sb, pill_rect, 13.0, palette, alpha);
        }

        let icon_scale = if reduced {
            1.0
        } else {
            k.glyph * if is_hovered { 1.04 } else { 1.0 }
        };
        if (icon_scale - 1.0).abs() > 0.002 {
            let (icx, icy) = rect_center(icon_rect);
            let xform = scale_around(icx, icy, icon_scale);
            ctx.SetTransform(&xform);
        }
        if draw_icon_or_badge(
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
            drawn += 1;
        }
        if (icon_scale - 1.0).abs() > 0.002 {
            let id = identity_matrix();
            ctx.SetTransform(&id);
        }
        draw_text_with_shadow(
            ctx,
            sb,
            &entry.name,
            &text.row_name,
            text_rect,
            with_alpha(palette.text_primary, alpha),
            with_alpha(palette.text_shadow, alpha),
        );
    }

    drawn
}
