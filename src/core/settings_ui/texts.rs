//! 设置面板中英双语独立文案表（不往 `src/core/i18n.rs` 塞入设置页长文案）。

use crate::core::i18n::UiLang;

macro_rules! define_settings_texts {
    ($($field:ident: ($zh:literal, $en:literal)),+ $(,)?) => {
        /// 设置面板 3 页全部静态文案。
        #[derive(Debug)]
        pub struct SettingsTexts {
            $(pub $field: &'static str,)+
        }

        static ZH_SETTINGS_TEXTS: SettingsTexts = SettingsTexts { $($field: $zh,)+ };
        static EN_SETTINGS_TEXTS: SettingsTexts = SettingsTexts { $($field: $en,)+ };

        impl SettingsTexts {
            #[cfg(test)]
            pub(crate) fn all(&self) -> Vec<&'static str> {
                vec![$(self.$field),+]
            }
        }
    };
}

define_settings_texts! {
    window_title: ("EdgeWave 设置", "EdgeWave Settings"),
    nav_trigger_quiet: ("呼出与屏蔽", "Trigger & Quiet"),
    nav_content_shortcuts: ("内容与习惯", "Content & Shortcuts"),
    nav_appearance_backup: ("外观与备份", "Appearance & Backup"),

    page1_subtitle: (
        "控制贴边唤出方式、防误触缓冲与免打扰名单",
        "Configure edge activation, accidental-trigger guards, and quiet list"
    ),
    page2_subtitle: (
        "管理应用来源、自定义快捷方式、搜索别名与自选图标",
        "Manage app sources, custom shortcuts, search aliases, and custom icons"
    ),
    page3_subtitle: (
        "调整明暗主题、三档玻璃效果、空桌面时钟与本地备份",
        "Adjust color mode, glass preset, desktop clock, and local backup"
    ),

    // 页面 1 分组与控件
    p1_sec_edge: ("呼出位置与触发", "Edge Activation"),
    p1_side_title: ("停靠侧边", "Dock Side"),
    p1_side_desc: ("选择贴靠屏幕左侧或右侧唤出面板", "Choose left or right screen edge to trigger"),
    p1_side_left: ("左侧", "Left"),
    p1_side_right: ("右侧", "Right"),

    p1_monitor_title: ("多屏策略", "Multi-Monitor Policy"),
    p1_monitor_desc: ("在拼接多屏时限制是否仅主显示器触发", "Control whether only the primary display triggers"),
    p1_monitor_all: ("全部外边缘", "All Outer Edges"),
    p1_monitor_primary: ("仅主屏", "Primary Only"),

    p1_sens_title: ("悬停展开速度", "Hover Open Speed"),
    p1_sens_desc: ("光标贴边停顿多久后展开抽屉", "Delay before opening after hovering the edge"),
    p1_sens_fast: ("快 (60ms)", "Fast (60ms)"),
    p1_sens_standard: ("适中 (100ms)", "Balanced (100ms)"),
    p1_sens_guarded: ("防误触 (180ms)", "Guarded (180ms)"),

    p1_zone_title: ("触发区范围预设", "Trigger Zone Preset"),
    p1_zone_desc: ("避开右上角关闭按钮、滚动条两端与任务栏", "Avoid close buttons, scrollbar ends, and taskbar"),
    p1_zone_standard: ("常规 (16%–84%)", "Standard (16%-84%)"),
    p1_zone_center: ("仅中部 (28%–72%)", "Center (28%-72%)"),

    p1_release_guard_title: ("松手短缓冲", "Release Guard"),
    p1_release_guard_desc: ("鼠标拖放松开后的防误触保护时长 (ms)", "Guard window after releasing a mouse button (ms)"),

    p1_sec_hotkey: ("快捷键与全屏屏蔽", "Shortcut & Fullscreen"),
    p1_hotkey_title: ("全局搜索快捷键", "Global Search Shortcut"),
    p1_hotkey_desc: ("启用后可在任意应用中直接唤出搜索", "Summon search directly from any app"),
    p1_hotkey_record: ("录制快捷键...", "Record..."),

    p1_fullscreen_title: ("全屏自动隐藏", "Auto-Hide in Fullscreen"),
    p1_fullscreen_desc: ("全屏游戏或视频期间自动屏蔽贴边唤出", "Suppress edge trigger during fullscreen apps"),

    p1_sec_blacklist: ("免打扰进程黑名单", "Quiet Process Blacklist"),
    p1_blacklist_empty: ("暂无免打扰进程；可通过托盘将前台应用加入", "No quiet processes yet; add one from the tray menu"),
    p1_clear_all: ("清空全部", "Clear All"),
    p1_remove: ("移除", "Remove"),

    // 页面 2 分组与控件
    p2_sec_sources: ("应用来源与启动", "App Sources & Launch"),
    p2_source_title: ("应用来源预设", "Source Preset"),
    p2_source_desc: ("仅展示桌面图标，或包含开始菜单与商店应用", "Show desktop icons only, or include Start & Store"),
    p2_source_desktop: ("仅桌面", "Desktop Only"),
    p2_source_apps: ("全部应用", "All Apps"),

    p2_uwp_title: ("包含微软商店应用", "Include Microsoft Store Apps"),
    p2_uwp_desc: ("将已安装的 UWP / Store 应用纳入列表与搜索", "Include installed UWP / Store apps in list and search"),
    p2_switch_running_title: ("已运行则切回窗口", "Switch to Running Window"),
    p2_switch_running_desc: (
        "点击普通桌面应用时优先切回已打开的窗口（按住 Shift 点击可强制新开）",
        "Focus an already-open desktop app instead of launching a duplicate (Shift+click forces new)"
    ),

    p2_sec_custom: ("自定义快捷方式", "Custom Shortcuts"),
    p2_add_shortcut: ("添加快捷方式...", "Add Shortcut..."),
    p2_add_link: ("添加链接...", "Add Link..."),
    p2_custom_edit_link: ("编辑链接", "Edit link"),
    p2_badge_link: ("链接", "Link"),
    p2_custom_empty: ("暂无自定义快捷方式", "No custom shortcuts yet"),
    p2_path_ok: ("正常", "OK"),
    p2_path_missing: ("路径失效", "Missing"),
    p2_badge_admin: ("管理员", "Admin"),
    p2_custom_args: ("参数", "Args"),
    p2_custom_dir: ("目录", "Dir"),
    p2_custom_clear_dir: ("清目录", "Clear Dir"),
    p2_run_as_admin_on: ("取消提权", "No Admin"),
    p2_run_as_admin_off: ("管理员", "Admin"),

    p2_sec_folders: ("弹出文件夹与分组", "Popover Folders & Groups"),
    p2_add_folder: ("添加文件夹…", "Add Folder…"),
    p2_folders_empty: ("暂无弹出文件夹或分组", "No popover folders or groups yet"),
    p2_folder_missing: ("缺失", "Missing"),

    p2_sec_hidden: ("已隐藏应用", "Hidden Apps"),
    p2_hidden_empty: ("暂无已隐藏应用", "No hidden apps"),
    p2_restore: ("恢复", "Restore"),
    p2_restore_all: ("全部恢复", "Restore All"),

    p2_sec_aliases: ("搜索别名一览", "Search Aliases"),
    p2_aliases_empty: ("暂无自定义搜索别名；可在应用右键菜单中添加", "No search aliases yet; add from an app's context menu"),
    p2_edit: ("编辑...", "Edit..."),
    p2_clear: ("清空", "Clear"),

    p2_sec_icons: ("自选图标一览", "Custom Icons"),
    p2_icons_empty: ("暂无自选图标；可在应用右键菜单中更换", "No custom icons yet; set one from an app's context menu"),
    p2_restore_default: ("恢复默认", "Restore Default"),

    p2_sec_health: ("路径体检", "Path Health Check"),
    p2_health_title: ("检查并修复失效路径", "Check & Relocate Missing Paths"),
    p2_health_desc: ("复用失效路径体检流程，逐项重定位且不静默删除", "Inspect broken entries and relocate without silent deletion"),
    p2_health_btn: ("检查并修复失效路径...", "Check & Relocate..."),
    p2_recent_title: ("最近启动排序记录", "Recent Launch History"),
    p2_recent_desc: (
        "本地仅以单向哈希保存启动频次用于搜索加权，不含明文路径，也不会随备份导出",
        "Stored locally as one-way hashes for search ranking; never contains paths or exports in backups"
    ),
    p2_recent_btn: ("清空记录", "Clear History"),

    // 页面 3 分组与控件
    p3_sec_visual: ("主题与玻璃效果", "Theme & Glass"),
    p3_theme_title: ("明暗模式", "Color Mode"),
    p3_theme_desc: ("自动跟随背景亮度，或固定浅色 / 深色", "Match wallpaper luminance, or lock Light / Dark"),
    p3_theme_auto: ("自动", "Auto"),
    p3_theme_light: ("浅色", "Light"),
    p3_theme_dark: ("深色", "Dark"),

    p3_density_title: ("面板玻璃效果", "Panel Glass Effect"),
    p3_density_desc: ("极简纯色关闭折射抓屏；不提供任意折射参数滑块", "Minimal disables backdrop capture; no arbitrary sliders"),
    p3_density_minimal: ("极简纯色", "Minimal"),
    p3_density_balanced: ("轻盈", "Balanced"),
    p3_density_crystal: ("晶莹", "Crystal"),

    p3_reflection_title: ("边缘高光强弱", "Edge Highlight"),
    p3_reflection_desc: ("调整玻璃边缘反光与亮边存在感", "Adjust specular rim intensity on glass surfaces"),
    p3_reflection_soft: ("柔和", "Soft"),
    p3_reflection_crystal: ("晶莹", "Crystal"),
    p3_reflection_subtle: ("微光", "Subtle"),

    p3_icon_style_title: ("图标风格", "Icon Style"),
    p3_icon_style_desc: ("统一图标底座形态，或保留原始轮廓", "Unify icon base shape or keep original silhouettes"),
    p3_icon_liquid: ("液态玻璃底座", "Glass Base"),
    p3_icon_squircle: ("圆角方底", "Squircle"),
    p3_icon_original: ("原样", "Original"),

    p3_list_density_title: ("列表密度", "List Density"),
    p3_list_density_desc: (
        "调整主列表与弹出目录的行高和图标尺寸，紧凑档同屏显示更多项",
        "Adjust row height and icon size; Compact fits more items on screen"
    ),
    p3_list_density_cozy: ("舒适", "Cozy"),
    p3_list_density_compact: ("紧凑", "Compact"),

    p3_bubble_title: ("滑动字母气泡", "Letter Scrub Bubble"),
    p3_bubble_desc: ("拖动字母轨时在侧边显示当前定位字母", "Show floating letter indicator while scrubbing the rail"),

    p3_accent_title: ("高亮随壁纸", "Tint Accents to Wallpaper"),
    p3_accent_desc: ("提取壁纸主题色用于强调色与滚动条", "Adapt accent highlights and scrollbar to wallpaper"),

    p3_music_enabled_title: ("顶部音乐脉动带", "Top Music Pulse Strip"),
    p3_music_enabled_desc: ("检测到系统正在播放媒体时在顶部展示极简音乐脉动带", "Show a minimal pulse strip at the top when media is playing"),

    p3_music_spectrum_title: ("音频频谱丝带波浪", "Audio Spectrum Ribbon Wave"),
    p3_music_spectrum_desc: ("按需采集系统输出音频驱动连续丝带波浪（隐藏与节能时自动停采）", "Drive a continuous ribbon wave from on-demand loopback audio (stops when hidden or in power saver)"),

    p3_sec_ambient: ("空桌面欣赏模式", "Desktop Ambient Mode"),
    p3_ambient_title: ("启用空桌面欣赏模式", "Enable Desktop Ambient Mode"),
    p3_ambient_desc: ("纯桌面露出时以无暗幕极简时钟浮现", "Show minimal clock when the desktop is exposed"),
    p3_ambient_pos_title: ("欣赏态位置", "Ambient Position"),
    p3_ambient_pos_desc: (
        "调整空桌面时钟与常用列表的屏幕位置，给壁纸主体留出空间",
        "Place ambient clock & favorites to keep wallpaper subjects clear"
    ),
    p3_ambient_pos_edge: ("同侧", "Same Side"),
    p3_ambient_pos_center: ("居中", "Center"),
    p3_ambient_pos_opposite: ("对侧", "Opposite"),
    p3_clock_only_title: ("纯时钟档", "Clock Only"),
    p3_clock_only_desc: ("仅显示时钟与日期，隐藏常用应用列表", "Show only time and date without favorites list"),
    p3_clock_fmt_title: ("时钟制式", "Clock Format"),
    p3_clock_fmt_desc: ("选择跟随系统区域设置或固定 24h / 12h", "Follow system locale or lock 24h / 12h display"),
    p3_clock_auto: ("跟随系统", "System"),
    p3_clock_24h: ("24 小时制", "24-Hour"),
    p3_clock_12h: ("12 小时制", "12-Hour"),

    p3_sec_runtime: ("刷新、省电与系统", "Refresh, Power & System"),
    p3_live_title: ("动态壁纸玻璃刷新", "Live Wallpaper Refresh"),
    p3_live_desc: ("仅在非极简档位下按固定节拍同步折射背景", "Sync refraction background on a fixed interval"),
    p3_live_off: ("关闭", "Off"),
    p3_live_eco: ("1.5s", "1.5s"),
    p3_live_standard: ("0.85s", "0.85s"),
    p3_live_fast: ("0.5s", "0.5s"),
    p3_live_ultra: ("0.2s", "0.2s"),

    p3_power_title: ("电池与节能自动省电", "Auto Power Saver"),
    p3_power_desc: ("电池放慢刷新、节能临时切极简，绝不改写保存配置", "Throttle on battery and soften in saver without mutating config"),

    p3_autostart_title: ("开机自启", "Start with Windows"),
    p3_autostart_desc: ("系统级只读状态；切换将直接更新开机启动项", "System state; toggling updates the Windows startup entry"),

    p3_lang_title: ("界面语言", "Interface Language"),
    p3_lang_desc: ("选择主面板与设置窗口的界面语言", "Select bilingual copy for panel and settings"),
    p3_lang_auto: ("跟随系统", "System"),
    p3_lang_zh: ("中文", "中文"),
    p3_lang_en: ("English", "English"),

    p3_sec_backup: ("配置备份与迁移", "Config Backup & Migration"),
    p3_backup_desc: ("导出默认不含最近启动记录；导入前自动留底", "Exports omit recent launches; pre-import backup is automatic"),
    p3_backup_portable_note: (
        "当前为便携模式（portable.flag），数据保存在程序旁 data 目录",
        "Portable mode active (portable.flag); data stored in ./data"
    ),
    p3_backup_export: ("导出配置备份...", "Export Backup..."),
    p3_backup_import: ("导入配置备份...", "Import Backup..."),
    p3_backup_restore: ("恢复导入前备份...", "Restore Pre-Import..."),
    p3_dirs_title: ("本地数据与日志目录", "Data & Log Folders"),
    p3_dirs_desc: (
        "快速打开配置数据目录（便携模式对应 data 目录）或日志目录用于迁移与排障",
        "Open the config data folder (or ./data in portable mode) or log folder for migration and troubleshooting"
    ),
    p3_open_data_dir: ("打开数据目录", "Open Data Folder"),
    p3_open_logs_dir: ("打开日志目录", "Open Logs Folder"),

    // 版本与更新卡片
    p3_sec_updates: ("版本与更新", "Version & Updates"),
    p3_updates_auto_title: (
        "自动检查更新（每 24 小时）",
        "Auto-Check for Updates (Every 24 h)"
    ),
    p3_updates_auto_desc: (
        "启动后静默检查 GitHub 发布页，仅发现新版本时提示",
        "Silently check GitHub releases after startup; notify only when an update is available"
    ),
    p3_updates_version_title: ("软件版本", "App Version"),
    p3_updates_check_btn: ("检查更新", "Check for Updates"),
    p3_updates_apply_btn: ("下载并更新", "Download & Update"),
    p3_updates_reveal_btn: ("定位压缩包", "Show in Explorer"),
    p3_updates_releases_btn: ("打开发布页", "Releases Page"),

    // 底部固定栏
    footer_synced: ("已与当前配置同步", "All changes saved"),
    footer_dirty: ("有未保存更改", "Unsaved changes"),
    footer_previewing: ("预览中 · 未保存", "Previewing · Unsaved"),
    footer_preview_stale: ("预览已过期 · 点「预览效果」刷新", "Preview outdated · Click Preview"),
    footer_preview_btn: ("预览效果", "Preview"),
    footer_cancel_btn: ("取消", "Cancel"),
    footer_apply_btn: ("保存并应用", "Apply"),
}

