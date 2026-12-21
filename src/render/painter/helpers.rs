use crate::core::model::RectF;
use crate::app::AppState;
use crate::render::palette::{with_alpha, Palette};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Brush, ID2D1DeviceContext, ID2D1SolidColorBrush, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_ROUNDED_RECT,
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

/// 键盘焦点可视化外环（对齐青音 `:focus-visible`，2px 主题色描边 + 2px 外偏）。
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
