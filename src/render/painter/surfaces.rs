use super::helpers::{cursor_near_rect, draw_pill, SharedBrush};
use crate::app::AppState;
use crate::core::layout::PanelSide;
use crate::core::qyin_glass::GlassDensity;
use crate::render::palette::{with_alpha, Palette};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1RenderTarget, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT,
};

pub(super) unsafe fn draw_edge_scrim(
    ctx: &ID2D1DeviceContext,
    app: &AppState,
    palette: Palette,
    panel_alpha: f32,
    scrim_w: f32,
) -> windows::core::Result<()> {
    let stops = palette.scrim_stops(app.config.appearance.scrim_max_opacity, panel_alpha);
    let stop_collection = ID2D1RenderTarget::CreateGradientStopCollection(
        ctx,
        &stops,
        D2D1_GAMMA_2_2,
        D2D1_EXTEND_MODE_CLAMP,
    )?;
    let (grad_start, grad_end) = match app.side {
        PanelSide::Left => (
            D2D_POINT_2F { x: 0.0, y: 0.0 },
            D2D_POINT_2F { x: scrim_w, y: 0.0 },
        ),
        PanelSide::Right => (
            D2D_POINT_2F {
                x: app.width_dip,
                y: 0.0,
            },
            D2D_POINT_2F {
                x: (app.width_dip - scrim_w).max(0.0),
                y: 0.0,
            },
        ),
    };
    let scrim_brush = ctx.CreateLinearGradientBrush(
        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: grad_start,
            endPoint: grad_end,
        },
        None,
        &stop_collection,
    )?;
    ctx.FillRectangle(
        &D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: app.width_dip,
            bottom: app.height_dip,
        },
        &scrim_brush,
    );
    Ok(())
}

/// 光学液态玻璃表面绘制原语：多层柔和投影 + 垂直透光玻璃主体 + 顶部镜面曲面高光 + 对角线菲涅尔亮边 + 光标追踪流光。
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_liquid_glass_surface(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    rect: D2D_RECT_F,
    radius: f32,
    top_color: D2D1_COLOR_F,
    bottom_color: D2D1_COLOR_F,
    palette: Palette,
    alpha: f32,
    elevated_shadow: bool,
    cursor_dip: Option<(f32, f32)>,
) {
    let w = (rect.right - rect.left).max(1.0);
    let h = (rect.bottom - rect.top).max(1.0);
    let rounded = D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    };

    // 1. 分层柔和外投影
    if elevated_shadow {
        let shadow_outer = D2D_RECT_F {
            left: rect.left - 3.5,
            top: rect.top + 3.5,
            right: rect.right + 3.5,
            bottom: rect.bottom + 10.0,
        };
        draw_pill(
            ctx,
            sb,
            shadow_outer,
            radius + 2.5,
            with_alpha(palette.menu_shadow, 0.50 * alpha),
            None,
        );
        let shadow_inner = D2D_RECT_F {
            left: rect.left - 1.0,
            top: rect.top + 1.5,
            right: rect.right + 1.0,
            bottom: rect.bottom + 4.5,
        };
        draw_pill(
            ctx,
            sb,
            shadow_inner,
            radius + 0.8,
            with_alpha(palette.menu_shadow, 0.78 * alpha),
            None,
        );
    } else {
        let soft_shadow = D2D_RECT_F {
            left: rect.left,
            top: rect.top + 1.5,
            right: rect.right,
            bottom: rect.bottom + 2.8,
        };
        draw_pill(
            ctx,
            sb,
            soft_shadow,
            radius,
            with_alpha(palette.menu_shadow, 0.34 * alpha),
            None,
        );
    }

    // 2. 光学垂直玻璃主体渐变
    let body_stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: with_alpha(top_color, alpha),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: with_alpha(bottom_color, alpha),
        },
    ];
    if let Ok(sc) = ID2D1RenderTarget::CreateGradientStopCollection(
        ctx,
        &body_stops,
        D2D1_GAMMA_2_2,
        D2D1_EXTEND_MODE_CLAMP,
    ) {
        if let Ok(brush) = ctx.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F {
                    x: rect.left,
                    y: rect.top,
                },
                endPoint: D2D_POINT_2F {
                    x: rect.left,
                    y: rect.bottom,
                },
            },
            None,
            &sc,
        ) {
            ctx.FillRoundedRectangle(&rounded, &brush);
        }
    }

    // 3. 顶部曲面液态镜面高光带（上半部平滑衰减）
    let sheen_stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: with_alpha(palette.glass_sheen, alpha),
        },
        D2D1_GRADIENT_STOP {
            position: 0.42,
            color: with_alpha(palette.glass_sheen, 0.22 * alpha),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: with_alpha(palette.glass_sheen, 0.0),
        },
    ];
    if let Ok(sc) = ID2D1RenderTarget::CreateGradientStopCollection(
        ctx,
        &sheen_stops,
        D2D1_GAMMA_2_2,
        D2D1_EXTEND_MODE_CLAMP,
    ) {
        if let Ok(brush) = ctx.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F {
                    x: rect.left,
                    y: rect.top,
                },
                endPoint: D2D_POINT_2F {
                    x: rect.left,
                    y: rect.top + h * 0.58,
                },
            },
            None,
            &sc,
        ) {
            ctx.FillRoundedRectangle(&rounded, &brush);
        }
    }

    // 4. 光标追踪局部表面反光（RadialGradientBrush 随光标流动）
    let near_cursor = cursor_near_rect(cursor_dip, rect, 48.0);
    if let Some((cx, cy)) = near_cursor {
        let glow_r = w.max(h).clamp(72.0, 175.0) * 0.65;
        let glow_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: with_alpha(palette.glass_cursor_glow, alpha),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: with_alpha(palette.glass_cursor_glow, 0.0),
            },
        ];
        if let Ok(sc) = ID2D1RenderTarget::CreateGradientStopCollection(
            ctx,
            &glow_stops,
            D2D1_GAMMA_2_2,
            D2D1_EXTEND_MODE_CLAMP,
        ) {
            if let Ok(rbrush) = ctx.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: D2D_POINT_2F { x: cx, y: cy },
                    gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                    radiusX: glow_r,
                    radiusY: glow_r,
                },
                None,
                &sc,
            ) {
                ctx.FillRoundedRectangle(&rounded, &rbrush);
            }
        }
    }

    // 5. 对角线菲涅尔折射亮边（左上亮白 -> 中段柔和 -> 右下微色光）
    let rim_stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: with_alpha(palette.glass_rim_bright, alpha),
        },
        D2D1_GRADIENT_STOP {
            position: 0.48,
            color: with_alpha(palette.pill_border, 0.72 * alpha),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: with_alpha(palette.glass_rim_soft, alpha),
        },
    ];
    if let Ok(sc) = ID2D1RenderTarget::CreateGradientStopCollection(
        ctx,
        &rim_stops,
        D2D1_GAMMA_2_2,
        D2D1_EXTEND_MODE_CLAMP,
    ) {
        if let Ok(brush) = ctx.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F {
                    x: rect.left,
                    y: rect.top,
                },
                endPoint: D2D_POINT_2F {
                    x: rect.right,
                    y: rect.bottom,
                },
            },
            None,
            &sc,
        ) {
            ctx.DrawRoundedRectangle(&rounded, &brush, 1.0, None);
        }
    }

    // 6. 光标追踪流动亮边（光标靠近边框时，该段玻璃边缘折射出流动镜面亮斑）
    if let Some((cx, cy)) = near_cursor {
        let rim_r = w.min(h).clamp(76.0, 140.0);
        let rim_glow_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: with_alpha(palette.glass_cursor_rim, alpha),
            },
            D2D1_GRADIENT_STOP {
                position: 0.45,
                color: with_alpha(palette.glass_cursor_rim, 0.30 * alpha),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: with_alpha(palette.glass_cursor_rim, 0.0),
            },
        ];
        if let Ok(sc) = ID2D1RenderTarget::CreateGradientStopCollection(
            ctx,
            &rim_glow_stops,
            D2D1_GAMMA_2_2,
            D2D1_EXTEND_MODE_CLAMP,
        ) {
            if let Ok(rbrush) = ctx.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: D2D_POINT_2F { x: cx, y: cy },
                    gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                    radiusX: rim_r,
                    radiusY: rim_r,
                },
                None,
                &sc,
            ) {
                ctx.DrawRoundedRectangle(&rounded, &rbrush, 1.35, None);
            }
        }
    }
}

