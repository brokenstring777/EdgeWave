use crate::core::model::RectF;
use crate::app::AppState;
use crate::render::palette::{with_alpha, Palette};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Brush, ID2D1DeviceContext, ID2D1SolidColorBrush, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_ELLIPSE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{IDWriteTextFormat, DWRITE_MEASURING_MODE_NATURAL};

pub(super) struct SharedBrush {
    pub(super) solid: ID2D1SolidColorBrush,
    pub(super) as_brush: ID2D1Brush,
}

impl SharedBrush {
    #[inline]
    pub(super) unsafe fn set(&self, color: D2D1_COLOR_F) {
        self.solid.SetColor(&color);
    }
}

pub(super) fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.x + r.w,
        bottom: r.y + r.h,
    }
}

pub(super) fn identity_matrix() -> Matrix3x2 {
    Matrix3x2 {
        M11: 1.0,
        M12: 0.0,
        M21: 0.0,
        M22: 1.0,
        M31: 0.0,
        M32: 0.0,
    }
}

pub(super) fn scale_around(cx: f32, cy: f32, scale: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: scale,
        M12: 0.0,
        M21: 0.0,
        M22: scale,
        M31: cx * (1.0 - scale),
        M32: cy * (1.0 - scale),
    }
}

/// 弹出层进出场组合变换（围绕 `(cx, cy)` 缩放并叠加水平位移 `slide_x`），
/// 与 `core::smooth_motion::transform_rect_around` 逐像素严格等价。
pub(super) fn popover_transform(cx: f32, cy: f32, scale: f32, slide_x: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: scale,
        M12: 0.0,
        M21: 0.0,
        M22: scale,
        M31: cx * (1.0 - scale) + slide_x,
        M32: cy * (1.0 - scale),
    }
}

/// Direct2D 行向量右乘组合（`p * (a * b) = (p * a) * b`），用于在弹出层外层变换内安全叠加子缩放。
pub(super) fn mul_matrix3x2(a: Matrix3x2, b: Matrix3x2) -> Matrix3x2 {
    Matrix3x2 {
        M11: a.M11 * b.M11 + a.M12 * b.M21,
        M12: a.M11 * b.M12 + a.M12 * b.M22,
        M21: a.M21 * b.M11 + a.M22 * b.M21,
        M22: a.M21 * b.M12 + a.M22 * b.M22,
        M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31,
        M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32,
    }
}

pub(super) fn rect_center(r: D2D_RECT_F) -> (f32, f32) {
    ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5)
}

pub(super) fn cursor_near_rect(cursor: Option<(f32, f32)>, r: D2D_RECT_F, pad: f32) -> Option<(f32, f32)> {
    let (cx, cy) = cursor?;
    if cx >= r.left - pad && cx <= r.right + pad && cy >= r.top - pad && cy <= r.bottom + pad {
        Some((cx, cy))
    } else {
        None
    }
}

pub(super) fn inset_rect_f(r: RectF, dx: f32, dy: f32) -> RectF {
    RectF {
        x: r.x + dx,
        y: r.y + dy,
        w: (r.w - dx * 2.0).max(1.0),
        h: (r.h - dy * 2.0).max(1.0),
    }
}

pub(super) fn shift_rect_xy(r: RectF, dx: f32, dy: f32) -> RectF {
    RectF {
        x: r.x + dx,
        y: r.y + dy,
        w: r.w,
        h: r.h,
    }
}

/// 主列表与壁纸欣赏态行胶囊参数 `(vertical_inset_dip, corner_radius_dip, search_bar_inset_dip)`，
/// 供 `list_painter`、`ambient_painter` 与 `glass_lenses` 共用，保证 D2D 绘制与 D3D11 折射 100% 锁步。
pub(super) fn list_row_pill_metrics(row_h: f32) -> (f32, f32, f32) {
    if row_h < 39.0 {
        (2.0, 11.0, 6.0)
    } else {
        (2.5, 13.0, 8.0)
    }
}

/// 弹出层行胶囊参数 `(vertical_inset_dip, corner_radius_dip)`，
/// 供 `popover_painter` 与 `glass_lenses` 共用，保证 D2D 绘制与 D3D11 折射 100% 锁步。
pub(super) fn popover_row_pill_metrics(row_h: f32) -> (f32, f32) {
    if row_h < 33.0 {
        (1.5, 9.0)
    } else {
        (2.0, 10.0)
    }
}

