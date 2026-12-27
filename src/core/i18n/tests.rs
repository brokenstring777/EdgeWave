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
    assert!(UiLang::ZhCn
        .hotkey_register_failed("Alt+Z")
        .contains("搜索快捷键 > 更换快捷键..."));
    assert!(UiLang::EnUs
        .hotkey_register_failed("Alt+Z")
        .contains("Search Shortcut > Change Shortcut..."));
    assert!(UiLang::ZhCn.autostart_failed(true, "denied").contains("开机自动启动"));
    assert!(UiLang::EnUs.autostart_failed(false, "denied").contains("disable"));
    assert_eq!(UiLang::EnUs.tray_remove_custom_root(1), "Remove Custom Shortcut (1)");
    assert_eq!(UiLang::EnUs.tray_remove_custom_root(3), "Remove Custom Shortcuts (3)");
    assert!(UiLang::ZhCn.tray_remove_custom_item("Tool", true).contains("找不到文件"));
    assert!(UiLang::EnUs.tray_remove_custom_item("Tool", true).contains("not found"));
    assert_eq!(UiLang::EnUs.toast_group_updated(1), "Updated group (1 item)");
    assert_eq!(UiLang::EnUs.toast_group_updated(3), "Updated group (3 items)");
}

#[test]
fn quiet_list_formatted_texts_follow_language() {
    assert_eq!(UiLang::ZhCn.tray_quiet_list_root(0), "全屏与免打扰");
    assert_eq!(UiLang::EnUs.tray_quiet_list_root(0), "Fullscreen & Quiet");
    assert_eq!(UiLang::ZhCn.tray_quiet_list_root(3), "全屏与免打扰 (3)");
    assert_eq!(UiLang::EnUs.tray_quiet_list_root(3), "Fullscreen & Quiet (3)");
    assert_eq!(UiLang::ZhCn.tray_quiet_add_fg("Code.exe"), "暂不触发: Code.exe");
    assert_eq!(UiLang::EnUs.tray_quiet_add_fg("Code.exe"), "Pause for: Code.exe");
    assert_eq!(
        UiLang::ZhCn.tray_quiet_remove_fg("Code.exe"),
        "已暂停触发: Code.exe（点此恢复）"
    );
    assert_eq!(
        UiLang::EnUs.tray_quiet_remove_fg("Code.exe"),
        "Paused for: Code.exe (Resume)"
    );
    assert_eq!(UiLang::ZhCn.tray_quiet_remove_item("vlc.exe"), "恢复触发: vlc.exe");
    assert_eq!(UiLang::EnUs.tray_quiet_remove_item("vlc.exe"), "Resume: vlc.exe");
    assert_eq!(UiLang::ZhCn.tray_quiet_clear_all(2), "清空暂停名单 (2)");
    assert_eq!(UiLang::EnUs.tray_quiet_clear_all(2), "Clear List (2)");
}

#[test]
fn temp_pause_label_follows_language_and_remaining_minutes() {
    assert_eq!(UiLang::ZhCn.tray_temp_pause(None), "暂停 30 分钟");
    assert_eq!(
        UiLang::ZhCn.tray_temp_pause(Some(24)),
        "取消 30 分钟暂停（剩余 24 分钟）"
    );
    assert_eq!(
        UiLang::ZhCn.tray_temp_pause(Some(1)),
        "取消 30 分钟暂停（剩余 1 分钟）"
    );
    assert_eq!(UiLang::EnUs.tray_temp_pause(None), "Pause for 30 Minutes");
    assert_eq!(
        UiLang::EnUs.tray_temp_pause(Some(24)),
        "Resume from 30-min Pause (24m left)"
    );
    assert_eq!(
        UiLang::EnUs.tray_temp_pause(Some(1)),
        "Resume from 30-min Pause (1m left)"
    );
    // 静态文案与格式化文案同源：中文静态项与无倒计时主文案一致。
    assert_eq!(texts(UiLang::ZhCn).tray_temp_pause, "暂停 30 分钟");
    assert_eq!(texts(UiLang::EnUs).tray_temp_pause, "Pause for 30 Minutes");
}

fn contains_cjk_or_fullwidth(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            '\u{3000}'..='\u{303F}'
                | '\u{3400}'..='\u{4DBF}'
                | '\u{4E00}'..='\u{9FFF}'
                | '\u{F900}'..='\u{FAFF}'
                | '\u{FF00}'..='\u{FFEF}'
        )
    })
}

