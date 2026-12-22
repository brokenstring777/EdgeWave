use crate::core::config::{SensitivityPreset, SourcePreset};
use crate::core::i18n::{self, LanguagePref, UiLang};
use crate::core::layout::PanelSide;
use crate::core::logger;
use crate::core::qyin_glass::{GlassDensity, GlassReflection};
use std::mem::size_of;
use std::ptr::null_mut;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    GetSystemMetrics, LoadIconW, LoadImageW, PostMessageW, SetForegroundWindow, TrackPopupMenuEx,
    HICON, HMENU, ICONINFO, IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTCOLOR, MF_CHECKED, MF_GRAYED,
    MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, SM_CXSMICON, SM_CYSMICON, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_NULL,
};

const TRAY_UID: u32 = 1;
const CMD_SHOW: usize = 1001;
const CMD_PAUSE: usize = 1002;
const CMD_TOGGLE_HOTKEY: usize = 1003;
const CMD_CHANGE_HOTKEY: usize = 1004;
const CMD_ADD_FAV: usize = 1005;
const CMD_ADD_PANEL: usize = 1006;
const CMD_ADD_FOLDER: usize = 1007;
const CMD_TOGGLE_GLASS: usize = 1008;
const CMD_TOGGLE_AMBIENT: usize = 1010;
const CMD_TOGGLE_ACCENT: usize = 1011;
const CMD_TOGGLE_UWP: usize = 1012;
const CMD_MODE_DESKTOP: usize = 1017;
const CMD_MODE_APPS: usize = 1018;
const CMD_RESCAN: usize = 1013;
const CMD_OPEN_CONFIG: usize = 1014;
const CMD_AUTOSTART: usize = 1015;
const CMD_EXIT: usize = 1016;
const CMD_UNHIDE_ALL: usize = 1020;
const CMD_DENSITY_MINIMAL: usize = 1030;
const CMD_DENSITY_BALANCED: usize = 1031;
const CMD_DENSITY_CRYSTAL: usize = 1032;
const CMD_REFL_CRYSTAL: usize = 1035;
const CMD_REFL_SOFT: usize = 1036;
const CMD_REFL_SUBTLE: usize = 1037;
const CMD_SIDE_LEFT: usize = 1040;
const CMD_SIDE_RIGHT: usize = 1041;
const CMD_THEME_AUTO: usize = 1045;
const CMD_THEME_LIGHT: usize = 1046;
const CMD_THEME_DARK: usize = 1047;
const CMD_TOGGLE_FULLSCREEN: usize = 1048;
const CMD_OPEN_LOGS_DIR: usize = 1049;
const CMD_TOGGLE_LIVE_BACKDROP: usize = 1050;
const CMD_LANG_AUTO: usize = 1051;
const CMD_LANG_ZH: usize = 1052;
const CMD_LANG_EN: usize = 1053;
const CMD_MONITOR_ALL: usize = 1054;
const CMD_MONITOR_PRIMARY: usize = 1055;
const CMD_SENS_FAST: usize = 1056;
const CMD_SENS_STANDARD: usize = 1057;
const CMD_SENS_GUARDED: usize = 1058;
const CMD_BLACKLIST_TOGGLE_FG: usize = 1059;
const CMD_BLACKLIST_CLEAR: usize = 1060;
const CMD_UNHIDE_BASE: usize = 2000;
const MAX_UNHIDE_MENU_ITEMS: usize = 200;
const CMD_REMOVE_CUSTOM_BASE: usize = 2300;
const MAX_CUSTOM_MENU_ITEMS: usize = 200;
const CMD_BLACKLIST_REMOVE_BASE: usize = 2600;
const MAX_BLACKLIST_MENU_ITEMS: usize = 100;

pub struct TrayMenuState<'a> {
    pub paused: bool,
    pub ignore_fullscreen: bool,
    pub hotkey_enabled: bool,
    pub hotkey_conflict: bool,
    pub hotkey_label: &'a str,
    pub theme_mode: &'a str,
    pub glass_density: GlassDensity,
    pub glass_reflection: GlassReflection,
    pub desktop_ambient: bool,
    pub wallpaper_accent: bool,
    pub live_backdrop_refresh: bool,
    pub liquid_glass_icons: bool,
    pub source_preset: Option<SourcePreset>,
    pub uwp_enabled: bool,
    pub panel_side: PanelSide,
    pub primary_monitor_only: bool,
    pub sensitivity_preset: Option<SensitivityPreset>,
    pub foreground_app_exe: Option<&'a str>,
    pub fullscreen_blacklist: &'a [String],
    pub language_pref: LanguagePref,
    pub ui_lang: UiLang,
    pub autostart_enabled: bool,
    pub hidden_apps: &'a [String],
    pub custom_apps: &'a [(String, bool)],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ShowPanel,
    TogglePause,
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
    ToggleDesktopAmbient,
    ToggleWallpaperAccent,
    ToggleLiveBackdrop,
    SetDesktopMode,
    SetAppsMode,
    ToggleUwp,
    SetSide(PanelSide),
    SetPrimaryMonitorOnly(bool),
    SetSensitivityPreset(SensitivityPreset),
    ToggleForegroundBlacklist,
    RemoveBlacklistItem(usize),
    ClearBlacklist,
    SetLanguage(LanguagePref),
    Rescan,
    OpenConfig,
    OpenLogsDir,
    UnhideApp(usize),
    UnhideAllApps,
    RemoveCustomApp(usize),
    ToggleAutostart,
    Exit,
}

