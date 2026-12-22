use crate::core::logger;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::UI::Shell::{
    SHFileOperationW, ShellExecuteExW, ShellExecuteW, FOF_ALLOWUNDO, FO_DELETE,
    SEE_MASK_INVOKEIDLIST, SHELLEXECUTEINFOW, SHFILEOPSTRUCTW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const CF_UNICODETEXT: u32 = 13;
const MAX_CLIPBOARD_U16: usize = 1024;

/// 检测本机是否安装 WinRust 的 `rust-explorer.exe`，用于无缝联动打开文件夹与定位文件。
pub fn detect_rust_explorer() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        candidates.push(PathBuf::from(pf).join(r"rust-explorer\rust-explorer.exe"));
    }
    candidates.push(PathBuf::from(r"C:\Program Files\rust-explorer\rust-explorer.exe"));
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local).join(r"Programs\rust-explorer\rust-explorer.exe"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// 打开目录：若本机安装了 `rust-explorer.exe` 则优先用其打开，否则回退系统默认资源管理器。
pub fn open_folder(dir: &str) -> Result<(), String> {
    if let Some(rx) = detect_rust_explorer() {
        match Command::new(&rx).arg(dir).spawn() {
            Ok(_) => {
                logger::info(&format!(
                    "已通过 rust-explorer 打开目录: {}",
                    logger::redact_path(dir)
                ));
                return Ok(());
            }
            Err(err) => {
                logger::warn(&format!("rust-explorer 打开目录失败，回退系统打开: {err}"));
            }
        }
    }
    shell_execute_open(dir, false)
}

/// 在文件管理器中定位并选中指定文件：优先联动 `rust-explorer.exe --select`，否则回退 `explorer.exe /select,`。
pub fn reveal_in_explorer(target: &str) -> Result<(), String> {
    if let Some(rx) = detect_rust_explorer() {
        match Command::new(&rx).arg("--select").arg(target).spawn() {
            Ok(_) => {
                logger::info(&format!(
                    "已通过 rust-explorer 定位文件: {}",
                    logger::redact_path(target)
                ));
                return Ok(());
            }
            Err(err) => {
                logger::warn(&format!("rust-explorer --select 失败，回退 explorer.exe: {err}"));
            }
        }
    }
    let arg = format!("/select,{target}");
    Command::new("explorer.exe")
        .arg(arg)
        .spawn()
        .map_err(|e| format!("打开文件所在位置失败: {e}"))?;
    logger::info(&format!(
        "已通过 explorer.exe 定位文件: {}",
        logger::redact_path(target)
    ));
    Ok(())
}

/// 使用 Windows `ShellExecuteW` 启动 `.lnk` 快捷方式、`.exe`、`.url` 或普通文件/目录。
pub fn launch_path(target: &str, as_admin: bool) -> Result<(), String> {
    if !as_admin && Path::new(target).is_dir() {
        return open_folder(target);
    }
    shell_execute_open(target, as_admin)
}

fn shell_execute_open(target: &str, as_admin: bool) -> Result<(), String> {
    let verb = if as_admin { w!("runas") } else { w!("open") };
    let wide_target = HSTRING::from(target);

    // SAFETY: ShellExecuteW 接受有效空终止 UTF-16 路径字符串，返回值 > 32 表示成功。
    let ret = unsafe { ShellExecuteW(None, verb, &wide_target, None, None, SW_SHOWNORMAL) };
    let code = ret.0 as isize;
    if code <= 32 {
        let msg = format!(
            "ShellExecuteW 启动失败 (code={code}): {}",
            logger::redact_path(target)
        );
        logger::error(&msg);
        return Err(msg);
    }

    logger::info(&format!(
        "已启动目标: {} (admin={as_admin})",
        logger::redact_path(target)
    ));
    Ok(())
}

/// 打开系统原生文件/快捷方式“属性”窗口。
pub fn open_properties(hwnd: HWND, target: &str) -> Result<(), String> {
    let wide_target = HSTRING::from(target);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_INVOKEIDLIST,
        hwnd,
        lpVerb: w!("properties"),
        lpFile: PCWSTR(wide_target.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: wide_target 在 ShellExecuteExW 调用期间保持存活。
    unsafe {
        ShellExecuteExW(&mut info).map_err(|e| {
            format!(
                "打开属性窗口失败 ({}): {e}",
                logger::redact_path(target)
            )
        })?;
    }
    logger::info(&format!("已打开属性窗口: {}", logger::redact_path(target)));
    Ok(())
}

/// 安全将桌面文件或快捷方式移至回收站（带 FOF_ALLOWUNDO，绝不永久硬删）。
pub fn move_to_recycle_bin(hwnd: HWND, target: &str) -> bool {
    let mut wide: Vec<u16> = target.encode_utf16().collect();
    // SHFileOperationW 的 pFrom 要求双空终止字符串
    wide.push(0);
    wide.push(0);

    let mut op = SHFILEOPSTRUCTW {
        hwnd,
        wFunc: FO_DELETE,
        pFrom: PCWSTR(wide.as_ptr()),
        pTo: PCWSTR::null(),
        fFlags: FOF_ALLOWUNDO.0 as u16,
        ..Default::default()
    };

    // SAFETY: wide 双空终止且在 SHFileOperationW 调用期间有效。
    let ret = unsafe { SHFileOperationW(&mut op) };
    let ok = ret == 0 && !op.fAnyOperationsAborted.as_bool();
    if ok {
        logger::info(&format!("已移至回收站: {}", logger::redact_path(target)));
    } else if ret != 0 {
        logger::warn(&format!(
            "移至回收站未完成 (code={ret}): {}",
            logger::redact_path(target)
        ));
    }
    ok
}

/// 使用纯 Win32 剪贴板 API 复制 UTF-16 文本。
pub fn copy_to_clipboard(hwnd: HWND, text: &str) -> Result<(), String> {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let byte_len = wide.len() * size_of::<u16>();

    // SAFETY: OpenClipboard 成功后必须在任意返回路径调用 CloseClipboard；
    // SetClipboardData 成功后内存所有权移交系统，仅在失败时由本方 GlobalFree。
    unsafe {
        OpenClipboard(hwnd).map_err(|e| format!("OpenClipboard 失败: {e}"))?;
        let res = (|| -> Result<(), String> {
            EmptyClipboard().map_err(|e| format!("EmptyClipboard 失败: {e}"))?;
            let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len)
                .map_err(|e| format!("GlobalAlloc 失败: {e}"))?;
            let ptr = GlobalLock(hmem);
            if ptr.is_null() {
                let _ = GlobalFree(hmem);
                return Err("GlobalLock 返回空指针".to_string());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr.cast::<u16>(), wide.len());
            let _ = GlobalUnlock(hmem);

            if let Err(err) = SetClipboardData(CF_UNICODETEXT, HANDLE(hmem.0)) {
                let _ = GlobalFree(hmem);
                return Err(format!("SetClipboardData 失败: {err}"));
            }
            Ok(())
        })();
        let _ = CloseClipboard();
        res
    }
}

/// 使用纯 Win32 剪贴板 API 读取 UTF-16 文本（上限 1024 个 UTF-16 代码单元，防超大剪贴板卡顿）。
pub fn read_clipboard_text(hwnd: HWND) -> Option<String> {
    // SAFETY: OpenClipboard 成功后任意退出路径都会 CloseClipboard；
    // 读取严格受 GlobalSize 与 MAX_CLIPBOARD_U16 上限双重约束并在返回前 GlobalUnlock。
    unsafe {
        if OpenClipboard(hwnd).is_err() {
            return None;
        }
        let result = (|| -> Option<String> {
            let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
            if handle.0.is_null() {
                return None;
            }
            let hmem = HGLOBAL(handle.0);
            let max_units = (GlobalSize(hmem) / size_of::<u16>()).min(MAX_CLIPBOARD_U16);
            if max_units == 0 {
                return Some(String::new());
            }
            let ptr = GlobalLock(hmem);
            if ptr.is_null() {
                return None;
            }
            let src = ptr.cast::<u16>();
            let mut units = Vec::with_capacity(max_units.min(128));
            for i in 0..max_units {
                let unit = src.add(i).read();
                if unit == 0 {
                    break;
                }
                units.push(unit);
            }
            let _ = GlobalUnlock(hmem);
            Some(String::from_utf16_lossy(&units))
        })();
        let _ = CloseClipboard();
        result
    }
}
