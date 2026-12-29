//! 隐藏冷启动 GPU / DirectWrite / 底层羽化幕按需延迟初始化协调模块（M6）。
//!
//! 隐藏启动期间不创建 `DCompDevice`、`TextCache` 与 `ScrimOverlay`，仅在首次展开面板
//! 或首次进入壁纸欣赏态时一次性按目标尺寸建到位，并自动补传隐藏期间暂存的预解码图标。

mod hibernation;

use super::scrim_layer::ScrimOverlay;
use super::WindowHost;
use crate::core::gpu_lifecycle::{DeviceRecoveryGuard, RecoveryDecision};
use crate::core::logger;
use crate::core::model::DecodedIcon;
use crate::render::dcomp_device::DCompDevice;
use crate::render::text_cache::TextCache;
use std::collections::HashMap;
use std::time::Instant;

const MIN_DPI: f32 = 96.0;

#[derive(Debug, Clone, PartialEq)]
struct InitStageSummary {
    dcomp_ms: f64,
    dwrite_ms: f64,
    scrim_ms: f64,
    scrim_err: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum InitFailure {
    Device(String),
    Text(String),
}

/// 将任意 DPI 夹紧到合法下界（`96.0`），对 `NaN` / `±Inf` / 零或负值统一回退 `96.0`。
pub(super) fn clamp_dpi(dpi: f32) -> f32 {
    if dpi.is_finite() {
        dpi.max(MIN_DPI)
    } else {
        MIN_DPI
    }
}

/// 按期望逻辑宽度（DIP）、目标显示器物理高度与 DPI 计算首次创建 SwapChain 的目标物理像素与夹紧 DPI。
pub(super) fn compute_initial_surface_px(
    desired_width_dip: f32,
    monitor_height_px: i32,
    dpi: f32,
) -> (u32, u32, f32) {
    let clamped_dpi = clamp_dpi(dpi);
    let scale = clamped_dpi / MIN_DPI;
    let safe_w_dip = if desired_width_dip.is_finite() {
        desired_width_dip.max(1.0)
    } else {
        1.0
    };
    let width_px = (safe_w_dip * scale).round().max(1.0) as u32;
    let height_px = monitor_height_px.max(1) as u32;
    (width_px, height_px, clamped_dpi)
}

/// 按给定物理像素宽高与 DPI 换算逻辑 DIP 宽高（用于隐藏冷启动初始尺寸与无设备态几何回退）。
pub(super) fn px_to_dip(width_px: u32, height_px: u32, dpi: f32) -> (f32, f32) {
    let scale = clamp_dpi(dpi) / MIN_DPI;
    (
        width_px.max(1) as f32 / scale,
        height_px.max(1) as f32 / scale,
    )
}

/// 隐藏态暂存预解码图标：`replace_pending == true` 时整体替换以防重复扫描堆积，否则按键合并。
pub(super) fn defer_predecoded_icons(
    pending: &mut HashMap<String, DecodedIcon>,
    icons: HashMap<String, DecodedIcon>,
    replace_pending: bool,
) {
    if replace_pending {
        *pending = icons;
    } else {
        pending.extend(icons);
    }
}

/// 消费并清空隐藏态暂存的预解码图标映射，同时归还其堆缓冲。
pub(super) fn take_pending_predecoded_icons(
    pending: &mut HashMap<String, DecodedIcon>,
) -> HashMap<String, DecodedIcon> {
    std::mem::take(pending)
}

/// 图形管线按需初始化三阶段纯状态流转（可脱离真实 GPU 独立单测）：
/// - 已就绪热路径直返 `Ok(None)`，零回调；
/// - `Device` 或 `Text` 失败时保留已完成阶段状态，允许后续重试且不重复构建已就绪阶段；
/// - `Scrim` 仅尝试一次，失败记录错误字符串并回退单窗口绘制，不阻断展示。
fn ensure_graphics_pipeline<D, T, S, FD, FT, FS>(
    device: &mut Option<D>,
    text: &mut Option<T>,
    scrim: &mut Option<S>,
    scrim_init_attempted: &mut bool,
    mut create_device: FD,
    mut create_text: FT,
    mut create_scrim: FS,
) -> Result<Option<InitStageSummary>, InitFailure>
where
    FD: FnMut() -> Result<D, String>,
    FT: FnMut() -> Result<T, String>,
    FS: FnMut() -> Result<S, String>,
{
    if device.is_some() && text.is_some() {
        return Ok(None);
    }

    let mut dcomp_ms = 0.0;
    if device.is_none() {
        let t0 = Instant::now();
        match create_device() {
            Ok(dev) => {
                dcomp_ms = t0.elapsed().as_secs_f64() * 1000.0;
                *device = Some(dev);
            }
            Err(err) => return Err(InitFailure::Device(err)),
        }
    }

    let mut dwrite_ms = 0.0;
    if text.is_none() {
        let t0 = Instant::now();
        match create_text() {
            Ok(tc) => {
                dwrite_ms = t0.elapsed().as_secs_f64() * 1000.0;
                *text = Some(tc);
            }
            Err(err) => return Err(InitFailure::Text(err)),
        }
    }

    let mut scrim_ms = 0.0;
    let mut scrim_err = None;
    if !*scrim_init_attempted {
        *scrim_init_attempted = true;
        let t0 = Instant::now();
        match create_scrim() {
            Ok(overlay) => {
                scrim_ms = t0.elapsed().as_secs_f64() * 1000.0;
                *scrim = Some(overlay);
            }
            Err(err) => {
                scrim_ms = t0.elapsed().as_secs_f64() * 1000.0;
                *scrim = None;
                scrim_err = Some(err);
            }
        }
    }

    Ok(Some(InitStageSummary {
        dcomp_ms,
        dwrite_ms,
        scrim_ms,
        scrim_err,
    }))
}

/// 图形管线冷初始化失败时记入设备自愈熔断窗口；达到上限触发 30s 冷却时返回 `true`。
fn record_cold_init_failure(guard: &mut DeviceRecoveryGuard, now_ms: u64) -> bool {
    guard.begin_attempt(now_ms) == RecoveryDecision::CooldownActive
}

impl WindowHost {
    pub(super) fn current_dpi(&self) -> f32 {
        let raw = self
            .device
            .as_ref()
            .map(DCompDevice::dpi)
            .unwrap_or(self.last_known_dpi);
        clamp_dpi(raw)
    }

