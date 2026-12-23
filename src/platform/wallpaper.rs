use crate::core::logger;
use crate::core::theme_luminance::{
    decide_light_theme, is_likely_black_frame_bgra, sample_edge_theme_bgra,
};
use std::fs;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, UNIX_EPOCH};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{BOOL, ERROR_SUCCESS, GENERIC_READ, HWND};
use windows::Win32::Graphics::Dwm::DwmGetColorizationColor;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE,
    REG_DWORD,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

mod bounded;
mod dynamic;
#[cfg(test)]
mod tests;

use self::bounded::{print_window_in_flight, run_bounded_with_cancel, BoundedOutcome};
use self::dynamic::{
    capture_window_thumbnail_bgra, find_dynamic_wallpaper_hwnd,
    is_dynamic_wallpaper_tree_responsive,
};

pub(super) const SAMPLE_W: u32 = 64;
pub(super) const SAMPLE_H: u32 = 36;
pub(super) const PW_RENDERFULLCONTENT_RAW: u32 = 2;
/// 动态壁纸窗口 `WM_NULL` 探活超时（毫秒）。
const DYNAMIC_PROBE_TIMEOUT_MS: u32 = 120;
/// `PrintWindow` 隔离执行上限；超时即回退 DWM/系统主题，避免挂死 StaWorker。
const PRINT_WINDOW_TIMEOUT: Duration = Duration::from_millis(400);
/// 等待 `PrintWindow` 期间响应退出取消的轮询片长。
const PRINT_WINDOW_CANCEL_SLICE: Duration = Duration::from_millis(20);

static PRINT_WINDOW_TIMEOUT_LOGGED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone)]
pub struct WallpaperThemeSample {
    pub is_light: bool,
    pub luminance: Option<f32>,
    pub accent_rgb: Option<[u8; 3]>,
    pub is_dynamic: bool,
    pub source: String,
}

struct RegKeyGuard(HKEY);

impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 当前结构体独占注册表键句柄，析构时关闭一次。
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

/// 轻量壁纸指纹（用于检测 Windows 幻灯片循环换图或第三方壁纸替换，零图像解码开销）。
pub fn current_wallpaper_fingerprint() -> Option<(u64, u64)> {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let transcoded = PathBuf::from(appdata).join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
        if let Ok(meta) = fs::metadata(&transcoded) {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            return Some((mtime, meta.len()));
        }
    }
    if let Some(p) = query_spi_desktop_wallpaper() {
        if let Ok(meta) = fs::metadata(&p) {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            return Some((mtime, meta.len()));
        }
    }
    None
}

