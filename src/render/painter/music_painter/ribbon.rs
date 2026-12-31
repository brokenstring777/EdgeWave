//! 连续三次贝塞尔液态丝带波浪绘制器（统一取色 `Palette.accent`，两端羽化收敛）。

use super::super::helpers::SharedBrush;
use crate::core::model::RectF;
use crate::core::spectrum::{SpectrumRenderState, SPECTRUM_BANDS};
use crate::render::palette::{with_alpha, Palette};
use std::f32::consts::PI;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW,
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D_POINT_2F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1RenderTarget, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
};

/// 计算 20 段频谱在条带内的平滑波浪控制点（左右两端按 `sin(πt)` 包络羽化收敛至 0）。
fn build_wave_points(
    x_start: f32,
    width: f32,
    base_y: f32,
    max_amp: f32,
    bands: &[f32; SPECTRUM_BANDS],
) -> [D2D_POINT_2F; SPECTRUM_BANDS] {
    let mut pts = [D2D_POINT_2F { x: x_start, y: base_y }; SPECTRUM_BANDS];
    let last = (SPECTRUM_BANDS - 1) as f32;
    for (i, slot) in pts.iter_mut().enumerate() {
        let t = (i as f32) / last;
        let env = (PI * t).sin().max(0.0).powf(0.85);
        let energy = bands[i].clamp(0.0, 1.0);
        *slot = D2D_POINT_2F {
            x: x_start + width * t,
            y: base_y - energy * env * max_amp,
        };
    }
    pts
}

/// 将采样点序列转换为 Catmull-Rom 切线对应的三次贝塞尔段写入几何 sink。
unsafe fn trace_catmull_rom_beziers(
    sink: &windows::Win32::Graphics::Direct2D::ID2D1GeometrySink,
    pts: &[D2D_POINT_2F; SPECTRUM_BANDS],
    base_y: f32,
) {
    for i in 0..(SPECTRUM_BANDS - 1) {
        let p0 = if i == 0 { pts[0] } else { pts[i - 1] };
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = if i + 2 < SPECTRUM_BANDS {
            pts[i + 2]
        } else {
            pts[SPECTRUM_BANDS - 1]
        };
        // Catmull-Rom -> Cubic Bezier（系数 1/6），将控制点 y 夹紧不超过 base_y 防止波谷过冲下凹。
        let c1 = D2D_POINT_2F {
            x: p1.x + (p2.x - p0.x) / 6.0,
            y: (p1.y + (p2.y - p0.y) / 6.0).min(base_y),
        };
        let c2 = D2D_POINT_2F {
            x: p2.x - (p3.x - p1.x) / 6.0,
            y: (p2.y - (p3.y - p1.y) / 6.0).min(base_y),
        };
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: c1,
            point2: c2,
            point3: p2,
        });
    }
}

/// 绘制液态丝带波浪（含 16% -> 0% 线性渐变微光填充与 1.3 DIP 曲线描边）。
/// 返回 `true` 表示已成功绘制波浪；返回 `false` 时调用方回退到 1.2 DIP 静息微线。
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_spectrum_ribbon(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    rect: RectF,
    expanded: bool,
    has_progress: bool,
    palette: Palette,
    base_alpha: f32,
    spectrum: &SpectrumRenderState,
) -> bool {
    if !spectrum.is_visible_wave() {
        return false;
    }
    let width = (rect.w - 16.0).max(0.0);
    if width < 24.0 {
        return false;
    }
    let Ok(factory) = ctx.GetFactory() else {
        return false;
    };
    let x_start = rect.x + 8.0;
    let base_y = if expanded {
        rect.y + rect.h - if has_progress { 4.5 } else { 2.0 }
    } else {
        rect.y + rect.h - 1.5
    };
    let max_amp = if expanded {
        5.5 * spectrum.amp_scale.clamp(0.0, 1.0)
    } else {
        9.5 * spectrum.amp_scale.clamp(0.0, 1.0)
    };
    let eff_alpha = (base_alpha * spectrum.alpha_scale.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    if eff_alpha <= 0.005 || max_amp <= 0.1 {
        return false;
    }
    let pts = build_wave_points(x_start, width, base_y, max_amp, &spectrum.bands);

    // 1. 填充几何：波峰向基线 16% -> 0% 极轻渐变微光
    if let Ok(fill_geo) = factory.CreatePathGeometry() {
        if let Ok(sink) = fill_geo.Open() {
            sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_FILLED);
            trace_catmull_rom_beziers(&sink, &pts, base_y);
            sink.AddLine(D2D_POINT_2F {
                x: x_start + width,
                y: base_y,
            });
            sink.AddLine(D2D_POINT_2F {
                x: x_start,
                y: base_y,
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            if sink.Close().is_ok() {
                let top_alpha = if expanded {
                    0.12 * eff_alpha
                } else {
                    0.16 * eff_alpha
                };
                let stops = [
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: with_alpha(palette.accent, top_alpha),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: D2D1_COLOR_F {
                            r: palette.accent.r,
                            g: palette.accent.g,
                            b: palette.accent.b,
                            a: 0.0,
                        },
                    },
                ];
                if let Ok(col) = ID2D1RenderTarget::CreateGradientStopCollection(
                    ctx,
                    &stops,
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                ) {
                    if let Ok(brush) = ctx.CreateLinearGradientBrush(
                        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                            startPoint: D2D_POINT_2F {
                                x: x_start,
                                y: base_y - max_amp,
                            },
                            endPoint: D2D_POINT_2F {
                                x: x_start,
                                y: base_y,
                            },
                        },
                        None,
                        &col,
                    ) {
                        ctx.FillGeometry(&fill_geo, &brush, None);
                    }
                }
            }
        }
    }

    // 2. 描边几何：1.3 DIP（展开态 1.0 DIP）连续细曲线
    if let Ok(stroke_geo) = factory.CreatePathGeometry() {
        if let Ok(sink) = stroke_geo.Open() {
            sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_HOLLOW);
            trace_catmull_rom_beziers(&sink, &pts, base_y);
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            if sink.Close().is_ok() {
                let stroke_w = if expanded { 1.0 } else { 1.3 };
                let stroke_alpha = if expanded {
                    0.55 * eff_alpha
                } else {
                    eff_alpha
                };
                sb.set(with_alpha(palette.accent, stroke_alpha));
                ctx.DrawGeometry(&stroke_geo, &sb.as_brush, stroke_w, None);
            }
        }
    }

    true
}
