use super::bounded::{print_window_in_flight, run_bounded_with_cancel, BoundedOutcome};
use super::{
    DYNAMIC_PROBE_TIMEOUT_MS, PRINT_WINDOW_CANCEL_SLICE, PRINT_WINDOW_TIMEOUT,
    PRINT_WINDOW_TIMEOUT_LOGGED, PW_RENDERFULLCONTENT_RAW,
};
use crate::core::logger;
use crate::core::theme_luminance::is_likely_black_frame_bgra;
use crate::render::glass_renderer::clamp_capture_size_px;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::w;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject,
    GetDC, GetDIBits, GdiFlush, ReleaseDC, SelectObject, SetBrushOrgEx, SetStretchBltMode,
    StretchBlt, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HALFTONE, HBITMAP, HDC,
    HGDIOBJ, SRCCOPY,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GetClassNameW, GetWindowRect, IsWindowVisible,
    SendMessageTimeoutW, SMTO_ABORTIFHUNG, SMTO_BLOCK, WM_NULL,
};

struct ScreenDcGuard(HDC);

impl Drop for ScreenDcGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 释放由 GetDC(None) 获取的屏幕设备上下文。
            unsafe {
                ReleaseDC(None, self.0);
            }
        }
    }
}

struct MemDcGuard(HDC);

impl Drop for MemDcGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 销毁由 CreateCompatibleDC 创建的内存 DC。
            unsafe {
                let _ = DeleteDC(self.0);
            }
        }
    }
}

struct BitmapGuard(HBITMAP);

impl Drop for BitmapGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 销毁由 CreateCompatibleBitmap 创建的位图。
            unsafe {
                let _ = DeleteObject(HGDIOBJ(self.0.0));
            }
        }
    }
}

struct SelectedObjGuard {
    dc: HDC,
    old: HGDIOBJ,
}

impl Drop for SelectedObjGuard {
    fn drop(&mut self) {
        if !self.dc.is_invalid() && !self.old.is_invalid() {
            // SAFETY: 在销毁位图或 DC 前恢复原有 GDI 对象，防止早退分支遗漏导致句柄泄漏。
            unsafe {
                let _ = SelectObject(self.dc, self.old);
            }
        }
    }
}

fn is_hwnd_responsive(hwnd: HWND, timeout_ms: u32) -> bool {
    let mut _res: usize = 0;
    // SAFETY: WM_NULL 无副作用，SMTO_ABORTIFHUNG | SMTO_BLOCK 在目标卡死时按 timeout_ms 有界返回。
    let ret = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            timeout_ms,
            Some(&mut _res),
        )
    };
    ret.0 != 0
}

/// 探测动态壁纸宿主及其直接可见渲染子窗口（例如 WorkerW -> WinRustWallpaper）是否及时响应消息。
pub(super) fn is_dynamic_wallpaper_tree_responsive(target: HWND, timeout_ms: u32) -> bool {
    if !is_hwnd_responsive(target, timeout_ms) {
        return false;
    }
    // SAFETY: 只读遍历直接子窗口句柄并发送无副作用 WM_NULL。
    unsafe {
        let mut child = match FindWindowExW(target, None, None, None) {
            Ok(c) if !c.0.is_null() => c,
            _ => return true,
        };
        for _ in 0..8 {
            if IsWindowVisible(child).as_bool() && !is_hwnd_responsive(child, timeout_ms) {
                return false;
            }
            child = match FindWindowExW(target, child, None, None) {
                Ok(next) if !next.0.is_null() => next,
                _ => break,
            };
        }
    }
    true
}

/// 查找承载动态壁纸的 WorkerW/Progman 渲染子窗口（排除系统 SHELLDLL_DefView 图标层）。
pub(super) fn find_dynamic_wallpaper_hwnd() -> Option<HWND> {
    let mut found = HWND::default();
    // SAFETY: 同步枚举顶层 WorkerW 窗口，查找挂在底层动态壁纸宿主下的可见渲染子窗口。
    unsafe {
        let ptr = &mut found as *mut HWND as isize;
        let _ = EnumWindows(Some(enum_workerw_proc), LPARAM(ptr));
        if !found.0.is_null() {
            return Some(found);
        }
        if let Ok(progman) = FindWindowW(w!("Progman"), None) {
            if let Some(child) = find_render_child_under(progman) {
                return Some(child);
            }
        }
    }
    None
}

