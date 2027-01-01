mod commands;
mod icon;
mod menu;
#[cfg(test)]
mod tests;

use crate::core::config::{
    LiveBackdropIntervalPreset, SensitivityPreset, SourcePreset, TriggerZonePreset,
};
use crate::core::i18n::{self, LanguagePref, UiLang};
use crate::core::ambient_clock::AmbientClockFormat;
use crate::core::layout::PanelSide;
use crate::core::logger;
use crate::core::qyin_glass::{GlassDensity, GlassReflection};
use std::mem::size_of;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, LoadIconW, HICON, IDI_APPLICATION};

const TRAY_UID: u32 = 1;

pub struct TrayMenuState<'a> {
    /// 手动长期暂停（复选框状态）；临时暂停由 `temp_pause_remaining_minutes` 表达。
    pub paused: bool,
    /// 临时暂停剩余分钟数（向上取整、至少 1）；`None` 时显示「暂停 30 分钟」。
    pub temp_pause_remaining_minutes: Option<u64>,
    pub ignore_fullscreen: bool,
    pub hotkey_enabled: bool,
    pub hotkey_conflict: bool,
    pub hotkey_label: &'a str,
    pub theme_mode: &'a str,
    pub glass_density: GlassDensity,
    pub glass_reflection: GlassReflection,
    pub desktop_ambient: bool,
    pub ambient_clock_only: bool,
    pub ambient_clock_format: AmbientClockFormat,
    pub wallpaper_accent: bool,
    pub live_backdrop_refresh: bool,
    pub live_backdrop_interval_preset: Option<LiveBackdropIntervalPreset>,
    /// 「电池与节能自动省电」总开关勾选状态。
    pub auto_power_saver: bool,
    pub liquid_glass_icons: bool,
    pub rail_scrub_bubble: bool,
    pub source_preset: Option<SourcePreset>,
    pub uwp_enabled: bool,
    pub panel_side: PanelSide,
    pub primary_monitor_only: bool,
    pub sensitivity_preset: Option<SensitivityPreset>,
    pub trigger_zone_preset: Option<TriggerZonePreset>,
    pub foreground_app_exe: Option<&'a str>,
    pub fullscreen_blacklist: &'a [String],
    pub language_pref: LanguagePref,
    pub ui_lang: UiLang,
    pub autostart_enabled: bool,
    pub has_pre_import_backup: bool,
    pub hidden_apps: &'a [String],
    pub custom_apps: &'a [(String, bool)],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ShowPanel,
    TogglePause,
    ToggleTemporaryPause,
    ToggleIgnoreFullscreen,
    ToggleHotkey,
    ChangeHotkey,
    AddShortcutToFavorites,
    AddShortcutToPanel,
    AddFolder,
    SetTheme(&'static str),
    SetGlassDensity(GlassDensity),
    SetGlassReflection(GlassReflection),
    ToggleLiquidGlassIcons,
    ToggleRailScrubBubble,
    ToggleDesktopAmbient,
    ToggleAmbientClockOnly,
    SetAmbientClockFormat(AmbientClockFormat),
    ToggleWallpaperAccent,
    SetLiveBackdropMode(Option<LiveBackdropIntervalPreset>),
    ToggleAutoPowerSaver,
    SetDesktopMode,
    SetAppsMode,
    ToggleUwp,
    SetSide(PanelSide),
    SetPrimaryMonitorOnly(bool),
    SetSensitivityPreset(SensitivityPreset),
    SetTriggerZonePreset(TriggerZonePreset),
    ToggleForegroundBlacklist,
    RemoveBlacklistItem(usize),
    ClearBlacklist,
    SetLanguage(LanguagePref),
    Rescan,
    OpenConfig,
    OpenLogsDir,
    ExportConfigBackup,
    ImportConfigBackup,
    RestorePreImportBackup,
    CheckMissingPaths,
    UnhideApp(usize),
    UnhideAllApps,
    RemoveCustomApp(usize),
    ToggleAutostart,
    OpenSettings,
    CheckUpdates,
    Exit,
}

/// 纯 Win32 系统托盘图标封装，析构时可靠执行 `NIM_DELETE` 与 `DestroyIcon`。
pub struct TrayIcon {
    hwnd: HWND,
    callback_msg: u32,
    custom_icon: Option<HICON>,
    added: bool,
}

