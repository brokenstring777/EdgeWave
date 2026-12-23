use super::*;

#[test]
fn language_pref_parse_known_accepts_aliases_case_insensitively() {
    for raw in ["auto", "AUTO", " Auto "] {
        assert_eq!(LanguagePref::parse_known(raw), Some(LanguagePref::Auto));
    }
    for raw in ["zh", "ZH", "zh-cn", "zh_CN", "ZH-HANS"] {
        assert_eq!(LanguagePref::parse_known(raw), Some(LanguagePref::ZhCn));
    }
    for raw in ["en", "EN", "en-us", "en_US", "en-GB"] {
        assert_eq!(LanguagePref::parse_known(raw), Some(LanguagePref::EnUs));
    }
}

#[test]
fn language_pref_unknown_falls_back_to_auto() {
    for raw in ["", "fr", "zh-TW", "en-AU", "chinese", "en-US-x"] {
        assert_eq!(LanguagePref::parse_known(raw), None, "raw={raw:?}");
        assert_eq!(LanguagePref::parse(raw), LanguagePref::Auto, "raw={raw:?}");
    }
}

#[test]
fn language_pref_config_strings_and_resolution_roundtrip() {
    let cases = [
        (LanguagePref::Auto, "auto"),
        (LanguagePref::ZhCn, "zh-CN"),
        (LanguagePref::EnUs, "en-US"),
    ];
    for (pref, raw) in cases {
        assert_eq!(pref.as_config_str(), raw);
        assert_eq!(LanguagePref::parse(raw), pref);
    }
    assert_eq!(LanguagePref::Auto.resolve(UiLang::ZhCn), UiLang::ZhCn);
    assert_eq!(LanguagePref::Auto.resolve(UiLang::EnUs), UiLang::EnUs);
    assert_eq!(LanguagePref::ZhCn.resolve(UiLang::EnUs), UiLang::ZhCn);
    assert_eq!(LanguagePref::EnUs.resolve(UiLang::ZhCn), UiLang::EnUs);
}

#[test]
fn win32_lang_id_maps_by_primary_language() {
    assert_eq!(UiLang::from_win32_lang_id(0x0804), UiLang::ZhCn);
    assert_eq!(UiLang::from_win32_lang_id(0x0404), UiLang::ZhCn);
    assert_eq!(UiLang::from_win32_lang_id(0x0C04), UiLang::ZhCn);
    assert_eq!(UiLang::from_win32_lang_id(0x0409), UiLang::EnUs);
    assert_eq!(UiLang::from_win32_lang_id(0x0411), UiLang::EnUs);
}

#[test]
fn dwrite_locale_matches_ui_language() {
    assert_eq!(UiLang::ZhCn.dwrite_locale(), "zh-cn");
    assert_eq!(UiLang::EnUs.dwrite_locale(), "en-us");
}

#[test]
fn ambient_date_formats_in_chinese_and_english() {
    assert_eq!(format_ambient_date(12, 22, 0, UiLang::ZhCn), "12月22日  星期日");
    assert_eq!(format_ambient_date(12, 22, 0, UiLang::EnUs), "Dec 22  Sun");
    assert_eq!(format_ambient_date(1, 5, 2, UiLang::ZhCn), "1月5日  星期二");
    assert_eq!(format_ambient_date(1, 5, 2, UiLang::EnUs), "Jan 5  Tue");
    assert_eq!(format_ambient_date(7, 9, 6, UiLang::EnUs), "Jul 9  Sat");
}

#[test]
fn all_static_texts_are_non_empty_in_both_languages() {
    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let table = texts(lang);
        let all = table.all();
        assert!(!all.is_empty());
        for (idx, text) in all.iter().enumerate() {
            assert!(!text.trim().is_empty(), "lang={lang:?} index={idx}");
        }
    }
}

#[test]
fn formatted_status_texts_follow_language() {
    assert_eq!(UiLang::ZhCn.search_count(12), "12 项");
    assert_eq!(UiLang::EnUs.search_count(12), "12");
    assert_eq!(UiLang::ZhCn.hotkey_active("Alt+Z"), "已生效: Alt+Z");
    assert_eq!(UiLang::EnUs.hotkey_active("Alt+Z"), "Active: Alt+Z");
    assert_eq!(UiLang::ZhCn.hotkey_in_use("Alt+Z"), "Alt+Z 已被占用，请换组合键");
    assert_eq!(UiLang::EnUs.hotkey_in_use("Alt+Z"), "Alt+Z is in use");
    assert!(UiLang::ZhCn.tray_toggle_hotkey("Alt+Z", true).contains("冲突"));
    assert!(UiLang::EnUs
        .hotkey_register_failed("Alt+Z")
        .contains("Change Search Hotkey..."));
    assert!(UiLang::EnUs.autostart_failed(false, "denied").contains("disable"));
    assert!(UiLang::EnUs.tray_remove_custom_item("Tool", true).contains("missing"));
}

#[test]
fn quiet_list_formatted_texts_follow_language() {
    assert_eq!(UiLang::ZhCn.tray_quiet_list_root(0), "全屏与免打扰");
    assert_eq!(UiLang::EnUs.tray_quiet_list_root(0), "Fullscreen & Quiet");
    assert_eq!(UiLang::ZhCn.tray_quiet_list_root(3), "全屏与免打扰 (3)");
    assert_eq!(UiLang::EnUs.tray_quiet_list_root(3), "Fullscreen & Quiet (3)");
    assert_eq!(UiLang::ZhCn.tray_quiet_add_fg("Code.exe"), "静默当前应用: Code.exe");
    assert_eq!(UiLang::EnUs.tray_quiet_add_fg("Code.exe"), "Silence Current: Code.exe");
    assert_eq!(
        UiLang::ZhCn.tray_quiet_remove_fg("Code.exe"),
        "已静默: Code.exe（点击移除）"
    );
    assert_eq!(
        UiLang::EnUs.tray_quiet_remove_fg("Code.exe"),
        "Silenced: Code.exe (Click to remove)"
    );
    assert_eq!(UiLang::ZhCn.tray_quiet_remove_item("vlc.exe"), "移除: vlc.exe");
    assert_eq!(UiLang::EnUs.tray_quiet_remove_item("vlc.exe"), "Remove: vlc.exe");
    assert_eq!(UiLang::ZhCn.tray_quiet_clear_all(2), "清空名单 (2)");
    assert_eq!(UiLang::EnUs.tray_quiet_clear_all(2), "Clear List (2)");
}