pub(super) struct RowKinematics {
    pub(super) tx: f32,
    pub(super) ty: f32,
    pub(super) stretch: (f32, f32),
    pub(super) glyph: f32,
    pub(super) power: f32,
    pub(super) pulse: f32,
    pub(super) light: (f32, f32),
}

pub(super) fn row_spring_kinematics(app: &AppState, id: &str, hovered_or_selected: bool) -> RowKinematics {
    let reduced = app.glass_style.reduce_motion;
    if let Some(m) = app.row_motion_ref(id) {
        RowKinematics {
            tx: if reduced { 0.0 } else { m.dx * 24.0 },
            ty: if reduced { 0.0 } else { m.dy * 12.0 },
            stretch: (m.sx, m.sy),
            glyph: m.glyph,
            power: m.pressure.max(if hovered_or_selected { 0.16 } else { 0.0 }),
            pulse: m.pulse,
            light: if reduced { (0.0, 0.0) } else { m.light },
        }
    } else {
        RowKinematics {
            tx: 0.0,
            ty: 0.0,
            stretch: (1.0, 1.0),
            glyph: 1.0,
            power: if hovered_or_selected { 0.16 } else { 0.0 },
            pulse: 0.0,
            light: (0.0, 0.0),
        }
    }
}

pub(super) fn popover_row_kinematics(app: &AppState, idx: usize, hovered_or_focused: bool) -> RowKinematics {
    let reduced = app.glass_style.reduce_motion;
    if let Some(m) = app.popover_row_motion_ref(idx) {
        RowKinematics {
            tx: if reduced { 0.0 } else { m.dx * 18.0 },
            ty: if reduced { 0.0 } else { m.dy * 10.0 },
            stretch: (m.sx, m.sy),
            glyph: m.glyph,
            power: m.pressure.max(if hovered_or_focused { 0.16 } else { 0.0 }),
            pulse: m.pulse,
            light: if reduced { (0.0, 0.0) } else { m.light },
        }
    } else {
        RowKinematics {
            tx: 0.0,
            ty: 0.0,
            stretch: (1.0, 1.0),
            glyph: 1.0,
            power: if hovered_or_focused { 0.16 } else { 0.0 },
            pulse: 0.0,
            light: (0.0, 0.0),
        }
    }
}

/// 绘制运行微点：先铺低透明反相托底（半径 2.8 DIP），再绘主题色圆点（半径 2.0 DIP）。
pub(super) unsafe fn draw_running_dot(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    cx: f32,
    cy: f32,
    palette: Palette,
    alpha: f32,
) {
    let halo = if palette.is_light() {
        D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.70 }
    } else {
        D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.45 }
    };
    sb.set(with_alpha(halo, alpha));
    ctx.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: 2.8, radiusY: 2.8 }, &sb.as_brush);
    sb.set(with_alpha(palette.accent, alpha * 0.96));
    ctx.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: 2.0, radiusY: 2.0 }, &sb.as_brush);
}

/// 键盘焦点可视化外环（对齐青音 `:focus-visible`，反相衬边 + 2px 主题色主环）。
pub(super) unsafe fn draw_focus_ring(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    rect: D2D_RECT_F,
    radius: f32,
    palette: Palette,
    alpha: f32,
) {
    let ring = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: rect.left - 2.0,
            top: rect.top - 2.0,
            right: rect.right + 2.0,
            bottom: rect.bottom + 2.0,
        },
        radiusX: radius + 2.0,
        radiusY: radius + 2.0,
    };
    let halo = if palette.is_light() {
        D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.72 }
    } else {
        D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.48 }
    };
    sb.set(with_alpha(halo, alpha));
    ctx.DrawRoundedRectangle(&ring, &sb.as_brush, 3.2, None);
    sb.set(with_alpha(palette.accent, 0.95 * alpha));
    ctx.DrawRoundedRectangle(&ring, &sb.as_brush, 2.0, None);
}

pub(super) unsafe fn draw_pill(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    rect: D2D_RECT_F,
    radius: f32,
    fill: D2D1_COLOR_F,
    border: Option<D2D1_COLOR_F>,
) {
    let rounded = D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    };
    sb.set(fill);
    ctx.FillRoundedRectangle(&rounded, &sb.as_brush);
    if let Some(b) = border {
        sb.set(b);
        ctx.DrawRoundedRectangle(&rounded, &sb.as_brush, 1.0, None);
    }
}

