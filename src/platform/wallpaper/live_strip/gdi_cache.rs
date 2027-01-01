//! 专用抓帧线程独占的 GDI 缓冲缓存（RAII 逆序释放，仅在尺寸变化时重建）。

use super::super::dynamic::{
    clamp_dynamic_capture_size, compute_strip_capture_mapping, BitmapGuard, MemDcGuard,
    ScreenDcGuard, SelectedObjGuard,
};
use super::bgra_pool::take_reusable_bgra;
use super::super::PW_RENDERFULLCONTENT_RAW;
use crate::render::glass_renderer::clamp_capture_size_px;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, GdiFlush, GetDC,
    SelectObject, SetBrushOrgEx, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HALFTONE, HDC, HGDIOBJ, SRCCOPY,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

/// 仅在尺寸变化时才重建全屏抓取位图（纯逻辑可测）。
pub(in crate::platform::wallpaper) fn should_rebuild_full_buffer(
    current: Option<(i32, i32)>,
    next: (i32, i32),
) -> bool {
    current != Some(next)
}

/// 仅在尺寸变化时才重建输出 DIB（纯逻辑可测）。
pub(in crate::platform::wallpaper) fn should_rebuild_out_buffer(
    current: Option<(u32, u32)>,
    next: (u32, u32),
) -> bool {
    current != Some(next)
}

/// 字段声明顺序即逆序释放顺序：先恢复旧选入对象，再销毁位图，最后销毁内存 DC。
struct FullBuffer {
    w: i32,
    h: i32,
    _sel: SelectedObjGuard,
    _bmp: BitmapGuard,
    dc: MemDcGuard,
}

/// 字段声明顺序即逆序释放顺序：先恢复旧选入对象，再销毁 DIB，最后销毁内存 DC。
struct OutDibBuffer {
    w: u32,
    h: u32,
    bits: *mut c_void,
    byte_len: usize,
    _sel: SelectedObjGuard,
    _bmp: BitmapGuard,
    dc: MemDcGuard,
}

/// 专用抓帧线程独占的 GDI 缓冲缓存；空闲超时、显式释放或线程退出时整体 `Drop`。
pub(super) struct LiveStripGdiCache {
    screen_dc: ScreenDcGuard,
    full: Option<FullBuffer>,
    out: Option<OutDibBuffer>,
}

impl LiveStripGdiCache {
    pub(super) fn new() -> Option<Self> {
        // SAFETY: 获取屏幕参考 DC，交由 `ScreenDcGuard` 在作用域结束或释放时成对 `ReleaseDC`。
        let screen_dc = ScreenDcGuard(unsafe { GetDC(None) });
        if screen_dc.0.is_invalid() {
            return None;
        }
        Some(Self {
            screen_dc,
            full: None,
            out: None,
        })
    }

    /// # Safety
    /// 仅在独占该缓存的抓帧线程中调用。
    unsafe fn ensure_full(&mut self, cap_w: i32, cap_h: i32) -> Option<HDC> {
        let cur = self.full.as_ref().map(|b| (b.w, b.h));
        if should_rebuild_full_buffer(cur, (cap_w, cap_h)) {
            self.full = None;
            let dc = MemDcGuard(CreateCompatibleDC(self.screen_dc.0));
            if dc.0.is_invalid() {
                return None;
            }
            let bmp = BitmapGuard(CreateCompatibleBitmap(self.screen_dc.0, cap_w, cap_h));
            if bmp.0.is_invalid() {
                return None;
            }
            let old = SelectObject(dc.0, HGDIOBJ(bmp.0 .0));
            if old.is_invalid() {
                return None;
            }
            let sel = SelectedObjGuard { dc: dc.0, old };
            self.full = Some(FullBuffer {
                w: cap_w,
                h: cap_h,
                _sel: sel,
                _bmp: bmp,
                dc,
            });
        }
        self.full.as_ref().map(|b| b.dc.0)
    }

