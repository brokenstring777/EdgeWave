//! 原生配置备份与重定位文件对话框 / 确认弹窗（复用 Win32 `IFileSaveDialog` / `IFileOpenDialog` / `MessageBoxW`）。

use crate::core::config_backup;
use crate::core::i18n::UiLang;
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog, IShellItem,
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NODEREFERENCELINKS, FOS_OVERWRITEPROMPT,
    FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_TOPMOST,
    MB_YESNO,
};

/// RAII 封装 Shell `GetDisplayName` 返回的 `PWSTR`，保证任何退出路径都配对调用 `CoTaskMemFree`。
struct CoTaskMemGuard(PWSTR);

impl Drop for CoTaskMemGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: 指针由 Shell COM 方法经任务内存分配器返回，当前守卫独占且仅释放一次。
            unsafe {
                CoTaskMemFree(Some(self.0.0.cast()));
            }
        }
    }
}

fn shell_item_fs_path(item: &IShellItem) -> Option<String> {
    // SAFETY: 在主 STA 线程调用 GetDisplayName，返回的 PWSTR 立即由 CoTaskMemGuard 托管释放。
    let pwstr = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH).ok()? };
    let guard = CoTaskMemGuard(pwstr);
    // SAFETY: guard.0 非空时指向以 NUL 结尾的 UTF-16 缓冲，在 guard 析构前有效。
    unsafe { guard.0.to_string().ok() }
}

/// 弹出原生「保存备份」对话框（`*.toml`，默认后缀 `toml`，开启覆盖提示）。
pub fn pick_export_backup_file(owner: HWND, default_name: &str, lang: UiLang) -> Option<String> {
    // SAFETY: 在主 STA 线程实例化并显示 IFileSaveDialog，结果经 CoTaskMemGuard 释放。
    unsafe {
        let dialog: IFileSaveDialog =
            CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let title = HSTRING::from(config_backup::export_dialog_title(lang));
        let _ = dialog.SetTitle(PCWSTR(title.as_ptr()));
        let filter_name = HSTRING::from(config_backup::export_filter_label(lang));
        let filters = [COMDLG_FILTERSPEC {
            pszName: PCWSTR(filter_name.as_ptr()),
            pszSpec: w!("*.toml"),
        }];
        let _ = dialog.SetFileTypes(&filters);
        let _ = dialog.SetDefaultExtension(w!("toml"));
        let file_name = HSTRING::from(default_name);
        let _ = dialog.SetFileName(PCWSTR(file_name.as_ptr()));
        let _ = dialog.SetOptions(FOS_OVERWRITEPROMPT | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST);

        if dialog.Show(owner).is_err() {
            return None;
        }
        let item = dialog.GetResult().ok()?;
        shell_item_fs_path(&item)
    }
}

/// 弹出原生「选择备份文件导入」对话框（仅 `*.toml`，必须存在）。
pub fn pick_import_backup_file(owner: HWND, lang: UiLang) -> Option<String> {
    // SAFETY: 在主 STA 线程实例化并显示 IFileOpenDialog，结果经 CoTaskMemGuard 释放。
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let title = HSTRING::from(config_backup::import_dialog_title(lang));
        let _ = dialog.SetTitle(PCWSTR(title.as_ptr()));
        let filter_name = HSTRING::from(config_backup::import_filter_label(lang));
        let filters = [COMDLG_FILTERSPEC {
            pszName: PCWSTR(filter_name.as_ptr()),
            pszSpec: w!("*.toml"),
        }];
        let _ = dialog.SetFileTypes(&filters);
        let _ = dialog.SetOptions(FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM);

        if dialog.Show(owner).is_err() {
            return None;
        }
        let item = dialog.GetResult().ok()?;
        shell_item_fs_path(&item)
    }
}

