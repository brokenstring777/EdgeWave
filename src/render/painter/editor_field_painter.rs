use super::helpers::{draw_pill, draw_text_with_shadow, SharedBrush};
use crate::core::text_edit::SingleLineEditor;
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use std::borrow::Cow;
use windows::Win32::Graphics::Direct2D::Common::{D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{ID2D1DeviceContext, D2D1_ANTIALIAS_MODE_ALIASED};

pub(crate) const TOP_BAR_INPUT_LEFT_PAD: f32 = 34.0;
pub(crate) const TOP_BAR_INPUT_RIGHT_PAD: f32 = 46.0;

/// 返回顶部胶囊输入框的 `(left_dip, width_dip)`，绘制与 IME 定位/命中测试共用同一坐标口径。
pub(crate) fn top_bar_input_bounds(bar_x: f32, bar_w: f32) -> (f32, f32) {
    let left = bar_x + TOP_BAR_INPUT_LEFT_PAD;
    let width = (bar_w - TOP_BAR_INPUT_LEFT_PAD - TOP_BAR_INPUT_RIGHT_PAD).max(1.0);
    (left, width)
}

/// 根据光标相对输入框左边缘的偏移计算水平滚动偏移，保证超长输入不溢出右侧按钮。
pub(crate) fn compute_editor_scroll_x(caret_x_rel: f32, field_w: f32) -> f32 {
    if caret_x_rel > field_w - 4.0 {
        (caret_x_rel - (field_w - 6.0)).max(0.0)
    } else {
        0.0
    }
}

/// 共用单行编辑区渲染助手：支持横向裁切滚动、全选底色、IME 预编辑下划线与静态强调色光标线。
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_editor_field(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    editor: &SingleLineEditor,
    placeholder: &str,
    input_rect: D2D_RECT_F,
    palette: Palette,
    text: &TextCache,
    panel_alpha: f32,
) {
    if editor.is_empty_visual() {
        draw_text_with_shadow(
            ctx,
            sb,
            placeholder,
            &text.subtitle,
            input_rect,
            with_alpha(palette.text_secondary, panel_alpha),
            with_alpha(palette.text_shadow, panel_alpha),
        );
        return;
    }

    let field_w = (input_rect.right - input_rect.left).max(1.0);
    let field_h = (input_rect.bottom - input_rect.top).max(1.0);
    let cy = (input_rect.top + input_rect.bottom) * 0.5;
    let (before, preedit, after) = editor.display_parts();
    let before_w = text.measure_text_width(before, &text.row_name, field_h);
    let preedit_w = text.measure_text_width(preedit, &text.row_name, field_h);
    let caret_x_rel = before_w + preedit_w;
    let scroll_x = compute_editor_scroll_x(caret_x_rel, field_w);

    ctx.PushAxisAlignedClip(&input_rect, D2D1_ANTIALIAS_MODE_ALIASED);

    if editor.is_select_all() {
        let after_w = text.measure_text_width(after, &text.row_name, field_h);
        let sel_w = before_w + preedit_w + after_w;
        let sel_rect = D2D_RECT_F {
            left: input_rect.left - scroll_x - 2.0,
            top: (cy - 11.0).max(input_rect.top + 4.0),
            right: input_rect.left - scroll_x + sel_w + 2.0,
            bottom: (cy + 11.0).min(input_rect.bottom - 4.0),
        };
        draw_pill(
            ctx,
            sb,
            sel_rect,
            4.0,
            with_alpha(palette.accent, 0.28 * panel_alpha),
            None,
        );
    }

    let display: Cow<'_, str> = if preedit.is_empty() {
        Cow::Borrowed(editor.text())
    } else {
        let mut combined = String::with_capacity(before.len() + preedit.len() + after.len());
        combined.push_str(before);
        combined.push_str(preedit);
        combined.push_str(after);
        Cow::Owned(combined)
    };
    let text_rect = D2D_RECT_F {
        left: input_rect.left - scroll_x,
        top: input_rect.top,
        right: input_rect.left - scroll_x + 10_000.0,
        bottom: input_rect.bottom,
    };
    draw_text_with_shadow(
        ctx,
        sb,
        &display,
        &text.row_name,
        text_rect,
        with_alpha(palette.text_primary, panel_alpha),
        with_alpha(palette.text_shadow, panel_alpha),
    );

    if !preedit.is_empty() {
        let ul_y = cy + 9.5;
        sb.set(with_alpha(palette.accent, panel_alpha));
        ctx.DrawLine(
            D2D_POINT_2F {
                x: input_rect.left + before_w - scroll_x,
                y: ul_y,
            },
            D2D_POINT_2F {
                x: input_rect.left + before_w + preedit_w - scroll_x,
                y: ul_y,
            },
            &sb.as_brush,
            1.2,
            None,
        );
    }

    if !editor.is_select_all() {
        let caret_x = input_rect.left + caret_x_rel - scroll_x;
        sb.set(with_alpha(palette.accent, panel_alpha));
        ctx.DrawLine(
            D2D_POINT_2F {
                x: caret_x,
                y: cy - 9.0,
            },
            D2D_POINT_2F {
                x: caret_x,
                y: cy + 9.0,
            },
            &sb.as_brush,
            1.5,
            None,
        );
    }

    ctx.PopAxisAlignedClip();
}
