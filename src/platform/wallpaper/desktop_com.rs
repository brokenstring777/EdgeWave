//! STA COM `IDesktopWallpaper` 按屏静态/幻灯片/纯色/跨屏全景（`DWPOS_SPAN`）壁纸采样。
//!
//! 仅允许在 `StaWorker` 已初始化 `COINIT_APARTMENTTHREADED` 的 STA 线程中调用；
//! 严禁在 UI 主线程直接调用 COM。

use super::{
    decode_wallpaper_thumbnail_bgra_sized, is_readable_image_candidate, query_fallback_theme,
    resolve_wallpaper_path, MultiMonitorWallpaperSample, SAMPLE_H, SAMPLE_W, SPAN_SAMPLE_H,
    SPAN_SAMPLE_W,
};
use crate::core::logger;
use crate::core::model::{MonitorSampleTarget, MonitorWallpaperSample};
use crate::core::theme_luminance::{
    colorref_to_rgb, crop_bgra_normalized, match_wallpaper_entries, normalized_crop_in_bounds,
    sample_edge_theme_bgra, solid_color_theme_metrics, virtual_desktop_bounds, EdgeThemeMetrics,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper, DWPOS_SPAN};

/// RAII 封装由 `IDesktopWallpaper` COM 接口分配的 `PWSTR`，保证任意返回/错误/panic 路径均释放。
struct CoTaskMemPwstr(PWSTR);

impl CoTaskMemPwstr {
    fn as_pcwstr(&self) -> PCWSTR {
        PCWSTR(self.0.0)
    }

    fn to_string_lossy(&self) -> String {
        if self.0.is_null() {
            return String::new();
        }
        // SAFETY: `self.0` 由 IDesktopWallpaper 返回并保证以 NUL 结尾，在本 guard 存活期间只读有效。
        unsafe { self.0.to_string().unwrap_or_default() }
    }
}

impl Drop for CoTaskMemPwstr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: 所有由 GetMonitorDevicePathAt / GetWallpaper 返回的 PWSTR 均由 COM 任务内存分配，
            // 必须在 Drop 时成对调用 CoTaskMemFree 防止内存泄漏。
            unsafe {
                CoTaskMemFree(Some(self.0.0.cast()));
            }
            self.0 = PWSTR::null();
        }
    }
}

enum DesktopEntrySource {
    Image(PathBuf),
    Empty,
    Unavailable,
}

struct DesktopWallpaperSnapshot {
    entries: Vec<((i32, i32, i32, i32), DesktopEntrySource)>,
    is_span: bool,
    span_fallback_path: Option<PathBuf>,
    background_rgb: Option<[u8; 3]>,
}

fn query_desktop_wallpaper_snapshot(shutdown: &AtomicBool) -> Option<DesktopWallpaperSnapshot> {
    if shutdown.load(Ordering::Acquire) {
        return None;
    }
    // SAFETY: 仅在后台 STA COM 套间中创建并使用壳层只读接口 IDesktopWallpaper，所有返回 PWSTR 均立即交由 CoTaskMemPwstr RAII 释放。
    unsafe {
        let wp: IDesktopWallpaper =
            match CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) {
                Ok(v) => v,
                Err(err) => {
                    logger::warn(&format!(
                        "CoCreateInstance(IDesktopWallpaper) 失败，回退单壁纸采样: {err}"
                    ));
                    return None;
                }
            };

        let is_span = wp.GetPosition().map(|p| p == DWPOS_SPAN).unwrap_or(false);
        let background_rgb = wp.GetBackgroundColor().ok().map(|c| colorref_to_rgb(c.0));
        let span_fallback_path = if is_span {
            wp.GetWallpaper(PCWSTR::null()).ok().and_then(|raw| {
                let guard = CoTaskMemPwstr(raw);
                let s = guard.to_string_lossy();
                let trimmed = s.trim();
                (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
            })
        } else {
            None
        };

        let count = wp.GetMonitorDevicePathCount().unwrap_or(0);
        let mut entries = Vec::with_capacity(count as usize);
        for i in 0..count {
            if shutdown.load(Ordering::Acquire) {
                return None;
            }
            let Ok(raw_id) = wp.GetMonitorDevicePathAt(i) else {
                continue;
            };
            let id_guard = CoTaskMemPwstr(raw_id);
            if id_guard.0.is_null() {
                continue;
            }
            let Ok(rc) = wp.GetMonitorRECT(id_guard.as_pcwstr()) else {
                // Windows 会保留已断开显示器的历史设备路径，其 GetMonitorRECT 失败，安全跳过。
                continue;
            };
            if rc.right <= rc.left || rc.bottom <= rc.top {
                continue;
            }
            let source = match wp.GetWallpaper(id_guard.as_pcwstr()) {
                Ok(raw_wp) => {
                    let wp_guard = CoTaskMemPwstr(raw_wp);
                    let s = wp_guard.to_string_lossy();
                    let trimmed = s.trim();
                    if trimmed.is_empty() {
                        DesktopEntrySource::Empty
                    } else {
                        DesktopEntrySource::Image(PathBuf::from(trimmed))
                    }
                }
                Err(_) => DesktopEntrySource::Unavailable,
            };
            entries.push(((rc.left, rc.top, rc.right, rc.bottom), source));
        }

        Some(DesktopWallpaperSnapshot {
            entries,
            is_span,
            span_fallback_path,
            background_rgb,
        })
    }
}

