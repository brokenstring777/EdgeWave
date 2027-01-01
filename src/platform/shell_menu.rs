use crate::core::i18n::{self, UiLang};
use crate::core::logger;
use crate::platform::app_scanner::{clean_launch_display_name, localized_display_name};
use std::cell::RefCell;
use std::mem::size_of;
use std::path::Path;
use windows::core::{w, HSTRING, Interface, PCSTR, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    BHID_SFUIObject, FileOpenDialog, IContextMenu, IContextMenu2, IContextMenu3,
    IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, CMF_NORMAL, CMINVOKECOMMANDINFO,
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NODEREFERENCELINKS, FOS_PATHMUSTEXIST,
    FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreatePopupMenu, DestroyMenu, GetCursorPos, PostMessageW, SetForegroundWindow,
    TrackPopupMenuEx, HMENU, SW_SHOWNORMAL, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TPM_TOPALIGN, WM_DRAWITEM, WM_INITMENUPOPUP, WM_MEASUREITEM, WM_MENUCHAR, WM_NULL,
};

const CMD_SHELL_BASE: u32 = 1;
const CMD_SHELL_MAX: u32 = 0x7000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellMenuOutcome {
    Executed,
    Cancelled,
    Failed,
}

struct MenuGuard(HMENU);

impl Drop for MenuGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 菜单由当前结构体独占，析构时销毁。
            unsafe {
                let _ = DestroyMenu(self.0);
            }
        }
    }
}

struct ActiveShellMenu {
    cm3: Option<IContextMenu3>,
    cm2: Option<IContextMenu2>,
}

thread_local! {
    // 已使用 const {} 初始化；clippy 1.100 在新 std thread_local! 宏展开下对该写法误报 missing_const_for_thread_local。
    #[allow(clippy::missing_const_for_thread_local)]
    static ACTIVE_SHELL_MENU: RefCell<Option<ActiveShellMenu>> = const { RefCell::new(None) };
}

struct ActiveShellMenuGuard;

impl ActiveShellMenuGuard {
    fn install(cm: &IContextMenu) -> Self {
        let active = ActiveShellMenu {
            cm3: cm.cast::<IContextMenu3>().ok(),
            cm2: cm.cast::<IContextMenu2>().ok(),
        };
        ACTIVE_SHELL_MENU.with(|cell| {
            *cell.borrow_mut() = Some(active);
        });
        Self
    }
}

impl Drop for ActiveShellMenuGuard {
    fn drop(&mut self) {
        ACTIVE_SHELL_MENU.with(|cell| {
            let _ = cell.borrow_mut().take();
        });
    }
}

fn is_shell_menu_forward_msg(msg: u32) -> bool {
    matches!(
        msg,
        WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR
    )
}

fn default_handled_lresult(msg: u32) -> LRESULT {
    match msg {
        WM_DRAWITEM | WM_MEASUREITEM => LRESULT(1),
        _ => LRESULT(0),
    }
}

