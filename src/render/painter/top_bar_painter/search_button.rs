use super::super::helpers::{draw_pill, SharedBrush};
use crate::app::AppState;
use crate::core::layout::HitTarget;
use crate::core::qyin_glass::GlassDensity;
use crate::render::palette::{with_alpha, Palette};
use windows::Win32::Graphics::Direct2D::Common::{D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{ID2D1DeviceContext, D2D1_ELLIPSE};

/// 常规展开态顶部极简放大镜搜索按钮（低存在感，点击后进入可输入搜索态）。
#[allow(clippy::too_many_arguments)]
pub(in crate::render::painter) unsafe fn draw_search_icon_button(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    rect: D2D_RECT_F,
    palette: Palette,
    panel_alpha: f32,
    use_d3d_glass: bool,
) {
    let hovered = app.hover == HitTarget::SearchButton;
    let btn_alpha = panel_alpha * if hovered { 0.96 } else { 0.68 };
    let r = (rect.right - rect.left) * 0.5;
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

    let cx = (rect.left + rect.right) * 0.5;
    let cy = (rect.top + rect.bottom) * 0.5;
    sb.set(with_alpha(
        if hovered {
            palette.accent
        } else {
            palette.text_primary
        },
        btn_alpha,
    ));
    ctx.DrawEllipse(
        &D2D1_ELLIPSE {
            point: D2D_POINT_2F {
                x: cx - 1.3,
                y: cy - 1.3,
            },
            radiusX: 4.8,
            radiusY: 4.8,
        },
        &sb.as_brush,
        1.5,
        None,
    );
    ctx.DrawLine(
        D2D_POINT_2F {
            x: cx + 2.2,
            y: cy + 2.2,
        },
        D2D_POINT_2F {
            x: cx + 5.6,
            y: cy + 5.6,
        },
        &sb.as_brush,
        1.6,
        None,
    );
}