#[test]
fn english_texts_and_formatters_have_no_non_whitelist_cjk() {
    let en = texts(UiLang::EnUs);
    let whitelist = [en.tray_language_submenu, en.tray_language_zh];
    assert_eq!(en.tray_language_submenu, "Language (语言)");
    assert_eq!(en.tray_language_zh, "简体中文");

    for (idx, text) in en.all().iter().enumerate() {
        if whitelist.contains(text) {
            continue;
        }
        assert!(
            !contains_cjk_or_fullwidth(text),
            "unexpected CJK/fullwidth in EnUs static text index={idx}: {text:?}"
        );
    }

    let formatted = [
        UiLang::EnUs.search_count(42),
        UiLang::EnUs.tray_toggle_hotkey("Alt+Z", false),
        UiLang::EnUs.tray_toggle_hotkey("Ctrl+Shift+Z", true),
        UiLang::EnUs.hotkey_active("Alt+Z"),
        UiLang::EnUs.hotkey_in_use("Alt+Z"),
        UiLang::EnUs.hotkey_register_failed("Alt+Z"),
        UiLang::EnUs.autostart_failed(true, "denied"),
        UiLang::EnUs.autostart_failed(false, "denied"),
        UiLang::EnUs.tray_remove_custom_root(1),
        UiLang::EnUs.tray_remove_custom_root(3),
        UiLang::EnUs.tray_remove_custom_item("Tool", false),
        UiLang::EnUs.tray_remove_custom_item("Tool", true),
        UiLang::EnUs.tray_restore_hidden_root(4),
        UiLang::EnUs.tray_restore_item("App"),
        UiLang::EnUs.tray_restore_all(4),
        UiLang::EnUs.tray_quiet_list_root(0),
        UiLang::EnUs.tray_quiet_list_root(3),
        UiLang::EnUs.tray_quiet_add_fg("vlc.exe"),
        UiLang::EnUs.tray_quiet_remove_fg("vlc.exe"),
        UiLang::EnUs.tray_quiet_remove_item("vlc.exe"),
        UiLang::EnUs.tray_quiet_clear_all(3),
        UiLang::EnUs.tray_temp_pause(None),
        UiLang::EnUs.tray_temp_pause(Some(1)),
        UiLang::EnUs.tray_temp_pause(Some(24)),
        UiLang::EnUs.menu_add_to_group("Work"),
        UiLang::EnUs.menu_remove_from_group("Work"),
        UiLang::EnUs.toast_group_updated(1),
        UiLang::EnUs.toast_group_updated(3),
        UiLang::EnUs.group_picker_placeholder("Work", 3),
        format_ambient_date(12, 23, 3, UiLang::EnUs),
    ];
    for text in formatted {
        assert!(!text.trim().is_empty(), "empty formatted EnUs string");
        assert!(
            !contains_cjk_or_fullwidth(&text),
            "unexpected CJK/fullwidth in EnUs formatted text: {text:?}"
        );
    }
}