/// 供窗口过程调用的安全边界：仅转发原生右键菜单的 4 类消息，未处理时返回 `None` 回退 `DefWindowProcW`。
pub(crate) unsafe fn handle_shell_menu_message(
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> Option<LRESULT> {
    if !is_shell_menu_forward_msg(msg) {
        return None;
    }
    // 极短 try_borrow 作用域内 clone 出接口后立即释放 RefCell 借用，严禁跨 COM 调用持有借用（防壳扩展泵消息重入 panic）。
    let (cm3, cm2) = ACTIVE_SHELL_MENU.with(|cell| {
        if let Ok(borrow) = cell.try_borrow() {
            if let Some(active) = borrow.as_ref() {
                return (active.cm3.clone(), active.cm2.clone());
            }
        }
        (None, None)
    });
    if let Some(cm3) = cm3 {
        let mut lres = default_handled_lresult(msg);
        // SAFETY: 仅在 TrackPopupMenuEx 活跃期间安装，克隆出的 COM 引用保证调用期存活。
        if cm3.HandleMenuMsg2(msg, wparam, lparam, Some(&mut lres)).is_ok() {
            return Some(lres);
        }
    }
    if let Some(cm2) = cm2 {
        // SAFETY: 同上，WM_MENUCHAR 不经 IContextMenu2::HandleMenuMsg 转发（避免 MNC_* 返回值歧义）。
        if msg != WM_MENUCHAR && cm2.HandleMenuMsg(msg, wparam, lparam).is_ok() {
            return Some(default_handled_lresult(msg));
        }
    }
    None
}

/// 启用 Windows 10/11 原生深色右键菜单支持（让托盘菜单与“更多系统选项”二级原生菜单也呈暗色外观）。
pub fn enable_dark_native_menus() {
    type SetPreferredAppModeFn = unsafe extern "system" fn(i32) -> i32;
    type FlushMenuThemesFn = unsafe extern "system" fn();

    // SAFETY: 仅从 System32 加载系统自带 uxtheme.dll 并按 Windows 1903+ 稳定序数启用 AllowDark(1)。
    // 若旧版系统不含该导出则安全跳过，绝不崩溃。
    unsafe {
        let Ok(hmod) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else {
            return;
        };
        if let Some(proc_mode) = GetProcAddress(hmod, PCSTR(135usize as *const u8)) {
            let set_mode: SetPreferredAppModeFn = std::mem::transmute(proc_mode);
            let _ = set_mode(1); // AllowDark
        }
        if let Some(proc_flush) = GetProcAddress(hmod, PCSTR(136usize as *const u8)) {
            let flush: FlushMenuThemesFn = std::mem::transmute(proc_flush);
            flush();
        }
    }
}

/// 弹出完整 Windows 原生 Shell 右键菜单（作为自绘磨砂菜单底部「更多系统选项 ▸」的一键入口）。
/// 返回 [`ShellMenuOutcome`] 区分命令已执行（建议刷新）、用户取消（不刷新）与桥接失败（提示错误且不刷新）。
pub fn show_native_shell_menu(hwnd: HWND, target_path: &str) -> ShellMenuOutcome {
    // SAFETY: 在主 STA 线程调用 Shell IContextMenu 与标准 Win32 TrackPopupMenuEx。
    unsafe {
        let hmenu = match CreatePopupMenu() {
            Ok(h) => h,
            Err(err) => {
                logger::warn(&format!(
                    "创建系统右键菜单失败 ({}): {err}",
                    logger::redact_path(target_path)
                ));
                return ShellMenuOutcome::Failed;
            }
        };
        let guard = MenuGuard(hmenu);

        let item: IShellItem = match SHCreateItemFromParsingName(&HSTRING::from(target_path), None) {
            Ok(it) => it,
            Err(err) => {
                logger::warn(&format!(
                    "解析系统右键目标 ShellItem 失败 ({}): {err}",
                    logger::redact_path(target_path)
                ));
                return ShellMenuOutcome::Failed;
            }
        };
        let cm: IContextMenu = match item.BindToHandler(None, &BHID_SFUIObject) {
            Ok(handler) => handler,
            Err(err) => {
                logger::warn(&format!(
                    "绑定系统 IContextMenu 失败 ({}): {err}",
                    logger::redact_path(target_path)
                ));
                return ShellMenuOutcome::Failed;
            }
        };

        if let Err(err) = cm.QueryContextMenu(guard.0, 0, CMD_SHELL_BASE, CMD_SHELL_MAX, CMF_NORMAL) {
            logger::warn(&format!(
                "填充系统右键菜单失败 ({}): {err}",
                logger::redact_path(target_path)
            ));
            return ShellMenuOutcome::Failed;
        }

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        if !SetForegroundWindow(hwnd).as_bool() {
            logger::warn(&format!(
                "原生右键菜单置前窗口失败，继续尝试弹出 ({})",
                logger::redact_path(target_path)
            ));
        }

        let flags = (TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_TOPALIGN).0;
        let selected = {
            let _forward_guard = ActiveShellMenuGuard::install(&cm);
            let sel = TrackPopupMenuEx(guard.0, flags, pt.x, pt.y, hwnd, None).0 as u32;
            drop(_forward_guard);
            sel
        };
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));

        if !(CMD_SHELL_BASE..=CMD_SHELL_MAX).contains(&selected) {
            return ShellMenuOutcome::Cancelled;
        }
        let offset = (selected - CMD_SHELL_BASE) as usize;
        let info = CMINVOKECOMMANDINFO {
            cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
            hwnd,
            lpVerb: PCSTR(offset as *const u8),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        match cm.InvokeCommand(&info) {
            Ok(()) => ShellMenuOutcome::Executed,
            Err(err) => {
                logger::warn(&format!(
                    "执行系统右键菜单命令失败 ({}): {err}",
                    logger::redact_path(target_path)
                ));
                ShellMenuOutcome::Failed
            }
        }
    }
}

/// 弹出 Windows 原生文件选择器，允许用户选择任意 `.lnk`、`.exe`、`.url` 或常用文件添加到面板 / ★ 常用。
/// 使用 `FOS_NODEREFERENCELINKS` 保留快捷方式本身路径。
pub fn pick_shortcut_file(owner: HWND, lang: UiLang) -> Option<(String, String)> {
    let t = i18n::texts(lang);
    // SAFETY: 在主 STA 线程实例化 IFileOpenDialog，选择结果通过 CoTaskMemFree 释放。
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let title = HSTRING::from(t.picker_shortcut_title);
        let _ = dialog.SetTitle(PCWSTR(title.as_ptr()));
        let shortcut_filter = HSTRING::from(t.picker_shortcut_filter);
        let all_filter = HSTRING::from(t.picker_all_files);
        let filters = [
            COMDLG_FILTERSPEC {
                pszName: PCWSTR(shortcut_filter.as_ptr()),
                pszSpec: w!("*.lnk;*.exe;*.url"),
            },
            COMDLG_FILTERSPEC {
                pszName: PCWSTR(all_filter.as_ptr()),
                pszSpec: w!("*.*"),
            },
        ];
        let _ = dialog.SetFileTypes(&filters);
        let _ = dialog.SetOptions(FOS_FILEMUSTEXIST | FOS_NODEREFERENCELINKS);

        if dialog.Show(owner).is_err() {
            return None;
        }
        let item = dialog.GetResult().ok()?;
        let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0.cast()));
        let path = path?;

        let p = Path::new(&path);
        let raw_display = localized_display_name(&path).unwrap_or_else(|| {
            p.file_stem()
                .or_else(|| p.file_name())
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.clone())
        });
        let display_name = clean_launch_display_name(p, p.is_dir(), &raw_display);
        Some((display_name, path))
    }
}