/// 弹出原生应用重定位文件选择器（保留快捷方式自身路径，支持在标题中显示条目名）。
pub fn pick_relocate_app_file(owner: HWND, title: &str, lang: UiLang) -> Option<String> {
    // SAFETY: 在主 STA 线程实例化并显示 IFileOpenDialog，结果经 CoTaskMemGuard 释放。
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let title_h = HSTRING::from(title);
        let _ = dialog.SetTitle(PCWSTR(title_h.as_ptr()));
        let app_filter = HSTRING::from(config_backup::relocate_app_filter_label(lang));
        let all_filter = HSTRING::from(config_backup::relocate_all_files_filter_label(lang));
        let filters = [
            COMDLG_FILTERSPEC {
                pszName: PCWSTR(app_filter.as_ptr()),
                pszSpec: w!("*.lnk;*.exe;*.url"),
            },
            COMDLG_FILTERSPEC {
                pszName: PCWSTR(all_filter.as_ptr()),
                pszSpec: w!("*.*"),
            },
        ];
        let _ = dialog.SetFileTypes(&filters);
        let _ = dialog.SetOptions(
            FOS_FILEMUSTEXIST | FOS_NODEREFERENCELINKS | FOS_FORCEFILESYSTEM,
        );

        if dialog.Show(owner).is_err() {
            return None;
        }
        let item = dialog.GetResult().ok()?;
        shell_item_fs_path(&item)
    }
}

/// 弹出原生文件夹重定位选择器（`FOS_PICKFOLDERS`，支持在标题中显示文件夹名）。
pub fn pick_relocate_folder(owner: HWND, title: &str, _lang: UiLang) -> Option<String> {
    // SAFETY: 在主 STA 线程实例化并显示 IFileOpenDialog，结果经 CoTaskMemGuard 释放。
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let title_h = HSTRING::from(title);
        let _ = dialog.SetTitle(PCWSTR(title_h.as_ptr()));
        let _ = dialog.SetOptions(FOS_PICKFOLDERS | FOS_PATHMUSTEXIST | FOS_FORCEFILESYSTEM);

        if dialog.Show(owner).is_err() {
            return None;
        }
        let item = dialog.GetResult().ok()?;
        shell_item_fs_path(&item)
    }
}

/// 弹出原生自选图标重定位选择器（仅 `.png` / `.ico` / `.exe`）。
pub fn pick_relocate_icon_file(owner: HWND, title: &str, lang: UiLang) -> Option<String> {
    // SAFETY: 在主 STA 线程实例化并显示 IFileOpenDialog，结果经 CoTaskMemGuard 释放。
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let title_h = HSTRING::from(title);
        let _ = dialog.SetTitle(PCWSTR(title_h.as_ptr()));
        let icon_filter = HSTRING::from(config_backup::relocate_icon_filter_label(lang));
        let filters = [COMDLG_FILTERSPEC {
            pszName: PCWSTR(icon_filter.as_ptr()),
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
        shell_item_fs_path(&item)
    }
}

/// 显示置顶「是 / 否」确认对话框。
pub fn confirm_yes_no(owner: HWND, title: &str, body: &str) -> bool {
    let title_h = HSTRING::from(title);
    let body_h = HSTRING::from(body);
    // SAFETY: 在主 UI 线程弹出模态确认框，HSTRING 在调用期间有效。
    unsafe {
        MessageBoxW(
            owner,
            &body_h,
            &title_h,
            MB_YESNO | MB_ICONQUESTION | MB_TOPMOST,
        ) == IDYES
    }
}

/// 显示置顶信息提示对话框。
pub fn show_info_dialog(owner: HWND, title: &str, body: &str) {
    let title_h = HSTRING::from(title);
    let body_h = HSTRING::from(body);
    // SAFETY: 在主 UI 线程弹出模态信息框，HSTRING 在调用期间有效。
    unsafe {
        let _ = MessageBoxW(owner, &body_h, &title_h, MB_OK | MB_ICONINFORMATION | MB_TOPMOST);
    }
}

/// 显示置顶警告提示对话框。
pub fn show_warning_dialog(owner: HWND, title: &str, body: &str) {
    let title_h = HSTRING::from(title);
    let body_h = HSTRING::from(body);
    // SAFETY: 在主 UI 线程弹出模态警告框，HSTRING 在调用期间有效。
    unsafe {
        let _ = MessageBoxW(owner, &body_h, &title_h, MB_OK | MB_ICONWARNING | MB_TOPMOST);
    }
}