/// 获取指定界面语言的设置面板静态文案表。
pub fn settings_texts(lang: UiLang) -> &'static SettingsTexts {
    match lang {
        UiLang::ZhCn => &ZH_SETTINGS_TEXTS,
        UiLang::EnUs => &EN_SETTINGS_TEXTS,
    }
}

/// 自定义触发区区间只读提示文案（不覆盖用户自定义值）。
pub fn custom_trigger_zone_note(range: [f32; 2], lang: UiLang) -> String {
    let start_pct = (range[0] * 100.0).round().clamp(0.0, 100.0) as i32;
    let end_pct = (range[1] * 100.0).round().clamp(0.0, 100.0) as i32;
    match lang {
        UiLang::ZhCn => format!("当前自定义区间：{start_pct}%–{end_pct}%（未覆盖）"),
        UiLang::EnUs => format!("Current custom range: {start_pct}%-{end_pct}% (preserved)"),
    }
}

/// 自定义悬停毫秒数只读提示文案。
pub fn custom_hover_delay_note(ms: u64, lang: UiLang) -> String {
    match lang {
        UiLang::ZhCn => format!("当前自定义值：{ms}ms（未覆盖）"),
        UiLang::EnUs => format!("Current custom value: {ms}ms (preserved)"),
    }
}

