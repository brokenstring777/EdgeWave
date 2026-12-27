//! `UiLang` 动态文案方法（零 `unsafe` / 零 `windows::`）。

use super::{texts, truncate_chars, UiLang};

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
            Self::ZhCn => format!("✓ 移出分组: {}", truncate_chars(group_name, 8)),
            Self::EnUs => format!("✓ Remove: {}", truncate_chars(group_name, 10)),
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
