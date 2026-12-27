use super::helpers::{
    draw_focus_ring, draw_pill, draw_text_with_shadow, identity_matrix, inset_rect_f,
    list_row_pill_metrics, rect_center, row_spring_kinematics, scale_around, shift_rect_xy,
    to_d2d_rect, SharedBrush,
};
use super::icons::{draw_icon_or_badge, draw_uri_placeholder_icon};
use super::surfaces::draw_row_glass_by_density;
use crate::app::AppState;
use crate::core::layout::{AmbientLayout, HitTarget};
use crate::core::model::RectF;
use crate::core::model::AppKind;
use crate::render::bitmap_cache::BitmapCache;
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

const AMBIENT_DIVIDER_W_DIP: f32 = 42.0;

fn centered_text_rect(rect: RectF, measured_w: f32) -> D2D_RECT_F {
    let dx = ((rect.w - measured_w) * 0.5).max(0.0);
    D2D_RECT_F {
        left: rect.x + dx,
        top: rect.y,
        right: rect.x + rect.w,
        bottom: rect.y + rect.h,
    }
}

fn ambient_divider_x(date_rect: RectF, centered: bool) -> f32 {
    if centered {
        date_rect.x + ((date_rect.w - AMBIENT_DIVIDER_W_DIP) * 0.5).max(0.0)
    } else {
        date_rect.x
    }
}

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

    if app.hover == HitTarget::AmbientClockArea {
        let left = (amb.clock_rect.x.min(amb.date_rect.x) - 12.0).max(2.0);
        let top = amb.clock_rect.y.min(amb.date_rect.y) - 6.0;
        let right = ((amb.clock_rect.x + amb.clock_rect.w).max(amb.date_rect.x + amb.date_rect.w) + 12.0).min(app.width_dip - 2.0);
        let bottom = (amb.clock_rect.y + amb.clock_rect.h).max(amb.date_rect.y + amb.date_rect.h) + 6.0;
        let hover_rect = D2D_RECT_F {
            left,
            top,
            right,
            bottom,
        };
        draw_pill(
            ctx,
            sb,
            hover_rect,
            14.0,
            with_alpha(palette.pill_fill, 0.55 * panel_alpha),
            Some(with_alpha(palette.pill_border, 0.35 * panel_alpha)),
        );
    }

    let clock_d2d = if amb.centered {
        let w = text.measure_text_width(&app.ambient_time, &text.ambient_clock, amb.clock_rect.h);
        centered_text_rect(amb.clock_rect, w)
    } else {
        to_d2d_rect(amb.clock_rect)
    };
    draw_text_with_shadow(
        ctx,
        sb,
        &app.ambient_time,
        &text.ambient_clock,
        clock_d2d,
        with_alpha(palette.text_primary, panel_alpha),
        with_alpha(palette.text_shadow, panel_alpha),
    );

    let date_d2d = if amb.centered {
        let w = text.measure_text_width(&app.ambient_date, &text.ambient_date, amb.date_rect.h);
        centered_text_rect(amb.date_rect, w)
    } else {
        to_d2d_rect(amb.date_rect)
    };
    draw_text_with_shadow(
        ctx,
        sb,
        &app.ambient_date,
        &text.ambient_date,
        date_d2d,
        with_alpha(palette.text_secondary, panel_alpha),
        with_alpha(palette.text_shadow, panel_alpha),
    );

    if amb.rows.is_empty() {
        return 0;
    }

    let divider_left = ambient_divider_x(amb.date_rect, amb.centered);
    sb.set(with_alpha(palette.accent, 0.55 * panel_alpha));
    ctx.FillRectangle(
        &D2D_RECT_F {
            left: divider_left,
            top: amb.divider_y,
            right: divider_left + AMBIENT_DIVIDER_W_DIP,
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

        let (pill_inset_y, pill_radius, _) = list_row_pill_metrics(row.rect.h);
        let pill_rect = to_d2d_rect(shift_rect_xy(
            inset_rect_f(row.rect, 0.0, pill_inset_y),
            slide + k.tx,
            k.ty,
        ));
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
        if is_kb_focused {
            draw_focus_ring(ctx, sb, pill_rect, pill_radius, palette, alpha);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centered_text_rect_and_divider_clamp_without_overflow() {
        let r = RectF { x: 60.0, y: 100.0, w: 240.0, h: 58.0 };
        let c = centered_text_rect(r, 120.0);
        assert!((c.left - 120.0).abs() < 1e-4);
        assert!((c.right - 300.0).abs() < 1e-4);

        // 超宽文本夹紧回左边界，不溢出左侧
        let overflow = centered_text_rect(r, 320.0);
        assert!((overflow.left - 60.0).abs() < 1e-4);
        assert!((overflow.right - 300.0).abs() < 1e-4);

        assert!((ambient_divider_x(r, false) - 60.0).abs() < 1e-4);
        assert!((ambient_divider_x(r, true) - (60.0 + (240.0 - 42.0) * 0.5)).abs() < 1e-4);
    }
}
