use crate::core::config::icon_cache_dir;
use crate::core::config::validate_custom_icon_path;
use crate::core::icon_normalize::{
    decode_png_straight_rgba, normalize_icon_with_style, IconStyle, NORMALIZED_SIZE,
};
use crate::core::logger;
use crate::core::model::fnv1a64_hex;
use std::fs::{self, File};
use std::io::BufWriter;
use std::mem::size_of;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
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

const ALL_ICON_STYLES: [IconStyle; 3] = [
    IconStyle::LiquidGlass,
    IconStyle::Squircle,
    IconStyle::Original,
];

fn source_mtime_secs(source: &str) -> Option<u64> {
    fs::metadata(source)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
}

static TMP_PNG_SEQ: AtomicU64 = AtomicU64::new(0);

fn normalize_cache_source(source: &str) -> String {
    source.trim().replace('/', "\\").to_lowercase()
}

fn cache_path_for_source(source: &str, mtime_secs: u64, style: IconStyle) -> std::path::PathBuf {
    let norm = normalize_cache_source(source);
    let key = fnv1a64_hex(&format!(
        "{norm}|{mtime_secs}|sz={NORMALIZED_SIZE}|style={}",
        style.cache_tag()
    ));
    icon_cache_dir().join(format!("{key}.png"))
}

/// 轻量校验磁盘缓存 PNG：文件非空且能用 `png::Decoder` 正常读取 PNG 头信息。
pub(crate) fn is_valid_cached_png(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() == 0 {
        return false;
    }
    let Ok(file) = File::open(path) else {
        return false;
    };
    png::Decoder::new(file).read_info().is_ok()
}

/// 该源在全部 IconStyle 下可能对应的磁盘缓存 PNG 路径（供单项 GPU 位图失效使用）。
pub fn cached_icon_paths_for_source(source: &str) -> Vec<String> {
    let mtime_secs = source_mtime_secs(source).unwrap_or(0);
    ALL_ICON_STYLES
        .iter()
        .map(|style| {
            cache_path_for_source(source, mtime_secs, *style)
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

/// 删除该源在所有 IconStyle 下的磁盘缓存 PNG；不存在的文件静默忽略。
pub fn invalidate_icon_cache_for_source(source: &str) {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return;
    }
    let mtime_secs = source_mtime_secs(trimmed).unwrap_or(0);
    for style in ALL_ICON_STYLES {
        let path = cache_path_for_source(trimmed, mtime_secs, style);
        if let Err(err) = fs::remove_file(&path) {
            if err.kind() != std::io::ErrorKind::NotFound {
                logger::warn(&format!(
                    "删除图标磁盘缓存失败 ({}): {err}",
                    logger::redact_path(&path.to_string_lossy())
                ));
            }
        }
    }
}

/// 从自选图标（`.png` / `.ico` / `.exe`）加载并归一化到磁盘缓存。
/// 失败时返回不含原始路径的错误描述，由扫描层记录脱敏 WARN 并回退原目标图标。
pub fn extract_or_load_custom_icon(
    source: &str,
    style: IconStyle,
    stats: &mut IconCacheStats,
) -> Result<String, String> {
    let Some(expanded) = validate_custom_icon_path(source) else {
        return Err("不支持的自选图标扩展名（仅接受 .png / .ico / .exe）".to_string());
    };
    let mtime_secs = source_mtime_secs(&expanded)
        .ok_or_else(|| "自选图标文件不存在或无法读取元数据".to_string())?;
    let cache_dir = icon_cache_dir();
    fs::create_dir_all(&cache_dir).map_err(|e| format!("创建图标缓存目录失败: {e}"))?;
    let png_path = cache_path_for_source(&expanded, mtime_secs, style);
    if png_path.exists() {
        if is_valid_cached_png(&png_path) {
            stats.cache_hits += 1;
            return Ok(png_path.to_string_lossy().into_owned());
        }
        let _ = fs::remove_file(&png_path);
    }
    let ext = std::path::Path::new(&expanded)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    let (w, h, straight_rgba) = match ext.as_str() {
        "png" => decode_png_straight_rgba(std::path::Path::new(&expanded))?,
        "ico" | "exe" => extract_shell_icon_rgba(&expanded, NORMALIZED_SIZE as i32)?,
        _ => return Err("不支持的自选图标扩展名".to_string()),
    };
    let normalized = normalize_icon_with_style(w, h, straight_rgba, style);
    write_png_rgba(&png_path, NORMALIZED_SIZE, NORMALIZED_SIZE, &normalized)
        .map_err(|e| format!("写入自选图标缓存失败: {e}"))?;
    stats.extracted += 1;
    Ok(png_path.to_string_lossy().into_owned())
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

    let mtime_secs = source_mtime_secs(target).unwrap_or(0);
    let png_path = cache_path_for_source(target, mtime_secs, style);

    if png_path.exists() {
        if is_valid_cached_png(&png_path) {
            stats.cache_hits += 1;
            return Some(png_path.to_string_lossy().into_owned());
        }
        let _ = fs::remove_file(&png_path);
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
    let pid = std::process::id();
    let seq = TMP_PNG_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut tmp_name = path
        .file_name()
        .map(std::ffi::OsString::from)
        .unwrap_or_else(|| std::ffi::OsString::from("icon.png"));
    tmp_name.push(format!(".tmp.{pid}.{seq}"));
    let tmp_path = path.with_file_name(tmp_name);
    let write_res = (|| -> Result<(), String> {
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
            .map_err(|e| format!("写入 PNG 数据失败: {e}"))
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    fs::rename(&tmp_path, path).or_else(|_| {
        let _ = fs::remove_file(path);
        fs::rename(&tmp_path, path).map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            format!("替换缓存 PNG 失败: {e}")
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn cache_key_normalizes_case_slashes_and_whitespace() {
        let p1 = cache_path_for_source(r"  C:/Apps/Foo/Bar.exe ", 42, IconStyle::LiquidGlass);
        let p2 = cache_path_for_source(r"c:\apps\foo\bar.exe", 42, IconStyle::LiquidGlass);
        assert_eq!(p1, p2);
    }

    #[test]
    fn is_valid_cached_png_rejects_empty_and_corrupt_and_accepts_valid_png() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "edgewave_icon_cache_test_{}_{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");

        let empty = dir.join("empty.png");
        fs::write(&empty, []).unwrap();
        assert!(!is_valid_cached_png(&empty));

        let corrupt = dir.join("corrupt.png");
        fs::write(&corrupt, b"not a real png file at all").unwrap();
        assert!(!is_valid_cached_png(&corrupt));

        let valid = dir.join("valid.png");
        write_png_rgba(&valid, 1, 1, &[255, 0, 0, 255]).expect("write 1x1 png");
        assert!(is_valid_cached_png(&valid));

        let _ = fs::remove_dir_all(&dir);
    }
}
