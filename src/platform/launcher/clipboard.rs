use crate::core::logger;
use std::mem::size_of;
use std::path::Path;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};

const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const MAX_CLIPBOARD_U16: usize = 1024;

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

/// 使用纯 Win32 剪贴板 API 以 `CF_HDROP` 写入真实文件/文件夹本体，供桌面与资源管理器直接粘贴。
pub fn copy_file_to_clipboard(hwnd: HWND, path: &str) -> Result<(), String> {
    if !Path::new(path).exists() {
        return Err(format!(
            "目标文件不存在或已被删除，未修改剪贴板: {}",
            logger::redact_path(path)
        ));
    }
    let payload = crate::core::clipboard_hdrop::encode_dropfiles_utf16(path)?;

    // SAFETY: GlobalAlloc(GMEM_MOVEABLE) 得到的 hglobal 在 SetClipboardData 成功前
    // 始终由本方负责 GlobalFree；一旦 SetClipboardData 成功，内存所有权移交 Windows
    // 剪贴板，严禁再 GlobalFree。OpenClipboard 成功后任意返回路径均须 CloseClipboard。
    unsafe {
        let hglobal = GlobalAlloc(GMEM_MOVEABLE, payload.len())
            .map_err(|e| format!("GlobalAlloc 失败: {e}"))?;
        let mut clipboard_open = false;
        let mut handed_off = false;
        let res = (|| -> Result<(), String> {
            let ptr = GlobalLock(hglobal);
            if ptr.is_null() {
                return Err("GlobalLock 返回空指针".to_string());
            }
            std::ptr::copy_nonoverlapping(payload.as_ptr(), ptr.cast::<u8>(), payload.len());
            let _ = GlobalUnlock(hglobal);

            OpenClipboard(hwnd).map_err(|e| format!("OpenClipboard 失败: {e}"))?;
            clipboard_open = true;
            EmptyClipboard().map_err(|e| format!("EmptyClipboard 失败: {e}"))?;
            SetClipboardData(CF_HDROP, HANDLE(hglobal.0))
                .map_err(|e| format!("SetClipboardData 失败: {e}"))?;
            handed_off = true;
            Ok(())
        })();
        if clipboard_open {
            let _ = CloseClipboard();
        }
        if !handed_off {
            let _ = GlobalFree(hglobal);
        }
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