unsafe extern "system" fn enum_workerw_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let out = &mut *(lparam.0 as *mut HWND);
    let mut cls = [0u16; 32];
    let len = GetClassNameW(hwnd, &mut cls);
    if len <= 0 {
        return BOOL(1);
    }
    if String::from_utf16_lossy(&cls[..len as usize]) != "WorkerW" {
        return BOOL(1);
    }
    // 跳过包含桌面图标列表 (SHELLDLL_DefView) 的 WorkerW，只看承载动态壁纸的 WorkerW
    if FindWindowExW(hwnd, None, w!("SHELLDLL_DefView"), None).is_ok() {
        return BOOL(1);
    }
    if let Some(child) = find_render_child_under(hwnd) {
        *out = child;
        return BOOL(0);
    }
    BOOL(1)
}

unsafe fn find_render_child_under(parent: HWND) -> Option<HWND> {
    let mut child = FindWindowExW(parent, None, None, None).ok()?;
    while !child.0.is_null() {
        if IsWindowVisible(child).as_bool() {
            let mut cls = [0u16; 64];
            let len = GetClassNameW(child, &mut cls);
            let cname = if len > 0 {
                String::from_utf16_lossy(&cls[..len as usize])
            } else {
                String::new()
            };
            if cname != "SHELLDLL_DefView" && cname != "SysListView32" {
                let mut rc = RECT::default();
                if GetWindowRect(child, &mut rc).is_ok()
                    && (rc.right - rc.left) >= 200
                    && (rc.bottom - rc.top) >= 200
                {
                    return Some(child);
                }
            }
        }
        child = match FindWindowExW(parent, child, None, None) {
            Ok(next) if !next.0.is_null() => next,
            _ => break,
        };
    }
    None
}

const MAX_DYNAMIC_CAPTURE_W: i32 = 7680;
const MAX_DYNAMIC_CAPTURE_H: i32 = 4320;
const MAX_DYNAMIC_CAPTURE_PIXELS: i64 = 7680 * 2160;

/// 按宽高上限与总像素预算钳制动态壁纸抓帧尺寸，保持临时位图内存有界。
pub(super) fn clamp_dynamic_capture_size(raw_w: i32, raw_h: i32) -> (i32, i32) {
    let w = raw_w.clamp(1, MAX_DYNAMIC_CAPTURE_W);
    let max_h = (MAX_DYNAMIC_CAPTURE_PIXELS / i64::from(w))
        .clamp(1, i64::from(MAX_DYNAMIC_CAPTURE_H)) as i32;
    (w, raw_h.clamp(1, max_h))
}

/// 一次有界 `PrintWindow` 捕获到的动态壁纸宿主流缩略帧及其物理桌面边界矩形。
pub(super) struct CapturedDynamicFrame {
    pub(super) rect: (i32, i32, i32, i32),
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) bgra: Vec<u8>,
}

