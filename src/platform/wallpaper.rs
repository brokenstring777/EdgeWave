use crate::core::logger;
use crate::core::model::{fnv1a64, MonitorSampleTarget, MonitorWallpaperSample};
use crate::core::theme_luminance::{
    crop_bgra_normalized, is_likely_black_frame_bgra, normalized_crop_in_bounds,
    sample_edge_theme_bgra,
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
mod desktop_com;
mod dynamic;
mod live_strip;
#[cfg(test)]
mod tests;

use self::bounded::{print_window_in_flight, run_bounded_with_cancel, BoundedOutcome};
use self::dynamic::{
    capture_window_frame_bgra, find_dynamic_wallpaper_hwnd, is_dynamic_wallpaper_tree_responsive,
};
pub use self::live_strip::{
    capture_dynamic_backdrop_strip, recycle_live_strip_bgra, release_live_strip_cache,
    LiveStripBgraGuard,
};

pub(super) const SAMPLE_W: u32 = 64;
pub(super) const SAMPLE_H: u32 = 36;
/// 跨屏全景（`DWPOS_SPAN`）与多屏动态壁纸单次抓帧缩略尺寸，保证按屏裁剪后每屏仍有充足像素。
pub(super) const SPAN_SAMPLE_W: u32 = 192;
pub(super) const SPAN_SAMPLE_H: u32 = 108;
pub(super) const PW_RENDERFULLCONTENT_RAW: u32 = 2;
/// 动态壁纸窗口 `WM_NULL` 探活超时（毫秒）。
const DYNAMIC_PROBE_TIMEOUT_MS: u32 = 120;
/// `PrintWindow` 隔离执行上限；超时即回退 DWM/系统主题，避免挂死 StaWorker。
const PRINT_WINDOW_TIMEOUT: Duration = Duration::from_millis(400);
/// 等待 `PrintWindow` 期间响应退出取消的轮询片长。
const PRINT_WINDOW_CANCEL_SLICE: Duration = Duration::from_millis(20);
/// `CachedFiles` 元数据指纹折叠的最大文件条目数上限。
const MAX_CACHED_WALLPAPER_ENTRIES: usize = 64;

static PRINT_WINDOW_TIMEOUT_LOGGED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone)]
pub struct MultiMonitorWallpaperSample {
    pub samples: Vec<MonitorWallpaperSample>,
    pub fallback_is_light: bool,
    pub fallback_accent: Option<[u8; 3]>,
    pub is_dynamic: bool,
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

fn file_mtime_ms_and_len(path: &Path) -> Option<(u64, u64)> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    Some((mtime, meta.len()))
}