struct DecodeBatchCache {
    thumbs: HashMap<(String, u32, u32), Option<Vec<u8>>>,
    full_metrics: HashMap<String, Option<EdgeThemeMetrics>>,
    fallback_path: Option<Option<PathBuf>>,
}

impl DecodeBatchCache {
    fn new() -> Self {
        Self {
            thumbs: HashMap::new(),
            full_metrics: HashMap::new(),
            fallback_path: None,
        }
    }

    fn normalize_key(path: &Path) -> String {
        path.to_string_lossy().trim().to_ascii_lowercase()
    }

    fn decode_cached(&mut self, path: &Path, width: u32, height: u32) -> Option<&[u8]> {
        let key = (Self::normalize_key(path), width, height);
        if !self.thumbs.contains_key(&key) {
            let decoded = if is_readable_image_candidate(path) {
                match decode_wallpaper_thumbnail_bgra_sized(path, width, height) {
                    Ok(bgra) => Some(bgra),
                    Err(err) => {
                        logger::warn(&format!(
                            "壁纸缩略图解码失败 ({}): {err}",
                            logger::redact_path(&path.to_string_lossy())
                        ));
                        None
                    }
                }
            } else {
                None
            };
            self.thumbs.insert(key.clone(), decoded);
        }
        self.thumbs.get(&key).and_then(|v| v.as_deref())
    }

    fn sample_full_image(&mut self, path: &Path, is_right: bool) -> Option<EdgeThemeMetrics> {
        let key = Self::normalize_key(path);
        if let Some(&cached) = self.full_metrics.get(&key) {
            return cached;
        }
        let metrics = self
            .decode_cached(path, SAMPLE_W, SAMPLE_H)
            .and_then(|bgra| sample_edge_theme_bgra(SAMPLE_W, SAMPLE_H, bgra, is_right));
        self.full_metrics.insert(key, metrics);
        metrics
    }

    fn sample_span_image(
        &mut self,
        path: &Path,
        target: &MonitorSampleTarget,
        virtual_bounds: (i32, i32, i32, i32),
        is_right: bool,
    ) -> Option<EdgeThemeMetrics> {
        let crop = normalized_crop_in_bounds(
            (target.left, target.top, target.right, target.bottom),
            virtual_bounds,
        )?;
        let bgra = self.decode_cached(path, SPAN_SAMPLE_W, SPAN_SAMPLE_H)?;
        let (cw, ch, sub) = crop_bgra_normalized(SPAN_SAMPLE_W, SPAN_SAMPLE_H, bgra, crop)?;
        sample_edge_theme_bgra(cw, ch, &sub, is_right)
    }

    fn fallback_static_path(&mut self) -> Option<PathBuf> {
        if self.fallback_path.is_none() {
            self.fallback_path = Some(resolve_wallpaper_path());
        }
        self.fallback_path.as_ref().and_then(|p| p.clone())
    }
}

