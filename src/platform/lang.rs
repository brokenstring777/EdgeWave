use crate::core::i18n::UiLang;
use windows::core::PCWSTR;
use windows::Win32::Globalization::{GetLocaleInfoEx, GetUserDefaultUILanguage, LOCALE_SSHORTTIME};

pub fn detect_system_ui_lang() -> UiLang {
    // SAFETY: GetUserDefaultUILanguage 是只读查询，返回当前用户的 Windows 界面语言 LANGID。
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    UiLang::from_win32_lang_id(lang_id)
}

/// 只读查询用户当前区域设置中的短时间格式：含 `h` 且不含 `H` 判为 12 小时制；
/// 查询失败或无格式串时兜底 24 小时制。
pub fn detect_system_uses_12_hour_time() -> bool {
    let mut buf = [0u16; 64];
    // SAFETY: GetLocaleInfoEx 只读查询 LOCALE_SSHORTTIME 到一个栈上定长宽字符缓冲。
    let len = unsafe {
        GetLocaleInfoEx(
            PCWSTR::null(),
            LOCALE_SSHORTTIME,
            Some(&mut buf),
        )
    };
    if len <= 1 {
        return false;
    }
    let count = (len as usize - 1).min(buf.len());
    let format = String::from_utf16_lossy(&buf[..count]);
    format.contains('h') && !format.contains('H')
}