#[test]
fn search_alias_and_quick_action_texts_follow_language() {
    let zh = texts(UiLang::ZhCn);
    let en = texts(UiLang::EnUs);
    assert_eq!(zh.menu_edit_search_aliases, "设置搜索别名...");
    assert_eq!(en.menu_edit_search_aliases, "Edit Search Aliases...");
    assert_eq!(zh.toast_aliases_updated, "已更新搜索别名");
    assert_eq!(en.toast_aliases_updated, "Search aliases updated");
    assert_eq!(zh.toast_aliases_cleared, "已清除搜索别名");
    assert_eq!(en.toast_aliases_cleared, "Search aliases cleared");
    assert!(!zh.alias_editor_placeholder.trim().is_empty());
    assert!(!en.alias_editor_placeholder.trim().is_empty());
    assert!(!contains_cjk_or_fullwidth(en.menu_edit_search_aliases));
    assert!(!contains_cjk_or_fullwidth(en.alias_editor_placeholder));
    assert!(!contains_cjk_or_fullwidth(en.toast_aliases_updated));
    assert!(!contains_cjk_or_fullwidth(en.toast_aliases_cleared));
}
#[test]
fn icon_repair_ambient_clock_and_tray_submenu_texts_are_bilingual() {
    let zh = texts(UiLang::ZhCn);
    let en = texts(UiLang::EnUs);
    assert_eq!(zh.menu_choose_custom_icon, "自选图标...");
    assert_eq!(en.menu_choose_custom_icon, "Choose Custom Icon...");
    assert_eq!(zh.menu_restore_default_icon, "恢复默认图标");
    assert_eq!(en.menu_restore_default_icon, "Restore Default Icon");
    assert_eq!(zh.menu_reextract_icon, "重新提取图标");
    assert_eq!(en.menu_reextract_icon, "Re-extract Icon");
    assert_eq!(zh.toast_custom_icon_updated, "已更新自选图标");
    assert_eq!(en.toast_custom_icon_updated, "Custom icon updated");
    assert_eq!(zh.toast_custom_icon_restored, "已恢复默认图标");
    assert_eq!(en.toast_custom_icon_restored, "Default icon restored");
    assert_eq!(zh.toast_icon_reextracted, "已重新提取图标");
    assert_eq!(en.toast_icon_reextracted, "Icon re-extracted");
    assert_eq!(zh.tray_ambient_submenu, "壁纸欣赏模式");
    assert_eq!(en.tray_ambient_submenu, "Desktop Ambient Mode");
    assert_eq!(zh.tray_ambient_clock_only, "纯时钟档（仅时钟与日期）");
    assert_eq!(en.tray_ambient_clock_only, "Clock Only (Time & Date)");
    assert_eq!(zh.tray_ambient_clock_format_auto, "跟随系统");
    assert_eq!(en.tray_ambient_clock_format_auto, "Follow System");
    assert_eq!(zh.tray_ambient_clock_format_24h, "24 小时制");
    assert_eq!(en.tray_ambient_clock_format_24h, "24-Hour Clock");
    assert_eq!(zh.tray_ambient_clock_format_12h, "12 小时制");
    assert_eq!(en.tray_ambient_clock_format_12h, "12-Hour Clock");
    for text in [
        en.menu_choose_custom_icon,
        en.menu_restore_default_icon,
        en.menu_reextract_icon,
        en.toast_custom_icon_updated,
        en.toast_custom_icon_restored,
        en.toast_icon_reextracted,
        en.picker_custom_icon_title,
        en.picker_custom_icon_filter,
        en.tray_ambient_submenu,
        en.tray_ambient_clock_only,
        en.tray_ambient_clock_format_auto,
        en.tray_ambient_clock_format_24h,
        en.tray_ambient_clock_format_12h,
    ] {
        assert!(!text.trim().is_empty());
        assert!(!contains_cjk_or_fullwidth(text), "unexpected CJK/fullwidth in EnUs: {text:?}");
    }
}
#[test]
fn energy_saver_tray_and_toast_texts_are_bilingual() {
    let zh = texts(UiLang::ZhCn);
    let en = texts(UiLang::EnUs);
    assert_eq!(zh.tray_auto_power_saver, "电池与节能自动省电");
    assert_eq!(en.tray_auto_power_saver, "Auto Power Saver on Battery");
    assert_eq!(zh.toast_energy_saver, "已进入节能模式，玻璃与动效已降级");
    assert_eq!(
        en.toast_energy_saver,
        "Energy Saver on: glass and motion reduced"
    );
    for text in [en.tray_auto_power_saver, en.toast_energy_saver] {
        assert!(!text.trim().is_empty());
        assert!(
            !contains_cjk_or_fullwidth(text),
            "unexpected CJK/fullwidth in EnUs: {text:?}"
        );
    }
}

