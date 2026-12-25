//! 弹出层原地即时快筛绘制（顶栏 24×24 放大镜微钮 + 圆角 8 DIP 内嵌快筛胶囊）。

use super::editor_field_painter::draw_editor_field;
use super::helpers::{draw_focus_ring, draw_pill, draw_text_plain, to_d2d_rect, SharedBrush};
use super::surfaces::draw_liquid_glass_pill;
use crate::app::AppState;
use crate::core::i18n;
use crate::core::layout::HitTarget;
use crate::core::model::RectF;
use crate::core::qyin_glass::GlassDensity;
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::Win32::Graphics::Direct2D::Common::{D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{ID2D1DeviceContext, D2D1_ELLIPSE};

const POPOVER_FILTER_LEFT_PAD: f32 = 24.0;
const POPOVER_FILTER_RIGHT_PAD: f32 = 24.0;

/// 返回弹出层内嵌快筛条的文本编辑区 `(left_dip, width_dip)`，绘制、点击落光标与 IME 锚点共用同一口径。
pub(crate) fn popover_filter_input_bounds(bar_x: f32, bar_w: f32) -> (f32, f32) {
    let left = bar_x + POPOVER_FILTER_LEFT_PAD;
    let width = (bar_w - POPOVER_FILTER_LEFT_PAD - POPOVER_FILTER_RIGHT_PAD).max(1.0);
    (left, width)
}

/// 绘制弹出层顶栏 `24×24` 放大镜微钮：未开启低存在感，开启态带主题色微底与强调色图标。
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_popover_filter_button(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    filter_btn: RectF,
    palette: Palette,
    panel_alpha: f32,
    use_d3d_glass: bool,
) {
    let btn_rect = to_d2d_rect(filter_btn);
    let active = app.is_popover_filter_active();
    let kb_focused = app.keyboard_focus == Some(HitTarget::PopoverFilterButton);
    let hovered = kb_focused || app.hover == HitTarget::PopoverFilterButton;

    if active {
        if !use_d3d_glass && app.glass_style.density != GlassDensity::Minimal && hovered {
            draw_liquid_glass_pill(ctx, sb, btn_rect, 8.0, palette, panel_alpha, app.cursor_dip);
        }
        draw_pill(
            ctx,
            sb,
            btn_rect,
            8.0,
            with_alpha(palette.accent, panel_alpha * if hovered { 0.30 } else { 0.20 }),
            Some(with_alpha(
                palette.accent,
                panel_alpha * if hovered { 0.78 } else { 0.56 },
            )),
        );
    } else {
        match app.glass_style.density {
            GlassDensity::Minimal => {
                let fill = if hovered {
                    palette.pill_fill_hover
                } else {
                    palette.pill_fill
                };
                draw_pill(
                    ctx,
                    sb,
                    btn_rect,
                    8.0,
                    with_alpha(fill, panel_alpha * if hovered { 0.88 } else { 0.28 }),
                    Some(with_alpha(
                        palette.pill_border,
                        panel_alpha * if hovered { 0.55 } else { 0.20 },
                    )),
                );
            }
            GlassDensity::Balanced => {
                if !hovered {
                    draw_pill(
                        ctx,
                        sb,
                        btn_rect,
                        8.0,
                        with_alpha(palette.pill_fill, panel_alpha * 0.24),
                        Some(with_alpha(palette.pill_border, panel_alpha * 0.18)),
                    );
                } else if !use_d3d_glass {
                    draw_liquid_glass_pill(
                        ctx,
                        sb,
                        btn_rect,
                        8.0,
                        palette,
                        panel_alpha,
                        app.cursor_dip,
                    );
                } else {
                    draw_pill(
                        ctx,
                        sb,
                        btn_rect,
                        8.0,
                        with_alpha(palette.pill_fill_hover, panel_alpha * 0.14),
                        Some(with_alpha(palette.pill_border, panel_alpha * 0.48)),
                    );
                }
            }
            GlassDensity::Crystal => {
                if !use_d3d_glass {
                    if hovered {
                        draw_liquid_glass_pill(
                            ctx,
                            sb,
                            btn_rect,
                            8.0,
                            palette,
                            panel_alpha,
                            app.cursor_dip,
                        );
                    } else {
                        draw_pill(
                            ctx,
                            sb,
                            btn_rect,
                            8.0,
                            with_alpha(palette.pill_fill, panel_alpha * 0.38),
                            Some(with_alpha(palette.pill_border, panel_alpha * 0.26)),
                        );
                    }
                } else if hovered {
                    draw_pill(
                        ctx,
                        sb,
                        btn_rect,
                        8.0,
                        with_alpha(palette.pill_fill_hover, panel_alpha * 0.14),
                        Some(with_alpha(palette.pill_border, panel_alpha * 0.48)),
                    );
                }
            }
        }
    }

    if kb_focused {
        draw_focus_ring(ctx, sb, btn_rect, 8.0, palette, panel_alpha);
    }

    let cx = (btn_rect.left + btn_rect.right) * 0.5;
    let cy = (btn_rect.top + btn_rect.bottom) * 0.5;
    let icon_color = if active || hovered {
        with_alpha(palette.accent, panel_alpha * 0.96)
    } else {
        with_alpha(palette.text_primary, panel_alpha * 0.72)
    };
    sb.set(icon_color);
    ctx.DrawEllipse(
        &D2D1_ELLIPSE {
            point: D2D_POINT_2F {
                x: cx - 1.1,
                y: cy - 1.1,
            },
            radiusX: 3.8,
            radiusY: 3.8,
        },
        &sb.as_brush,
        1.4,
        None,
    );
    ctx.DrawLine(
        D2D_POINT_2F {
            x: cx + 1.7,
            y: cy + 1.7,
        },
        D2D_POINT_2F {
            x: cx + 4.4,
            y: cy + 4.4,
        },
        &sb.as_brush,
        1.5,
        None,
    );
}

/// 绘制弹出层圆角 8 DIP 内嵌快筛胶囊（复用单行编辑器渲染 + 右侧 `×` 清除/关闭按钮）。
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_popover_filter_bar(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    filter_bar: RectF,
    filter_clear: Option<RectF>,
    palette: Palette,
    text: &TextCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) {
    let t = i18n::texts(app.ui_lang);
    let bar_rect = to_d2d_rect(filter_bar);

    let (fill_alpha, border_alpha) = if use_d3d_glass {
        (0.24, 0.52)
    } else if app.glass_style.density == GlassDensity::Minimal {
        (0.86, 0.52)
    } else {
        (0.68, 0.55)
    };
    draw_pill(
        ctx,
        sb,
        bar_rect,
        8.0,
        with_alpha(palette.pill_fill, panel_alpha * fill_alpha),
        Some(with_alpha(palette.accent, panel_alpha * border_alpha)),
    );

    // 左侧小放大镜图标
    let icon_cx = bar_rect.left + 13.0;
    let cy = (bar_rect.top + bar_rect.bottom) * 0.5;
    sb.set(with_alpha(palette.accent, panel_alpha * 0.92));
    ctx.DrawEllipse(
        &D2D1_ELLIPSE {
            point: D2D_POINT_2F {
                x: icon_cx - 1.0,
                y: cy - 1.0,
            },
            radiusX: 3.4,
            radiusY: 3.4,
        },
        &sb.as_brush,
        1.3,
        None,
    );
    ctx.DrawLine(
        D2D_POINT_2F {
            x: icon_cx + 1.5,
            y: cy + 1.5,
        },
        D2D_POINT_2F {
            x: icon_cx + 4.0,
            y: cy + 4.0,
        },
        &sb.as_brush,
        1.4,
        None,
    );

    // 中间单行输入区（复用文本、全选底色、IME 预编辑下划线与光标渲染）
    let (in_left, in_w) = popover_filter_input_bounds(filter_bar.x, filter_bar.w);
    let input_rect = D2D_RECT_F {
        left: in_left,
        top: bar_rect.top,
        right: in_left + in_w,
        bottom: bar_rect.bottom,
    };
    draw_editor_field(
        ctx,
        sb,
        &app.popover_filter_editor,
        t.popover_filter_placeholder,
        input_rect,
        palette,
        text,
        panel_alpha,
    );

    // 右侧 `×` 清除/关闭按钮
    if let Some(clear) = filter_clear {
        let clear_rect = to_d2d_rect(clear);
        let clear_hovered = app.hover == HitTarget::PopoverFilterClear;
        if clear_hovered {
            let hover_pill = D2D_RECT_F {
                left: clear_rect.left + 2.0,
                top: clear_rect.top + 3.0,
                right: clear_rect.right - 2.0,
                bottom: clear_rect.bottom - 3.0,
            };
            draw_pill(
                ctx,
                sb,
                hover_pill,
                6.0,
                with_alpha(palette.pill_fill_hover, panel_alpha * 0.72),
                Some(with_alpha(palette.pill_border, panel_alpha * 0.45)),
            );
        }
        let glyph_color = if clear_hovered {
            palette.accent
        } else {
            palette.text_secondary
        };
        draw_text_plain(
            ctx,
            sb,
            "×",
            &text.badge,
            clear_rect,
            with_alpha(glyph_color, panel_alpha),
        );
    }
}
