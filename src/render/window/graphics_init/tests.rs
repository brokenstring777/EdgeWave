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

#[test]
fn double_deep_teardown_clears_all_slots_in_order_and_allows_clean_rebuild() {
    use super::hibernation::{clear_pipeline_slots, PipelineSlots};

    let mut glass = Some(10u32);
    let mut glass_attempted = true;
    let mut text = Some(20u32);
    let mut scrim = Some(30u32);
    let mut scrim_attempted = true;
    let mut device = Some(40u32);

    let order = std::cell::RefCell::new(Vec::<&'static str>::new());
    let first_had_any = clear_pipeline_slots(
        PipelineSlots {
            glass: &mut glass,
            glass_init_attempted: &mut glass_attempted,
            text: &mut text,
            scrim: &mut scrim,
            scrim_init_attempted: &mut scrim_attempted,
            device: &mut device,
        },
        |_| order.borrow_mut().push("glass"),
        || order.borrow_mut().push("bitmaps"),
        |_| order.borrow_mut().push("scrim"),
        |_| order.borrow_mut().push("device"),
    );

    assert!(first_had_any);
    assert_eq!(*order.borrow(), vec!["glass", "bitmaps", "scrim", "device"]);
    assert_eq!((glass, text, scrim, device), (None, None, None, None));
    assert!(!glass_attempted);
    assert!(!scrim_attempted);

    // 连续第二次深休眠清理：所有槽位保持归零且无多余资源回调
    order.borrow_mut().clear();
    let second_had_any = clear_pipeline_slots(
        PipelineSlots {
            glass: &mut glass,
            glass_init_attempted: &mut glass_attempted,
            text: &mut text,
            scrim: &mut scrim,
            scrim_init_attempted: &mut scrim_attempted,
            device: &mut device,
        },
        |_| order.borrow_mut().push("glass"),
        || order.borrow_mut().push("bitmaps"),
        |_| order.borrow_mut().push("scrim"),
        |_| order.borrow_mut().push("device"),
    );
    assert!(!second_had_any);
    assert_eq!(*order.borrow(), vec!["bitmaps"]);
    assert_eq!((glass, text, scrim, device), (None, None, None, None));
    assert!(!glass_attempted);
    assert!(!scrim_attempted);

    // 深休眠卸载后再次初始化必须完整重建全部三阶段（含重置后的 scrim_attempted）
    let rebuilt = ensure_graphics_pipeline(
        &mut device,
        &mut text,
        &mut scrim,
        &mut scrim_attempted,
        || Ok(41),
        || Ok(21),
        || Ok(31),
    );
    assert!(matches!(rebuilt, Ok(Some(ref s)) if s.scrim_err.is_none()));
    assert_eq!((device, text, scrim, scrim_attempted), (Some(41), Some(21), Some(31), true));
}

#[test]
fn cold_init_failures_share_device_recovery_window_and_trip_cooldown() {
    use crate::core::gpu_lifecycle::{RECOVERY_COOLDOWN_MS, RECOVERY_WINDOW_MS};

    let mut guard = DeviceRecoveryGuard::new();
    let t0 = 5_000;

    // 第 1 次：首轮设备丢失自愈尝试（随后冷初始化失败，recover_from_device_lost_ex 不重复记账）
    assert_eq!(guard.begin_attempt(t0), RecoveryDecision::Proceed);

    // 第 2、3 次：后续按需冷初始化连续失败，共用同一 10s 滑窗计数
    assert!(!guard.is_in_cooldown(t0 + 1_000));
    assert!(!record_cold_init_failure(&mut guard, t0 + 1_000));
    assert!(!guard.is_in_cooldown(t0 + 2_000));
    assert!(!record_cold_init_failure(&mut guard, t0 + 2_000));

    // 第 4 次：10s 窗口内达到上限，触发 30s 冷却熔断
    assert!(record_cold_init_failure(&mut guard, t0 + 3_000));
    assert!(guard.is_in_cooldown(t0 + 3_000));
    assert_eq!(
        guard.cooldown_remaining_ms(t0 + 3_000),
        RECOVERY_COOLDOWN_MS
    );

    // 冷却期内（即便超出 10s 窗口）仍保持拦截；到期后恢复放行
    assert!(guard.is_in_cooldown(t0 + 3_000 + RECOVERY_WINDOW_MS));
    assert!(!guard.is_in_cooldown(t0 + 3_000 + RECOVERY_COOLDOWN_MS));
    assert_eq!(
        guard.begin_attempt(t0 + 3_000 + RECOVERY_COOLDOWN_MS),
        RecoveryDecision::Proceed
    );
}
