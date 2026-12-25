use super::helpers::{
    draw_pill, draw_text_with_shadow, identity_matrix, rect_center, scale_around, to_d2d_rect,
    SharedBrush,
};
use crate::app::AppState;
use crate::core::micro_ui::{
    LIST_SCROLL_CUE_RADIUS_DIP, RAIL_BUBBLE_MIN_ALPHA, RAIL_BUBBLE_RADIUS_DIP,
};
use crate::core::qyin_glass::GlassDensity;
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

/// 主列表/弹出层之上、右键菜单与引导卡之下的微交互前景层（纯 D2D，不触发抓屏或着色器编译）。
pub(super) unsafe fn draw_micro_ui_overlays(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    palette: Palette,
    text: &TextCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) {
    draw_list_scroll_cue(ctx, sb, app, palette, panel_alpha);
    draw_rail_bubble(ctx, sb, app, palette, text, panel_alpha, use_d3d_glass);
}

unsafe fn draw_list_scroll_cue(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    palette: Palette,
    panel_alpha: f32,
) {
    let alpha = app.list_scroll_cue_alpha();
    if alpha <= RAIL_BUBBLE_MIN_ALPHA {
        return;
    }
    let Some(rect) = app.list_scroll_cue_rect() else {
        return;
    };
    draw_pill(
        ctx,
        sb,
        to_d2d_rect(rect),
        LIST_SCROLL_CUE_RADIUS_DIP,
        with_alpha(palette.scroll_thumb, panel_alpha * alpha),
        None,
    );
}

unsafe fn draw_rail_bubble(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    palette: Palette,
    text: &TextCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) {
    let alpha = app.rail_bubble_alpha();
    if alpha <= RAIL_BUBBLE_MIN_ALPHA {
        return;
    }
    let Some(rect) = app.rail_bubble_rect() else {
        return;
    };
    let d2d_rect = to_d2d_rect(rect);
    let paint_alpha = (alpha * panel_alpha).clamp(0.0, 1.0);
    let density = app.glass_style.density;
    let bubble_scale = app.rail_bubble.scale(app.glass_style.reduce_motion);
    let (cx, cy) = rect_center(d2d_rect);
    let scaled = (bubble_scale - 1.0).abs() > 0.002;
    if scaled {
        let xform = scale_around(cx, cy, bubble_scale);
        ctx.SetTransform(&xform);
    }

    // 有底图时圆底已由 Pass 1 投影 + Pass 2 D3D11 液态玻璃水珠绘制，这里只保留同变换的居中字母。
    if !use_d3d_glass {
        if density == GlassDensity::Minimal {
            draw_pill(
                ctx,
                sb,
                d2d_rect,
                RAIL_BUBBLE_RADIUS_DIP,
                with_alpha(palette.pill_fill_hover, paint_alpha * 0.85),
                Some(with_alpha(palette.pill_border, paint_alpha * 0.42)),
            );
        } else {
            super::surfaces::draw_liquid_glass_pill(
                ctx,
                sb,
                d2d_rect,
                RAIL_BUBBLE_RADIUS_DIP,
                palette,
                paint_alpha,
                app.cursor_dip,
            );
        }
    }

    draw_text_with_shadow(
        ctx,
        sb,
        app.rail_bubble.label(),
        &text.rail_bubble,
        d2d_rect,
        with_alpha(palette.text_primary, paint_alpha * 0.98),
        with_alpha(palette.text_shadow, paint_alpha * 0.42),
    );
    if scaled {
        let id = identity_matrix();
        ctx.SetTransform(&id);
    }
}