/// 通过 `IDesktopWallpaper` 在 STA 线程按屏采样静态/幻灯片/纯色/`DWPOS_SPAN` 壁纸；
/// 任何单屏或接口失败均优雅回退 `TranscodedWallpaper` / `query_fallback_theme()`，绝不静默丢弃。
pub(super) fn sample_static_wallpapers_for_monitors(
    monitors: &[MonitorSampleTarget],
    is_right: bool,
    shutdown: &AtomicBool,
) -> Option<MultiMonitorWallpaperSample> {
    if shutdown.load(Ordering::Acquire) || monitors.is_empty() {
        return None;
    }

    let snapshot = query_desktop_wallpaper_snapshot(shutdown);
    if shutdown.load(Ordering::Acquire) {
        return None;
    }

    let mut cache = DecodeBatchCache::new();
    let mut samples = Vec::with_capacity(monitors.len());

    let matched_indices: Vec<Option<usize>> = if let Some(ref snap) = snapshot {
        let rect_entries: Vec<(usize, (i32, i32, i32, i32))> = snap
            .entries
            .iter()
            .enumerate()
            .map(|(idx, (rc, _))| (idx, *rc))
            .collect();
        match_wallpaper_entries(&rect_entries, monitors)
    } else {
        vec![None; monitors.len()]
    };

    let span_bounds = snapshot.as_ref().and_then(|snap| {
        if !snap.is_span || monitors.len() <= 1 {
            return None;
        }
        let com_rects: Vec<(i32, i32, i32, i32)> =
            snap.entries.iter().map(|(rc, _)| *rc).collect();
        virtual_desktop_bounds(&com_rects).or_else(|| {
            let mon_rects: Vec<(i32, i32, i32, i32)> = monitors
                .iter()
                .map(|m| (m.left, m.top, m.right, m.bottom))
                .collect();
            virtual_desktop_bounds(&mon_rects)
        })
    });

    for (mon, matched_idx) in monitors.iter().zip(matched_indices) {
        if shutdown.load(Ordering::Acquire) {
            return None;
        }

        let mut metrics: Option<EdgeThemeMetrics> = None;
        let mut source = String::new();

        if let (Some(snap), Some(entry_idx)) = (&snapshot, matched_idx) {
            match &snap.entries[entry_idx].1 {
                DesktopEntrySource::Image(path) => {
                    metrics = if let Some(bounds) = span_bounds {
                        cache.sample_span_image(path, mon, bounds, is_right)
                    } else {
                        cache.sample_full_image(path, is_right)
                    };
                    if metrics.is_some() {
                        source = if span_bounds.is_some() {
                            format!("SPAN:{}", path.to_string_lossy())
                        } else {
                            path.to_string_lossy().into_owned()
                        };
                    }
                }
                DesktopEntrySource::Empty => {
                    if let (Some(bounds), Some(span_path)) =
                        (span_bounds, snap.span_fallback_path.as_deref())
                    {
                        metrics = cache.sample_span_image(span_path, mon, bounds, is_right);
                        if metrics.is_some() {
                            source = format!("SPAN:{}", span_path.to_string_lossy());
                        }
                    }
                    if metrics.is_none() {
                        if let Some(rgb) = snap.background_rgb {
                            metrics = Some(solid_color_theme_metrics(rgb));
                            source = format!(
                                "纯色背景(#{:02X}{:02X}{:02X})",
                                rgb[0], rgb[1], rgb[2]
                            );
                        }
                    }
                }
                DesktopEntrySource::Unavailable => {}
            }
        }

        if metrics.is_none() {
            if shutdown.load(Ordering::Acquire) {
                return None;
            }
            if let Some(fallback_path) = cache.fallback_static_path() {
                metrics = if let Some(bounds) = span_bounds {
                    cache.sample_span_image(&fallback_path, mon, bounds, is_right)
                } else {
                    cache.sample_full_image(&fallback_path, is_right)
                };
                if metrics.is_some() {
                    source = fallback_path.to_string_lossy().into_owned();
                }
            }
        }

        if metrics.is_none() && source.is_empty() {
            source = "SystemUsesLightTheme+DWM".to_string();
        }

        samples.push(MonitorWallpaperSample {
            key: mon.key,
            metrics,
            source,
        });
    }

    if shutdown.load(Ordering::Acquire) {
        return None;
    }

    let need_fallback = samples.iter().any(|s| s.metrics.is_none());
    let (fallback_is_light, fallback_accent) = if need_fallback {
        query_fallback_theme()
    } else {
        (false, None)
    };

    Some(MultiMonitorWallpaperSample {
        samples,
        fallback_is_light,
        fallback_accent,
        is_dynamic: false,
    })
}