struct MenuGuard(HMENU);

impl Drop for MenuGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 菜单句柄由当前结构体独占，析构时销毁。
            unsafe {
                let _ = DestroyMenu(self.0);
            }
        }
    }
}

struct BitmapGuard(HBITMAP);

impl Drop for BitmapGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 临时 GDI 位图在图标创建完成后立刻释放。
            unsafe {
                let _ = DeleteObject(self.0);
            }
        }
    }
}

/// 纯 Win32 系统托盘图标封装，析构时可靠执行 `NIM_DELETE` 与 `DestroyIcon`。
pub struct TrayIcon {
    hwnd: HWND,
    custom_icon: Option<HICON>,
    added: bool,
}

impl TrayIcon {
    pub fn new(hwnd: HWND, callback_msg: u32, ui_lang: UiLang) -> Self {
        let custom_icon = load_embedded_tray_icon().or_else(create_wave_tray_icon);
        let hicon = custom_icon.unwrap_or_else(|| {
            // SAFETY: 回退加载系统默认应用图标。
            unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() }
        });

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

        // SAFETY: 注册系统托盘图标至当前主窗口。
        let added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
        if !added {
            logger::warn("Shell_NotifyIconW(NIM_ADD) 注册托盘图标失败");
        }
        Self {
            hwnd,
            custom_icon,
            added,
        }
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
        let t = i18n::texts(state.ui_lang);
        // SAFETY: 严格遵循 Win32 规范：SetForegroundWindow -> TrackPopupMenuEx -> PostMessageW(WM_NULL)。
        unsafe {
            let hmenu = CreatePopupMenu().ok()?;
            let guard = MenuGuard(hmenu);

            append_item(guard.0, CMD_SHOW, t.tray_show);
            append_check(guard.0, CMD_PAUSE, t.tray_pause, state.paused);
            append_check(
                guard.0,
                CMD_TOGGLE_FULLSCREEN,
                t.tray_fullscreen_quiet,
                state.ignore_fullscreen,
            );
            let shown_blacklist_count = state
                .fullscreen_blacklist
                .len()
                .min(MAX_BLACKLIST_MENU_ITEMS);
            let quiet_root = state
                .ui_lang
                .tray_quiet_list_root(state.fullscreen_blacklist.len());
            attach_submenu(guard.0, &quiet_root, |sub| {
                populate_quiet_list_submenu(sub, state, shown_blacklist_count);
            });
            let _ = AppendMenuW(guard.0, MF_SEPARATOR, 0, None);

            let hk_text = state.ui_lang.tray_toggle_hotkey(
                state.hotkey_label,
                state.hotkey_enabled && state.hotkey_conflict,
            );
            append_check(guard.0, CMD_TOGGLE_HOTKEY, &hk_text, state.hotkey_enabled);
            append_item(guard.0, CMD_CHANGE_HOTKEY, t.tray_change_hotkey);
            let _ = AppendMenuW(guard.0, MF_SEPARATOR, 0, None);

            append_item(guard.0, CMD_ADD_FAV, t.tray_add_shortcut_favorites);
            append_item(guard.0, CMD_ADD_PANEL, t.tray_add_shortcut_panel);
            append_item(guard.0, CMD_ADD_FOLDER, t.tray_add_folder);
            let shown_custom_count = state.custom_apps.len().min(MAX_CUSTOM_MENU_ITEMS);
            if !state.custom_apps.is_empty() {
                let root_label = state.ui_lang.tray_remove_custom_root(state.custom_apps.len());
                attach_submenu(guard.0, &root_label, |sub| {
                    populate_custom_apps_submenu(
                        sub,
                        state.custom_apps,
                        shown_custom_count,
                        state.ui_lang,
                    );
                });
            }
            let _ = AppendMenuW(guard.0, MF_SEPARATOR, 0, None);

            attach_submenu(guard.0, t.tray_source_submenu, |sub| {
                populate_source_submenu(sub, state);
            });
            attach_submenu(guard.0, t.tray_appearance_submenu, |sub| {
                populate_appearance_submenu(sub, state);
            });
            attach_submenu(guard.0, t.tray_edge_submenu, |sub| {
                populate_edge_submenu(sub, state);
            });
            attach_submenu(guard.0, t.tray_language_submenu, |sub| {
                populate_language_submenu(sub, state.language_pref, state.ui_lang);
            });
            let shown_hidden_count = state.hidden_apps.len().min(MAX_UNHIDE_MENU_ITEMS);
            if !state.hidden_apps.is_empty() {
                let root_label = state.ui_lang.tray_restore_hidden_root(state.hidden_apps.len());
                attach_submenu(guard.0, &root_label, |sub| {
                    populate_hidden_submenu(sub, state.hidden_apps, shown_hidden_count, state.ui_lang);
                });
            }
            let _ = AppendMenuW(guard.0, MF_SEPARATOR, 0, None);

            append_item(guard.0, CMD_RESCAN, t.tray_refresh);
            append_item(guard.0, CMD_OPEN_CONFIG, t.tray_open_config);
            append_item(guard.0, CMD_OPEN_LOGS_DIR, t.tray_open_logs);
            append_check(
                guard.0,
                CMD_AUTOSTART,
                t.tray_autostart,
                state.autostart_enabled,
            );
            let _ = AppendMenuW(guard.0, MF_SEPARATOR, 0, None);
            append_item(guard.0, CMD_EXIT, t.tray_exit);

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);