#[test]
fn backup_tray_texts_are_bilingual_and_cjk_clean() {
    let zh = texts(UiLang::ZhCn);
    let en = texts(UiLang::EnUs);
    assert_eq!(zh.tray_backup_submenu, "配置备份与迁移");
    assert_eq!(en.tray_backup_submenu, "Config Backup & Migration");
    assert_eq!(zh.tray_backup_export, "导出配置备份...");
    assert_eq!(en.tray_backup_export, "Export Config Backup...");
    assert_eq!(zh.tray_backup_import, "导入配置备份...");
    assert_eq!(en.tray_backup_import, "Import Config Backup...");
    assert_eq!(zh.tray_backup_restore, "恢复导入前备份...");
    assert_eq!(en.tray_backup_restore, "Restore Pre-Import Backup...");
    assert_eq!(zh.tray_backup_check_paths, "检查并修复失效路径...");
    assert_eq!(
        en.tray_backup_check_paths,
        "Check & Relocate Missing Paths..."
    );
    for text in [
        en.tray_backup_submenu,
        en.tray_backup_export,
        en.tray_backup_import,
        en.tray_backup_restore,
        en.tray_backup_check_paths,
    ] {
        assert!(!text.trim().is_empty());
        assert!(
            !contains_cjk_or_fullwidth(text),
            "unexpected CJK/fullwidth in EnUs: {text:?}"
        );
    }
}

#[test]
fn settings_tray_text_is_bilingual_and_cjk_clean() {
    let zh = texts(UiLang::ZhCn).tray_settings;
    let en = texts(UiLang::EnUs).tray_settings;
    assert_eq!(zh, "设置...");
    assert_eq!(en, "Settings...");
    assert!(!contains_cjk_or_fullwidth(en));
}

#[test]
fn open_new_instance_menu_text_is_bilingual_and_cjk_clean() {
    let zh = texts(UiLang::ZhCn).menu_open_new_instance;
    let en = texts(UiLang::EnUs).menu_open_new_instance;
    assert_eq!(zh, "打开新实例");
    assert_eq!(en, "Open New Instance");
    assert!(!contains_cjk_or_fullwidth(en));
}

#[test]
fn pin_panel_menu_and_toast_texts_are_bilingual_and_cjk_clean() {
    let zh = texts(UiLang::ZhCn);
    let en = texts(UiLang::EnUs);
    assert_eq!(zh.menu_pin_panel, "钉住面板（防自动收起）");
    assert_eq!(en.menu_pin_panel, "Pin Panel (Stay Open)");
    assert_eq!(zh.menu_unpin_panel, "取消钉住面板");
    assert_eq!(en.menu_unpin_panel, "Unpin Panel");
    assert_eq!(
        zh.toast_panel_pinned,
        "已钉住面板 · 可直接拖入文件，按 Esc 取消"
    );
    assert_eq!(
        en.toast_panel_pinned,
        "Panel pinned · drop files freely, press Esc to unpin"
    );
    assert_eq!(zh.toast_panel_unpinned, "已取消钉住面板");
    assert_eq!(en.toast_panel_unpinned, "Panel unpinned");
    for text in [
        en.menu_pin_panel,
        en.menu_unpin_panel,
        en.toast_panel_pinned,
        en.toast_panel_unpinned,
    ] {
        assert!(!contains_cjk_or_fullwidth(text));
    }
}

#[test]
fn workspace_launch_menu_and_popover_texts_are_bilingual_and_cjk_clean() {
    let zh = texts(UiLang::ZhCn);
    let en = texts(UiLang::EnUs);
    assert_eq!(zh.menu_launch_app_group, "一键启动全部应用");
    assert_eq!(en.menu_launch_app_group, "Launch All Apps");
    assert_eq!(zh.popover_launch_group, "齐发");
    assert_eq!(en.popover_launch_group, "Launch");
    assert_eq!(zh.popover_manage_group_short, "管理");
    assert_eq!(en.popover_manage_group_short, "Edit");
    for text in [
        en.menu_launch_app_group,
        en.popover_launch_group,
        en.popover_manage_group_short,
    ] {
        assert!(!text.trim().is_empty());
        assert!(!contains_cjk_or_fullwidth(text));
    }
}

