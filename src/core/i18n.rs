#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiLang {
    #[default]
    ZhCn,
    EnUs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LanguagePref {
    #[default]
    Auto,
    ZhCn,
    EnUs,
}

impl LanguagePref {
    pub fn parse_known(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "zh" | "zh-cn" | "zh_cn" | "zh-hans" => Some(Self::ZhCn),
            "en" | "en-us" | "en_us" | "en-gb" => Some(Self::EnUs),
            _ => None,
        }
    }

    pub fn parse(s: &str) -> Self {
        Self::parse_known(s).unwrap_or_default()
    }

    pub fn as_config_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::ZhCn => "zh-CN",
            Self::EnUs => "en-US",
        }
    }

    pub fn resolve(self, system: UiLang) -> UiLang {
        match self {
            Self::Auto => system,
            Self::ZhCn => UiLang::ZhCn,
            Self::EnUs => UiLang::EnUs,
        }
    }
}

impl UiLang {
    pub fn from_win32_lang_id(lang_id: u16) -> Self {
        if (lang_id & 0x03FF) == 0x04 {
            Self::ZhCn
        } else {
            Self::EnUs
        }
    }

    pub fn dwrite_locale(self) -> &'static str {
        match self {
            Self::ZhCn => "zh-cn",
            Self::EnUs => "en-us",
        }
    }

    pub fn search_count(self, count: usize) -> String {
        match self {
            Self::ZhCn => format!("{count} 项"),
            Self::EnUs => format!("{count}"),
        }
    }

    pub fn tray_toggle_hotkey(self, label: &str, conflict: bool) -> String {
        match (self, conflict) {
            (Self::ZhCn, true) => format!("启用搜索热键 ({label} · 冲突)"),
            (Self::ZhCn, false) => format!("启用搜索热键 ({label})"),
            (Self::EnUs, true) => format!("Enable Search Hotkey ({label} · conflict)"),
            (Self::EnUs, false) => format!("Enable Search Hotkey ({label})"),
        }
    }

    pub fn hotkey_active(self, label: &str) -> String {
        match self {
            Self::ZhCn => format!("已生效: {label}"),
            Self::EnUs => format!("Active: {label}"),
        }
    }

    pub fn hotkey_in_use(self, label: &str) -> String {
        match self {
            Self::ZhCn => format!("{label} 已被占用，请换组合键"),
            Self::EnUs => format!("{label} is in use"),
        }
    }

    pub fn hotkey_register_failed(self, label: &str) -> String {
        match self {
            Self::ZhCn => format!(
                "全局搜索热键 {label} 注册失败（可能被其他程序占用）。\n\n请右键系统托盘图标，点击「更改搜索热键...」更换其他组合键。"
            ),
            Self::EnUs => format!(
                "Could not register global hotkey {label} (it may be in use).\n\nRight-click the tray icon and choose \"Change Search Hotkey...\" to pick another shortcut."
            ),
        }
    }

    pub fn autostart_failed(self, enable: bool, err: &str) -> String {
        match (self, enable) {
            (Self::ZhCn, true) => {
                format!("无法开启「登录 Windows 后自动启动」：\n\n{err}")
            }
            (Self::ZhCn, false) => {
                format!("无法关闭「登录 Windows 后自动启动」：\n\n{err}")
            }
            (Self::EnUs, true) => format!("Could not enable \"Start with Windows\":\n\n{err}"),
            (Self::EnUs, false) => format!("Could not disable \"Start with Windows\":\n\n{err}"),
        }
    }

    pub fn tray_remove_custom_root(self, count: usize) -> String {
        match self {
            Self::ZhCn => format!("移除自定义快捷方式 ({count})"),
            Self::EnUs => format!("Remove Custom Shortcut ({count})"),
        }
    }

    pub fn tray_remove_custom_item(self, name: &str, missing: bool) -> String {
        match (self, missing) {
            (Self::ZhCn, true) => format!("移除: {name}（已失效）"),
            (Self::ZhCn, false) => format!("移除: {name}"),
            (Self::EnUs, true) => format!("Remove: {name} (missing)"),
            (Self::EnUs, false) => format!("Remove: {name}"),
        }
    }

    pub fn tray_restore_hidden_root(self, count: usize) -> String {
        match self {
            Self::ZhCn => format!("恢复已隐藏项目 ({count})"),
            Self::EnUs => format!("Restore Hidden Items ({count})"),
        }
    }

    pub fn tray_restore_item(self, name: &str) -> String {
        match self {
            Self::ZhCn => format!("恢复: {name}"),
            Self::EnUs => format!("Restore: {name}"),
        }
    }

    pub fn tray_restore_all(self, count: usize) -> String {
        match self {
            Self::ZhCn => format!("全部恢复 ({count})"),
            Self::EnUs => format!("Restore All ({count})"),
        }
    }

    pub fn tray_quiet_list_root(self, count: usize) -> String {
        match (self, count) {
            (Self::ZhCn, 0) => "全屏与免打扰".to_string(),
            (Self::ZhCn, n) => format!("全屏与免打扰 ({n})"),
            (Self::EnUs, 0) => "Fullscreen & Quiet".to_string(),
            (Self::EnUs, n) => format!("Fullscreen & Quiet ({n})"),
        }
    }

    pub fn tray_quiet_add_fg(self, exe: &str) -> String {
        match self {
            Self::ZhCn => format!("静默当前应用: {exe}"),
            Self::EnUs => format!("Silence Current: {exe}"),
        }
    }

    pub fn tray_quiet_remove_fg(self, exe: &str) -> String {
        match self {
            Self::ZhCn => format!("已静默: {exe}（点击移除）"),
            Self::EnUs => format!("Silenced: {exe} (Click to remove)"),
        }
    }

    pub fn tray_quiet_remove_item(self, exe: &str) -> String {
        match self {
            Self::ZhCn => format!("移除: {exe}"),
            Self::EnUs => format!("Remove: {exe}"),
        }
    }

    pub fn tray_quiet_clear_all(self, count: usize) -> String {
        match self {
            Self::ZhCn => format!("清空名单 ({count})"),
            Self::EnUs => format!("Clear List ({count})"),
        }
    }

    pub fn menu_add_to_group(self, group_name: &str) -> String {
        match self {
            Self::ZhCn => format!("加入分组: {}", truncate_chars(group_name, 10)),
            Self::EnUs => format!("Add to: {}", truncate_chars(group_name, 12)),
        }
    }

    pub fn menu_remove_from_group(self, group_name: &str) -> String {
        match self {
            Self::ZhCn => format!("移出分组: {}", truncate_chars(group_name, 10)),
            Self::EnUs => format!("Remove: {}", truncate_chars(group_name, 12)),
        }
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    let mut chars = trimmed.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

pub fn format_ambient_date(month: u16, day: u16, weekday: u16, lang: UiLang) -> String {
    const ZH_WEEKDAYS: [&str; 7] = ["日", "一", "二", "三", "四", "五", "六"];
    const EN_MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const EN_WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let weekday_idx = (weekday as usize) % 7;
    match lang {
        UiLang::ZhCn => format!(
            "{month}月{day}日  星期{}",
            ZH_WEEKDAYS[weekday_idx]
        ),
        UiLang::EnUs => {
            let month_idx = (month.saturating_sub(1) as usize) % 12;
            format!("{} {day}  {}", EN_MONTHS[month_idx], EN_WEEKDAYS[weekday_idx])
        }
    }
}

macro_rules! define_ui_texts {
    ($($field:ident: ($zh:literal, $en:literal)),+ $(,)?) => {
        #[derive(Debug)]
        pub struct UiTexts {
            $(pub $field: &'static str,)+
        }

        static ZH_CN_TEXTS: UiTexts = UiTexts { $($field: $zh,)+ };
        static EN_US_TEXTS: UiTexts = UiTexts { $($field: $en,)+ };

        impl UiTexts {
            #[cfg(test)]
            pub fn all(&self) -> Vec<&'static str> {
                vec![$(self.$field),+]
            }
        }
    };
}

define_ui_texts! {
    tray_tooltip: ("EdgeWave 边缘启动器", "EdgeWave Edge Launcher"),
    tray_show: ("立即展开面板", "Show Panel Now"),
    tray_pause: ("暂停边缘唤醒", "Pause Edge Activation"),
    tray_fullscreen_quiet: ("全屏免打扰", "Fullscreen Quiet Mode"),
    tray_hotkey_submenu: ("搜索与热键", "Search & Hotkey"),
    tray_content_submenu: ("内容与快捷方式", "Content & Shortcuts"),
    tray_system_submenu: ("系统与维护", "System & Maintenance"),
    tray_appearance_advanced_submenu: ("高级细节", "Advanced Details"),
    tray_live_interval_submenu: ("动态跟随频率", "Live Sync Interval"),
    tray_live_interval_fast: ("流畅 (500ms)", "Fast (500 ms)"),
    tray_live_interval_standard: ("标准 (850ms · 默认)", "Standard (850 ms · Default)"),
    tray_live_interval_eco: ("省电 (1500ms)", "Power Saver (1500 ms)"),
    tray_change_hotkey: ("更改搜索热键...", "Change Search Hotkey..."),
    tray_add_shortcut_favorites: ("添加快捷方式到 ★ 常用...", "Add Shortcut to ★ Favorites..."),
    tray_add_shortcut_panel: ("添加快捷方式到面板...", "Add Shortcut to Panel..."),
    tray_add_folder: ("添加常用文件夹...", "Add Favorite Folder..."),
    tray_source_submenu: ("应用来源", "App Source"),
    tray_source_desktop: ("桌面模式（仅桌面图标）", "Desktop Mode (Desktop only)"),
    tray_source_apps: ("应用模式（桌面 + 开始菜单 + 商店）", "Apps Mode (Desktop + Start Menu + Store)"),
    tray_source_uwp: ("包含微软商店应用 (UWP)", "Include Microsoft Store Apps (UWP)"),
    tray_appearance_submenu: ("外观与玻璃", "Appearance & Glass"),
    tray_density_minimal: ("密度：极简羽化（不抓屏）", "Density: Minimal (No Capture)"),
    tray_density_balanced: ("密度：轻盈玻璃", "Density: Light Glass"),
    tray_density_crystal: ("密度：晶莹玻璃", "Density: Crystal Glass"),
    tray_reflection_crystal: ("反光：晶莹", "Reflection: Crystal"),
    tray_reflection_soft: ("反光：柔和", "Reflection: Soft"),
    tray_reflection_subtle: ("反光：微光", "Reflection: Subtle"),
    tray_theme_auto: ("主题：跟随壁纸自动", "Theme: Follow Wallpaper"),
    tray_theme_light: ("主题：浅色", "Theme: Light"),
    tray_theme_dark: ("主题：深色", "Theme: Dark"),
    tray_liquid_glass_icons: ("图标液态玻璃底座", "Liquid Glass Icon Base"),
    tray_wallpaper_accent: ("跟随壁纸主题色", "Follow Wallpaper Accent"),
    tray_live_backdrop: ("动态壁纸实时跟随", "Live Wallpaper Sync"),
    tray_ambient: ("壁纸欣赏模式", "Wallpaper Ambient Mode"),
    tray_edge_submenu: ("边缘与触发", "Edge & Trigger"),
    tray_side_left: ("侧边：左侧", "Side: Left"),
    tray_side_right: ("侧边：右侧", "Side: Right"),
    tray_monitor_all: ("显示器：全部外边缘", "Monitors: All Outer Edges"),
    tray_monitor_primary: ("显示器：仅主显示器", "Monitors: Primary Only"),
    tray_sens_fast: ("灵敏度：敏捷 (60ms)", "Sensitivity: Fast (60 ms)"),
    tray_sens_standard: ("灵敏度：标准 (100ms)", "Sensitivity: Standard (100 ms)"),
    tray_sens_guarded: ("灵敏度：防误触 (180ms)", "Sensitivity: Guarded (180 ms)"),
    tray_quiet_list_empty_hint: ("暂无可添加的前台应用", "No foreground app detected"),
    tray_language_submenu: ("语言 (Language)", "Language (语言)"),
    tray_language_auto: ("跟随系统 (Auto)", "Follow System (Auto)"),
    tray_language_zh: ("简体中文", "简体中文"),
    tray_language_en: ("English", "English"),
    tray_refresh: ("刷新应用与图标", "Refresh Apps & Icons"),
    tray_open_config: ("打开配置文件", "Open Config File"),
    tray_open_logs: ("打开日志目录", "Open Logs Folder"),
    tray_autostart: ("登录 Windows 后自动启动", "Start with Windows"),
    tray_exit: ("退出 EdgeWave", "Exit EdgeWave"),

    menu_open: ("打开", "Open"),
    menu_remove_favorite: ("从 ★ 常用移除", "Remove from ★ Favorites"),
    menu_pin_favorite: ("固定到 ★ 常用", "Pin to ★ Favorites"),
    menu_move_fav_up: ("上移常用", "Move favorite up"),
    menu_move_fav_down: ("下移常用", "Move favorite down"),
    menu_move_fav_top: ("置顶常用", "Move favorite to top"),
    menu_move_fav_bottom: ("置底常用", "Move favorite to bottom"),
    menu_copy_app_path: ("复制应用路径", "Copy app path"),
    menu_remove_custom: ("从面板移除此快捷方式", "Remove from panel"),
    menu_hide_app: ("从 EdgeWave 隐藏", "Hide from EdgeWave"),
    menu_run_as_admin: ("以管理员身份运行", "Run as administrator"),
    menu_reveal_in_explorer: ("打开文件所在位置", "Open file location"),
    menu_copy_path: ("复制路径", "Copy path"),
    menu_properties: ("属性", "Properties"),
    menu_more_system_options: ("更多系统选项", "More system options"),
    menu_pin_folder: ("固定为常用文件夹", "Pin as favorite folder"),
    menu_move_to_recycle: ("移至回收站", "Move to Recycle Bin"),
    menu_add_folder: ("添加常用文件夹...", "Add favorite folder..."),
    menu_create_app_group: ("新建应用分组...", "New app group..."),
    menu_create_app_group_with: ("新建分组并加入...", "New group with app..."),
    menu_remove_from_current_group: ("从当前分组移除", "Remove from group"),
    menu_rename_folder: ("重命名文件夹...", "Rename folder..."),
    menu_sort_by_name: ("按名称排序", "Sort by name"),
    menu_sort_by_modified: ("按修改时间排序", "Sort by modified"),
    menu_move_up: ("上移一位", "Move up one"),
    menu_move_down: ("下移一位", "Move down one"),
    menu_move_to_top: ("置顶", "Move to top"),
    menu_move_to_bottom: ("置底", "Move to bottom"),
    menu_remove_folder: ("从 ★ 移除此文件夹", "Remove ★ folder"),
    menu_add_shortcut_favorites: ("添加快捷方式到 ★ 常用...", "Add shortcut to ★..."),
    menu_add_shortcut_panel: ("添加快捷方式到面板...", "Add shortcut to panel..."),
    menu_refresh_desktop: ("刷新桌面图标", "Refresh desktop icons"),
    menu_open_desktop: ("打开桌面文件夹", "Open Desktop folder"),
    menu_collapse_panel: ("收起面板", "Collapse panel"),

    search_placeholder: ("搜索应用 / 拼音首字母...", "Search apps / initials..."),
    rename_folder_placeholder: ("输入新文件夹名称...", "Enter folder name..."),
    create_group_placeholder: ("输入应用分组名称...", "Enter group name..."),
    hotkey_record_prompt: ("按下新组合键 (如 Alt+Z)...", "Press keys (e.g. Alt+Z)..."),
    home_header_favorites: ("★ 常用", "★ Favorites"),
    home_header_preview: ("快速预览 · 右键固定到 ★ 常用", "Quick Preview · Right-click to pin"),
    list_loading: ("正在加载桌面图标...", "Loading desktop icons..."),
    list_search_empty: ("未找到匹配的应用", "No matching apps"),
    list_empty_title: ("暂无可显示的应用", "No apps to show"),
    list_empty_hint_mode: ("右键托盘可切换为「应用模式」", "Right-click the tray for Apps Mode"),
    list_empty_hint_add: ("或右键此处手动添加快捷方式", "Or right-click here to add shortcuts"),
    list_empty_btn_apps: ("切换为应用模式", "Switch to Apps Mode"),
    popover_fallback_title: ("文件夹", "Folder"),
    open_folder: ("打开文件夹", "Open Folder"),
    popover_loading: ("正在读取目录内容...", "Reading folder..."),
    popover_empty: ("此文件夹暂无可展示项目", "This folder is empty"),
    badge_folder: ("目", "D"),
    badge_file: ("文", "F"),

    onboarding_title: ("欢迎使用 EdgeWave", "Welcome to EdgeWave"),
    onboarding_tip_wake_left: ("① 鼠标贴靠屏幕左侧边缘唤出", "① Hover the left screen edge to open"),
    onboarding_tip_wake_right: ("① 鼠标贴靠屏幕右侧边缘唤出", "① Hover the right screen edge to open"),
    onboarding_tip_pinyin: ("② 上下滑动字母轨按拼音快速定位", "② Scroll the rail to jump by pinyin"),
    onboarding_tip_click_right: ("③ 右移点击打开应用或弹出文件夹", "③ Move right: open apps or folders"),
    onboarding_tip_click_left: ("③ 左移点击打开应用或弹出文件夹", "③ Move left: open apps or folders"),
    onboarding_tray_hint: ("右键系统托盘图标可调整设置", "Right-click the tray icon for settings"),
    onboarding_button: ("开始使用", "Get Started"),

    picker_shortcut_title: ("选择要添加到 EdgeWave 的快捷方式、程序或文件", "Choose a shortcut, program, or file to add to EdgeWave"),
    picker_shortcut_filter: ("快捷方式与程序 (*.lnk;*.exe;*.url)", "Shortcuts & Programs (*.lnk;*.exe;*.url)"),
    picker_all_files: ("所有文件 (*.*)", "All Files (*.*)"),
    picker_folder_title: ("选择要添加到 ★ 常用的文件夹", "Choose a folder to add to ★ Favorites"),

    toast_path_copied: ("已复制路径", "Path copied"),
    toast_app_hidden: ("已从列表隐藏", "App hidden"),
    toast_sorted_by_name: ("已按名称排序", "Sorted by name"),
    toast_sorted_by_modified: ("已按修改时间排序", "Sorted by modified"),
    toast_pinned_favorite: ("已固定到 ★ 常用", "Pinned to ★ Favorites"),
    toast_unpinned_favorite: ("已从 ★ 常用移除", "Removed from ★ Favorites"),
    toast_folder_pinned: ("已固定为常用文件夹", "Pinned as favorite folder"),
    toast_folder_removed: ("已移除常用文件夹", "Folder removed"),
    toast_folder_renamed: ("已重命名文件夹", "Folder renamed"),
    toast_custom_removed: ("已移除自定义快捷方式", "Custom shortcut removed"),
    toast_switched_apps_mode: ("已切换为应用模式", "Switched to Apps Mode"),
    toast_refreshing: ("正在刷新列表...", "Refreshing list..."),
    toast_group_created: ("已新建应用分组", "App group created"),
    toast_group_exists: ("分组名称已存在", "Group already exists"),
    toast_added_to_group: ("已加入应用分组", "Added to group"),
    toast_removed_from_group: ("已移出应用分组", "Removed from group"),
    toast_moved_to_top: ("已置顶", "Moved to top"),
    toast_moved_to_bottom: ("已置底", "Moved to bottom"),
}

pub fn texts(lang: UiLang) -> &'static UiTexts {
    match lang {
        UiLang::ZhCn => &ZH_CN_TEXTS,
        UiLang::EnUs => &EN_US_TEXTS,
    }
}

#[cfg(test)]
mod tests {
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
}