impl TrayIcon {
    pub fn new(hwnd: HWND, callback_msg: u32, ui_lang: UiLang) -> Self {
        let custom_icon = icon::load_embedded_tray_icon().or_else(icon::create_wave_tray_icon);
        let hicon = custom_icon.unwrap_or_else(|| {
            // SAFETY: 回退加载系统默认应用图标。
            unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() }
        });
        let added = register_notify_icon(hwnd, callback_msg, hicon, ui_lang);
        if !added {
            logger::warn("Shell_NotifyIconW(NIM_ADD) 注册托盘图标失败");
        }
        Self {
            hwnd,
            callback_msg,
            custom_icon,
            added,
        }
    }

    /// Explorer 重启（TaskbarCreated）后重建托盘图标：先 NIM_ADD，失败再回退 NIM_MODIFY。
    pub fn re_register(&mut self, ui_lang: UiLang) -> bool {
        let new_icon = icon::load_embedded_tray_icon().or_else(icon::create_wave_tray_icon);
        let mut replaced_old = None;
        let hicon = match new_icon {
            Some(new_icon) => {
                replaced_old = self.custom_icon.replace(new_icon);
                new_icon
            }
            None => self.custom_icon.unwrap_or_else(|| {
                // SAFETY: 回退加载系统默认应用图标。
                unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() }
            }),
        };
        let added = register_notify_icon(self.hwnd, self.callback_msg, hicon, ui_lang);
        let modified = if added {
            false
        } else {
            let nid = notify_icon_data(self.hwnd, self.callback_msg, hicon, ui_lang);
            // SAFETY: 旧图标仍在时以相同的 NIF_MESSAGE | NIF_ICON | NIF_TIP 更新绑定。
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid).as_bool() }
        };
        if let Some(old) = replaced_old {
            // SAFETY: Shell_NotifyIconW 调用完成后再释放被替换下来的旧 HICON。
            unsafe {
                let _ = DestroyIcon(old);
            }
        }
        // 保持粘性：一旦注册成功过，后续重建失败也不得清除标记，
        // 否则 `Drop` 会跳过 `NIM_DELETE`，在 Shell 侧残留幽灵托盘图标条目。
        self.added = self.added || added || modified;
        if self.added {
            logger::info("TaskbarCreated 后已自动重建系统托盘图标");
        } else {
            logger::warn("TaskbarCreated 后重建系统托盘图标失败");
        }
        self.added
    }

    pub fn update_tooltip(&self, ui_lang: UiLang) {
        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_UID,
            uFlags: NIF_TIP,
            ..Default::default()
        };
        write_wide_buf(&mut nid.szTip, i18n::texts(ui_lang).tray_tooltip);
        // SAFETY: 更新已注册托盘图标的悬停提示文本，不改变图标或回调绑定。
        let updated = unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid).as_bool() };
        if !updated {
            logger::warn("Shell_NotifyIconW(NIM_MODIFY) 更新托盘提示失败");
        }
    }

    pub fn show_context_menu(&self, state: &TrayMenuState<'_>) -> Option<TrayAction> {
        menu::show_context_menu(self.hwnd, state)
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        if self.added {
            let nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: TRAY_UID,
                ..Default::default()
            };
            // SAFETY: 退出时注销托盘图标，避免任务栏残留幽灵图标。
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
        }
        if let Some(icon) = self.custom_icon.take() {
            // SAFETY: 释放由 CreateIconIndirect 或 LoadImageW 创建的自定义 HICON。
            unsafe {
                let _ = DestroyIcon(icon);
            }
        }
    }
}

fn notify_icon_data(hwnd: HWND, callback_msg: u32, hicon: HICON, ui_lang: UiLang) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: callback_msg,
        hIcon: hicon,
        ..Default::default()
    };
    write_wide_buf(&mut nid.szTip, i18n::texts(ui_lang).tray_tooltip);
    nid
}

fn register_notify_icon(hwnd: HWND, callback_msg: u32, hicon: HICON, ui_lang: UiLang) -> bool {
    let nid = notify_icon_data(hwnd, callback_msg, hicon, ui_lang);
    // SAFETY: 注册系统托盘图标至当前主窗口。
    unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() }
}

fn write_wide_buf(dst: &mut [u16], text: &str) {
    let cap = dst.len().saturating_sub(1);
    for (slot, ch) in dst.iter_mut().take(cap).zip(text.encode_utf16()) {
        *slot = ch;
    }
}
