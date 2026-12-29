use crate::core::i18n::UiLang;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::BOOL;
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_LIGHT, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_HIT_TEST_METRICS,
    DWRITE_PARAGRAPH_ALIGNMENT, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_METRICS, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};

pub struct TextCache {
    factory: IDWriteFactory,
    pub rail_letter: IDWriteTextFormat,
    pub rail_bubble: IDWriteTextFormat,
    pub card_title: IDWriteTextFormat,
    pub group_header: IDWriteTextFormat,
    pub row_name: IDWriteTextFormat,
    pub menu_item: IDWriteTextFormat,
    pub badge: IDWriteTextFormat,
    pub subtitle: IDWriteTextFormat,
    pub subtitle_wrap: IDWriteTextFormat,
    pub ambient_clock: IDWriteTextFormat,
    pub ambient_date: IDWriteTextFormat,
}

impl TextCache {
    pub fn new(lang: UiLang) -> Result<Self, String> {
        // SAFETY: DirectWrite 共享工厂与只读文本格式在主 UI 线程初始化并长期复用。
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory 失败: {e}"))?;
            let locale = HSTRING::from(lang.dwrite_locale());
            let locale_ptr = PCWSTR(locale.as_ptr());

            let rail_letter = create_format(
                &factory,
                locale_ptr,
                11.5,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let rail_bubble = create_format(
                &factory,
                locale_ptr,
                17.0,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let card_title = create_format(
                &factory,
                locale_ptr,
                16.0,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let group_header = create_format(
                &factory,
                locale_ptr,
                12.0,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let row_name = create_format(
                &factory,
                locale_ptr,
                13.5,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let menu_item = create_format(
                &factory,
                locale_ptr,
                12.8,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let badge = create_format(
                &factory,
                locale_ptr,
                11.0,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let subtitle = create_format(
                &factory,
                locale_ptr,
                11.5,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let subtitle_wrap = create_format_with_wrap(
                &factory,
                locale_ptr,
                11.5,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                DWRITE_WORD_WRAPPING_WRAP,
            )?;
            let ambient_clock = create_format(
                &factory,
                locale_ptr,
                50.0,
                DWRITE_FONT_WEIGHT_LIGHT,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let ambient_date = create_format(
                &factory,
                locale_ptr,
                14.0,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;

            Ok(Self {
                factory,
                rail_letter,
                rail_bubble,
                card_title,
                group_header,
                row_name,
                menu_item,
                badge,
                subtitle,
                subtitle_wrap,
                ambient_clock,
                ambient_date,
            })
        }
    }

    /// 为单行文本创建可设置局部字重/绘制效果的 `IDWriteTextLayout`；失败时返回 `None`。
    pub fn create_single_line_layout(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        max_w: f32,
        max_h: f32,
    ) -> Option<IDWriteTextLayout> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: `wide` 与 `format` 在调用期间有效；返回的 COM 布局对象在调用方 Drop 时释放。
        unsafe {
            self.factory
                .CreateTextLayout(&wide, format, max_w.max(1.0), max_h.max(1.0))
                .ok()
        }
    }

    /// 测量单行文本逻辑宽度（使用 `widthIncludingTrailingWhitespace`，确保尾部空格正常推进光标）。
    pub fn measure_text_width(&self, text: &str, format: &IDWriteTextFormat, max_h: f32) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: wide 与 format 在 DirectWrite 调用期间有效；CreateTextLayout 仅做只读布局测量。
        unsafe {
            let Ok(layout) = self
                .factory
                .CreateTextLayout(&wide, format, 10_000.0, max_h.max(1.0))
            else {
                return 0.0;
            };
            let mut metrics = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut metrics).is_ok() {
                metrics.widthIncludingTrailingWhitespace.max(0.0)
            } else {
                0.0
            }
        }
    }

    /// 将相对文本框左边缘的 X 偏移（DIP）命中映射为合法 UTF-8 字节索引。
    pub fn hit_test_byte_index(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        max_h: f32,
        rel_x_dip: f32,
    ) -> usize {
        if text.is_empty() || rel_x_dip <= 0.0 {
            return 0;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let h = max_h.max(1.0);
        // SAFETY: wide 与 format 在调用期间保持有效；命中结果经 utf16_offset_to_utf8_byte 边界对齐。
        unsafe {
            let Ok(layout) = self.factory.CreateTextLayout(&wide, format, 10_000.0, h) else {
                return text.len();
            };
            let mut is_trailing_hit = BOOL(0);
            let mut is_inside = BOOL(0);
            let mut hit_metrics = DWRITE_HIT_TEST_METRICS::default();
            if layout
                .HitTestPoint(
                    rel_x_dip,
                    h * 0.5,
                    &mut is_trailing_hit,
                    &mut is_inside,
                    &mut hit_metrics,
                )
                .is_err()
            {
                return text.len();
            }
            let u16_pos = hit_metrics.textPosition.saturating_add(if is_trailing_hit.as_bool() {
                hit_metrics.length
            } else {
                0
            });
            utf16_offset_to_utf8_byte(text, u16_pos)
        }
    }
}

/// 将 UTF-16 代码单元偏移安全映射为合法 UTF-8 字节索引（对齐 surrogate pair 与字符串边界）。
pub fn utf16_offset_to_utf8_byte(text: &str, u16_pos: u32) -> usize {
    let target = u16_pos as usize;
    let mut u16_acc = 0usize;
    for (byte_idx, ch) in text.char_indices() {
        if u16_acc >= target {
            return byte_idx;
        }
        let len16 = ch.len_utf16();
        if u16_acc + len16 > target {
            return byte_idx;
        }
        u16_acc += len16;
    }
    text.len()
}

unsafe fn create_format(
    factory: &IDWriteFactory,
    locale: PCWSTR,
    size_dip: f32,
    weight: DWRITE_FONT_WEIGHT,
    text_align: DWRITE_TEXT_ALIGNMENT,
    para_align: DWRITE_PARAGRAPH_ALIGNMENT,
) -> Result<IDWriteTextFormat, String> {
    create_format_with_wrap(
        factory,
        locale,
        size_dip,
        weight,
        text_align,
        para_align,
        DWRITE_WORD_WRAPPING_NO_WRAP,
    )
}

unsafe fn create_format_with_wrap(
    factory: &IDWriteFactory,
    locale: PCWSTR,
    size_dip: f32,
    weight: DWRITE_FONT_WEIGHT,
    text_align: DWRITE_TEXT_ALIGNMENT,
    para_align: DWRITE_PARAGRAPH_ALIGNMENT,
    wrapping: DWRITE_WORD_WRAPPING,
) -> Result<IDWriteTextFormat, String> {
    let format = factory
        .CreateTextFormat(
            w!("Segoe UI Variable Text"),
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size_dip,
            locale,
        )
        .or_else(|_| {
            factory.CreateTextFormat(
                w!("Microsoft YaHei UI"),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size_dip,
                locale,
            )
        })
        .map_err(|e| format!("CreateTextFormat 失败: {e}"))?;

    format
        .SetWordWrapping(wrapping)
        .map_err(|e| format!("SetWordWrapping 失败: {e}"))?;
    format
        .SetTextAlignment(text_align)
        .map_err(|e| format!("SetTextAlignment 失败: {e}"))?;
    format
        .SetParagraphAlignment(para_align)
        .map_err(|e| format!("SetParagraphAlignment 失败: {e}"))?;

    let trimming = DWRITE_TRIMMING {
        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
        delimiter: 0,
        delimiterCount: 0,
    };
    let ellipsis = factory.CreateEllipsisTrimmingSign(&format).ok();
    let _ = format.SetTrimming(&trimming, ellipsis.as_ref());
    Ok(format)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_offset_maps_ascii_cjk_and_surrogate_pairs_safely() {
        assert_eq!(utf16_offset_to_utf8_byte("", 0), 0);
        assert_eq!(utf16_offset_to_utf8_byte("", 5), 0);

        let ascii = "abc";
        assert_eq!(utf16_offset_to_utf8_byte(ascii, 0), 0);
        assert_eq!(utf16_offset_to_utf8_byte(ascii, 2), 2);
        assert_eq!(utf16_offset_to_utf8_byte(ascii, 9), 3);

        // "你" (u16=1, u8=3) + "🚀" (u16=2, u8=4) + "A" (u16=1, u8=1)
        let mixed = "你🚀A";
        assert_eq!(utf16_offset_to_utf8_byte(mixed, 0), 0);
        assert_eq!(utf16_offset_to_utf8_byte(mixed, 1), 3);
        // 落在 surrogate pair 中间时安全对齐到 emoji 起点
        assert_eq!(utf16_offset_to_utf8_byte(mixed, 2), 3);
        assert_eq!(utf16_offset_to_utf8_byte(mixed, 3), 7);
        assert_eq!(utf16_offset_to_utf8_byte(mixed, 4), 8);
        assert_eq!(utf16_offset_to_utf8_byte(mixed, 99), 8);
    }
}