            let flags = (TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_LEFTALIGN).0;
            let cmd = TrackPopupMenuEx(guard.0, flags, pt.x, pt.y, self.hwnd, None).0 as usize;
            let _ = PostMessageW(self.hwnd, WM_NULL, WPARAM(0), LPARAM(0));
            map_command(
                cmd,
                shown_hidden_count,
                shown_custom_count,
                shown_blacklist_count,
            )
        }
    }
}

/// # Safety
/// `menu` 必须是由 `CreatePopupMenu` 创建且仍有效的菜单句柄。
unsafe fn append_item(menu: HMENU, id: usize, label: &str) {
    let text = HSTRING::from(label);
    let _ = AppendMenuW(menu, MF_STRING, id, PCWSTR(text.as_ptr()));
}

/// # Safety
/// `menu` 必须是由 `CreatePopupMenu` 创建且仍有效的菜单句柄。
unsafe fn append_disabled(menu: HMENU, label: &str) {
    let text = HSTRING::from(label);
    let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, PCWSTR(text.as_ptr()));
}

/// # Safety
/// `menu` 必须是由 `CreatePopupMenu` 创建且仍有效的菜单句柄。
unsafe fn append_check(menu: HMENU, id: usize, label: &str, checked: bool) {
    let flag = MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED };
    let text = HSTRING::from(label);
    let _ = AppendMenuW(menu, flag, id, PCWSTR(text.as_ptr()));
}

/// 创建二级子菜单并挂载到父菜单；挂载失败或中途返回时由 `MenuGuard` 显式调用 `DestroyMenu`，零泄漏。
///
/// # Safety
/// `parent` 必须是由 `CreatePopupMenu` 创建且仍有效的父菜单句柄。
unsafe fn attach_submenu(parent: HMENU, label: &str, build: impl FnOnce(HMENU)) {
    let Ok(sub) = CreatePopupMenu() else {
        logger::warn(&format!("创建托盘子菜单失败: {label}"));
        return;
    };
    let sub_guard = MenuGuard(sub);
    build(sub_guard.0);
    let text = HSTRING::from(label);
    if AppendMenuW(parent, MF_POPUP, sub_guard.0 .0 as usize, PCWSTR(text.as_ptr())).is_ok() {
        // 挂载成功后子菜单所有权移交父菜单，由父菜单 DestroyMenu 时级联释放。
        std::mem::forget(sub_guard);
    } else {
        logger::warn(&format!("挂载托盘子菜单失败: {label}"));
    }
}

/// # Safety
/// `sub` 必须是由 `CreatePopupMenu` 创建且仍有效的子菜单句柄。
unsafe fn populate_source_submenu(sub: HMENU, state: &TrayMenuState<'_>) {
    let t = i18n::texts(state.ui_lang);
    append_check(
        sub,
        CMD_MODE_DESKTOP,
        t.tray_source_desktop,
        state.source_preset == Some(SourcePreset::Desktop),
    );
    append_check(
        sub,
        CMD_MODE_APPS,
        t.tray_source_apps,
        state.source_preset == Some(SourcePreset::Apps),
    );
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    append_check(
        sub,
        CMD_TOGGLE_UWP,
        t.tray_source_uwp,
        state.uwp_enabled,
    );
}

