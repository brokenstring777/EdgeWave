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
            (Self::ZhCn, true) => format!("启用快捷键 ({label} · 冲突)"),
            (Self::ZhCn, false) => format!("启用快捷键 ({label})"),
            (Self::EnUs, true) => format!("Enable Shortcut ({label} · conflict)"),
            (Self::EnUs, false) => format!("Enable Shortcut ({label})"),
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
                "全局搜索快捷键 {label} 注册失败（可能被其他程序占用）。\n\n请右键系统托盘图标，点击「搜索快捷键 > 更换快捷键...」更换其他组合键。"
            ),
            Self::EnUs => format!(
                "Could not register global shortcut {label} (it may be in use).\n\nRight-click the tray icon and choose \"Search Shortcut > Change Shortcut...\" to pick another shortcut."
            ),
        }
    }

    pub fn autostart_failed(self, enable: bool, err: &str) -> String {
        match (self, enable) {
            (Self::ZhCn, true) => {
                format!("无法开启「开机自动启动」：\n\n{err}")
            }
            (Self::ZhCn, false) => {
                format!("无法关闭「开机自动启动」：\n\n{err}")
            }
            (Self::EnUs, true) => format!("Could not enable \"Start with Windows\":\n\n{err}"),
            (Self::EnUs, false) => format!("Could not disable \"Start with Windows\":\n\n{err}"),
        }
    }

    pub fn tray_remove_custom_root(self, count: usize) -> String {
        match (self, count) {
            (Self::ZhCn, n) => format!("移除自定义快捷方式 ({n})"),
            (Self::EnUs, 1) => "Remove Custom Shortcut (1)".to_string(),
            (Self::EnUs, n) => format!("Remove Custom Shortcuts ({n})"),
        }
    }

    pub fn tray_remove_custom_item(self, name: &str, missing: bool) -> String {
        match (self, missing) {
            (Self::ZhCn, true) => format!("移除: {name}（找不到文件）"),
            (Self::ZhCn, false) => format!("移除: {name}"),
            (Self::EnUs, true) => format!("Remove: {name} (not found)"),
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
            Self::ZhCn => format!("暂不触发: {exe}"),
            Self::EnUs => format!("Pause for: {exe}"),
        }
    }

    pub fn tray_quiet_remove_fg(self, exe: &str) -> String {
        match self {
            Self::ZhCn => format!("已暂停触发: {exe}（点此恢复）"),
            Self::EnUs => format!("Paused for: {exe} (Resume)"),
        }
    }

    pub fn tray_quiet_remove_item(self, exe: &str) -> String {
        match self {
            Self::ZhCn => format!("恢复触发: {exe}"),
            Self::EnUs => format!("Resume: {exe}"),
        }
    }

    pub fn tray_quiet_clear_all(self, count: usize) -> String {
        match self {
            Self::ZhCn => format!("清空暂停名单 ({count})"),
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

    pub fn toast_group_updated(self, count: usize) -> String {
        match (self, count) {
            (Self::ZhCn, n) => format!("已更新分组（{n} 项）"),
            (Self::EnUs, 1) => "Updated group (1 item)".to_string(),
            (Self::EnUs, n) => format!("Updated group ({n} items)"),
        }
    }

    pub fn group_picker_placeholder(self, group_name: &str, count: usize) -> String {
        match self {
            Self::ZhCn => format!("{} ({count}) · 筛选...", truncate_chars(group_name, 8)),
            Self::EnUs => format!("{} ({count}) · Filter...", truncate_chars(group_name, 10)),
        }
    }

    /// 托盘「暂停 30 分钟 / 取消 30 分钟暂停」动态文案；`remaining_minutes` 为 `None` 表示当前不在临时暂停。
    pub fn tray_temp_pause(self, remaining_minutes: Option<u64>) -> String {
        match (self, remaining_minutes) {
            (Self::ZhCn, None) => texts(Self::ZhCn).tray_temp_pause.to_string(),
            (Self::ZhCn, Some(m)) => format!("取消 30 分钟暂停（剩余 {m} 分钟）"),
            (Self::EnUs, None) => texts(Self::EnUs).tray_temp_pause.to_string(),
            (Self::EnUs, Some(m)) => format!("Resume from 30-min Pause ({m}m left)"),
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
    tray_pause: ("暂停贴边唤出", "Pause Edge Trigger"),
    tray_temp_pause: ("暂停 30 分钟", "Pause for 30 Minutes"),
    tray_fullscreen_quiet: ("全屏时自动隐藏", "Auto-Pause in Fullscreen"),
    tray_hotkey_submenu: ("搜索快捷键", "Search Shortcut"),
    tray_content_submenu: ("内容与快捷方式", "Content & Shortcuts"),
    tray_system_submenu: ("系统与维护", "System & Maintenance"),
    tray_theme_submenu: ("明暗模式", "Color Mode"),
    tray_density_submenu: ("面板玻璃效果", "Panel Glass Effect"),
    tray_reflection_submenu: ("边缘高光强弱", "Edge Highlight"),
    tray_live_mode_submenu: ("动态壁纸玻璃刷新", "Live Wallpaper Blur"),
    tray_live_mode_off: ("关闭（省电 · 默认）", "Off (Power Saver · Default)"),
    tray_live_interval_fast: ("流畅 (0.5秒)", "Smooth (0.5 s)"),
    tray_live_interval_standard: ("标准 (0.85秒)", "Standard (0.85 s)"),
    tray_live_interval_eco: ("省电 (1.5秒)", "Power Saver (1.5 s)"),
    tray_change_hotkey: ("更换快捷键...", "Change Shortcut..."),
    tray_add_shortcut_favorites: ("添加快捷方式到 ★ 常用...", "Add Shortcut to ★ Favorites..."),
    tray_add_shortcut_panel: ("添加快捷方式到面板...", "Add Shortcut to Panel..."),
    tray_add_folder: ("添加常用文件夹...", "Add Favorite Folder..."),
    tray_source_submenu: ("应用来源", "App Source"),
    tray_source_desktop: ("仅桌面图标", "Desktop Icons Only"),
    tray_source_apps: ("全部应用（桌面、开始菜单、商店）", "All Apps (Desktop, Start & Store)"),
    tray_source_uwp: ("包含微软商店应用", "Include Microsoft Store Apps"),
    tray_appearance_submenu: ("外观与玻璃", "Appearance & Glass"),
    tray_density_minimal: ("极简纯色（不抓屏）", "Minimal Solid (No Capture)"),
    tray_density_balanced: ("轻盈毛玻璃", "Light Frosted Glass"),
    tray_density_crystal: ("晶莹毛玻璃", "Crystal Frosted Glass"),
    tray_reflection_crystal: ("明亮", "Bright"),
    tray_reflection_soft: ("柔和", "Soft"),
    tray_reflection_subtle: ("微光", "Subtle"),
    tray_theme_auto: ("自动（随背景明暗）", "Auto (Match Background)"),
    tray_theme_light: ("浅色", "Light"),
    tray_theme_dark: ("深色", "Dark"),
    tray_liquid_glass_icons: ("图标加玻璃底座", "Glass Icon Bases"),
    tray_rail_scrub_bubble: ("滑动字母显示气泡", "Letter Scrub Bubble"),
    tray_wallpaper_accent: ("高亮与滚动条随壁纸", "Tint Accents to Wallpaper"),
    tray_ambient: ("空桌面时钟与常用", "Desktop Clock & Favorites"),
    tray_ambient_submenu: ("壁纸欣赏模式", "Desktop Ambient Mode"),
    tray_ambient_clock_only: ("纯时钟档（仅时钟与日期）", "Clock Only (Time & Date)"),
    tray_ambient_clock_format_auto: ("跟随系统", "Follow System"),
    tray_ambient_clock_format_24h: ("24 小时制", "24-Hour Clock"),
    tray_ambient_clock_format_12h: ("12 小时制", "12-Hour Clock"),
    tray_edge_submenu: ("贴边唤出", "Edge Trigger"),
    tray_side_left: ("屏幕左侧", "Left Edge"),
    tray_side_right: ("屏幕右侧", "Right Edge"),
    tray_monitor_all: ("全部显示器外边缘", "All Outer Screen Edges"),
    tray_monitor_primary: ("仅主显示器", "Primary Screen Only"),
    tray_sens_fast: ("悬停快速展开 (0.06秒)", "Open After 0.06 s (Fast)"),
    tray_sens_standard: ("悬停适中展开 (0.10秒)", "Open After 0.10 s (Default)"),
    tray_sens_guarded: ("悬停防误触展开 (0.18秒)", "Open After 0.18 s (Delayed)"),
    tray_trigger_zone_standard: ("触发区范围：常规（16%–84%）", "Trigger Zone: Standard (16%-84%)"),
    tray_trigger_zone_center: ("触发区范围：仅中部防误触（28%–72%）", "Trigger Zone: Center Guard (28%-72%)"),
    tray_quiet_list_empty_hint: ("未检测到前台应用", "No foreground app detected"),
    tray_language_submenu: ("语言 (Language)", "Language (语言)"),
    tray_language_auto: ("跟随系统 (Auto)", "Follow System (Auto)"),
    tray_language_zh: ("简体中文", "简体中文"),
    tray_language_en: ("English", "English"),
    tray_refresh: ("刷新应用与图标", "Refresh Apps & Icons"),
    tray_open_config: ("打开配置文件", "Open Config File"),
    tray_open_logs: ("打开日志目录", "Open Logs Folder"),
    tray_backup_submenu: ("配置备份与迁移", "Config Backup & Migration"),
    tray_backup_export: ("导出配置备份...", "Export Config Backup..."),
    tray_backup_import: ("导入配置备份...", "Import Config Backup..."),
    tray_backup_restore: ("恢复导入前备份...", "Restore Pre-Import Backup..."),
    tray_backup_check_paths: ("检查并修复失效路径...", "Check & Relocate Missing Paths..."),
    tray_autostart: ("开机自动启动", "Start with Windows"),
    tray_auto_power_saver: ("电池与节能自动省电", "Auto Power Saver on Battery"),
    tray_settings: ("设置...", "Settings..."),
    tray_exit: ("退出 EdgeWave", "Exit EdgeWave"),

    menu_open: ("打开", "Open"),
    menu_open_new_instance: ("打开新实例", "Open New Instance"),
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
    menu_open_in_terminal: ("在终端打开", "Open in Terminal"),
    menu_copy_path: ("复制路径", "Copy path"),
    menu_edit_search_aliases: ("设置搜索别名...", "Edit Search Aliases..."),
    menu_edit_custom_args: ("编辑启动参数...", "Edit Launch Args..."),
    menu_set_working_dir: ("设置工作目录...", "Set Working Dir..."),
    menu_clear_working_dir: ("清除工作目录", "Clear Working Dir"),
    menu_choose_custom_icon: ("自选图标...", "Choose Custom Icon..."),
    menu_restore_default_icon: ("恢复默认图标", "Restore Default Icon"),
    menu_reextract_icon: ("重新提取图标", "Re-extract Icon"),
    menu_properties: ("属性", "Properties"),
    menu_more_system_options: ("更多系统选项", "More system options"),
    menu_pin_folder: ("固定为常用文件夹", "Pin as favorite folder"),
    menu_move_to_recycle: ("移至回收站", "Move to Recycle Bin"),
    menu_add_folder: ("添加常用文件夹...", "Add favorite folder..."),
    menu_create_app_group: ("新建应用分组...", "New app group..."),
    menu_create_app_group_with: ("新建分组并加入...", "New group with app..."),
    menu_launch_app_group: ("一键启动全部应用", "Launch All Apps"),
    menu_manage_group_members: ("管理成员...", "Manage members..."),
    menu_remove_from_current_group: ("从当前分组移除", "Remove from group"),
    menu_rename_folder: ("重命名文件夹...", "Rename folder..."),
    menu_rename_group: ("重命名分组...", "Rename group..."),
    menu_sort_by_name: ("按名称排序", "Sort by name"),
    menu_sort_by_modified: ("按修改时间排序", "Sort by modified"),
    menu_move_up: ("上移一位", "Move up one"),
    menu_move_down: ("下移一位", "Move down one"),
    menu_move_to_top: ("置顶", "Move to top"),
    menu_move_to_bottom: ("置底", "Move to bottom"),
    menu_remove_folder: ("从 ★ 移除此文件夹", "Remove ★ folder"),
    menu_remove_group: ("从 ★ 移除此分组", "Remove ★ group"),
    menu_add_shortcut_favorites: ("添加快捷方式到 ★ 常用...", "Add shortcut to ★..."),
    menu_add_shortcut_panel: ("添加快捷方式到面板...", "Add shortcut to panel..."),
    menu_refresh_desktop: ("刷新桌面图标", "Refresh desktop icons"),
    menu_refresh_apps: ("刷新应用列表", "Refresh app list"),
    menu_open_desktop: ("打开桌面文件夹", "Open Desktop folder"),
    menu_shortcut_help: ("快捷键速查 (F1)", "Keyboard Shortcuts (F1)"),
    menu_pin_panel: ("钉住面板（防自动收起）", "Pin Panel (Stay Open)"),
    menu_unpin_panel: ("取消钉住面板", "Unpin Panel"),
    menu_collapse_panel: ("收起面板", "Collapse panel"),

    search_placeholder: ("搜索应用 / 拼音首字母...", "Search apps / initials..."),
    rename_folder_placeholder: ("输入新文件夹名称...", "Enter folder name..."),
    rename_group_placeholder: ("输入新分组名称...", "Enter group name..."),
    create_group_placeholder: ("输入应用分组名称...", "Enter group name..."),
    alias_editor_placeholder: ("输入搜索别名，逗号或空格分隔...", "Search aliases, comma or space"),
    custom_args_placeholder: ("输入启动参数，回车保存（留空清除）", "Launch args, Enter to save (empty clears)"),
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
    popover_open_short: ("打开", "Open"),
    popover_sort_modified_short: ("时间", "Recent"),
    popover_sort_name_short: ("名称", "Name"),
    popover_launch_group: ("齐发", "Launch"),
    popover_manage_group: ("管理", "Manage"),
    popover_manage_group_short: ("管理", "Edit"),
    group_picker_done: ("完成", "Done"),
    popover_loading: ("正在读取目录内容...", "Reading folder..."),
    popover_empty: ("此文件夹暂无可展示项目", "This folder is empty"),
    popover_empty_group: ("分组暂无应用，点右上「管理」添加", "No apps yet. Click Manage to add."),
    popover_filter_placeholder: ("筛选此列表...", "Filter items..."),
    popover_filter_empty: ("没有匹配的条目", "No matching items"),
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
    picker_custom_icon_title: ("选择自选图标（.png / .ico / .exe）", "Choose a Custom Icon (.png / .ico / .exe)"),
    picker_custom_icon_filter: ("图标文件 (*.png;*.ico;*.exe)", "Icon Files (*.png;*.ico;*.exe)"),
    picker_shortcut_filter: ("快捷方式与程序 (*.lnk;*.exe;*.url)", "Shortcuts & Programs (*.lnk;*.exe;*.url)"),
    picker_all_files: ("所有文件 (*.*)", "All Files (*.*)"),
    picker_folder_title: ("选择要添加到 ★ 常用的文件夹", "Choose a folder to add to ★ Favorites"),

    toast_path_copied: ("已复制路径", "Path copied"),
    toast_aliases_updated: ("已更新搜索别名", "Search aliases updated"),
    toast_aliases_cleared: ("已清除搜索别名", "Search aliases cleared"),
    toast_custom_args_updated: ("已更新启动参数", "Launch args updated"),
    toast_custom_args_cleared: ("已清除启动参数", "Launch args cleared"),
    toast_working_dir_updated: ("已更新工作目录", "Working directory updated"),
    toast_working_dir_cleared: ("已清除工作目录", "Working directory cleared"),
    toast_custom_icon_updated: ("已更新自选图标", "Custom icon updated"),
    toast_custom_icon_restored: ("已恢复默认图标", "Default icon restored"),
    toast_icon_reextracted: ("已重新提取图标", "Icon re-extracted"),
    toast_app_hidden: ("已从列表隐藏", "App hidden"),
    toast_sorted_by_name: ("已按名称排序", "Sorted by name"),
    toast_sorted_by_modified: ("已按修改时间排序", "Sorted by modified"),
    toast_pinned_favorite: ("已固定到 ★ 常用", "Pinned to ★ Favorites"),
    toast_unpinned_favorite: ("已从 ★ 常用移除", "Removed from ★ Favorites"),
    toast_folder_pinned: ("已固定为常用文件夹", "Pinned as favorite folder"),
    toast_folder_removed: ("已移除常用文件夹", "Folder removed"),
    toast_folder_renamed: ("已重命名文件夹", "Folder renamed"),
    toast_group_removed: ("已移除应用分组", "Group removed"),
    toast_group_renamed: ("已重命名分组", "Group renamed"),
    toast_custom_removed: ("已移除自定义快捷方式", "Custom shortcut removed"),
    toast_switched_apps_mode: ("已切换为应用模式", "Switched to Apps Mode"),
    toast_refreshing: ("正在刷新列表...", "Refreshing list..."),
    toast_group_exists: ("分组名称已存在", "Group already exists"),
    toast_added_to_group: ("已加入应用分组", "Added to group"),
    toast_removed_from_group: ("已移出应用分组", "Removed from group"),
    toast_moved_to_top: ("已置顶", "Moved to top"),
    toast_moved_to_bottom: ("已置底", "Moved to bottom"),
    toast_energy_saver: ("已进入节能模式，玻璃与动效已降级", "Energy Saver on: glass and motion reduced"),
    toast_panel_pinned: ("已钉住面板 · 可直接拖入文件，按 Esc 取消", "Panel pinned · drop files freely, press Esc to unpin"),
    toast_panel_unpinned: ("已取消钉住面板", "Panel unpinned"),
}

pub fn texts(lang: UiLang) -> &'static UiTexts {
    match lang {
        UiLang::ZhCn => &ZH_CN_TEXTS,
        UiLang::EnUs => &EN_US_TEXTS,
    }
}

#[cfg(test)]
mod tests;