    /// # Safety
    /// 仅在独占该缓存的抓帧线程中调用。
    unsafe fn ensure_out(&mut self, out_w: u32, out_h: u32) -> Option<(HDC, *mut c_void, usize)> {
        let cur = self.out.as_ref().map(|b| (b.w, b.h));
        if should_rebuild_out_buffer(cur, (out_w, out_h)) {
            self.out = None;
            let dc = MemDcGuard(CreateCompatibleDC(self.screen_dc.0));
            if dc.0.is_invalid() {
                return None;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: out_w as i32,
                    biHeight: -(out_h as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = null_mut();
            let dib = CreateDIBSection(dc.0, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            if dib.is_invalid() || bits.is_null() {
                return None;
            }
            let bmp = BitmapGuard(dib);
            let old = SelectObject(dc.0, HGDIOBJ(bmp.0 .0));
            if old.is_invalid() {
                return None;
            }
            let sel = SelectedObjGuard { dc: dc.0, old };
            let _ = SetStretchBltMode(dc.0, HALFTONE);
            let _ = SetBrushOrgEx(dc.0, 0, 0, None);
            let byte_len = (out_w as usize).checked_mul(out_h as usize)?.checked_mul(4)?;
            self.out = Some(OutDibBuffer {
                w: out_w,
                h: out_h,
                bits,
                byte_len,
                _sel: sel,
                _bmp: bmp,
                dc,
            });
        }
        self.out.as_ref().map(|b| (b.dc.0, b.bits, b.byte_len))
    }

    /// 抓取单帧；`Err(())` 表示 `PrintWindow` 失败（调用方应清空缓存的 HWND）。
    ///
    /// # Safety
    /// 仅在独占该缓存的抓帧线程中调用；`target` 为经校验的动态壁纸渲染子窗句柄。
    pub(super) unsafe fn capture(
        &mut self,
        target: HWND,
        strip_x: i32,
        strip_y: i32,
        strip_w_px: u32,
        strip_h_px: u32,
    ) -> Result<Option<(u32, u32, Vec<u8>)>, ()> {
        let mut rc = RECT::default();
        if GetWindowRect(target, &mut rc).is_err() {
            return Ok(None);
        }
        let (host_w, host_h) = (rc.right - rc.left, rc.bottom - rc.top);
        if host_w <= 0 || host_h <= 0 {
            return Ok(None);
        }
        let (cap_w, cap_h) = clamp_dynamic_capture_size(host_w, host_h);
        let (out_w, out_h) = clamp_capture_size_px(strip_w_px, strip_h_px);
        let strip_r = strip_x.saturating_add(strip_w_px.min(i32::MAX as u32) as i32);
        let strip_b = strip_y.saturating_add(strip_h_px.min(i32::MAX as u32) as i32);
        let Some(map) = compute_strip_capture_mapping(
            (rc.left, rc.top, rc.right, rc.bottom),
            (strip_x, strip_y, strip_r, strip_b),
            (cap_w, cap_h),
            (out_w as i32, out_h as i32),
        ) else {
            return Ok(None);
        };

        let Some(full_dc) = self.ensure_full(cap_w, cap_h) else {
            return Ok(None);
        };
        if !PrintWindow(target, full_dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT_RAW)).as_bool() {
            return Err(());
        }

        let Some((out_dc, bits, byte_len)) = self.ensure_out(out_w, out_h) else {
            return Ok(None);
        };
        let (sx, sy, sw, sh) = (map.src_x, map.src_y, map.src_w, map.src_h);
        let (dx, dy, dw, dh) = (map.dst_x, map.dst_y, map.dst_w, map.dst_h);
        if dx != 0 || dy != 0 || dw != out_w as i32 || dh != out_h as i32 {
            std::ptr::write_bytes(bits, 0, byte_len);
        }
        let blt_ok = if sw == dw && sh == dh {
            BitBlt(out_dc, dx, dy, dw, dh, full_dc, sx, sy, SRCCOPY).is_ok()
        } else {
            StretchBlt(out_dc, dx, dy, dw, dh, full_dc, sx, sy, sw, sh, SRCCOPY).as_bool()
        };
        if !blt_ok {
            return Ok(None);
        }
        let _ = GdiFlush();
        // 复用回收池中的帧缓冲：避免 `200 ms` 极速档下每帧申请/释放整块连续内存。
        let mut bgra = take_reusable_bgra(byte_len);
        bgra.copy_from_slice(std::slice::from_raw_parts(bits.cast::<u8>(), byte_len));
        for px in bgra.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        Ok(Some((out_w, out_h, bgra)))
    }
}
