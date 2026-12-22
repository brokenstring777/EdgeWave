use crate::core::i18n::UiLang;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_LIGHT, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};

pub struct TextCache {
    _factory: IDWriteFactory,
    pub rail_letter: IDWriteTextFormat,
    pub card_title: IDWriteTextFormat,
    pub group_header: IDWriteTextFormat,
    pub row_name: IDWriteTextFormat,
    pub menu_item: IDWriteTextFormat,
    pub badge: IDWriteTextFormat,
    pub subtitle: IDWriteTextFormat,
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
                _factory: factory,
                rail_letter,
                card_title,
                group_header,
                row_name,
                menu_item,
                badge,
                subtitle,
                ambient_clock,
                ambient_date,
            })
        }
    }
}

unsafe fn create_format(
    factory: &IDWriteFactory,
    locale: PCWSTR,
    size_dip: f32,
    weight: DWRITE_FONT_WEIGHT,
    text_align: DWRITE_TEXT_ALIGNMENT,
    para_align: DWRITE_PARAGRAPH_ALIGNMENT,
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
        .SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)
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
    let _ = format.SetTrimming(&trimming, None);
    Ok(format)
}