/// # Safety
/// `sub` 必须是由 `CreatePopupMenu` 创建且仍有效的子菜单句柄。
unsafe fn populate_appearance_submenu(sub: HMENU, state: &TrayMenuState<'_>) {
    let t = i18n::texts(state.ui_lang);
    append_check(
        sub,
        CMD_DENSITY_MINIMAL,
        t.tray_density_minimal,
        state.glass_density == GlassDensity::Minimal,
    );
    append_check(
        sub,
        CMD_DENSITY_BALANCED,
        t.tray_density_balanced,
        state.glass_density == GlassDensity::Balanced,
    );
    append_check(
        sub,
        CMD_DENSITY_CRYSTAL,
        t.tray_density_crystal,
        state.glass_density == GlassDensity::Crystal,
    );
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    append_check(
        sub,
        CMD_REFL_CRYSTAL,
        t.tray_reflection_crystal,
        state.glass_reflection == GlassReflection::Crystal,
    );
    append_check(
        sub,
        CMD_REFL_SOFT,
        t.tray_reflection_soft,
        state.glass_reflection == GlassReflection::Soft,
    );
    append_check(
        sub,
        CMD_REFL_SUBTLE,
        t.tray_reflection_subtle,
        state.glass_reflection == GlassReflection::Subtle,
    );
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    let theme_norm = match state.theme_mode.trim().to_ascii_lowercase().as_str() {
        "light" => "light",
        "dark" => "dark",
        _ => "auto",
    };
    append_check(
        sub,
        CMD_THEME_AUTO,
        t.tray_theme_auto,
        theme_norm == "auto",
    );
    append_check(sub, CMD_THEME_LIGHT, t.tray_theme_light, theme_norm == "light");
    append_check(sub, CMD_THEME_DARK, t.tray_theme_dark, theme_norm == "dark");
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    append_check(
        sub,
        CMD_TOGGLE_GLASS,
        t.tray_liquid_glass_icons,
        state.liquid_glass_icons,
    );
    append_check(
        sub,
        CMD_TOGGLE_ACCENT,
        t.tray_wallpaper_accent,
        state.wallpaper_accent,
    );
    append_check(
        sub,
        CMD_TOGGLE_LIVE_BACKDROP,
        t.tray_live_backdrop,
        state.live_backdrop_refresh,
    );
    append_check(
        sub,
        CMD_TOGGLE_AMBIENT,
        t.tray_ambient,
        state.desktop_ambient,
    );
}

/// # Safety
/// `sub` 必须是由 `CreatePopupMenu` 创建且仍有效的子菜单句柄。
unsafe fn populate_edge_submenu(sub: HMENU, state: &TrayMenuState<'_>) {
    let t = i18n::texts(state.ui_lang);
    append_check(
        sub,
        CMD_SIDE_LEFT,
        t.tray_side_left,
        state.panel_side == PanelSide::Left,
    );
    append_check(
        sub,
        CMD_SIDE_RIGHT,
        t.tray_side_right,
        state.panel_side == PanelSide::Right,
    );
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    append_check(
        sub,
        CMD_MONITOR_ALL,
        t.tray_monitor_all,
        !state.primary_monitor_only,
    );
    append_check(
        sub,
        CMD_MONITOR_PRIMARY,
        t.tray_monitor_primary,
        state.primary_monitor_only,
    );
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    append_check(
        sub,
        CMD_SENS_FAST,
        t.tray_sens_fast,
        state.sensitivity_preset == Some(SensitivityPreset::Fast),
    );
    append_check(
        sub,
        CMD_SENS_STANDARD,
        t.tray_sens_standard,
        state.sensitivity_preset == Some(SensitivityPreset::Standard),
    );
    append_check(
        sub,
        CMD_SENS_GUARDED,
        t.tray_sens_guarded,
        state.sensitivity_preset == Some(SensitivityPreset::Guarded),
    );
}

/// # Safety
/// `sub` 必须是由 `CreatePopupMenu` 创建且仍有效的子菜单句柄。
unsafe fn populate_quiet_list_submenu(
    sub: HMENU,
    state: &TrayMenuState<'_>,
    shown_blacklist_count: usize,
) {
    let t = i18n::texts(state.ui_lang);
    if state.foreground_app_exe.is_none() && state.fullscreen_blacklist.is_empty() {
        append_disabled(sub, t.tray_quiet_list_empty_hint);
        return;
    }
    if let Some(fg) = state.foreground_app_exe {
        let silenced = state
            .fullscreen_blacklist
            .iter()
            .any(|e| e.trim().eq_ignore_ascii_case(fg.trim()));
        let label = if silenced {
            state.ui_lang.tray_quiet_remove_fg(fg)
        } else {
            state.ui_lang.tray_quiet_add_fg(fg)
        };
        append_item(sub, CMD_BLACKLIST_TOGGLE_FG, &label);
    }
    if state.foreground_app_exe.is_some() && !state.fullscreen_blacklist.is_empty() {
        let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    }
    for (idx, exe) in state
        .fullscreen_blacklist
        .iter()
        .take(shown_blacklist_count)
        .enumerate()
    {
        let label = state.ui_lang.tray_quiet_remove_item(exe);
        append_item(sub, CMD_BLACKLIST_REMOVE_BASE + idx, &label);
    }
    if !state.fullscreen_blacklist.is_empty() {
        let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
        let clear_label = state
            .ui_lang
            .tray_quiet_clear_all(state.fullscreen_blacklist.len());
        append_item(sub, CMD_BLACKLIST_CLEAR, &clear_label);
    }
}