/// 将指定动态壁纸宿主窗口单次抓图并缩放为指定尺寸的 `BGRA` 缩略帧，供单屏或按屏裁剪复用。
pub(super) fn capture_window_frame_bgra(
    target: HWND,
    thumb_w: u32,
    thumb_h: u32,
) -> Option<CapturedDynamicFrame> {
    if thumb_w == 0 || thumb_h == 0 {
        return None;
    }
    // SAFETY: 所有 GDI DC / Bitmap 与选入状态均由 RAII Guard 托管，确保逆序恢复并立即释放临时位图。
    unsafe {
        let mut rc = RECT::default();
        GetWindowRect(target, &mut rc).ok()?;
        if rc.right <= rc.left || rc.bottom <= rc.top {
            return None;
        }
        // 支持双 4K / 异形拼接宽虚拟桌面，同时保持临时抓帧内存有界并在作用域结束立刻释放。
        let (src_w, src_h) = clamp_dynamic_capture_size(rc.right - rc.left, rc.bottom - rc.top);

        let screen_dc = ScreenDcGuard(GetDC(None));
        if screen_dc.0.is_invalid() {
            return None;
        }

        let thumb_dc = MemDcGuard(CreateCompatibleDC(screen_dc.0));
        if thumb_dc.0.is_invalid() {
            return None;
        }
        let thumb_bmp = BitmapGuard(CreateCompatibleBitmap(
            screen_dc.0,
            thumb_w as i32,
            thumb_h as i32,
        ));
        if thumb_bmp.0.is_invalid() {
            return None;
        }
        let thumb_sel = SelectedObjGuard {
            dc: thumb_dc.0,
            old: SelectObject(thumb_dc.0, HGDIOBJ(thumb_bmp.0.0)),
        };
        let _ = SetStretchBltMode(thumb_dc.0, HALFTONE);
        let _ = SetBrushOrgEx(thumb_dc.0, 0, 0, None);

        let blt_ok = {
            let full_dc = MemDcGuard(CreateCompatibleDC(screen_dc.0));
            if full_dc.0.is_invalid() {
                return None;
            }
            let full_bmp = BitmapGuard(CreateCompatibleBitmap(screen_dc.0, src_w, src_h));
            if full_bmp.0.is_invalid() {
                return None;
            }
            let _full_sel = SelectedObjGuard {
                dc: full_dc.0,
                old: SelectObject(full_dc.0, HGDIOBJ(full_bmp.0.0)),
            };
            let printed =
                PrintWindow(target, full_dc.0, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT_RAW))
                    .as_bool()
                    || PrintWindow(target, full_dc.0, PRINT_WINDOW_FLAGS(0)).as_bool();
            if !printed {
                return None;
            }
            StretchBlt(
                thumb_dc.0,
                0,
                0,
                thumb_w as i32,
                thumb_h as i32,
                full_dc.0,
                0,
                0,
                src_w,
                src_h,
                SRCCOPY,
            )
            .as_bool()
        };

        drop(thumb_sel);
        drop(thumb_dc);

        if !blt_ok {
            return None;
        }

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: thumb_w as i32,
                biHeight: -(thumb_h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; (thumb_w * thumb_h * 4) as usize];
        let lines = GetDIBits(
            screen_dc.0,
            thumb_bmp.0,
            0,
            thumb_h,
            Some(bgra.as_mut_ptr().cast()),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        if lines == 0 {
            return None;
        }
        Some(CapturedDynamicFrame {
            rect: (rc.left, rc.top, rc.left + src_w, rc.top + src_h),
            width: thumb_w,
            height: thumb_h,
            bgra,
        })
    }
}

/// 窄条裁剪映射：`src_*` 位于 `PrintWindow` 抓帧位图，`dst_*` 位于最终输出 DIB。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct StripCaptureMapping {
    pub(super) src_x: i32, pub(super) src_y: i32, pub(super) src_w: i32, pub(super) src_h: i32,
    pub(super) dst_x: i32, pub(super) dst_y: i32, pub(super) dst_w: i32, pub(super) dst_h: i32,
}