/// 在已初始化 STA COM 的后台线程中采样壁纸亮度与主题色；若进程正在退出则尽快取消返回 `None`。
/// 分级策略：
/// 1. 若检测到 WorkerW 下的动态壁纸子窗口，先做非阻塞探活并在有界超时内缩略采样；
/// 2. 否则解码当前静态/幻灯片壁纸（优先最新 TranscodedWallpaper / SPI 路径）；
/// 3. 若动态壁纸卡顿/黑帧或静态图不可读，自动回退 DWM 主题色 + SystemUsesLightTheme。
pub fn sample_auto_theme_in_sta_cancellable(
    is_right: bool,
    prev_is_light: Option<bool>,
    shutdown: &AtomicBool,
) -> Option<WallpaperThemeSample> {
    if shutdown.load(Ordering::Acquire) {
        return None;
    }

    // 通道 1：检测动态壁纸引擎宿主窗口（Wallpaper Engine / Lively / WinRust 视频层）
    if let Some(dyn_hwnd) = find_dynamic_wallpaper_hwnd() {
        if shutdown.load(Ordering::Acquire) {
            return None;
        }
        if is_dynamic_wallpaper_tree_responsive(dyn_hwnd, DYNAMIC_PROBE_TIMEOUT_MS) {
            let target_raw = dyn_hwnd.0 as isize;
            match run_bounded_with_cancel(
                print_window_in_flight(),
                PRINT_WINDOW_TIMEOUT,
                PRINT_WINDOW_CANCEL_SLICE,
                shutdown,
                move || capture_window_thumbnail_bgra(HWND(target_raw as *mut _)),
            ) {
                BoundedOutcome::Cancelled => return None,
                BoundedOutcome::Completed(Some(bgra)) => {
                    PRINT_WINDOW_TIMEOUT_LOGGED.store(false, Ordering::Release);
                    if !is_likely_black_frame_bgra(&bgra) {
                        if let Some(metrics) =
                            sample_edge_theme_bgra(SAMPLE_W, SAMPLE_H, &bgra, is_right)
                        {
                            let is_light = decide_light_theme(metrics.luminance, prev_is_light);
                            let accent = metrics.accent_rgb.or_else(query_dwm_accent_rgb);
                            return Some(WallpaperThemeSample {
                                is_light,
                                luminance: Some(metrics.luminance),
                                accent_rgb: accent,
                                is_dynamic: true,
                                source: "WorkerW(动态壁纸实时帧)".to_string(),
                            });
                        }
                    }
                }
                BoundedOutcome::TimedOut => {
                    if !PRINT_WINDOW_TIMEOUT_LOGGED.swap(true, Ordering::AcqRel) {
                        logger::warn("动态壁纸缩略抓帧超时，已回退系统/DWM 主题色");
                    }
                }
                BoundedOutcome::Busy | BoundedOutcome::Completed(None) => {}
            }
        } else if !PRINT_WINDOW_TIMEOUT_LOGGED.swap(true, Ordering::AcqRel) {
            logger::warn("检测到动态壁纸窗口暂未响应，已回退系统/DWM 主题色");
        }
        if shutdown.load(Ordering::Acquire) {
            return None;
        }
        // 动态壁纸处于硬件保护/独占 DXGI 返回黑帧或暂未响应时，回退 DWM 主题色 + 系统明暗
        let sys_light = query_system_uses_light_theme().unwrap_or(false);
        return Some(WallpaperThemeSample {
            is_light: sys_light,
            luminance: None,
            accent_rgb: query_dwm_accent_rgb(),
            is_dynamic: true,
            source: "DWM主题色(动态壁纸硬件层回退)".to_string(),
        });
    }

    if shutdown.load(Ordering::Acquire) {
        return None;
    }

    // 通道 2：静态壁纸或 Windows 幻灯片循环壁纸（WIC 64x36 缩略解码）
    if let Some(wp_path) = resolve_wallpaper_path() {
        if shutdown.load(Ordering::Acquire) {
            return None;
        }
        match decode_wallpaper_thumbnail_bgra(&wp_path) {
            Ok(bgra) => {
                if let Some(metrics) = sample_edge_theme_bgra(SAMPLE_W, SAMPLE_H, &bgra, is_right) {
                    let is_light = decide_light_theme(metrics.luminance, prev_is_light);
                    let accent = metrics.accent_rgb.or_else(query_dwm_accent_rgb);
                    return Some(WallpaperThemeSample {
                        is_light,
                        luminance: Some(metrics.luminance),
                        accent_rgb: accent,
                        is_dynamic: false,
                        source: wp_path.to_string_lossy().into_owned(),
                    });
                }
            }
            Err(err) => {
                logger::warn(&format!(
                    "壁纸缩略图解码失败，回退系统主题 ({}): {err}",
                    logger::redact_path(&wp_path.to_string_lossy())
                ));
            }
        }
    }

    if shutdown.load(Ordering::Acquire) {
        return None;
    }

    // 通道 3：系统明暗 + DWM 强调色回退
    let sys_light = query_system_uses_light_theme().unwrap_or(false);
    Some(WallpaperThemeSample {
        is_light: sys_light,
        luminance: None,
        accent_rgb: query_dwm_accent_rgb(),
        is_dynamic: false,
        source: "SystemUsesLightTheme+DWM".to_string(),
    })
}

/// 读取 Windows DWM 当前色彩强调色（ARGB -> RGB）。
pub fn query_dwm_accent_rgb() -> Option<[u8; 3]> {
    let mut argb = 0u32;
    let mut opaque = BOOL(0);
    // SAFETY: 只读查询系统 DWM 主题色。
    unsafe {
        DwmGetColorizationColor(&mut argb, &mut opaque).ok()?;
    }
    let r = ((argb >> 16) & 0xFF) as u8;
    let g = ((argb >> 8) & 0xFF) as u8;
    let b = (argb & 0xFF) as u8;
    Some([r, g, b])
}

