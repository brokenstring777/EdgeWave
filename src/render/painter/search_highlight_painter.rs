//! 搜索命中分段着色（DirectWrite `IDWriteTextLayout`）与极简顺位微标绘制。

use super::helpers::{draw_text_with_shadow, SharedBrush};
use crate::core::search_highlight::Utf16HighlightRange;
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::core::{IUnknown, Interface};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1SolidColorBrush, D2D1_DRAW_TEXT_OPTIONS_CLIP,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_RANGE,
};

const SLOT_DIGITS: [&str; 9] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];

/// 独立的搜索高亮强调色画刷（严禁复用 `SharedBrush`，避免前景切色覆盖 `SetDrawingEffect`）。
pub(super) struct HighlightBrush {
    solid: ID2D1SolidColorBrush,
    as_unk: IUnknown,
}

impl HighlightBrush {
    /// 在列表绘制循环外按需创建一次；失败时返回 `None` 触发优雅回退。
    pub(super) unsafe fn new(ctx: &ID2D1DeviceContext) -> Option<Self> {
        let init = D2D1_COLOR_F {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        let solid = ctx.CreateSolidColorBrush(&init, None).ok()?;
        let as_unk: IUnknown = solid.cast().ok()?;
        Some(Self { solid, as_unk })
    }

    #[inline]
    unsafe fn set(&self, color: D2D1_COLOR_F) {
        self.solid.SetColor(&color);
    }
}

/// 绘制支持局部高亮的单行阴影文本：
/// - `ranges` 为空时零开销委托 `draw_text_with_shadow`；
/// - 非空时先设 `SEMI_BOLD` 绘制纯阴影，再绑定独立强调色画刷绘制前景，全程保持 Grayscale 抗锯齿。
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_text_with_highlights(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    highlight_brush: Option<&HighlightBrush>,
    content: &str,
    format: &IDWriteTextFormat,
    text: &TextCache,
    rect: D2D_RECT_F,
    ranges: &[Utf16HighlightRange],
    fg: D2D1_COLOR_F,
    accent: D2D1_COLOR_F,
    shadow: D2D1_COLOR_F,
) {
    if ranges.is_empty() {
        draw_text_with_shadow(ctx, sb, content, format, rect, fg, shadow);
        return;
    }

    let u16_total = content.encode_utf16().count() as u32;
    let safe_ranges: Vec<DWRITE_TEXT_RANGE> = ranges
        .iter()
        .filter_map(|r| {
            if r.start >= u16_total || r.len == 0 {
                return None;
            }
            let len = r.len.min(u16_total - r.start);
            (len > 0).then_some(DWRITE_TEXT_RANGE {
                startPosition: r.start,
                length: len,
            })
        })
        .collect();
    if safe_ranges.is_empty() {
        draw_text_with_shadow(ctx, sb, content, format, rect, fg, shadow);
        return;
    }

    let max_w = (rect.right - rect.left).max(1.0);
    let max_h = (rect.bottom - rect.top).max(1.0);
    let (Some(accent_brush), Some(layout)) = (
        highlight_brush,
        text.create_single_line_layout(content, format, max_w, max_h),
    ) else {
        draw_text_with_shadow(ctx, sb, content, format, rect, fg, shadow);
        return;
    };

    // 1) 先统一对高亮范围加 SemiBold 字重，保证阴影与前景字形几何完全重合
    for &range in &safe_ranges {
        let _ = layout.SetFontWeight(DWRITE_FONT_WEIGHT_SEMI_BOLD, range);
    }

    // 2) 绘制纯阴影层（此时尚未挂载 DrawingEffect，整行统一走 shadow 画刷）
    sb.set(shadow);
    ctx.DrawTextLayout(
        D2D_POINT_2F {
            x: rect.left,
            y: rect.top + 1.0,
        },
        &layout,
        &sb.as_brush,
        D2D1_DRAW_TEXT_OPTIONS_CLIP,
    );

    // 3) 绑定独立强调色画刷至高亮区间（不修改渲染目标文字抗锯齿模式）
    accent_brush.set(accent);
    for &range in &safe_ranges {
        let _ = layout.SetDrawingEffect(&accent_brush.as_unk, range);
    }

    // 4) 绘制前景层（默认走 fg，高亮区间自动采用 accent_brush）
    sb.set(fg);
    ctx.DrawTextLayout(
        D2D_POINT_2F {
            x: rect.left,
            y: rect.top,
        },
        &layout,
        &sb.as_brush,
        D2D1_DRAW_TEXT_OPTIONS_CLIP,
    );
}

/// 为搜索态前 9 项（`idx < 9`）绘制极简无背景盒数字微标 `"1".."9"`。
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_search_slot_badge(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    idx: usize,
    badge_rect: D2D_RECT_F,
    is_selected: bool,
    palette: Palette,
    text: &TextCache,
    alpha: f32,
) {
    let Some(&digit) = SLOT_DIGITS.get(idx) else {
        return;
    };
    let fg = if is_selected {
        with_alpha(palette.accent, alpha * 0.88)
    } else {
        with_alpha(palette.text_secondary, alpha * 0.55)
    };
    draw_text_with_shadow(
        ctx,
        sb,
        digit,
        &text.badge,
        badge_rect,
        fg,
        with_alpha(palette.text_shadow, alpha * 0.65),
    );
}

/// 计算文件夹行文字区与搜索顺位微标区（微标位于右侧箭头 `▸/◂` 左侧，同步收窄文字右边界）。
pub(super) fn folder_row_text_and_badge_rect(
    row_rect: D2D_RECT_F,
    text_rect: D2D_RECT_F,
    show_badge: bool,
) -> (D2D_RECT_F, Option<D2D_RECT_F>) {
    if !show_badge {
        return (text_rect, None);
    }
    let badge_rect = D2D_RECT_F {
        left: row_rect.right - 36.0,
        top: row_rect.top,
        right: row_rect.right - 22.0,
        bottom: row_rect.bottom,
    };
    let narrowed_text = D2D_RECT_F {
        right: (badge_rect.left - 2.0)
            .min(text_rect.right)
            .max(text_rect.left),
        ..text_rect
    };
    (narrowed_text, Some(badge_rect))
}

/// 计算应用行文字区与搜索顺位微标区：
/// - 分组快速勾选态绝不绘制微标，保持与勾选圆圈的原有避让；
/// - 有运行微点时微标左移避让，无运行微点时紧贴行右侧，并同步收窄文字右边界。
pub(super) fn app_row_text_and_badge_rect(
    row_rect: D2D_RECT_F,
    text_rect: D2D_RECT_F,
    is_group_picker: bool,
    show_running_dot: bool,
    show_badge: bool,
) -> (D2D_RECT_F, Option<D2D_RECT_F>) {
    if is_group_picker {
        let narrowed = D2D_RECT_F {
            right: (text_rect.right - 14.0).max(text_rect.left),
            ..text_rect
        };
        return (narrowed, None);
    }
    if show_badge {
        let badge_rect = if show_running_dot {
            D2D_RECT_F {
                left: row_rect.right - 30.0,
                top: row_rect.top,
                right: row_rect.right - 16.0,
                bottom: row_rect.bottom,
            }
        } else {
            D2D_RECT_F {
                left: row_rect.right - 22.0,
                top: row_rect.top,
                right: row_rect.right - 8.0,
                bottom: row_rect.bottom,
            }
        };
        let narrowed = D2D_RECT_F {
            right: (badge_rect.left - 2.0)
                .min(text_rect.right)
                .max(text_rect.left),
            ..text_rect
        };
        return (narrowed, Some(badge_rect));
    }
    if show_running_dot {
        let narrowed = D2D_RECT_F {
            right: (text_rect.right - 10.0).max(text_rect.left),
            ..text_rect
        };
        return (narrowed, None);
    }
    (text_rect, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_rects() -> (D2D_RECT_F, D2D_RECT_F) {
        let row = D2D_RECT_F {
            left: 58.0,
            top: 100.0,
            right: 314.0,
            bottom: 142.0,
        };
        let text = D2D_RECT_F {
            left: 104.0,
            top: 100.0,
            right: 296.0,
            bottom: 142.0,
        };
        (row, text)
    }

    #[test]
    fn folder_badge_clears_chevron_and_narrows_text_right() {
        let (row, text) = sample_rects();
        let (t, badge) = folder_row_text_and_badge_rect(row, text, true);
        let badge = badge.expect("badge rect");
        let chevron_left = row.right - 22.0;
        assert!(badge.right <= chevron_left);
        assert!(t.right < badge.left);
    }

    #[test]
    fn app_badge_clears_running_dot_and_hides_in_group_picker() {
        let (row, text) = sample_rects();

        let (t_dot, b_dot) = app_row_text_and_badge_rect(row, text, false, true, true);
        let b_dot = b_dot.expect("badge with dot");
        let dot_left = row.right - 11.5;
        assert!(b_dot.right < dot_left);
        assert!(t_dot.right < b_dot.left);

        let (t_plain, b_plain) = app_row_text_and_badge_rect(row, text, false, false, true);
        let b_plain = b_plain.expect("badge without dot");
        assert!(b_plain.right <= row.right - 8.0);
        assert!(t_plain.right < b_plain.left);

        let (t_picker, b_picker) = app_row_text_and_badge_rect(row, text, true, true, true);
        assert!(b_picker.is_none());
        assert_eq!(t_picker.right, text.right - 14.0);
    }
}
