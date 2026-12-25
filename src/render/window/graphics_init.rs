//! 隐藏冷启动 GPU / DirectWrite / 底层羽化幕按需延迟初始化协调模块（M6）。
//!
//! 隐藏启动期间不创建 `DCompDevice`、`TextCache` 与 `ScrimOverlay`，仅在首次展开面板
//! 或首次进入壁纸欣赏态时一次性按目标尺寸建到位，并自动补传隐藏期间暂存的预解码图标。

use super::scrim_layer::ScrimOverlay;
use super::WindowHost;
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
    /// 否则不触发 GPU 创建，直接按像素/DPI 推算逻辑 DIP。
    pub(super) fn resize_surface_for_geometry(
        &mut self,
        width_px: u32,
        height_px: u32,
        dpi: f32,
    ) -> (f32, f32) {
        let clamped = clamp_dpi(dpi);
        if let Some(dev) = &mut self.device {
            if let Err(err) = dev.resize(width_px, height_px, clamped) {
                logger::error(&format!("安全 Resize 失败: {err}"));
            }
            self.last_known_dpi = clamp_dpi(dev.dpi());
            dev.size_dip()
        } else {
            self.last_known_dpi = clamped;
            px_to_dip(width_px, height_px, clamped)
        }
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
        if self.has_graphics_ready() {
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
            Ok(None) => return true,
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
mod tests {
    use super::*;

    fn sample_icon(seed: u8) -> DecodedIcon {
        DecodedIcon {
            width: 2,
            height: 2,
            premul_bgra: vec![seed; 16],
        }
    }

    #[test]
    fn clamp_dpi_guards_invalid_and_low_values() {
        assert_eq!(clamp_dpi(0.0), 96.0);
        assert_eq!(clamp_dpi(-120.0), 96.0);
        assert_eq!(clamp_dpi(72.0), 96.0);
        assert_eq!(clamp_dpi(f32::NAN), 96.0);
        assert_eq!(clamp_dpi(f32::INFINITY), 96.0);
        assert_eq!(clamp_dpi(96.0), 96.0);
        assert_eq!(clamp_dpi(144.0), 144.0);
    }

    #[test]
    fn compute_initial_surface_px_scales_and_clamps_dimensions() {
        assert_eq!(compute_initial_surface_px(360.0, 1080, 96.0), (360, 1080, 96.0));
        assert_eq!(compute_initial_surface_px(360.0, 1440, 144.0), (540, 1440, 144.0));
        assert_eq!(compute_initial_surface_px(0.0, 0, 48.0), (1, 1, 96.0));
        assert_eq!(compute_initial_surface_px(f32::NAN, -20, f32::NAN), (1, 1, 96.0));
    }

    #[test]
    fn px_to_dip_converts_using_clamped_dpi() {
        let (w, h) = px_to_dip(540, 1440, 144.0);
        assert!((w - 360.0).abs() < 0.01);
        assert!((h - 960.0).abs() < 0.01);

        let (min_w, min_h) = px_to_dip(0, 0, 0.0);
        assert!((min_w - 1.0).abs() < 0.01);
        assert!((min_h - 1.0).abs() < 0.01);
    }

    #[test]
    fn defer_predecoded_icons_replaces_merges_and_consumes_cleanly() {
        let mut pending = HashMap::new();

        let mut scan1 = HashMap::new();
        scan1.insert("a.png".to_string(), sample_icon(1));
        scan1.insert("b.png".to_string(), sample_icon(2));
        defer_predecoded_icons(&mut pending, scan1, true);
        assert_eq!(pending.len(), 2);

        // 隐藏期间再次全量扫描（replace_pending = true）必须覆盖旧批次，避免内存堆积
        let mut scan2 = HashMap::new();
        scan2.insert("c.png".to_string(), sample_icon(3));
        defer_predecoded_icons(&mut pending, scan2, true);
        assert_eq!(pending.len(), 1);
        assert!(pending.contains_key("c.png"));
        assert!(!pending.contains_key("a.png"));

        // 文件夹增量批次（replace_pending = false）按键合并，不冲掉已有主列表暂存
        let mut folder = HashMap::new();
        folder.insert("d.png".to_string(), sample_icon(4));
        defer_predecoded_icons(&mut pending, folder, false);
        assert_eq!(pending.len(), 2);
        assert!(pending.contains_key("c.png"));
        assert!(pending.contains_key("d.png"));

        // 首次展开上传前一次性消费并清空
        let taken = take_pending_predecoded_icons(&mut pending);
        assert_eq!(taken.len(), 2);
        assert!(pending.is_empty());
        assert_eq!(pending.capacity(), 0);
    }

    #[derive(Default)]
    struct MockPipeline {
        device: Option<u32>,
        text: Option<u32>,
        scrim: Option<u32>,
        scrim_attempted: bool,
        dev_calls: usize,
        text_calls: usize,
        scrim_calls: usize,
    }

    impl MockPipeline {
        fn run(
            &mut self,
            dev: Result<u32, &str>,
            txt: Result<u32, &str>,
            scr: Result<u32, &str>,
        ) -> Result<Option<InitStageSummary>, InitFailure> {
            let (dc, tc, sc) = (&mut self.dev_calls, &mut self.text_calls, &mut self.scrim_calls);
            ensure_graphics_pipeline(
                &mut self.device,
                &mut self.text,
                &mut self.scrim,
                &mut self.scrim_attempted,
                || { *dc += 1; dev.map_err(str::to_string) },
                || { *tc += 1; txt.map_err(str::to_string) },
                || { *sc += 1; scr.map_err(str::to_string) },
            )
        }
    }

    #[test]
    fn ensure_graphics_pipeline_is_idempotent_after_first_success() {
        let mut p = MockPipeline::default();
        let first = p.run(Ok(1), Ok(2), Ok(3));
        assert!(matches!(first, Ok(Some(ref s)) if s.scrim_err.is_none()));
        assert_eq!((p.device, p.text, p.scrim, p.scrim_attempted), (Some(1), Some(2), Some(3), true));
        assert_eq!((p.dev_calls, p.text_calls, p.scrim_calls), (1, 1, 1));

        // 重复触发必须走热路径直接返回 Ok(None)，不再次调用任何构造器
        assert_eq!(p.run(Ok(10), Ok(20), Ok(30)), Ok(None));
        assert_eq!((p.dev_calls, p.text_calls, p.scrim_calls), (1, 1, 1));
    }

    #[test]
    fn ensure_graphics_pipeline_recovers_after_device_and_text_failures() {
        let mut p = MockPipeline::default();

        // 第 1 次：设备创建失败，后续阶段不执行，允许重试
        assert_eq!(p.run(Err("gpu busy"), Ok(2), Ok(3)), Err(InitFailure::Device("gpu busy".into())));
        assert_eq!((p.device, p.text, p.scrim, p.scrim_attempted), (None, None, None, false));
        assert_eq!((p.dev_calls, p.text_calls, p.scrim_calls), (1, 0, 0));

        // 第 2 次：设备成功但 DirectWrite 失败，保留已创建的设备且不触发 Scrim
        assert_eq!(p.run(Ok(1), Err("dwrite err"), Ok(3)), Err(InitFailure::Text("dwrite err".into())));
        assert_eq!((p.device, p.text, p.scrim, p.scrim_attempted), (Some(1), None, None, false));
        assert_eq!((p.dev_calls, p.text_calls, p.scrim_calls), (2, 1, 0));

        // 第 3 次：复用已就绪设备，仅补建 DirectWrite 与 Scrim 并成功
        assert!(matches!(p.run(Ok(99), Ok(2), Ok(3)), Ok(Some(_))));
        assert_eq!((p.device, p.text, p.scrim, p.scrim_attempted), (Some(1), Some(2), Some(3), true));
        assert_eq!((p.dev_calls, p.text_calls, p.scrim_calls), (2, 2, 1));
    }

    #[test]
    fn ensure_graphics_pipeline_attempts_scrim_once_and_falls_back_cleanly() {
        let mut p = MockPipeline::default();
        let res = p.run(Ok(1), Ok(2), Err("scrim unavailable"));
        assert!(matches!(res, Ok(Some(ref s)) if s.scrim_err.as_deref() == Some("scrim unavailable")));
        assert_eq!((p.device, p.text, p.scrim, p.scrim_attempted), (Some(1), Some(2), None, true));
        assert_eq!(p.scrim_calls, 1);

        // 再次触发不再重试 Scrim，保持单窗口羽化幕回退且热路径返回 Ok(None)
        assert_eq!(p.run(Ok(9), Ok(9), Ok(9)), Ok(None));
        assert_eq!(p.scrim_calls, 1);
    }
}