/// 自定义动态刷新间隔只读提示文案。
pub fn custom_live_interval_note(ms: u64, lang: UiLang) -> String {
    match lang {
        UiLang::ZhCn => format!("当前自定义节拍：{ms}ms（未覆盖）"),
        UiLang::EnUs => format!("Current custom interval: {ms}ms (preserved)"),
    }
}

/// 自定义应用来源值只读提示文案。
pub fn custom_source_note(raw_source: &str, lang: UiLang) -> String {
    let shown = raw_source.trim();
    match lang {
        UiLang::ZhCn => format!("当前配置来源：{shown}"),
        UiLang::EnUs => format!("Current source value: {shown}"),
    }
}

/// 全局热键当前键位与冲突状态文案。
pub fn hotkey_status_note(label: &str, conflict: bool, lang: UiLang) -> String {
    match (lang, conflict) {
        (UiLang::ZhCn, true) => format!("当前键位：{label}（冲突）"),
        (UiLang::ZhCn, false) => format!("当前键位：{label}"),
        (UiLang::EnUs, true) => format!("Current: {label} (conflict)"),
        (UiLang::EnUs, false) => format!("Current: {label}"),
    }
}

/// 失效路径体检数量摘要文案。
pub fn missing_paths_badge(count: usize, lang: UiLang) -> String {
    match (lang, count) {
        (UiLang::ZhCn, 0) => "未发现失效路径".to_string(),
        (UiLang::ZhCn, n) => format!("发现 {n} 项失效路径"),
        (UiLang::EnUs, 0) => "No missing paths".to_string(),
        (UiLang::EnUs, 1) => "1 missing path".to_string(),
        (UiLang::EnUs, n) => format!("{n} missing paths"),
    }
}