    pub(super) fn has_graphics_ready(&self) -> bool {
        self.device.is_some() && self.text.is_some()
    }

    /// 面板几何同步时的表面 Resize 封装：设备已就绪则安全 Resize 并更新 `last_known_dpi`，
    /// 捕获设备丢失时走统一自愈路径并重新对齐目标尺寸；未就绪则不触发 GPU 创建，直接按像素/DPI 推算逻辑 DIP。
    pub(super) fn resize_surface_for_geometry(
        &mut self,
        width_px: u32,
        height_px: u32,
        dpi: f32,
    ) -> (f32, f32) {
        let clamped = clamp_dpi(dpi);
        if let Some(dev) = &mut self.device {
            match dev.resize(width_px, height_px, clamped) {
                Ok(()) => {
                    self.last_known_dpi = clamp_dpi(dev.dpi());
                    return dev.size_dip();
                }
                Err(err) if err.device_lost => {
                    logger::warn(&format!("安全 Resize 捕获设备丢失: {err}"));
                    if self.recover_from_device_lost("ResizeBuffers 设备丢失") {
                        if let Some(rebuilt) = &mut self.device {
                            if let Err(retry_err) = rebuilt.resize(width_px, height_px, clamped) {
                                logger::error(&format!("设备自愈后对齐 Resize 失败: {retry_err}"));
                            }
                            self.last_known_dpi = clamp_dpi(rebuilt.dpi());
                            return rebuilt.size_dip();
                        }
                    }
                    self.last_known_dpi = clamped;
                    return px_to_dip(width_px, height_px, clamped);
                }
                Err(err) => {
                    logger::error(&format!("安全 Resize 失败: {err}"));
                    self.last_known_dpi = clamp_dpi(dev.dpi());
                    return dev.size_dip();
                }
            }
        }
        self.last_known_dpi = clamped;
        px_to_dip(width_px, height_px, clamped)
    }

    pub(super) fn upload_or_defer_predecoded(
        &mut self,
        icons: HashMap<String, DecodedIcon>,
        replace_pending: bool,
    ) {
        if let Some(dev) = self.device.as_ref() {
            if !icons.is_empty() {
                self.bitmaps.upload_predecoded(dev.context(), &icons);
            }
        } else {
            defer_predecoded_icons(&mut self.pending_predecoded_icons, icons, replace_pending);
        }
    }

