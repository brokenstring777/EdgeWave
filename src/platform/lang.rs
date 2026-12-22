use crate::core::i18n::UiLang;
use windows::Win32::Globalization::GetUserDefaultUILanguage;

pub fn detect_system_ui_lang() -> UiLang {
    // SAFETY: GetUserDefaultUILanguage 是只读查询，返回当前用户的 Windows 界面语言 LANGID。
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    UiLang::from_win32_lang_id(lang_id)
}
