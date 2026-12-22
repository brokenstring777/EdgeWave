use super::helpers::{draw_text_with_shadow, to_d2d_rect, SharedBrush};
use super::surfaces::{draw_liquid_glass_pill, draw_minimal_surface};
use crate::app::AppState;
use crate::core::qyin_glass::GlassDensity;
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

/// 在主列表底部安全区绘制轻量非阻塞操作 Toast（复用液态玻璃 / 极简表面，零额外窗口）。
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_toast(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    palette: Palette,
    text: &TextCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) {
    let Some(toast) = &app.toast else {
        return;
    };
    let reduced = app.glass_style.reduce_motion;
    let alpha = (toast.alpha(reduced) * panel_alpha).clamp(0.0, 1.0);
    if alpha <= 0.01 {
        return;
    }
    let Some(rect_f) = app.toast_rect() else {
        return;
    };
    let rect = to_d2d_rect(rect_f);
    let radius = rect_f.h * 0.5;

    if !use_d3d_glass {
        if app.glass_style.density == GlassDensity::Minimal {
            draw_minimal_surface(ctx, sb, rect, radius, palette.menu_top, palette, alpha);
        } else {
            draw_liquid_glass_pill(ctx, sb, rect, radius, palette, alpha, app.cursor_dip);
        }
    }

    draw_text_with_shadow(
        ctx,
        sb,
        &toast.text,
        &text.badge,
        rect,
        with_alpha(palette.text_primary, alpha),
        with_alpha(palette.text_shadow, alpha),
    );
}