    pub(super) fn ensure_graphics_ready(&mut self) -> bool {
        if self.device.as_ref().is_some_and(|d| !d.is_healthy()) {
            return self.recover_from_device_lost_ex("展前探针设备丢失", true);
        }
        if self.has_graphics_ready() {
            self.cancel_gpu_hibernate_timer();
            self.gpu_hibernation.on_graphics_initialized();
            return true;
        }
        let now = self.now_ms();
        if self.device_recovery.is_in_cooldown(now) {
            if self.device.is_some() {
                self.teardown_graphics_pipeline("冷初始化失败清理半成品设备");
            }
            self.log_recovery_cooldown_if_due(now, "按需初始化冷却拦截");
            return false;
        }
        if !self.init_graphics_pipeline_cold() {
            if self.device.is_some() {
                self.teardown_graphics_pipeline("冷初始化失败清理半成品设备");
            }
            if record_cold_init_failure(&mut self.device_recovery, now) {
                self.log_recovery_cooldown_if_due(now, "按需初始化连续失败熔断");
            }
            return false;
        }
        true
    }

    pub(super) fn init_graphics_pipeline_cold(&mut self) -> bool {
        if self.has_graphics_ready() {
            self.cancel_gpu_hibernate_timer();
            self.gpu_hibernation.on_graphics_initialized();
            return true;
        }

        let total_start = Instant::now();
        let mon = self.current_monitor();
        let (target_w_px, target_h_px, dpi) = compute_initial_surface_px(
            self.app.desired_panel_width_dip(),
            mon.height_px(),
            mon.dpi,
        );
        let hwnd = self.hwnd;
        let ui_lang = self.app.ui_lang;

        let outcome = ensure_graphics_pipeline(
            &mut self.device,
            &mut self.text,
            &mut self.scrim,
            &mut self.scrim_init_attempted,
            || DCompDevice::new(hwnd, target_w_px, target_h_px, dpi),
            || TextCache::new(ui_lang),
            ScrimOverlay::new,
        );

        let summary = match outcome {
            Ok(None) => {
                self.cancel_gpu_hibernate_timer();
                self.gpu_hibernation.on_graphics_initialized();
                return true;
            }
            Ok(Some(summary)) => summary,
            Err(InitFailure::Device(err)) => {
                logger::error(&format!(
                    "首次展示按需初始化 DComp/D2D 图形设备失败，已中止本次展示: {err}"
                ));
                return false;
            }
            Err(InitFailure::Text(err)) => {
                if let Some(dev) = self.device.as_ref() {
                    self.last_known_dpi = clamp_dpi(dev.dpi());
                }
                logger::error(&format!(
                    "首次展示按需初始化 DirectWrite 文本缓存失败，已中止本次展示: {err}"
                ));
                return false;
            }
        };

        if let Some(err) = summary.scrim_err {
            logger::warn(&format!(
                "底层羽化幕窗口初始化失败，自动回退单窗口绘制羽化幕: {err}"
            ));
        }
        if let Some(dev) = self.device.as_ref() {
            self.last_known_dpi = clamp_dpi(dev.dpi());
        }

        if !self.pending_predecoded_icons.is_empty() {
            let mut pending = take_pending_predecoded_icons(&mut self.pending_predecoded_icons);
            if !self.pending_bitmap_invalidations.is_empty() {
                pending.retain(|path, _| !self.pending_bitmap_invalidations.contains(path));
            }
            if !pending.is_empty() {
                if let Some(dev) = self.device.as_ref() {
                    self.bitmaps.upload_predecoded(dev.context(), &pending);
                }
            }
        }

        self.cancel_gpu_hibernate_timer();
        self.gpu_hibernation.on_graphics_initialized();

        let (actual_w, actual_h, actual_dpi) = self
            .device
            .as_ref()
            .map(|d| {
                let (w, h) = d.size_px();
                (w, h, d.dpi())
            })
            .unwrap_or((target_w_px, target_h_px, dpi));
        let total_ms = total_start.elapsed().as_secs_f64() * 1000.0;
        logger::info(&format!(
            "首次展示按需初始化图形管线完成: DComp/D2D={:.1}ms, DirectWrite={:.1}ms, Scrim={:.1}ms, 合计={:.1}ms, 尺寸={}x{} px @ {:.0} DPI",
            summary.dcomp_ms, summary.dwrite_ms, summary.scrim_ms, total_ms, actual_w, actual_h, actual_dpi
        ));
        true
    }
}

#[cfg(test)]
mod tests;