/// 原生文件选择器：为应用挑选自选图标（仅 `.png` / `.ico` / `.exe`），返回完整路径。
pub fn pick_custom_icon_file(owner: HWND, lang: UiLang) -> Option<String> {
    let t = i18n::texts(lang);
    // SAFETY: 在主 STA 线程实例化 IFileOpenDialog，返回的 PWSTR 通过 CoTaskMemFree 释放。
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let title = HSTRING::from(t.picker_custom_icon_title);
        let _ = dialog.SetTitle(PCWSTR(title.as_ptr()));
        let filter_name = HSTRING::from(t.picker_custom_icon_filter);
        let filters = [COMDLG_FILTERSPEC {
            pszName: PCWSTR(filter_name.as_ptr()),
            pszSpec: w!("*.png;*.ico;*.exe"),
        }];
        let _ = dialog.SetFileTypes(&filters);
        let _ = dialog.SetOptions(
            FOS_FILEMUSTEXIST | FOS_NODEREFERENCELINKS | FOS_FORCEFILESYSTEM,
        );
        if dialog.Show(owner).is_err() {
            return None;
        }
        let item = dialog.GetResult().ok()?;
        let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0.cast()));
        path
    }
}

/// 弹出 Windows 原生文件夹选择器（`FOS_PICKFOLDERS`），允许用户自由添加任意常用文件夹到 ★ 收藏区。
pub fn pick_folder(owner: HWND, lang: UiLang) -> Option<(String, String)> {
    let t = i18n::texts(lang);
    // SAFETY: 在主 STA 线程实例化 IFileOpenDialog，返回的 PWSTR 通过 CoTaskMemFree 成对释放。
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let title = HSTRING::from(t.picker_folder_title);
        let _ = dialog.SetTitle(PCWSTR(title.as_ptr()));
        let _ = dialog.SetOptions(FOS_PICKFOLDERS | FOS_PATHMUSTEXIST | FOS_FORCEFILESYSTEM);

        if dialog.Show(owner).is_err() {
            return None;
        }
        let item = dialog.GetResult().ok()?;
        let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0.cast()));
        let path = path?;

        let display_name = localized_display_name(&path).unwrap_or_else(|| {
            Path::new(&path)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.clone())
        });
        Some((display_name, path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_shell_menu_forward_msg_matches_exactly_four_messages() {
        for msg in [WM_INITMENUPOPUP, WM_DRAWITEM, WM_MEASUREITEM, WM_MENUCHAR] {
            assert!(is_shell_menu_forward_msg(msg), "msg={msg} 应被转发");
        }
        for msg in [
            0u32,
            1,
            WM_NULL,
            0x0010,
            0x0100,
            0x0111,
            0x0201,
            0x0202,
            0x0113,
            u32::MAX,
        ] {
            assert!(!is_shell_menu_forward_msg(msg), "msg={msg:#x} 不应被转发");
        }
    }

    #[test]
    fn default_handled_lresult_matches_draw_measure_vs_other() {
        assert_eq!(default_handled_lresult(WM_DRAWITEM), LRESULT(1));
        assert_eq!(default_handled_lresult(WM_MEASUREITEM), LRESULT(1));
        assert_eq!(default_handled_lresult(WM_INITMENUPOPUP), LRESULT(0));
        assert_eq!(default_handled_lresult(WM_MENUCHAR), LRESULT(0));
    }

    #[test]
    fn handle_shell_menu_message_returns_none_without_active_menu() {
        // 测试线程未安装 ActiveShellMenuGuard，ACTIVE_SHELL_MENU 为空。
        for msg in [WM_INITMENUPOPUP, WM_DRAWITEM, WM_MEASUREITEM, WM_MENUCHAR, WM_NULL] {
            // SAFETY: 无活跃菜单时不接触任何 COM 对象即返回 None，可安全调用。
            let got = unsafe { handle_shell_menu_message(msg, WPARAM(0), LPARAM(0)) };
            assert_eq!(got, None, "msg={msg:#x} 无活跃菜单时应返回 None");
        }
    }
}