/// 绘制液态玻璃悬停胶囊（用于应用行、文件夹行、浮层文件行及按钮）。
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_liquid_glass_pill(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    rect: D2D_RECT_F,
    radius: f32,
    palette: Palette,
    alpha: f32,
    cursor_dip: Option<(f32, f32)>,
) {
    draw_liquid_glass_surface(
        ctx,
        sb,
        rect,
        radius,
        palette.pill_fill_hover,
        palette.pill_fill,
        palette,
        alpha,
        false,
        cursor_dip,
    );
}

pub(super) unsafe fn draw_minimal_surface(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    rect: D2D_RECT_F,
    radius: f32,
    fill: D2D1_COLOR_F,
    palette: Palette,
    alpha: f32,
) {
    draw_pill(
        ctx,
        sb,
        rect,
        radius,
        with_alpha(fill, alpha * 0.86),
        Some(with_alpha(palette.pill_border, alpha * 0.34)),
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_row_glass_by_density(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    density: GlassDensity,
    use_d3d_glass: bool,
    pill_rect: D2D_RECT_F,
    radius: f32,
    show_full: bool,
    palette: Palette,
    alpha: f32,
    cursor_dip: Option<(f32, f32)>,
) {
    match density {
        GlassDensity::Minimal => {
            if show_full {
                draw_pill(
                    ctx,
                    sb,
                    pill_rect,
                    radius,
                    with_alpha(palette.pill_fill_hover, alpha * 0.85),
                    Some(with_alpha(palette.pill_border, alpha * 0.42)),
                );
            } else {
                draw_pill(
                    ctx,
                    sb,
                    pill_rect,
                    radius,
                    with_alpha(palette.pill_fill, alpha * 0.48),
                    Some(with_alpha(palette.pill_border, alpha * 0.18)),
                );
            }
        }
        GlassDensity::Balanced => {
            if !show_full {
                draw_pill(
                    ctx,
                    sb,
                    pill_rect,
                    radius,
                    with_alpha(palette.pill_fill, alpha * 0.28),
                    Some(with_alpha(palette.pill_border, alpha * 0.16)),
                );
            } else if !use_d3d_glass {
                draw_liquid_glass_pill(ctx, sb, pill_rect, radius, palette, alpha, cursor_dip);
            }
        }
        GlassDensity::Crystal => {
            if !use_d3d_glass {
                draw_liquid_glass_pill(ctx, sb, pill_rect, radius, palette, alpha, cursor_dip);
            }
        }
    }
}