/// 将屏幕物理坐标下的折射窄条相对动态壁纸宿主 `host` 映射为抓帧/输出矩形（纯逻辑可测）。
/// 超出宿主的部分按宿主边界钳制；触发抓帧像素预算缩放时 source 按比例映射到抓帧位图。
pub(super) fn compute_strip_capture_mapping(
    host: (i32, i32, i32, i32),
    strip: (i32, i32, i32, i32),
    cap: (i32, i32),
    out: (i32, i32),
) -> Option<StripCaptureMapping> {
    let (hl, ht, hr, hb) = host;
    let (sl, st, sr, sb) = strip;
    let (cw, ch) = cap;
    let (ow, oh) = out;
    let (hw, hh) = (hr - hl, hb - ht);
    let (sw, sh) = (sr - sl, sb - st);
    if hw <= 0 || hh <= 0 || sw <= 0 || sh <= 0 || cw <= 0 || ch <= 0 || ow <= 0 || oh <= 0 {
        return None;
    }
    let (x0, x1) = (sl.max(hl).min(hr), sr.max(hl).min(hr));
    let (y0, y1) = (st.max(ht).min(hb), sb.max(ht).min(hb));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let cap_x0 = (i64::from(x0 - hl) * i64::from(cw) / i64::from(hw)) as i32;
    let cap_y0 = (i64::from(y0 - ht) * i64::from(ch) / i64::from(hh)) as i32;
    let cap_x1 = (i64::from(x1 - hl) * i64::from(cw) / i64::from(hw)) as i32;
    let cap_y1 = (i64::from(y1 - ht) * i64::from(ch) / i64::from(hh)) as i32;
    let dst_x0 = (i64::from(x0 - sl) * i64::from(ow) / i64::from(sw)) as i32;
    let dst_y0 = (i64::from(y0 - st) * i64::from(oh) / i64::from(sh)) as i32;
    let dst_x1 = (i64::from(x1 - sl) * i64::from(ow) / i64::from(sw)) as i32;
    let dst_y1 = (i64::from(y1 - st) * i64::from(oh) / i64::from(sh)) as i32;
    if cap_x1 <= cap_x0 || cap_y1 <= cap_y0 || dst_x1 <= dst_x0 || dst_y1 <= dst_y0 { return None; }
    Some(StripCaptureMapping {
        src_x: cap_x0, src_y: cap_y0, src_w: cap_x1 - cap_x0, src_h: cap_y1 - cap_y0,
        dst_x: dst_x0, dst_y: dst_y0, dst_w: dst_x1 - dst_x0, dst_h: dst_y1 - dst_y0,
    })
}

/// 一次 `PrintWindow(PW_RENDERFULLCONTENT)` 抓帧后按窄条映射裁剪到 `CreateDIBSection`。
unsafe fn capture_strip_frame_bgra(
    target: HWND, strip_x: i32, strip_y: i32, strip_w_px: u32, strip_h_px: u32,
) -> Option<(u32, u32, Vec<u8>)> {
    let mut rc = RECT::default();
    GetWindowRect(target, &mut rc).ok()?;
    let (host_w, host_h) = (rc.right - rc.left, rc.bottom - rc.top);
    if host_w <= 0 || host_h <= 0 { return None; }
    let (cap_w, cap_h) = clamp_dynamic_capture_size(host_w, host_h);
    let (out_w, out_h) = clamp_capture_size_px(strip_w_px, strip_h_px);
    let strip_r = strip_x.saturating_add(strip_w_px.min(i32::MAX as u32) as i32);
    let strip_b = strip_y.saturating_add(strip_h_px.min(i32::MAX as u32) as i32);
    let map = compute_strip_capture_mapping(
        (rc.left, rc.top, rc.right, rc.bottom),
        (strip_x, strip_y, strip_r, strip_b),
        (cap_w, cap_h),
        (out_w as i32, out_h as i32),
    )?;

    let screen_dc = ScreenDcGuard(GetDC(None));
    if screen_dc.0.is_invalid() { return None; }
    let full_dc = MemDcGuard(CreateCompatibleDC(screen_dc.0));
    if full_dc.0.is_invalid() { return None; }
    let full_bmp = BitmapGuard(CreateCompatibleBitmap(screen_dc.0, cap_w, cap_h));
    if full_bmp.0.is_invalid() { return None; }
    let _full_sel = SelectedObjGuard {
        dc: full_dc.0,
        old: SelectObject(full_dc.0, HGDIOBJ(full_bmp.0.0)),
    };
    if !PrintWindow(target, full_dc.0, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT_RAW)).as_bool() {
        return None;
    }

    let out_dc = MemDcGuard(CreateCompatibleDC(screen_dc.0));
    if out_dc.0.is_invalid() { return None; }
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
    let dib = CreateDIBSection(out_dc.0, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
    if dib.is_invalid() || bits.is_null() { return None; }
    let out_bmp = BitmapGuard(dib);
    let old = SelectObject(out_dc.0, HGDIOBJ(out_bmp.0.0));
    if old.is_invalid() { return None; }
    let _out_sel = SelectedObjGuard { dc: out_dc.0, old };
    let byte_len = (out_w as usize) * (out_h as usize) * 4;
    std::ptr::write_bytes(bits, 0, byte_len);
    let (sx, sy, sw, sh) = (map.src_x, map.src_y, map.src_w, map.src_h);
    let (dx, dy, dw, dh) = (map.dst_x, map.dst_y, map.dst_w, map.dst_h);
    let blt_ok = if sw == dw && sh == dh {
        BitBlt(out_dc.0, dx, dy, dw, dh, full_dc.0, sx, sy, SRCCOPY).is_ok()
    } else {
        let _ = SetStretchBltMode(out_dc.0, HALFTONE);
        let _ = SetBrushOrgEx(out_dc.0, 0, 0, None);
        StretchBlt(out_dc.0, dx, dy, dw, dh, full_dc.0, sx, sy, sw, sh, SRCCOPY).as_bool()
    };
    if !blt_ok { return None; }
    let _ = GdiFlush();
    let pixels = std::slice::from_raw_parts_mut(bits.cast::<u8>(), byte_len);
    for px in pixels.as_chunks_mut::<4>().0 { px[3] = 255; }
    Some((out_w, out_h, pixels.to_vec()))
}