/// # Safety
/// `sub` 必须是由 `CreatePopupMenu` 创建且仍有效的子菜单句柄。
unsafe fn populate_language_submenu(sub: HMENU, pref: LanguagePref, ui_lang: UiLang) {
    let t = i18n::texts(ui_lang);
    append_check(
        sub,
        CMD_LANG_AUTO,
        t.tray_language_auto,
        pref == LanguagePref::Auto,
    );
    append_check(
        sub,
        CMD_LANG_ZH,
        t.tray_language_zh,
        pref == LanguagePref::ZhCn,
    );
    append_check(
        sub,
        CMD_LANG_EN,
        t.tray_language_en,
        pref == LanguagePref::EnUs,
    );
}

/// # Safety
/// `sub` 必须是由 `CreatePopupMenu` 创建且仍有效的子菜单句柄。
unsafe fn populate_hidden_submenu(
    sub: HMENU,
    hidden_apps: &[String],
    shown_count: usize,
    lang: UiLang,
) {
    for (idx, name) in hidden_apps.iter().take(shown_count).enumerate() {
        let label = lang.tray_restore_item(name);
        append_item(sub, CMD_UNHIDE_BASE + idx, &label);
    }
    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
    let all_label = lang.tray_restore_all(hidden_apps.len());
    append_item(sub, CMD_UNHIDE_ALL, &all_label);
}

/// # Safety
/// `sub` 必须是由 `CreatePopupMenu` 创建且仍有效的子菜单句柄。
unsafe fn populate_custom_apps_submenu(
    sub: HMENU,
    custom_apps: &[(String, bool)],
    shown_count: usize,
    lang: UiLang,
) {
    for (idx, (name, is_missing)) in custom_apps.iter().take(shown_count).enumerate() {
        let label = lang.tray_remove_custom_item(name, *is_missing);
        append_item(sub, CMD_REMOVE_CUSTOM_BASE + idx, &label);
    }
}

fn map_command(
    cmd: usize,
    shown_hidden_count: usize,
    shown_custom_count: usize,
    shown_blacklist_count: usize,
) -> Option<TrayAction> {
    match cmd {
        CMD_SHOW => Some(TrayAction::ShowPanel),
        CMD_PAUSE => Some(TrayAction::TogglePause),
        CMD_TOGGLE_FULLSCREEN => Some(TrayAction::ToggleIgnoreFullscreen),
        CMD_TOGGLE_HOTKEY => Some(TrayAction::ToggleHotkey),
        CMD_CHANGE_HOTKEY => Some(TrayAction::ChangeHotkey),
        CMD_ADD_FAV => Some(TrayAction::AddShortcutToFavorites),
        CMD_ADD_PANEL => Some(TrayAction::AddShortcutToPanel),
        CMD_ADD_FOLDER => Some(TrayAction::AddFolder),
        CMD_THEME_AUTO => Some(TrayAction::SetTheme("auto")),
        CMD_THEME_LIGHT => Some(TrayAction::SetTheme("light")),
        CMD_THEME_DARK => Some(TrayAction::SetTheme("dark")),
        CMD_DENSITY_MINIMAL => Some(TrayAction::SetGlassDensity(GlassDensity::Minimal)),
        CMD_DENSITY_BALANCED => Some(TrayAction::SetGlassDensity(GlassDensity::Balanced)),
        CMD_DENSITY_CRYSTAL => Some(TrayAction::SetGlassDensity(GlassDensity::Crystal)),
        CMD_REFL_CRYSTAL => Some(TrayAction::SetGlassReflection(GlassReflection::Crystal)),
        CMD_REFL_SOFT => Some(TrayAction::SetGlassReflection(GlassReflection::Soft)),
        CMD_REFL_SUBTLE => Some(TrayAction::SetGlassReflection(GlassReflection::Subtle)),
        CMD_TOGGLE_GLASS => Some(TrayAction::ToggleLiquidGlassIcons),
        CMD_TOGGLE_AMBIENT => Some(TrayAction::ToggleDesktopAmbient),
        CMD_TOGGLE_ACCENT => Some(TrayAction::ToggleWallpaperAccent),
        CMD_TOGGLE_LIVE_BACKDROP => Some(TrayAction::ToggleLiveBackdrop),
        CMD_MODE_DESKTOP => Some(TrayAction::SetDesktopMode),
        CMD_MODE_APPS => Some(TrayAction::SetAppsMode),
        CMD_TOGGLE_UWP => Some(TrayAction::ToggleUwp),
        CMD_SIDE_LEFT => Some(TrayAction::SetSide(PanelSide::Left)),
        CMD_SIDE_RIGHT => Some(TrayAction::SetSide(PanelSide::Right)),
        CMD_MONITOR_ALL => Some(TrayAction::SetPrimaryMonitorOnly(false)),
        CMD_MONITOR_PRIMARY => Some(TrayAction::SetPrimaryMonitorOnly(true)),
        CMD_SENS_FAST => Some(TrayAction::SetSensitivityPreset(SensitivityPreset::Fast)),
        CMD_SENS_STANDARD => Some(TrayAction::SetSensitivityPreset(SensitivityPreset::Standard)),
        CMD_SENS_GUARDED => Some(TrayAction::SetSensitivityPreset(SensitivityPreset::Guarded)),
        CMD_BLACKLIST_TOGGLE_FG => Some(TrayAction::ToggleForegroundBlacklist),
        CMD_BLACKLIST_CLEAR => Some(TrayAction::ClearBlacklist),
        CMD_LANG_AUTO => Some(TrayAction::SetLanguage(LanguagePref::Auto)),
        CMD_LANG_ZH => Some(TrayAction::SetLanguage(LanguagePref::ZhCn)),
        CMD_LANG_EN => Some(TrayAction::SetLanguage(LanguagePref::EnUs)),
        CMD_RESCAN => Some(TrayAction::Rescan),
        CMD_OPEN_CONFIG => Some(TrayAction::OpenConfig),
        CMD_OPEN_LOGS_DIR => Some(TrayAction::OpenLogsDir),
        CMD_UNHIDE_ALL => Some(TrayAction::UnhideAllApps),
        c if (CMD_UNHIDE_BASE..CMD_UNHIDE_BASE + shown_hidden_count).contains(&c) => {
            Some(TrayAction::UnhideApp(c - CMD_UNHIDE_BASE))
        }
        c if (CMD_REMOVE_CUSTOM_BASE..CMD_REMOVE_CUSTOM_BASE + shown_custom_count).contains(&c) => {
            Some(TrayAction::RemoveCustomApp(c - CMD_REMOVE_CUSTOM_BASE))
        }
        c if (CMD_BLACKLIST_REMOVE_BASE..CMD_BLACKLIST_REMOVE_BASE + shown_blacklist_count)
            .contains(&c) =>
        {
            Some(TrayAction::RemoveBlacklistItem(c - CMD_BLACKLIST_REMOVE_BASE))
        }
        CMD_AUTOSTART => Some(TrayAction::ToggleAutostart),
        CMD_EXIT => Some(TrayAction::Exit),
        _ => None,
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
            // SAFETY: 释放由 CreateIconIndirect 创建的自定义 HICON。
            unsafe {
                let _ = DestroyIcon(icon);
            }
        }
    }
}

