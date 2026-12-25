use super::super::helpers::{draw_pill, SharedBrush};
use crate::app::AppState;
use crate::core::layout::HitTarget;
use crate::core::qyin_glass::GlassDensity;
use crate::render::palette::{with_alpha, Palette};
use windows::Win32::Graphics::Direct2D::Common::{D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{ID2D1DeviceContext, D2D1_ROUNDED_RECT};

/// 常规展开态顶部极简图钉按钮（与放大镜并排，未钉住低存在感，已钉住主题色高亮可辨）。
///
/// # Safety
/// 必须在主 UI 线程的 `BeginDraw`/`EndDraw` 渲染帧内调用，且 `ctx` 与 `sb` 有效。
#[allow(clippy::too_many_arguments)]
pub(in crate::render::painter) unsafe fn draw_pin_icon_button(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    rect: D2D_RECT_F,
    palette: Palette,
    panel_alpha: f32,
    use_d3d_glass: bool,
) {
    let hovered = app.hover == HitTarget::PinButton;
    let pinned = app.panel_pinned;
    let btn_alpha = panel_alpha * if pinned || hovered { 0.96 } else { 0.68 };
    let r = (rect.right - rect.left) * 0.5;

    if pinned {
        draw_pill(
            ctx,
            sb,
            rect,
            r,
            with_alpha(palette.accent, btn_alpha * 0.22),
            Some(with_alpha(palette.accent, btn_alpha * 0.72)),
        );
    } else {
        match app.glass_style.density {
            GlassDensity::Minimal => {
                if hovered {
                    draw_pill(
                        ctx,
                        sb,
                        rect,
                        r,
                        with_alpha(palette.pill_fill_hover, btn_alpha * 0.85),
                        Some(with_alpha(palette.pill_border, btn_alpha * 0.42)),
                    );
                }
            }
            GlassDensity::Balanced => {
                if !hovered {
                    draw_pill(
                        ctx,
                        sb,
                        rect,
                        r,
                        with_alpha(palette.pill_fill, btn_alpha * 0.28),
                        Some(with_alpha(palette.pill_border, btn_alpha * 0.18)),
                    );
                } else if !use_d3d_glass {
                    draw_pill(
                        ctx,
                        sb,
                        rect,
                        r,
                        with_alpha(palette.pill_fill_hover, btn_alpha),
                        Some(with_alpha(palette.pill_border, btn_alpha * 0.85)),
                    );
                }
            }
            GlassDensity::Crystal => {
                if !use_d3d_glass {
                    draw_pill(
                        ctx,
                        sb,
                        rect,
                        r,
                        with_alpha(
                            if hovered {
                                palette.pill_fill_hover
                            } else {
                                palette.pill_fill
                            },
                            btn_alpha,
                        ),
                        Some(with_alpha(palette.pill_border, btn_alpha * 0.85)),
                    );
                }
            }
        }
    }

    let cx = (rect.left + rect.right) * 0.5;
    let cy = (rect.top + rect.bottom) * 0.5;
    let icon_color = if pinned || hovered {
        palette.accent
    } else {
        palette.text_primary
    };
    sb.set(with_alpha(icon_color, btn_alpha));

    if pinned {
        // 实心主题色图钉主体 + 顶帽 + 底座横杠 + 垂直针尖
        let body = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: cx - 2.8,
                top: cy - 5.0,
                right: cx + 2.8,
                bottom: cy + 0.4,
            },
            radiusX: 1.2,
            radiusY: 1.2,
        };
        ctx.FillRoundedRectangle(&body, &sb.as_brush);
        ctx.DrawLine(
            D2D_POINT_2F { x: cx - 3.6, y: cy - 4.8 },
            D2D_POINT_2F { x: cx + 3.6, y: cy - 4.8 },
            &sb.as_brush,
            1.7,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: cx - 4.6, y: cy + 0.6 },
            D2D_POINT_2F { x: cx + 4.6, y: cy + 0.6 },
            &sb.as_brush,
            1.8,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: cx, y: cy + 0.8 },
            D2D_POINT_2F { x: cx, y: cy + 5.7 },
            &sb.as_brush,
            1.7,
            None,
        );
    } else {
        // 极简线性图钉轮廓
        ctx.DrawLine(
            D2D_POINT_2F { x: cx - 3.2, y: cy - 4.9 },
            D2D_POINT_2F { x: cx + 3.2, y: cy - 4.9 },
            &sb.as_brush,
            1.4,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: cx - 2.1, y: cy - 4.9 },
            D2D_POINT_2F { x: cx - 2.6, y: cy + 0.4 },
            &sb.as_brush,
            1.4,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: cx + 2.1, y: cy - 4.9 },
            D2D_POINT_2F { x: cx + 2.6, y: cy + 0.4 },
            &sb.as_brush,
            1.4,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: cx - 4.4, y: cy + 0.5 },
            D2D_POINT_2F { x: cx + 4.4, y: cy + 0.5 },
            &sb.as_brush,
            1.5,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: cx, y: cy + 0.7 },
            D2D_POINT_2F { x: cx, y: cy + 5.5 },
            &sb.as_brush,
            1.5,
            None,
        );
    }
}