#[test]
fn custom_args_and_popover_sort_texts_are_bilingual_and_cjk_clean() {
    let zh = texts(UiLang::ZhCn);
    let en = texts(UiLang::EnUs);
    assert_eq!(zh.menu_edit_custom_args, "编辑启动参数...");
    assert_eq!(en.menu_edit_custom_args, "Edit Launch Args...");
    assert_eq!(zh.menu_set_working_dir, "设置工作目录...");
    assert_eq!(en.menu_set_working_dir, "Set Working Dir...");
    assert_eq!(zh.menu_clear_working_dir, "清除工作目录");
    assert_eq!(en.menu_clear_working_dir, "Clear Working Dir");
    assert_eq!(zh.popover_open_short, "打开");
    assert_eq!(en.popover_open_short, "Open");
    assert_eq!(zh.popover_sort_modified_short, "时间");
    assert_eq!(en.popover_sort_modified_short, "Recent");
    assert_eq!(zh.popover_sort_name_short, "名称");
    assert_eq!(en.popover_sort_name_short, "Name");
    for text in [
        en.menu_edit_custom_args,
        en.menu_set_working_dir,
        en.menu_clear_working_dir,
        en.custom_args_placeholder,
        en.toast_custom_args_updated,
        en.toast_custom_args_cleared,
        en.toast_working_dir_updated,
        en.toast_working_dir_cleared,
        en.popover_open_short,
        en.popover_sort_modified_short,
        en.popover_sort_name_short,
    ] {
        assert!(!text.trim().is_empty());
        assert!(
            !contains_cjk_or_fullwidth(text),
            "unexpected CJK/fullwidth in EnUs M13 text: {text:?}"
        );
    }
}

#[test]
fn popover_filter_texts_are_bilingual_and_cjk_clean() {
    let zh = texts(UiLang::ZhCn);
    let en = texts(UiLang::EnUs);
    assert_eq!(zh.popover_filter_placeholder, "筛选此列表...");
    assert_eq!(en.popover_filter_placeholder, "Filter items...");
    assert_eq!(zh.popover_filter_empty, "没有匹配的条目");
    assert_eq!(en.popover_filter_empty, "No matching items");
    for text in [en.popover_filter_placeholder, en.popover_filter_empty] {
        assert!(!text.trim().is_empty());
        assert!(
            !contains_cjk_or_fullwidth(text),
            "unexpected CJK/fullwidth in EnUs M16 text: {text:?}"
        );
    }
}

#[test]
fn terminal_and_shortcut_help_menu_texts_are_bilingual_and_cjk_clean() {
    let zh = texts(UiLang::ZhCn);
    let en = texts(UiLang::EnUs);
    assert_eq!(zh.menu_open_in_terminal, "在终端打开");
    assert_eq!(en.menu_open_in_terminal, "Open in Terminal");
    assert_eq!(zh.menu_shortcut_help, "快捷键速查 (F1)");
    assert_eq!(en.menu_shortcut_help, "Keyboard Shortcuts (F1)");
    for text in [en.menu_open_in_terminal, en.menu_shortcut_help] {
        assert!(!contains_cjk_or_fullwidth(text));
    }
}

#[test]
fn context_menu_upgrade_labels_are_bilingual_cjk_clean_and_fit_24_chars() {
    let zh = texts(UiLang::ZhCn);
    let en = texts(UiLang::EnUs);
    assert_eq!(zh.menu_add_link, "添加链接...");
    assert_eq!(en.menu_add_link, "Add link...");
    assert_eq!(zh.menu_manage_all_groups, "管理更多分组...");
    assert_eq!(en.menu_manage_all_groups, "Manage all groups...");
    assert_eq!(zh.toast_shell_menu_failed, "无法执行系统右键操作");
    assert_eq!(en.toast_shell_menu_failed, "System menu action failed");

    for text in [
        en.menu_add_link,
        en.menu_manage_all_groups,
    ] {
        assert!(!contains_cjk_or_fullwidth(text));
        assert!(text.chars().count() <= 24);
    }
    assert!(!contains_cjk_or_fullwidth(en.toast_shell_menu_failed));
    assert!(!en.toast_shell_menu_failed.trim().is_empty());

    for name in ["Work", "VeryLongGroupNameABCDEF"] {
        let rm_en = UiLang::EnUs.menu_remove_from_group(name);
        assert!(rm_en.starts_with("✓ Remove: "));
        assert!(rm_en.chars().count() <= 24, "英文移出分组超长: {rm_en}");
        assert!(!contains_cjk_or_fullwidth(&rm_en));
        assert!(!contains_cjk_or_fullwidth(&UiLang::EnUs.menu_add_to_group(name)));
    }
    assert!(UiLang::ZhCn.menu_remove_from_group("超长分组名称abcdefghijklmnop").starts_with("✓ 移出分组: "));
    assert_eq!(UiLang::ZhCn.menu_remove_from_group("中文组"), "✓ 移出分组: 中文组");
}