fn write_wide_buf(dst: &mut [u16], text: &str) {
    let cap = dst.len().saturating_sub(1);
    for (slot, ch) in dst.iter_mut().take(cap).zip(text.encode_utf16()) {
        *slot = ch;
    }
}

/// 优先按当前系统托盘小图标物理尺寸加载内置多分辨率图标资源（ID=1），保证高 DPI 下清晰无锯齿。
fn load_embedded_tray_icon() -> Option<HICON> {
    // SAFETY: 传入当前模块句柄与编译期嵌入的图标资源 ID=1；未使用 LR_SHARED，返回句柄由 TrayIcon::drop 调用 DestroyIcon 释放。
    unsafe {
        let hmodule = GetModuleHandleW(None).ok()?;
        let cx = GetSystemMetrics(SM_CXSMICON).max(16);
        let cy = GetSystemMetrics(SM_CYSMICON).max(16);
        let handle = LoadImageW(
            hmodule,
            PCWSTR(std::ptr::without_provenance::<u16>(1)),
            IMAGE_ICON,
            cx,
            cy,
            LR_DEFAULTCOLOR,
        )
        .ok()?;
        if handle.0.is_null() {
            None
        } else {
            Some(HICON(handle.0))
        }
    }
}

/// 程序化生成 32x32 极简波浪徽章托盘图标（无需外部 .ico 文件）。
fn create_wave_tray_icon() -> Option<HICON> {
    const SIZE: i32 = 32;
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -SIZE,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    // SAFETY: 创建 32 位透明 DIB 位图与掩码位图合成 HICON，中间位图由 RAII 自动释放。
    unsafe {
        let mut bits: *mut core::ffi::c_void = null_mut();
        let color_bm = CreateDIBSection(HDC::default(), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let _color_guard = BitmapGuard(color_bm);
        if bits.is_null() {
            return None;
        }

        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u8>(), (SIZE * SIZE * 4) as usize);
        for y in 0..SIZE {
            for x in 0..SIZE {
                let fx = (x as f32 + 0.5) - 16.0;
                let fy = (y as f32 + 0.5) - 16.0;
                let rx = fx.abs() - 7.5;
                let ry = fy.abs() - 7.5;
                let dist = (rx.max(0.0).hypot(ry.max(0.0))) + rx.max(ry).min(0.0) - 6.0;
                let bg_cov = (0.5 - dist).clamp(0.0, 1.0);

                let wave_x = -3.0 + 4.5 * (-(fy * fy) / 48.0).exp();
                let stroke = (1.9 - (fx - wave_x).abs()).clamp(0.0, 1.0);
                let in_vertical = if fy.abs() <= 9.5 { 1.0 } else { 0.0 };
                let wave_cov = stroke * in_vertical;

                let a = (bg_cov * 255.0).round() as u8;
                let t = ((fy + 16.0) / 32.0).clamp(0.0, 1.0);
                let br = 30.0 * (1.0 - t) + 56.0 * t;
                let bg = 64.0 * (1.0 - t) + 122.0 * t;
                let bb = 175.0 * (1.0 - t) + 240.0 * t;

                let r = (br * (1.0 - wave_cov) + 245.0 * wave_cov).round() as u8;
                let g = (bg * (1.0 - wave_cov) + 250.0 * wave_cov).round() as u8;
                let b = (bb * (1.0 - wave_cov) + 255.0 * wave_cov).round() as u8;

                let idx = ((y * SIZE + x) * 4) as usize;
                pixels[idx] = b;
                pixels[idx + 1] = g;
                pixels[idx + 2] = r;
                pixels[idx + 3] = a;
            }
        }

        let mask_bm = CreateBitmap(SIZE, SIZE, 1, 1, None);
        let _mask_guard = BitmapGuard(mask_bm);
        let info = ICONINFO {
            fIcon: BOOL(1),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bm,
            hbmColor: color_bm,
        };
        CreateIconIndirect(&info).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_command_covers_submenus_and_hidden_bounds() {
        assert_eq!(
            map_command(CMD_DENSITY_MINIMAL, 0, 0, 0),
            Some(TrayAction::SetGlassDensity(GlassDensity::Minimal))
        );
        assert_eq!(
            map_command(CMD_DENSITY_BALANCED, 0, 0, 0),
            Some(TrayAction::SetGlassDensity(GlassDensity::Balanced))
        );
        assert_eq!(
            map_command(CMD_DENSITY_CRYSTAL, 0, 0, 0),
            Some(TrayAction::SetGlassDensity(GlassDensity::Crystal))
        );
        assert_eq!(
            map_command(CMD_REFL_CRYSTAL, 0, 0, 0),
            Some(TrayAction::SetGlassReflection(GlassReflection::Crystal))
        );
        assert_eq!(
            map_command(CMD_REFL_SOFT, 0, 0, 0),
            Some(TrayAction::SetGlassReflection(GlassReflection::Soft))
        );
        assert_eq!(
            map_command(CMD_REFL_SUBTLE, 0, 0, 0),
            Some(TrayAction::SetGlassReflection(GlassReflection::Subtle))
        );
        assert_eq!(
            map_command(CMD_SIDE_LEFT, 0, 0, 0),
            Some(TrayAction::SetSide(PanelSide::Left))
        );
        assert_eq!(
            map_command(CMD_SIDE_RIGHT, 0, 0, 0),
            Some(TrayAction::SetSide(PanelSide::Right))
        );
        assert_eq!(
            map_command(CMD_MONITOR_ALL, 0, 0, 0),
            Some(TrayAction::SetPrimaryMonitorOnly(false))
        );
        assert_eq!(
            map_command(CMD_MONITOR_PRIMARY, 0, 0, 0),
            Some(TrayAction::SetPrimaryMonitorOnly(true))
        );
        assert_eq!(
            map_command(CMD_SENS_FAST, 0, 0, 0),
            Some(TrayAction::SetSensitivityPreset(SensitivityPreset::Fast))
        );
        assert_eq!(
            map_command(CMD_SENS_STANDARD, 0, 0, 0),
            Some(TrayAction::SetSensitivityPreset(SensitivityPreset::Standard))
        );
        assert_eq!(
            map_command(CMD_SENS_GUARDED, 0, 0, 0),
            Some(TrayAction::SetSensitivityPreset(SensitivityPreset::Guarded))
        );
        assert_eq!(
            map_command(CMD_BLACKLIST_TOGGLE_FG, 0, 0, 0),
            Some(TrayAction::ToggleForegroundBlacklist)
        );
        assert_eq!(
            map_command(CMD_BLACKLIST_CLEAR, 0, 0, 0),
            Some(TrayAction::ClearBlacklist)
        );
        assert_eq!(map_command(CMD_THEME_AUTO, 0, 0, 0), Some(TrayAction::SetTheme("auto")));
        assert_eq!(map_command(CMD_THEME_LIGHT, 0, 0, 0), Some(TrayAction::SetTheme("light")));
        assert_eq!(map_command(CMD_THEME_DARK, 0, 0, 0), Some(TrayAction::SetTheme("dark")));
        assert_eq!(
            map_command(CMD_TOGGLE_FULLSCREEN, 0, 0, 0),
            Some(TrayAction::ToggleIgnoreFullscreen)
        );
        assert_eq!(
            map_command(CMD_OPEN_LOGS_DIR, 0, 0, 0),
            Some(TrayAction::OpenLogsDir)
        );
        assert_eq!(
            map_command(CMD_TOGGLE_LIVE_BACKDROP, 0, 0, 0),
            Some(TrayAction::ToggleLiveBackdrop)
        );
        assert_eq!(
            map_command(CMD_LANG_AUTO, 0, 0, 0),
            Some(TrayAction::SetLanguage(LanguagePref::Auto))
        );
        assert_eq!(
            map_command(CMD_LANG_ZH, 0, 0, 0),
            Some(TrayAction::SetLanguage(LanguagePref::ZhCn))
        );
        assert_eq!(
            map_command(CMD_LANG_EN, 0, 0, 0),
            Some(TrayAction::SetLanguage(LanguagePref::EnUs))
        );
        assert_eq!(
            map_command(CMD_UNHIDE_BASE, 2, 0, 0),
            Some(TrayAction::UnhideApp(0))
        );
        assert_eq!(
            map_command(CMD_UNHIDE_BASE + 1, 2, 0, 0),
            Some(TrayAction::UnhideApp(1))
        );
        assert_eq!(map_command(CMD_UNHIDE_BASE + 2, 2, 0, 0), None);
        assert_eq!(
            map_command(CMD_UNHIDE_ALL, 2, 0, 0),
            Some(TrayAction::UnhideAllApps)
        );
    }

    #[test]
    fn map_command_covers_remove_custom_and_blacklist_bounds_without_overlap() {
        const { assert!(CMD_UNHIDE_BASE + MAX_UNHIDE_MENU_ITEMS <= CMD_REMOVE_CUSTOM_BASE) };
        const { assert!(CMD_REMOVE_CUSTOM_BASE + MAX_CUSTOM_MENU_ITEMS <= CMD_BLACKLIST_REMOVE_BASE) };
        assert_eq!(map_command(CMD_REMOVE_CUSTOM_BASE, 0, 0, 0), None);
        assert_eq!(
            map_command(CMD_REMOVE_CUSTOM_BASE - 1, MAX_UNHIDE_MENU_ITEMS, MAX_CUSTOM_MENU_ITEMS, 0),
            None
        );
        assert_eq!(
            map_command(CMD_UNHIDE_BASE + MAX_UNHIDE_MENU_ITEMS - 1, MAX_UNHIDE_MENU_ITEMS, MAX_CUSTOM_MENU_ITEMS, 0),
            Some(TrayAction::UnhideApp(MAX_UNHIDE_MENU_ITEMS - 1))
        );
        assert_eq!(
            map_command(CMD_REMOVE_CUSTOM_BASE, MAX_UNHIDE_MENU_ITEMS, MAX_CUSTOM_MENU_ITEMS, 0),
            Some(TrayAction::RemoveCustomApp(0))
        );
        assert_eq!(
            map_command(CMD_REMOVE_CUSTOM_BASE + 1, 2, 2, 0),
            Some(TrayAction::RemoveCustomApp(1))
        );
        assert_eq!(map_command(CMD_REMOVE_CUSTOM_BASE + 2, 2, 2, 0), None);
        assert_eq!(
            map_command(CMD_REMOVE_CUSTOM_BASE + MAX_CUSTOM_MENU_ITEMS - 1, 0, MAX_CUSTOM_MENU_ITEMS, 0),
            Some(TrayAction::RemoveCustomApp(MAX_CUSTOM_MENU_ITEMS - 1))
        );
        assert_eq!(
            map_command(CMD_REMOVE_CUSTOM_BASE + MAX_CUSTOM_MENU_ITEMS, 0, MAX_CUSTOM_MENU_ITEMS, 0),
            None
        );
        assert_eq!(map_command(CMD_BLACKLIST_REMOVE_BASE, 0, 0, 0), None);
        assert_eq!(
            map_command(CMD_BLACKLIST_REMOVE_BASE - 1, 0, MAX_CUSTOM_MENU_ITEMS, MAX_BLACKLIST_MENU_ITEMS),
            None
        );
        assert_eq!(
            map_command(CMD_BLACKLIST_REMOVE_BASE, 0, 0, 2),
            Some(TrayAction::RemoveBlacklistItem(0))
        );
        assert_eq!(
            map_command(CMD_BLACKLIST_REMOVE_BASE + 1, 0, 0, 2),
            Some(TrayAction::RemoveBlacklistItem(1))
        );
        assert_eq!(map_command(CMD_BLACKLIST_REMOVE_BASE + 2, 0, 0, 2), None);
        assert_eq!(
            map_command(CMD_BLACKLIST_REMOVE_BASE + MAX_BLACKLIST_MENU_ITEMS - 1, 0, 0, MAX_BLACKLIST_MENU_ITEMS),
            Some(TrayAction::RemoveBlacklistItem(MAX_BLACKLIST_MENU_ITEMS - 1))
        );
        assert_eq!(
            map_command(CMD_BLACKLIST_REMOVE_BASE + MAX_BLACKLIST_MENU_ITEMS, 0, 0, MAX_BLACKLIST_MENU_ITEMS),
            None
        );
    }
}
