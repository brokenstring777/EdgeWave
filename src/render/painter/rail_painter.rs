use super::helpers::{
    draw_focus_ring, draw_pill, draw_text_with_shadow, identity_matrix, inset_rect_f, scale_around,
    to_d2d_rect, SharedBrush,
};
use super::surfaces::{draw_liquid_glass_pill, draw_liquid_glass_surface};
use crate::app::AppState;
use crate::core::layout::{clamp_rail_wave_offset, HitTarget};
use crate::core::qyin_glass::GlassDensity;
use crate::core::wave_physics::{RAIL_COUNT, RAIL_LABELS};
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

pub(super) unsafe fn draw_rail(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    palette: Palette,
    text: &TextCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) {
    let rail_cx_base = app.layout.rail_rect.x + app.layout.rail_rect.w * 0.5;
    let slot_h = app.layout.rail_slot_height.max(16.0);
    let tab_rect = to_d2d_rect(app.rail_tab_rect());

    if !use_d3d_glass {
        let base_rect = to_d2d_rect(inset_rect_f(app.layout.rail_rect, 4.0, 2.0));
        if app.glass_style.density == GlassDensity::Minimal {
            draw_pill(
                ctx,
                sb,
                base_rect,
                18.0,
                with_alpha(palette.pill_fill, panel_alpha * 0.42),
                Some(with_alpha(palette.pill_border, panel_alpha * 0.22)),
            );
            draw_pill(
                ctx,
                sb,
                tab_rect,
                12.0,
                with_alpha(palette.pill_fill_hover, panel_alpha * 0.90),
                Some(with_alpha(palette.accent, panel_alpha * 0.45)),
            );
        } else {
            draw_liquid_glass_surface(
                ctx,
                sb,
                base_rect,
                18.0,
                palette.glass_top,
                palette.glass_bottom,
                palette,
                panel_alpha * 0.85,
                true,
                app.cursor_dip,
            );
            draw_liquid_glass_pill(ctx, sb, tab_rect, 12.0, palette, panel_alpha, app.cursor_dip);
        }
    }

    if matches!(app.keyboard_focus, Some(HitTarget::RailSlot(_))) {
        draw_focus_ring(ctx, sb, tab_rect, 12.0, palette, panel_alpha);
    }

    for i in 0..RAIL_COUNT {
        let cx = rail_cx_base + clamp_rail_wave_offset(app.wave.offsets[i]);
        let cy = app.layout.rail_slot_centers[i];
        let raw_scale = 1.0 + (app.wave.scales[i] - 1.0) * 0.42;
        let is_active = i == app.active_slot;
        let scale = if is_active {
            raw_scale
                .max(if app.wave.is_scrubbing { 1.24 } else { 1.06 })
                .min(1.28)
        } else {
            raw_scale.clamp(1.0, 1.18)
        };
        let alpha = (app.wave.opacities[i] * panel_alpha).clamp(0.0, 1.0);

        let dim_for_bubble =
            is_active && app.config.appearance.rail_scrub_bubble && app.rail_bubble_alpha() > 0.5;
        let base_color = if is_active {
            palette.accent
        } else {
            palette.text_primary
        };
        let fg_alpha = if dim_for_bubble {
            panel_alpha * 0.28
        } else if is_active {
            panel_alpha
        } else {
            alpha
        };
        let fg = with_alpha(base_color, fg_alpha);
        let shadow = with_alpha(palette.text_shadow, if dim_for_bubble { alpha * 0.28 } else { alpha });

        let rect = D2D_RECT_F {
            left: cx - 16.0,
            top: cy - slot_h * 0.5 - 2.0,
            right: cx + 16.0,
            bottom: cy + slot_h * 0.5 + 2.0,
        };

        let xform = scale_around(cx, cy, scale);
        ctx.SetTransform(&xform);
        draw_text_with_shadow(ctx, sb, RAIL_LABELS[i], &text.rail_letter, rect, fg, shadow);
    }

    let id = identity_matrix();
    ctx.SetTransform(&id);
}