/// 最近启动哈希记录数量摘要文案。
pub fn recent_launches_badge(count: usize, lang: UiLang) -> String {
    match (lang, count) {
        (UiLang::ZhCn, 0) => "暂无记录".to_string(),
        (UiLang::ZhCn, n) => format!("已记录 {n} 项（仅哈希）"),
        (UiLang::EnUs, 0) => "Empty".to_string(),
        (UiLang::EnUs, 1) => "1 item (hashed)".to_string(),
        (UiLang::EnUs, n) => format!("{n} items (hashed)"),
    }
}

/// 虚拟应用分组成员数量说明。
pub fn app_group_member_count_note(count: usize, lang: UiLang) -> String {
    match (lang, count) {
        (UiLang::ZhCn, n) => format!("应用分组 · {n} 项"),
        (UiLang::EnUs, 1) => "App group · 1 item".to_string(),
        (UiLang::EnUs, n) => format!("App group · {n} items"),
    }
}

/// 自定义快捷方式副标题摘要：原始路径 + 可选参数 + 可选工作目录。
pub fn custom_shortcut_subtitle(
    path: &str,
    args: Option<&str>,
    working_dir: Option<&str>,
    lang: UiLang,
) -> String {
    let mut out = path.to_string();
    if let Some(a) = args.map(str::trim).filter(|s| !s.is_empty()) {
        match lang {
            UiLang::ZhCn => {
                out.push_str(" · 参数: ");
                out.push_str(a);
            }
            UiLang::EnUs => {
                out.push_str(" · Args: ");
                out.push_str(a);
            }
        }
    }
    if let Some(d) = working_dir.map(str::trim).filter(|s| !s.is_empty()) {
        match lang {
            UiLang::ZhCn => {
                out.push_str(" · 目录: ");
                out.push_str(d);
            }
            UiLang::EnUs => {
                out.push_str(" · Dir: ");
                out.push_str(d);
            }
        }
    }
    out
}

/// 松手短缓冲值显示文本。
pub fn format_ms_value(ms: u64, lang: UiLang) -> String {
    match (lang, ms) {
        (UiLang::ZhCn, 0) => "0 ms（关）".to_string(),
        (UiLang::EnUs, 0) => "0 ms (Off)".to_string(),
        (_, n) => format!("{n} ms"),
    }
}

mod updates;
pub use self::updates::{
    update_available_toast, update_error_text, update_fallback_toast, update_status_note,
    update_uptodate_toast,
};