fn fold_u64_fnv(acc: &mut u64, val: u64) {
    for b in val.to_le_bytes() {
        *acc ^= u64::from(b);
        *acc = acc.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

fn collect_dir_file_metadata(
    dir: &Path,
    key_prefix: &str,
    name_prefix: Option<&str>,
    records: &mut Vec<(String, u64, u64)>,
) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut collected = 0usize;
    for entry in rd.flatten().take(MAX_CACHED_WALLPAPER_ENTRIES * 4) {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if let Some(prefix) = name_prefix {
            if !name.starts_with(prefix) {
                continue;
            }
        }
        if collected >= MAX_CACHED_WALLPAPER_ENTRIES {
            break;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        records.push((format!("{key_prefix}{name}"), mtime, meta.len()));
        collected += 1;
    }
}

pub(super) fn compute_wallpaper_fingerprint_from_paths(
    transcoded: Option<&Path>,
    cached_dir: Option<&Path>,
    spi_fallback: Option<&Path>,
) -> Option<(u64, u64)> {
    let mut records: Vec<(String, u64, u64)> = Vec::new();
    if let Some((mtime, len)) = transcoded.and_then(file_mtime_ms_and_len) {
        records.push(("__transcoded__".to_string(), mtime, len));
    }
    if let Some(themes_dir) = transcoded
        .and_then(Path::parent)
        .filter(|p| !p.as_os_str().is_empty())
    {
        collect_dir_file_metadata(themes_dir, "themes/", Some("transcoded_"), &mut records);
    }
    if let Some(dir) = cached_dir {
        collect_dir_file_metadata(dir, "cached/", None, &mut records);
    }
    if !records.is_empty() {
        records.sort_by(|a, b| a.0.cmp(&b.0));
        let mut h_meta: u64 = 0xcbf2_9ce4_8422_2325;
        let mut h_mix: u64 = 0x8422_2325_cbf2_9ce4;
        for (name, mtime, len) in &records {
            fold_u64_fnv(&mut h_meta, fnv1a64(name.as_bytes()));
            fold_u64_fnv(&mut h_meta, *mtime);
            fold_u64_fnv(&mut h_meta, *len);
            h_mix = h_mix
                .rotate_left(13)
                .wrapping_add(*len)
                .wrapping_add((*mtime).rotate_right(7));
        }
        return Some((h_meta, h_mix ^ (records.len() as u64)));
    }
    spi_fallback.and_then(file_mtime_ms_and_len)
}

/// 轻量多屏壁纸指纹：零文件读取、零图像解码，折叠 `TranscodedWallpaper`、`Themes\Transcoded_00x`
/// 与 `Themes\CachedFiles\` 文件元数据（文件名 + 大小 + mtime），确保多屏仅副屏换图可稳定感知。
pub fn current_wallpaper_fingerprint() -> Option<(u64, u64)> {
    let themes_dir = std::env::var_os("APPDATA")
        .map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Themes"));
    let transcoded = themes_dir.as_ref().map(|d| d.join("TranscodedWallpaper"));
    let cached_dir = themes_dir.as_ref().map(|d| d.join("CachedFiles"));
    if let Some(fp) = compute_wallpaper_fingerprint_from_paths(
        transcoded.as_deref(),
        cached_dir.as_deref(),
        None,
    ) {
        return Some(fp);
    }
    let spi = query_spi_desktop_wallpaper();
    compute_wallpaper_fingerprint_from_paths(None, None, spi.as_deref())
}

/// 查询回退主题（系统明暗 + DWM 强调色），统一供 Worker 与实时折射黑帧路径复用。
pub fn query_fallback_theme() -> (bool, Option<[u8; 3]>) {
    (
        query_system_uses_light_theme().unwrap_or(false),
        query_dwm_accent_rgb(),
    )
}

/// 在已初始化 STA COM 的后台线程中按显示器独立采样壁纸亮度与主题色；退出时尽快协作取消返回 `None`。
/// 分级策略：
/// 1. 若检测到动态壁纸宿主活跃，整批严格执行**单次**受 C1 契约保护的有界 `PrintWindow` 抓帧，
///    再按各屏物理矩形安全裁剪出每屏对应区域计算 `EdgeThemeMetrics`；
/// 2. 否则经 `IDesktopWallpaper` 枚举各屏独立壁纸/纯色/`DWPOS_SPAN` 全景图，同图去重仅解码一次；
/// 3. 任一路径异常时自动回退 `TranscodedWallpaper` 与 DWM/系统明暗主题，绝不静默丢弃。
pub fn sample_wallpapers_for_monitors(
    monitors: &[MonitorSampleTarget],
    is_right: bool,
    shutdown: &AtomicBool,
) -> Option<MultiMonitorWallpaperSample> {
    if shutdown.load(Ordering::Acquire) || monitors.is_empty() {
        return None;
    }

    // 通道 1：动态壁纸引擎宿主窗口（整批最多一次受 C1 保护的 PrintWindow 抓帧，严禁 N 屏循环抓 N 次）
    if let Some(dyn_hwnd) = find_dynamic_wallpaper_hwnd() {
        if shutdown.load(Ordering::Acquire) {
            return None;
        }
        if is_dynamic_wallpaper_tree_responsive(dyn_hwnd, DYNAMIC_PROBE_TIMEOUT_MS) {
            let target_raw = dyn_hwnd.0 as isize;
            let (thumb_w, thumb_h) = if monitors.len() > 1 {
                (SPAN_SAMPLE_W, SPAN_SAMPLE_H)
            } else {
                (SAMPLE_W, SAMPLE_H)
            };
            match run_bounded_with_cancel(
                print_window_in_flight(),
                PRINT_WINDOW_TIMEOUT,
                PRINT_WINDOW_CANCEL_SLICE,
                shutdown,
                move || capture_window_frame_bgra(HWND(target_raw as *mut _), thumb_w, thumb_h),
            ) {
                BoundedOutcome::Cancelled => return None,
                BoundedOutcome::Completed(Some(frame)) => {
                    PRINT_WINDOW_TIMEOUT_LOGGED.store(false, Ordering::Release);
                    let mut samples = Vec::with_capacity(monitors.len());
                    for mon in monitors {
                        if shutdown.load(Ordering::Acquire) {
                            return None;
                        }
                        let metrics = if monitors.len() == 1 {
                            if !is_likely_black_frame_bgra(&frame.bgra) {
                                sample_edge_theme_bgra(
                                    frame.width,
                                    frame.height,
                                    &frame.bgra,
                                    is_right,
                                )
                            } else {
                                None
                            }
                        } else {
                            normalized_crop_in_bounds(
                                (mon.left, mon.top, mon.right, mon.bottom),
                                frame.rect,
                            )
                            .and_then(|crop| {
                                crop_bgra_normalized(frame.width, frame.height, &frame.bgra, crop)
                            })
                            .and_then(|(cw, ch, sub)| {
                                if !is_likely_black_frame_bgra(&sub) {
                                    sample_edge_theme_bgra(cw, ch, &sub, is_right)
                                } else {
                                    None
                                }
                            })
                        };
                        let source = if metrics.is_some() {
                            "WorkerW(动态壁纸实时帧)".to_string()
                        } else {
                            "DWM主题色(动态壁纸硬件层回退)".to_string()
                        };
                        samples.push(MonitorWallpaperSample {
                            key: mon.key,
                            metrics,
                            source,
                        });
                    }
                    let need_fallback = samples.iter().any(|s| s.metrics.is_none());
                    let (fallback_is_light, fallback_accent) = if need_fallback {
                        query_fallback_theme()
                    } else {
                        (false, None)
                    };
                    return Some(MultiMonitorWallpaperSample {
                        samples,
                        fallback_is_light,
                        fallback_accent,
                        is_dynamic: true,
                    });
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
        let (fallback_is_light, fallback_accent) = query_fallback_theme();
        let samples = monitors
            .iter()
            .map(|mon| MonitorWallpaperSample {
                key: mon.key,
                metrics: None,
                source: "DWM主题色(动态壁纸硬件层回退)".to_string(),
            })
            .collect();
        return Some(MultiMonitorWallpaperSample {
            samples,
            fallback_is_light,
            fallback_accent,
            is_dynamic: true,
        });
    }

    // 通道 2 & 3：STA IDesktopWallpaper 按屏静态/幻灯片/纯色/SPAN 采样与回退
    desktop_com::sample_static_wallpapers_for_monitors(monitors, is_right, shutdown)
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

pub(super) fn resolve_wallpaper_path() -> Option<PathBuf> {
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

pub(super) fn is_readable_image_candidate(path: &Path) -> bool {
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

pub(super) fn decode_wallpaper_thumbnail_bgra_sized(
    path: &Path,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    let wide = HSTRING::from(path.as_os_str());
    // SAFETY: 在 STA 线程使用 Windows Imaging Component (WIC) 将任意格式壁纸缩放到指定尺寸的 BGRA。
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
            .Initialize(&frame, width, height, WICBitmapInterpolationModeFant)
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

        let stride = width * 4;
        let mut buf = vec![0u8; (stride * height) as usize];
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
