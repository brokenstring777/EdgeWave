use crate::render::painter::helpers::{draw_pill, SharedBrush};
use crate::render::palette::{with_alpha, Palette};
use windows::Win32::Graphics::Direct2D::Common::{D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{ID2D1DeviceContext, D2D1_ELLIPSE};

/// 白名单链接的极简内置矢量占位图标（零联网、零图片资源）：
/// `https/http` 绘制地球经纬徽标，`ms-settings` 绘制齿轮徽标。
pub(in crate::render::painter) unsafe fn draw_uri_placeholder_icon(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    icon_rect: D2D_RECT_F,
    alpha: f32,
    palette: Palette,
    is_settings: bool,
) {
    draw_pill(
        ctx,
        sb,
        icon_rect,
        7.0,
        with_alpha(palette.pill_fill, alpha),
        Some(with_alpha(palette.pill_border, alpha)),
    );
    sb.set(with_alpha(palette.text_primary, alpha * 0.88));
    let cx = (icon_rect.left + icon_rect.right) * 0.5;
    let cy = (icon_rect.top + icon_rect.bottom) * 0.5;
    let size = (icon_rect.right - icon_rect.left)
        .min(icon_rect.bottom - icon_rect.top)
        .max(1.0);
    let r = size * 0.27;
    let stroke = (size * 0.045).max(1.2);
    let brush = &sb.as_brush;
    ctx.DrawEllipse(
        &D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: r,
            radiusY: r,
        },
        brush,
        stroke,
        None,
    );
    if is_settings {
        ctx.DrawEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: r * 0.34,
                radiusY: r * 0.34,
            },
            brush,
            stroke,
            None,
        );
        for i in 0..8 {
            let angle = (i as f32) * std::f32::consts::PI / 4.0;
            let (sin_a, cos_a) = angle.sin_cos();
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: cx + sin_a * r * 0.94,
                    y: cy - cos_a * r * 0.94,
                },
                D2D_POINT_2F {
                    x: cx + sin_a * r * 1.22,
                    y: cy - cos_a * r * 1.22,
                },
                brush,
                stroke,
                None,
            );
        }
    } else {
        ctx.DrawEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: r * 0.45,
                radiusY: r,
            },
            brush,
            stroke * 0.8,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - r,
                y: cy,
            },
            D2D_POINT_2F {
                x: cx + r,
                y: cy,
            },
            brush,
            stroke * 0.8,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - r * 0.86,
                y: cy - r * 0.5,
            },
            D2D_POINT_2F {
                x: cx + r * 0.86,
                y: cy - r * 0.5,
            },
            brush,
            stroke * 0.7,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - r * 0.86,
                y: cy + r * 0.5,
            },
            D2D_POINT_2F {
                x: cx + r * 0.86,
                y: cy + r * 0.5,
            },
            brush,
            stroke * 0.7,
            None,
        );
    }
}
