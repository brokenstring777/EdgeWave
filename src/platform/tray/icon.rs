use std::mem::size_of;
use std::ptr::null_mut;
use windows::core::PCWSTR;
use windows::Win32::Foundation::BOOL;
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, GetSystemMetrics, LoadImageW, HICON, ICONINFO, IMAGE_ICON, LR_DEFAULTCOLOR,
    SM_CXSMICON, SM_CYSMICON,
};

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

/// 优先按当前系统托盘小图标物理尺寸加载内置多分辨率图标资源（ID=1），保证高 DPI 下清晰无锯齿。
pub(super) fn load_embedded_tray_icon() -> Option<HICON> {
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
pub(super) fn create_wave_tray_icon() -> Option<HICON> {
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
        let color_bm =
            CreateDIBSection(HDC::default(), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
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
