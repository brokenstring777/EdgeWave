use super::helpers::{draw_pill, draw_text_with_shadow, SharedBrush};
use crate::render::bitmap_cache::BitmapCache;
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
mod uri_placeholder;
pub(super) use uri_placeholder::draw_uri_placeholder_icon;

use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_GRADIENT_STOP, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1RenderTarget, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_GAMMA_2_2, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT,
};

/// 矢量绘制双层液态玻璃文件夹图标，并按常见文件夹名自动匹配精致极简符号（彻底告别 `"目"` 占位字）。
pub(super) unsafe fn draw_liquid_glass_folder_icon(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    rect: D2D_RECT_F,
    folder_name: &str,
    palette: Palette,
    alpha: f32,
) {
    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    let pad_x = w * 0.07;
    let pad_y = h * 0.11;
    let left = rect.left + pad_x;
    let right = rect.right - pad_x;
    let top = rect.top + pad_y;
    let bottom = rect.bottom - pad_y * 0.7;
    let fw = right - left;
    let fh = bottom - top;

    // 1. 柔和底投影
    let shadow_r = D2D_RECT_F {
        left: left + 0.5,
        top: top + fh * 0.28,
        right: right - 0.5,
        bottom: bottom + 1.8,
    };
    draw_pill(
        ctx,
        sb,
        shadow_r,
        fw * 0.22,
        with_alpha(palette.menu_shadow, 0.52 * alpha),
        None,
    );

    // 2. 背面文件夹页签 + 背板
    let tab_rect = D2D_RECT_F {
        left,
        top,
        right: left + fw * 0.48,
        bottom: top + fh * 0.34,
    };
    draw_pill(
        ctx,
        sb,
        tab_rect,
        fw * 0.14,
        with_alpha(palette.folder_back, alpha),
        None,
    );

    let back_rect = D2D_RECT_F {
        left,
        top: top + fh * 0.14,
        right,
        bottom: bottom - fh * 0.10,
    };
    draw_pill(
        ctx,
        sb,
        back_rect,
        fw * 0.18,
        with_alpha(palette.folder_back, alpha),
        None,
    );

    // 3. 夹层微白文件纸片（增加层次纵深）
    let sheet_rect = D2D_RECT_F {
        left: left + fw * 0.10,
        top: top + fh * 0.20,
        right: right - fw * 0.10,
        bottom: top + fh * 0.44,
    };
    draw_pill(
        ctx,
        sb,
        sheet_rect,
        fw * 0.08,
        with_alpha(palette.glass_rim_bright, 0.55 * alpha),
        None,
    );

    // 4. 半透明液态玻璃前盖（垂直渐变 + 顶部折痕亮线 + 菲涅尔描边）
    let front_rect = D2D_RECT_F {
        left,
        top: top + fh * 0.26,
        right,
        bottom,
    };
    let front_rounded = D2D1_ROUNDED_RECT {
        rect: front_rect,
        radiusX: fw * 0.20,
        radiusY: fw * 0.20,
    };
    let front_stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: with_alpha(palette.folder_front_top, alpha),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: with_alpha(palette.folder_front_bottom, alpha),
        },
    ];
    if let Ok(sc) = ID2D1RenderTarget::CreateGradientStopCollection(
        ctx,
        &front_stops,
        D2D1_GAMMA_2_2,
        D2D1_EXTEND_MODE_CLAMP,
    ) {
        if let Ok(brush) = ctx.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F {
                    x: front_rect.left,
                    y: front_rect.top,
                },
                endPoint: D2D_POINT_2F {
                    x: front_rect.left,
                    y: front_rect.bottom,
                },
            },
            None,
            &sc,
        ) {
            ctx.FillRoundedRectangle(&front_rounded, &brush);
        }
    }

    // 前盖玻璃描边
    sb.set(with_alpha(palette.glass_rim_bright, 0.72 * alpha));
    ctx.DrawRoundedRectangle(&front_rounded, &sb.as_brush, 0.9, None);

    // 前盖顶部高光折痕
    sb.set(with_alpha(palette.glass_rim_bright, 0.80 * alpha));
    ctx.DrawLine(
        D2D_POINT_2F {
            x: front_rect.left + fw * 0.16,
            y: front_rect.top + 1.2,
        },
        D2D_POINT_2F {
            x: front_rect.right - fw * 0.16,
            y: front_rect.top + 1.2,
        },
        &sb.as_brush,
        0.9,
        None,
    );

    // 5. 按常见目录名绘制精致极简矢量符号
    let cx = (front_rect.left + front_rect.right) * 0.5;
    let cy = (front_rect.top + front_rect.bottom) * 0.5 + 0.5;
    let lower = folder_name.to_lowercase();
    sb.set(with_alpha(palette.folder_glyph, alpha));

    if lower.contains("下载") || lower.contains("download") {
        // 向下箭头 + 底部托盘线
        ctx.DrawLine(
            D2D_POINT_2F { x: cx, y: cy - 4.2 },
            D2D_POINT_2F { x: cx, y: cy + 2.2 },
            &sb.as_brush,
            1.4,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 3.0,
                y: cy - 0.5,
            },
            D2D_POINT_2F { x: cx, y: cy + 2.5 },
            &sb.as_brush,
            1.4,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx + 3.0,
                y: cy - 0.5,
            },
            D2D_POINT_2F { x: cx, y: cy + 2.5 },
            &sb.as_brush,
            1.4,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 3.8,
                y: cy + 4.4,
            },
            D2D_POINT_2F {
                x: cx + 3.8,
                y: cy + 4.4,
            },
            &sb.as_brush,
            1.3,
            None,
        );
    } else if lower.contains("文档") || lower.contains("document") {
        // 三条错落文档线
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 4.2,
                y: cy - 2.6,
            },
            D2D_POINT_2F {
                x: cx + 4.2,
                y: cy - 2.6,
            },
            &sb.as_brush,
            1.3,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 4.2,
                y: cy + 0.2,
            },
            D2D_POINT_2F {
                x: cx + 4.2,
                y: cy + 0.2,
            },
            &sb.as_brush,
            1.3,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 4.2,
                y: cy + 3.0,
            },
            D2D_POINT_2F {
                x: cx + 1.4,
                y: cy + 3.0,
            },
            &sb.as_brush,
            1.3,
            None,
        );
    } else if lower.contains("图片") || lower.contains("picture") || lower.contains("photo") {
        // 极简山峰折线 + 太阳小圆
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 4.5,
                y: cy + 3.2,
            },
            D2D_POINT_2F {
                x: cx - 1.2,
                y: cy - 1.5,
            },
            &sb.as_brush,
            1.3,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 1.2,
                y: cy - 1.5,
            },
            D2D_POINT_2F {
                x: cx + 1.4,
                y: cy + 1.8,
            },
            &sb.as_brush,
            1.3,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx + 1.0,
                y: cy + 1.4,
            },
            D2D_POINT_2F {
                x: cx + 2.8,
                y: cy - 0.6,
            },
            &sb.as_brush,
            1.3,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx + 2.8,
                y: cy - 0.6,
            },
            D2D_POINT_2F {
                x: cx + 4.8,
                y: cy + 3.2,
            },
            &sb.as_brush,
            1.3,
            None,
        );
        ctx.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F {
                    x: cx + 3.2,
                    y: cy - 2.8,
                },
                radiusX: 1.2,
                radiusY: 1.2,
            },
            &sb.as_brush,
        );
    } else if lower.contains("视频") || lower.contains("video") {
        // 播放三角形轮廓
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 2.2,
                y: cy - 3.4,
            },
            D2D_POINT_2F {
                x: cx - 2.2,
                y: cy + 3.4,
            },
            &sb.as_brush,
            1.35,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 2.2,
                y: cy - 3.4,
            },
            D2D_POINT_2F { x: cx + 3.8, y: cy },
            &sb.as_brush,
            1.35,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: cx + 3.8, y: cy },
            D2D_POINT_2F {
                x: cx - 2.2,
                y: cy + 3.4,
            },
            &sb.as_brush,
            1.35,
            None,
        );
    } else if lower.contains("音乐") || lower.contains("music") {
        // 极简音符
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx + 1.2,
                y: cy - 3.4,
            },
            D2D_POINT_2F {
                x: cx + 1.2,
                y: cy + 2.4,
            },
            &sb.as_brush,
            1.35,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx + 1.2,
                y: cy - 3.4,
            },
            D2D_POINT_2F {
                x: cx + 4.2,
                y: cy - 2.2,
            },
            &sb.as_brush,
            1.35,
            None,
        );
        ctx.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F {
                    x: cx - 0.8,
                    y: cy + 2.5,
                },
                radiusX: 1.9,
                radiusY: 1.5,
            },
            &sb.as_brush,
        );
    } else {
        // 默认文件夹：极简玻璃光折条
        sb.set(with_alpha(palette.folder_glyph, 0.58 * alpha));
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 4.0,
                y: cy + 0.5,
            },
            D2D_POINT_2F {
                x: cx + 4.0,
                y: cy + 0.5,
            },
            &sb.as_brush,
            1.35,
            None,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_icon_or_badge(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    bitmaps: &mut BitmapCache,
    icon_path: Option<&str>,
    fallback: &str,
    icon_rect: D2D_RECT_F,
    alpha: f32,
    palette: Palette,
    text: &TextCache,
) -> bool {
    if let Some(path) = icon_path {
        if let Some(bmp) = bitmaps.get_or_load(ctx, path) {
            ctx.DrawBitmap(
                bmp,
                Some(&icon_rect),
                alpha,
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                None,
                None,
            );
            return true;
        }
    }
    draw_pill(
        ctx,
        sb,
        icon_rect,
        7.0,
        with_alpha(palette.pill_fill, alpha),
        Some(with_alpha(palette.pill_border, alpha)),
    );
    draw_text_with_shadow(
        ctx,
        sb,
        fallback,
        &text.badge,
        icon_rect,
        with_alpha(palette.text_secondary, alpha),
        with_alpha(palette.text_shadow, alpha),
    );
    false
}