fn resolve_wallpaper_path() -> Option<PathBuf> {
    let spi = query_spi_desktop_wallpaper().filter(|p| is_readable_image_candidate(p));
    let transcoded = std::env::var_os("APPDATA")
        .map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Themes\TranscodedWallpaper"))
        .filter(|p| p.is_file());

    // 幻灯片模式下 TranscodedWallpaper 始终保存当前正在展示的那张壁纸；优先选取更新较新的文件
    match (spi, transcoded) {
        (Some(s), Some(t)) => {
            let s_mtime = fs::metadata(&s).and_then(|m| m.modified()).ok();
            let t_mtime = fs::metadata(&t).and_then(|m| m.modified()).ok();
            if t_mtime >= s_mtime {
                Some(t)
            } else {
                Some(s)
            }
        }
        (Some(s), None) => Some(s),
        (None, Some(t)) => Some(t),
        (None, None) => std::env::var_os("LOCALAPPDATA")
            .map(|l| PathBuf::from(l).join(r"rs-shell\wallpaper.bmp"))
            .filter(|p| p.is_file()),
    }
}

fn is_readable_image_candidate(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        None => true, // 例如 TranscodedWallpaper（无扩展名 JPEG）
        Some("jpg" | "jpeg" | "png" | "bmp" | "webp" | "tif" | "tiff" | "dib") => true,
        _ => false,
    }
}

fn query_spi_desktop_wallpaper() -> Option<PathBuf> {
    let mut buf = [0u16; 520];
    // SAFETY: SystemParametersInfoW(SPI_GETDESKWALLPAPER) 写入最多 buf.len() 个 UTF-16 字符。
    unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr().cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .ok()?;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..len]).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(PathBuf::from(s))
    }
}

fn decode_wallpaper_thumbnail_bgra(path: &Path) -> Result<Vec<u8>, String> {
    let wide = HSTRING::from(path.as_os_str());
    // SAFETY: 在 STA 线程使用 Windows Imaging Component (WIC) 将任意格式壁纸缩放到 64x36 BGRA。
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("CoCreateInstance(WIC) 失败: {e}"))?;

        let decoder = factory
            .CreateDecoderFromFilename(
                PCWSTR(wide.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .map_err(|e| format!("WIC CreateDecoderFromFilename 失败: {e}"))?;

        let frame = decoder
            .GetFrame(0)
            .map_err(|e| format!("WIC GetFrame(0) 失败: {e}"))?;

        let scaler = factory
            .CreateBitmapScaler()
            .map_err(|e| format!("WIC CreateBitmapScaler 失败: {e}"))?;
        scaler
            .Initialize(&frame, SAMPLE_W, SAMPLE_H, WICBitmapInterpolationModeFant)
            .map_err(|e| format!("WIC BitmapScaler::Initialize 失败: {e}"))?;

        let converter = factory
            .CreateFormatConverter()
            .map_err(|e| format!("WIC CreateFormatConverter 失败: {e}"))?;
        converter
            .Initialize(
                &scaler,
                &GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .map_err(|e| format!("WIC FormatConverter::Initialize 失败: {e}"))?;

        let stride = SAMPLE_W * 4;
        let mut buf = vec![0u8; (stride * SAMPLE_H) as usize];
        converter
            .CopyPixels(std::ptr::null(), stride, &mut buf)
            .map_err(|e| format!("WIC CopyPixels 失败: {e}"))?;
        Ok(buf)
    }
}

fn query_system_uses_light_theme() -> Option<bool> {
    // SAFETY: 只读查询 HKCU Personalize\SystemUsesLightTheme DWORD 值。
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        ) != ERROR_SUCCESS
        {
            return None;
        }
        let guard = RegKeyGuard(hkey);

        let mut val = 0u32;
        let mut size = size_of::<u32>() as u32;
        let mut kind = REG_DWORD;
        let err = RegQueryValueExW(
            guard.0,
            w!("SystemUsesLightTheme"),
            None,
            Some(&mut kind),
            Some((&mut val as *mut u32).cast::<u8>()),
            Some(&mut size),
        );
        if err == ERROR_SUCCESS {
            Some(val != 0)
        } else {
            None
        }
    }
}
