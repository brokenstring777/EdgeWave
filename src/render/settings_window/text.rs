//! 设置面板按需创建的 DirectWrite 文字格式缓存（随设置窗销毁全部释放）。

use crate::core::i18n::UiLang;
use crate::core::settings_ui::SETTINGS_TYPOGRAPHY;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};

pub(super) struct SettingsTextCache {
    _factory: IDWriteFactory,
    pub(super) page_title: IDWriteTextFormat,
    pub(super) section_title: IDWriteTextFormat,
    pub(super) control_title: IDWriteTextFormat,
    pub(super) control_desc: IDWriteTextFormat,
    pub(super) nav_item: IDWriteTextFormat,
    pub(super) nav_item_active: IDWriteTextFormat,
    pub(super) button: IDWriteTextFormat,
    pub(super) badge: IDWriteTextFormat,
    pub(super) footer_status: IDWriteTextFormat,
    pub(super) list_title: IDWriteTextFormat,
    pub(super) list_subtitle: IDWriteTextFormat,
}

impl SettingsTextCache {
    pub(super) fn new(lang: UiLang) -> Result<Self, String> {
        // SAFETY: 共享 DirectWrite 工厂与只读格式对象仅在 UI 线程创建并由结构体独占持有。
        let factory: IDWriteFactory = unsafe {
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("设置面板 DWriteCreateFactory 失败: {e}"))?
        };
        let locale = HSTRING::from(lang.dwrite_locale());
        let lp = PCWSTR(locale.as_ptr());
        let ty = SETTINGS_TYPOGRAPHY;

        Ok(Self {
            page_title: make_fmt(
                &factory,
                lp,
                ty.page_title_dip,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                false,
            )?,
            section_title: make_fmt(
                &factory,
                lp,
                ty.section_title_dip,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            control_title: make_fmt(
                &factory,
                lp,
                ty.control_title_dip,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                true,
            )?,
            control_desc: make_fmt(
                &factory,
                lp,
                ty.control_desc_dip,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                true,
            )?,
            nav_item: make_fmt(
                &factory,
                lp,
                ty.nav_item_dip,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            nav_item_active: make_fmt(
                &factory,
                lp,
                ty.nav_item_dip,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            button: make_fmt(
                &factory,
                lp,
                ty.button_dip,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            badge: make_fmt(
                &factory,
                lp,
                ty.badge_dip,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            footer_status: make_fmt(
                &factory,
                lp,
                ty.footer_status_dip,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            list_title: make_fmt(
                &factory,
                lp,
                ty.control_title_dip,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            list_subtitle: make_fmt(
                &factory,
                lp,
                ty.control_desc_dip,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            _factory: factory,
        })
    }
}

fn make_fmt(
    factory: &IDWriteFactory,
    locale: PCWSTR,
    size_dip: f32,
    weight: DWRITE_FONT_WEIGHT,
    text_align: DWRITE_TEXT_ALIGNMENT,
    para_align: DWRITE_PARAGRAPH_ALIGNMENT,
    wrap: bool,
) -> Result<IDWriteTextFormat, String> {
    // SAFETY: factory 与 locale 字符串在调用期间存活；配置字符级省略号截断。
    unsafe {
        let fmt = factory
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
            .map_err(|e| format!("设置面板 CreateTextFormat 失败: {e}"))?;
        let wrapping = if wrap {
            DWRITE_WORD_WRAPPING_WRAP
        } else {
            DWRITE_WORD_WRAPPING_NO_WRAP
        };
        fmt.SetWordWrapping(wrapping)
            .map_err(|e| format!("设置面板 SetWordWrapping 失败: {e}"))?;
        fmt.SetTextAlignment(text_align)
            .map_err(|e| format!("设置面板 SetTextAlignment 失败: {e}"))?;
        fmt.SetParagraphAlignment(para_align)
            .map_err(|e| format!("设置面板 SetParagraphAlignment 失败: {e}"))?;

        let trimming = DWRITE_TRIMMING {
            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
            delimiter: 0,
            delimiterCount: 0,
        };
        if let Ok(ellipsis) = factory.CreateEllipsisTrimmingSign(&fmt) {
            let _ = fmt.SetTrimming(&trimming, Some(&ellipsis));
        } else {
            let _ = fmt.SetTrimming(&trimming, None);
        }
        Ok(fmt)
    }
}