pub(super) unsafe fn draw_text_plain(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    content: &str,
    format: &IDWriteTextFormat,
    rect: D2D_RECT_F,
    fg: D2D1_COLOR_F,
) {
    let wide: Vec<u16> = content.encode_utf16().collect();
    sb.set(fg);
    ctx.DrawText(
        &wide,
        format,
        &rect,
        &sb.as_brush,
        D2D1_DRAW_TEXT_OPTIONS_NONE,
        DWRITE_MEASURING_MODE_NATURAL,
    );
}

pub(super) unsafe fn draw_text_with_shadow(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    content: &str,
    format: &IDWriteTextFormat,
    rect: D2D_RECT_F,
    fg: D2D1_COLOR_F,
    shadow: D2D1_COLOR_F,
) {
    let wide: Vec<u16> = content.encode_utf16().collect();
    let shadow_rect = D2D_RECT_F {
        left: rect.left,
        top: rect.top + 1.0,
        right: rect.right,
        bottom: rect.bottom + 1.0,
    };
    sb.set(shadow);
    ctx.DrawText(
        &wide,
        format,
        &shadow_rect,
        &sb.as_brush,
        D2D1_DRAW_TEXT_OPTIONS_NONE,
        DWRITE_MEASURING_MODE_NATURAL,
    );
    sb.set(fg);
    ctx.DrawText(
        &wide,
        format,
        &rect,
        &sb.as_brush,
        D2D1_DRAW_TEXT_OPTIONS_NONE,
        DWRITE_MEASURING_MODE_NATURAL,
    );
}

pub(super) fn shift_rect(r: D2D_RECT_F, dx: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.left + dx,
        top: r.top,
        right: r.right + dx,
        bottom: r.bottom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::smooth_motion::transform_rect_around;

    fn apply_matrix(m: Matrix3x2, x: f32, y: f32) -> (f32, f32) {
        (
            x * m.M11 + y * m.M21 + m.M31,
            x * m.M12 + y * m.M22 + m.M32,
        )
    }

    #[test]
    fn popover_transform_matches_d3d_transform_rect_around_and_nested_icon_scale() {
        let card = RectF {
            x: 340.0,
            y: 110.0,
            w: 252.0,
            h: 400.0,
        };
        let row = RectF {
            x: 348.0,
            y: 162.0,
            w: 236.0,
            h: 36.0,
        };
        let pcx = card.x + card.w * 0.5;
        let pcy = card.y + card.h * 0.5;
        let pop_scale = 0.962;
        let slide_x = -5.25;

        let d2d = popover_transform(pcx, pcy, pop_scale, slide_x);
        let d3d = transform_rect_around(row, pcx, pcy, pop_scale, slide_x);

        let (x0, y0) = apply_matrix(d2d, row.x, row.y);
        let (x1, y1) = apply_matrix(d2d, row.x + row.w, row.y + row.h);
        assert!((x0 - d3d.x).abs() < 1e-4);
        assert!((y0 - d3d.y).abs() < 1e-4);
        assert!(((x1 - x0) - d3d.w).abs() < 1e-4);
        assert!(((y1 - y0) - d3d.h).abs() < 1e-4);

        // 嵌套图标缩放：mul_matrix3x2(icon_scale, base) 等价于先局部缩放再应用弹出层外层矩阵
        let (icx, icy) = (368.0, 180.0);
        let icon_m = scale_around(icx, icy, 1.04);
        let combined = mul_matrix3x2(icon_m, d2d);
        let (px, py) = (357.0, 169.0);
        let (mid_x, mid_y) = apply_matrix(icon_m, px, py);
        let (seq_x, seq_y) = apply_matrix(d2d, mid_x, mid_y);
        let (mul_x, mul_y) = apply_matrix(combined, px, py);
        assert!((mul_x - seq_x).abs() < 1e-4);
        assert!((mul_y - seq_y).abs() < 1e-4);
    }

    #[test]
    fn pill_metrics_match_cozy_and_compact_row_heights() {
        assert_eq!(list_row_pill_metrics(42.0), (2.5, 13.0, 8.0));
        assert_eq!(list_row_pill_metrics(39.0), (2.5, 13.0, 8.0));
        assert_eq!(list_row_pill_metrics(36.0), (2.0, 11.0, 6.0));
        assert_eq!(popover_row_pill_metrics(36.0), (2.0, 10.0));
        assert_eq!(popover_row_pill_metrics(33.0), (2.0, 10.0));
        assert_eq!(popover_row_pill_metrics(30.0), (1.5, 9.0));
    }
}
