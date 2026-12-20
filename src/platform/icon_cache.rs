use crate::core::config::icon_cache_dir;
use crate::core::icon_normalize::{normalize_icon_with_style, IconStyle, NORMALIZED_SIZE};
use crate::core::logger;
use crate::core::model::fnv1a64_hex;
use std::fs::{self, File};
use std::io::BufWriter;
use std::mem::size_of;
use std::path::Path;
use std::time::UNIX_EPOCH;
use windows::core::{Interface, HSTRING};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::UI::Shell::{
    IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF, SIIGBF_BIGGERSIZEOK,
    SIIGBF_ICONONLY,
};

#[derive(Debug, Default)]
pub struct IconCacheStats {
    pub cache_hits: usize,
    pub extracted: usize,
    pub failed: usize,
}

/// RAII 封装，确保任意返回路径都释放 GDI `HBITMAP`，零句柄泄漏。
struct HBitmapGuard(HBITMAP);

impl Drop for HBitmapGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 当前结构体独占该 HBITMAP，释放一次。
            unsafe {
                let _ = DeleteObject(self.0);
            }
        }
    }
}

/// RAII 封装，确保 `GetDC(None)` 配对调用 `ReleaseDC`。
struct ScreenDcGuard(HDC);

impl Drop for ScreenDcGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 与 GetDC(None) 配对释放屏幕设备上下文。
            unsafe {
                ReleaseDC(None, self.0);
            }
        }
    }
}

/// 提取并归一化图标为高清 `96x96` PNG 缓存；命中磁盘缓存直接返回路径。
/// 必须在已初始化 `COINIT_APARTMENTTHREADED` 的 STA 线程中调用。
pub fn extract_or_load_icon(
    target: &str,
    style: IconStyle,
    stats: &mut IconCacheStats,
) -> Option<String> {
    let cache_dir = icon_cache_dir();
    if let Err(err) = fs::create_dir_all(&cache_dir) {
        logger::warn(&format!("创建图标缓存目录失败: {err}"));
        stats.failed += 1;
        return None;
    }

    let mtime_secs = fs::metadata(target)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let key = fnv1a64_hex(&format!(
        "{target}|{mtime_secs}|sz={NORMALIZED_SIZE}|style={}",
        style.cache_tag()
    ));
    let png_path = cache_dir.join(format!("{key}.png"));

    if png_path.exists()
        && fs::metadata(&png_path)
            .map(|m| m.len() > 0)
            .unwrap_or(false)
    {
        stats.cache_hits += 1;
        return Some(png_path.to_string_lossy().into_owned());
    }

    let (w, h, straight_rgba) = match extract_shell_icon_rgba(target, NORMALIZED_SIZE as i32) {
        Ok(res) => res,
        Err(err) => {
            logger::warn(&format!(
                "图标提取跳过 ({}): {err}",
                logger::redact_path(target)
            ));
            stats.failed += 1;
            return None;
        }
    };

    let normalized = normalize_icon_with_style(w, h, straight_rgba, style);
    if let Err(err) = write_png_rgba(&png_path, NORMALIZED_SIZE, NORMALIZED_SIZE, &normalized) {
        logger::warn(&format!(
            "图标缓存写入失败 ({}): {err}",
            logger::redact_path(&png_path.to_string_lossy())
        ));
        stats.failed += 1;
        return None;
    }

    stats.extracted += 1;
    Some(png_path.to_string_lossy().into_owned())
}

fn extract_shell_icon_rgba(target: &str, size_px: i32) -> Result<(u32, u32, Vec<u8>), String> {
    // SAFETY: 在 STA 线程调用 IShellItemImageFactory，返回的 HBITMAP 立刻装入 RAII HBitmapGuard。
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(target), None)
            .map_err(|e| format!("SHCreateItemFromParsingName 失败: {e}"))?;
        let factory: IShellItemImageFactory = item
            .cast()
            .map_err(|e| format!("cast IShellItemImageFactory 失败: {e}"))?;

        let req_size = SIZE {
            cx: size_px,
            cy: size_px,
        };
        let flags = SIIGBF(SIIGBF_BIGGERSIZEOK.0 | SIIGBF_ICONONLY.0);
        let hbm_raw = factory
            .GetImage(req_size, flags)
            .or_else(|_| factory.GetImage(req_size, SIIGBF_BIGGERSIZEOK))
            .map_err(|e| format!("GetImage 失败: {e}"))?;
        let hbm = HBitmapGuard(hbm_raw);

        let mut bm = BITMAP::default();
        let got = GetObjectW(
            hbm.0,
            size_of::<BITMAP>() as i32,
            Some((&mut bm as *mut BITMAP).cast()),
        );
        if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
            return Err("GetObjectW 读取位图尺寸无效".to_string());
        }

        let w = bm.bmWidth as u32;
        let h = bm.bmHeight as u32;
        let dc = ScreenDcGuard(GetDC(None));
        if dc.0.is_invalid() {
            return Err("GetDC(None) 失败".to_string());
        }

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: bm.bmWidth,
                // 负数高度表示自顶向下扫描行，避免图像上下颠倒
                biHeight: -bm.bmHeight,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let byte_len = (w as usize)
            .saturating_mul(h as usize)
            .saturating_mul(4);
        let mut bgra = vec![0u8; byte_len];
        let lines = GetDIBits(
            dc.0,
            hbm.0,
            0,
            h,
            Some(bgra.as_mut_ptr().cast()),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        if lines == 0 {
            return Err("GetDIBits 读取像素失败".to_string());
        }

        // BGRA -> 直通 RGBA，交给 pure Rust icon_normalize 统一处理
        for px in bgra.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
        }
        Ok((w, h, bgra))
    }
}

fn write_png_rgba(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let tmp_path = path.with_extension("png.tmp");
    {
        let file = File::create(&tmp_path).map_err(|e| format!("创建临时 PNG 失败: {e}"))?;
        let writer = BufWriter::new(file);
        let mut encoder = png::Encoder::new(writer, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut png_writer = encoder
            .write_header()
            .map_err(|e| format!("写入 PNG 头失败: {e}"))?;
        png_writer
            .write_image_data(rgba)
            .map_err(|e| format!("写入 PNG 数据失败: {e}"))?;
    }
    fs::rename(&tmp_path, path).or_else(|_| {
        let _ = fs::remove_file(path);
        fs::rename(&tmp_path, path).map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            format!("替换缓存 PNG 失败: {e}")
        })
    })
}