fn downsample_strip_64x36(w: u32, h: u32, bgra: &[u8]) -> Option<Vec<u8>> {
    const DST_W: usize = 64;
    const DST_H: usize = 36;
    if w == 0 || h == 0 { return None; }
    let expected = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    if bgra.len() < expected { return None; }
    let (sw, sh) = (w as usize, h as usize);
    let mut out = vec![0u8; DST_W * DST_H * 4];
    for dy in 0..DST_H {
        let sy = ((dy * sh + sh / 2) / DST_H).min(sh - 1);
        for dx in 0..DST_W {
            let sx = ((dx * sw + sw / 2) / DST_W).min(sw - 1);
            let src = (sy * sw + sx) * 4;
            let dst = (dy * DST_W + dx) * 4;
            out[dst..dst + 4].copy_from_slice(&bgra[src..src + 4]);
        }
    }
    Some(out)
}

/// 动态壁纸实时跟随的后台 WorkerW 直采入口：静态壁纸/宿主无响应/超时/全黑帧一律返回 `None`。
pub fn capture_dynamic_backdrop_strip(
    strip_x: i32, strip_y: i32, strip_w_px: u32, strip_h_px: u32,
    want_thumb: bool, shutdown: &AtomicBool,
) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
    if shutdown.load(Ordering::Acquire) { return None; }
    let target = find_dynamic_wallpaper_hwnd()?;
    if !is_dynamic_wallpaper_tree_responsive(target, DYNAMIC_PROBE_TIMEOUT_MS) { return None; }
    let target_raw = target.0 as isize;
    let outcome = run_bounded_with_cancel(
        print_window_in_flight(),
        PRINT_WINDOW_TIMEOUT,
        PRINT_WINDOW_CANCEL_SLICE,
        shutdown,
        move || unsafe {
            capture_strip_frame_bgra(HWND(target_raw as *mut _), strip_x, strip_y, strip_w_px, strip_h_px)
        },
    );
    let (w, h, bgra) = match outcome {
        BoundedOutcome::Completed(Some(frame)) => frame,
        BoundedOutcome::TimedOut => {
            if !PRINT_WINDOW_TIMEOUT_LOGGED.swap(true, Ordering::AcqRel) {
                logger::warn("动态壁纸实时折射抓帧超时，保留当前底图");
            }
            return None;
        }
        _ => return None,
    };
    let thumb = downsample_strip_64x36(w, h, &bgra)?;
    if is_likely_black_frame_bgra(&thumb) { return None; }
    Some((bgra, want_thumb.then_some(thumb)))
}
