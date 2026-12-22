//! Win32 输入法（IMM32）上下文 RAII 守卫与候选窗定位封装。

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Input::Ime::{
    ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext, ImmSetCandidateWindow,
    ImmSetCompositionWindow, CANDIDATEFORM, CFS_EXCLUDE, CFS_POINT, COMPOSITIONFORM, GCS_COMPSTR,
    HIMC,
};

struct ImcGuard {
    hwnd: HWND,
    himc: HIMC,
}

impl ImcGuard {
    fn acquire(hwnd: HWND) -> Option<Self> {
        // SAFETY: ImmGetContext 返回的 HIMC 句柄若有效，将在 Drop 中配对调用 ImmReleaseContext。
        let himc = unsafe { ImmGetContext(hwnd) };
        if himc.0.is_null() {
            None
        } else {
            Some(Self { hwnd, himc })
        }
    }
}

impl Drop for ImcGuard {
    fn drop(&mut self) {
        // SAFETY: 与 acquire() 中 ImmGetContext 配对释放，且仅执行一次。
        unsafe {
            let _ = ImmReleaseContext(self.hwnd, self.himc);
        }
    }
}

/// 同步中文 IME 组合窗与候选窗锚点（物理像素客户端坐标），避免遮挡输入文字。
pub fn set_ime_anchor(hwnd: HWND, x_px: i32, y_px: i32, line_h_px: i32) {
    let Some(guard) = ImcGuard::acquire(hwnd) else {
        return;
    };
    let h = line_h_px.max(12);
    let comp = COMPOSITIONFORM {
        dwStyle: CFS_POINT,
        ptCurrentPos: POINT { x: x_px, y: y_px },
        rcArea: RECT::default(),
    };
    let cand = CANDIDATEFORM {
        dwIndex: 0,
        dwStyle: CFS_EXCLUDE,
        ptCurrentPos: POINT {
            x: x_px,
            y: y_px + h,
        },
        rcArea: RECT {
            left: x_px,
            top: y_px,
            right: x_px + 2,
            bottom: y_px + h,
        },
    };
    // SAFETY: guard.himc 在本函数作用域内有效；结构体指针均为栈上已初始化值。
    unsafe {
        let _ = ImmSetCompositionWindow(guard.himc, &comp);
        let _ = ImmSetCandidateWindow(guard.himc, &cand);
    }
}

/// 读取当前 IME 预编辑（`GCS_COMPSTR`）UTF-16 文本并转换为 `String`。
pub fn read_ime_composition_string(hwnd: HWND) -> Option<String> {
    let guard = ImcGuard::acquire(hwnd)?;
    // SAFETY: 首次传入 None/0 仅查询字节长度；二次读取严格受分配缓冲区字节数限制。
    unsafe {
        let byte_len = ImmGetCompositionStringW(guard.himc, GCS_COMPSTR, None, 0);
        if byte_len < 0 {
            return None;
        }
        if byte_len == 0 {
            return Some(String::new());
        }
        let u16_len = (byte_len as usize) / 2;
        if u16_len == 0 {
            return Some(String::new());
        }
        let mut buf = vec![0u16; u16_len];
        let copied = ImmGetCompositionStringW(
            guard.himc,
            GCS_COMPSTR,
            Some(buf.as_mut_ptr().cast()),
            (u16_len * 2) as u32,
        );
        if copied < 0 {
            return None;
        }
        let actual_u16 = ((copied as usize) / 2).min(buf.len());
        Some(String::from_utf16_lossy(&buf[..actual_u16]))
    }
}
