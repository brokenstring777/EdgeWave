mod region;

pub(super) use self::region::{
    apply_window_region, compute_interactive_rects_px, compute_window_region_rects_px,
};
#[cfg(test)]
use crate::app::AppState;
use crate::core::layout::PanelSide;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{copy_nonoverlapping, null_mut};
use windows::core::w;
use windows::Win32::Foundation::{
    GetLastError, COLORREF, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, SIZE,
    WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP,
    HDC, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, IsWindow, RegisterClassExW, SetWindowPos,
    ShowWindow, UpdateLayeredWindow, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SW_HIDE, ULW_ALPHA, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

unsafe extern "system" fn scrim_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// 底层纯视觉羽化幕窗口：仅通过 UpdateLayeredWindow 绘制水平渐变暗幕，始终完全鼠标穿透。
pub(super) struct ScrimOverlay {
    hwnd: HWND,
    mem_dc: HDC,
    dib: HBITMAP,
    dib_bits: *mut u8,
    old_obj: HGDIOBJ,
    dib_size: (u32, u32),
    last_side: PanelSide,
    last_rgb: (u8, u8, u8),
    last_max_opacity_bits: u32,
    last_pos: (i32, i32),
    last_const_alpha: u8,
    uploaded: bool,
    visible: bool,
}

impl ScrimOverlay {
    pub(super) fn new() -> Result<Self, String> {
        // SAFETY: 在主 UI 线程注册轻量独立窗口类（DefWindowProcW），不与主窗口共用 wnd_proc。
        unsafe {
            let hinstance =
                GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW 失败: {e}"))?;
            let class_name = w!("EdgeWaveScrimOverlay");
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(scrim_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            if RegisterClassExW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err("RegisterClassExW(EdgeWaveScrimOverlay) 失败".to_string());
            }

            // 严禁添加 WS_EX_NOREDIRECTIONBITMAP，确保 UpdateLayeredWindow 正常合成。
            let ex_style = WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOOLWINDOW
                | WS_EX_TOPMOST
                | WS_EX_NOACTIVATE;
            let hwnd = CreateWindowExW(
                ex_style,
                class_name,
                w!("EdgeWaveScrim"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                hinstance,
                None,
            )
            .map_err(|e| format!("CreateWindowExW(EdgeWaveScrimOverlay) 失败: {e}"))?;

            let mem_dc = CreateCompatibleDC(HDC::default());
            if mem_dc.is_invalid() {
                let _ = DestroyWindow(hwnd);
                return Err("CreateCompatibleDC 失败".to_string());
            }

            Ok(Self {
                hwnd,
                mem_dc,
                dib: HBITMAP::default(),
                dib_bits: null_mut(),
                old_obj: HGDIOBJ::default(),
                dib_size: (0, 0),
                last_side: PanelSide::Left,
                last_rgb: (0, 0, 0),
                last_max_opacity_bits: 0,
                last_pos: (0, 0),
                last_const_alpha: 0,
                uploaded: false,
                visible: false,
            })
        }
    }

    pub(super) fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub(super) fn is_visible(&self) -> bool {
        self.visible
    }

    /// 亲和性恢复后强制下一帧 `UpdateLayeredWindow` + `SetWindowPos` 全量重传，杜绝羽化幕单帧滞后。
    pub(super) fn invalidate_for_affinity_restore(&mut self) {
        mark_scrim_unuploaded(&mut self.uploaded);
    }

    pub(super) fn hide(&mut self) {
        if self.visible {
            // SAFETY: 隐藏羽化幕窗口，不改变焦点与主窗口状态。
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
    }

    /// 彻底收起并释放羽化幕 DIB 后备位图（保留 `hide()` 给临时隐藏抓屏回退路径，避免无谓重建）。
    pub(super) fn hide_and_release(&mut self) {
        self.hide();
        self.release_dib();
    }

    fn release_dib(&mut self) {
        // SAFETY: 选回旧 GDI 对象后再释放当前 DIB 位图，避免句柄泄漏。
        unsafe {
            if !self.dib.is_invalid() {
                if !self.old_obj.is_invalid() {
                    let _ = SelectObject(self.mem_dc, self.old_obj);
                    self.old_obj = HGDIOBJ::default();
                }
                let _ = DeleteObject(self.dib);
                self.dib = HBITMAP::default();
            }
        }
        self.dib_bits = null_mut();
        self.dib_size = (0, 0);
        self.uploaded = false;
    }

    fn ensure_dib(&mut self, w: u32, h: u32) -> Result<bool, String> {
        if !self.dib.is_invalid() && self.dib_size == (w, h) {
            return Ok(false);
        }
        self.release_dib();

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = null_mut();
        // SAFETY: CreateDIBSection 创建 top-down 32-bit BGRA 位图，像素缓冲生命周期随 HBITMAP 保持有效。
        unsafe {
            let bmp = CreateDIBSection(self.mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(|e| format!("CreateDIBSection 失败: {e}"))?;
            if bmp.is_invalid() || bits.is_null() {
                if !bmp.is_invalid() {
                    let _ = DeleteObject(bmp);
                }
                return Err("CreateDIBSection 返回空位图".to_string());
            }
            let old = SelectObject(self.mem_dc, bmp);
            self.dib = bmp;
            self.dib_bits = bits.cast::<u8>();
            self.old_obj = old;
            self.dib_size = (w, h);
        }
        Ok(true)
    }

    fn fill_gradient(&mut self, w: u32, h: u32, side: PanelSide, rgb: (u8, u8, u8), max_op: f32) {
        if self.dib_bits.is_null() || w == 0 || h == 0 {
            return;
        }
        let row_bytes = (w as usize) * 4;
        // SAFETY: dib_bits 由 CreateDIBSection 按 w * h * 4 字节分配且当前仍然有效。
        unsafe {
            let first_row = std::slice::from_raw_parts_mut(self.dib_bits, row_bytes);
            fill_scrim_row_bgra(first_row, w, side, rgb, max_op);
            for y in 1..(h as usize) {
                let dst = self.dib_bits.add(y * row_bytes);
                copy_nonoverlapping(self.dib_bits, dst, row_bytes);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn sync(
        &mut self,
        anchor_hwnd: HWND,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
        side: PanelSide,
        scrim_rgb: (u8, u8, u8),
        max_opacity: f32,
        panel_alpha: f32,
    ) {
        if w == 0 || h == 0 || panel_alpha <= 0.002 {
            self.hide();
            return;
        }
        let recreated = match self.ensure_dib(w, h) {
            Ok(flag) => flag,
            Err(_) => {
                self.hide();
                return;
            }
        };
        let max_bits = max_opacity.to_bits();
        let style_changed = self.last_side != side
            || self.last_rgb != scrim_rgb
            || self.last_max_opacity_bits != max_bits;
        if recreated || style_changed {
            self.fill_gradient(w, h, side, scrim_rgb, max_opacity);
            self.last_side = side;
            self.last_rgb = scrim_rgb;
            self.last_max_opacity_bits = max_bits;
        }

        let const_alpha = (panel_alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: const_alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let need_full = recreated || style_changed || !self.uploaded || self.last_pos != (x, y);

        // SAFETY: 所有指针与句柄在 UpdateLayeredWindow/SetWindowPos 调用期间有效；
        // hWndInsertAfter = anchor_hwnd 保证羽化幕严格贴在主窗口正下方且不抢焦点。
        unsafe {
            let ok = if need_full {
                let pt_dst = POINT { x, y };
                let size = SIZE {
                    cx: w as i32,
                    cy: h as i32,
                };
                let pt_src = POINT { x: 0, y: 0 };
                UpdateLayeredWindow(
                    self.hwnd,
                    HDC::default(),
                    Some(&pt_dst),
                    Some(&size),
                    self.mem_dc,
                    Some(&pt_src),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                )
                .is_ok()
            } else if self.last_const_alpha != const_alpha {
                UpdateLayeredWindow(
                    self.hwnd,
                    HDC::default(),
                    None,
                    None,
                    HDC::default(),
                    None,
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                )
                .is_ok()
            } else {
                true
            };
            if !ok {
                return;
            }
            if !self.visible || need_full {
                let _ = SetWindowPos(
                    self.hwnd,
                    anchor_hwnd,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
        self.last_pos = (x, y);
        self.last_const_alpha = const_alpha;
        self.uploaded = true;
        self.visible = true;
    }
}

impl Drop for ScrimOverlay {
    fn drop(&mut self) {
        self.release_dib();
        // SAFETY: 释放自建内存 DC 与独立羽化幕窗口。
        unsafe {
            if !self.mem_dc.is_invalid() {
                let _ = DeleteDC(self.mem_dc);
                self.mem_dc = HDC::default();
            }
            if !self.hwnd.0.is_null() && IsWindow(self.hwnd).as_bool() {
                let _ = DestroyWindow(self.hwnd);
                self.hwnd = HWND::default();
            }
        }
    }
}

/// 将羽化幕上传标志复位为未上传态（纯逻辑辅助，供亲和性恢复锁步重刷与单测复用）。
pub(super) fn mark_scrim_unuploaded(uploaded: &mut bool) {
    *uploaded = false;
}

/// 与 `Palette::scrim_stops` 完全一致的水平渐变不透明度曲线（右侧模式镜像）。
pub(super) fn scrim_alpha_at(t: f32, side: PanelSide, max_opacity: f32) -> f32 {
    let base = max_opacity.clamp(0.20, 0.85);
    let u = match side {
        PanelSide::Left => t.clamp(0.0, 1.0),
        PanelSide::Right => 1.0 - t.clamp(0.0, 1.0),
    };
    let s1 = 0.46_f32 / 0.56_f32;
    let s2 = 0.20_f32 / 0.56_f32;
    let rel = if u <= 0.55 {
        1.0 + (s1 - 1.0) * (u / 0.55)
    } else if u <= 0.82 {
        s1 + (s2 - s1) * ((u - 0.55) / (0.82 - 0.55))
    } else {
        s2 * (1.0 - (u - 0.82) / (1.0 - 0.82))
    };
    (base * rel).clamp(0.0, 1.0)
}

pub(super) fn fill_scrim_row_bgra(
    row: &mut [u8],
    w: u32,
    side: PanelSide,
    scrim_rgb: (u8, u8, u8),
    max_opacity: f32,
) {
    let (r, g, b) = scrim_rgb;
    let denom = if w <= 1 { 1.0 } else { (w - 1) as f32 };
    for x in 0..(w as usize) {
        let t = (x as f32) / denom;
        let a_u8 = (scrim_alpha_at(t, side, max_opacity) * 255.0)
            .round()
            .clamp(0.0, 255.0) as u8;
        let scale = f32::from(a_u8) / 255.0;
        let base = x * 4;
        row[base] = (f32::from(b) * scale).round().clamp(0.0, f32::from(a_u8)) as u8;
        row[base + 1] = (f32::from(g) * scale).round().clamp(0.0, f32::from(a_u8)) as u8;
        row[base + 2] = (f32::from(r) * scale).round().clamp(0.0, f32::from(a_u8)) as u8;
        row[base + 3] = a_u8;
    }
}

#[cfg(test)]
mod micro_ui_tests;

#[cfg(test)]
mod tests;
