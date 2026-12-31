use super::bounded::{run_bounded_with_cancel, BoundedOutcome};
use super::compute_wallpaper_fingerprint_from_paths;
use super::dynamic::{clamp_dynamic_capture_size, compute_strip_capture_mapping};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[test]
fn clamp_dynamic_capture_size_preserves_portrait_and_dual_4k_within_pixel_budget() {
    assert_eq!(clamp_dynamic_capture_size(2160, 3840), (2160, 3840));
    assert_eq!(clamp_dynamic_capture_size(7680, 2160), (7680, 2160));
    assert_eq!(clamp_dynamic_capture_size(3840, 4320), (3840, 4320));
    assert_eq!(clamp_dynamic_capture_size(7680, 4320), (7680, 2160));
    assert_eq!(clamp_dynamic_capture_size(0, 0), (1, 1));
}

#[test]
fn bounded_capture_completes_fast_and_resets_gate() {
    let gate = Arc::new(AtomicBool::new(false));
    let shutdown = AtomicBool::new(false);
    let res = run_bounded_with_cancel(
        &gate,
        Duration::from_millis(300),
        Duration::from_millis(10),
        &shutdown,
        || Some(42usize),
    );
    assert_eq!(res, BoundedOutcome::Completed(Some(42)));
    assert!(!gate.load(Ordering::Acquire));
}

#[test]
fn bounded_capture_resets_gate_across_iterations_and_panic() {
    let gate = Arc::new(AtomicBool::new(false));
    let shutdown = AtomicBool::new(false);
    for i in 0..100usize {
        let res = run_bounded_with_cancel(
            &gate,
            Duration::from_millis(300),
            Duration::from_millis(10),
            &shutdown,
            move || Some(i),
        );
        assert_eq!(res, BoundedOutcome::Completed(Some(i)));
        assert!(
            !gate.load(Ordering::Acquire),
            "iteration {i}: gate must be released before Completed returns"
        );
    }

    let panicked = run_bounded_with_cancel::<usize>(
        &gate,
        Duration::from_millis(300),
        Duration::from_millis(10),
        &shutdown,
        || panic!("simulated capture panic"),
    );
    assert_eq!(panicked, BoundedOutcome::Completed(None));
    assert!(
        !gate.load(Ordering::Acquire),
        "gate must be released when worker panics"
    );

    let recovered = run_bounded_with_cancel(
        &gate,
        Duration::from_millis(300),
        Duration::from_millis(10),
        &shutdown,
        || Some(123usize),
    );
    assert_eq!(recovered, BoundedOutcome::Completed(Some(123)));
    assert!(!gate.load(Ordering::Acquire));
}

#[test]
fn bounded_capture_cancels_promptly_on_shutdown() {
    let gate = Arc::new(AtomicBool::new(false));
    let shutdown = Arc::new(AtomicBool::new(false));
    let (release_tx, release_rx) = mpsc::channel::<()>();

    let shutdown_trigger = Arc::clone(&shutdown);
    let trigger = thread::spawn(move || {
        thread::sleep(Duration::from_millis(30));
        shutdown_trigger.store(true, Ordering::Release);
    });

    let started = Instant::now();
    let res = run_bounded_with_cancel(
        &gate,
        Duration::from_millis(1000),
        Duration::from_millis(10),
        &shutdown,
        move || {
            let _ = release_rx.recv_timeout(Duration::from_millis(500));
            Some(1usize)
        },
    );
    let elapsed = started.elapsed();
    let _ = release_tx.send(());
    let _ = trigger.join();

    assert_eq!(res, BoundedOutcome::Cancelled);
    assert!(
        elapsed < Duration::from_millis(250),
        "退出取消应在远小于超时值内返回，实际 {:?}",
        elapsed
    );
}

#[test]
fn bounded_capture_times_out_and_circuit_breaks_while_in_flight() {
    let gate = Arc::new(AtomicBool::new(false));
    let shutdown = AtomicBool::new(false);
    let (release_tx, release_rx) = mpsc::channel::<()>();

    let first = run_bounded_with_cancel(
        &gate,
        Duration::from_millis(45),
        Duration::from_millis(10),
        &shutdown,
        move || {
            let _ = release_rx.recv_timeout(Duration::from_millis(600));
            Some(7usize)
        },
    );
    assert_eq!(first, BoundedOutcome::TimedOut);
    assert!(gate.load(Ordering::Acquire));

    let second = run_bounded_with_cancel(
        &gate,
        Duration::from_millis(200),
        Duration::from_millis(10),
        &shutdown,
        || Some(9usize),
    );
    assert_eq!(second, BoundedOutcome::Busy);

    let _ = release_tx.send(());
    let wait_deadline = Instant::now() + Duration::from_millis(500);
    while gate.load(Ordering::Acquire) && Instant::now() < wait_deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!gate.load(Ordering::Acquire));

    let third = run_bounded_with_cancel(
        &gate,
        Duration::from_millis(200),
        Duration::from_millis(10),
        &shutdown,
        || Some(99usize),
    );
    assert_eq!(third, BoundedOutcome::Completed(Some(99)));
}

#[test]
fn wallpaper_fingerprint_folds_cached_files_and_detects_secondary_monitor_swap() {
    let uniq = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let base = std::env::temp_dir().join(format!("ew_wp_fp_test_{uniq}"));
    let cached = base.join("CachedFiles");
    fs::create_dir_all(&cached).expect("应能创建临时测试目录");

    let transcoded = base.join("TranscodedWallpaper");
    let primary_cache = cached.join("CachedImage_2560_1440_POS4.jpg");
    let secondary_cache = cached.join("CachedImage_1920_1080_POS4.jpg");
    let spi_only = base.join("spi_fallback.jpg");
    fs::write(&transcoded, b"primary-transcoded-v1").unwrap();
    fs::write(&primary_cache, b"primary-cached-v1").unwrap();
    fs::write(&secondary_cache, b"secondary-cached-v1").unwrap();
    fs::write(&spi_only, b"spi-v1").unwrap();

    let fp1 = compute_wallpaper_fingerprint_from_paths(Some(&transcoded), Some(&cached), None);
    let fp1_again =
        compute_wallpaper_fingerprint_from_paths(Some(&transcoded), Some(&cached), None);
    assert!(fp1.is_some());
    assert_eq!(fp1, fp1_again, "未变更时多屏指纹应完全确定一致");

    // 仅副屏幻灯片换图（TranscodedWallpaper 与主屏缓存不变，仅副屏缓存大小变化）
    fs::write(&secondary_cache, b"secondary-cached-v2-different-len").unwrap();
    let fp2 = compute_wallpaper_fingerprint_from_paths(Some(&transcoded), Some(&cached), None);
    assert_ne!(fp1, fp2, "仅副屏 CachedFiles 变化时指纹必须变化");

    // 无 TranscodedWallpaper 与 CachedFiles 时正确回退 SPI 路径
    let empty_dir = base.join("empty_cached");
    let missing_transcoded = base.join("missing_transcoded");
    let fp_spi = compute_wallpaper_fingerprint_from_paths(
        Some(&missing_transcoded),
        Some(&empty_dir),
        Some(&spi_only),
    );
    assert!(fp_spi.is_some());
    assert_eq!(
        compute_wallpaper_fingerprint_from_paths(Some(&missing_transcoded), Some(&empty_dir), None),
        None
    );

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn wallpaper_fingerprint_detects_themes_transcoded_indexed_file_update() {
    let uniq = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let base = std::env::temp_dir().join(format!("ew_wp_transcoded_multi_{uniq}"));
    let cached = base.join("CachedFiles");
    fs::create_dir_all(&cached).expect("应能创建临时测试目录");

    let transcoded = base.join("TranscodedWallpaper");
    let transcoded_000 = base.join("Transcoded_000");
    let transcoded_001 = base.join("Transcoded_001");
    let cached_file = cached.join("CachedImage_2560_1440_POS4.jpg");
    fs::write(&transcoded, b"main-transcoded-fixed").unwrap();
    fs::write(&transcoded_000, b"mon0-transcoded-fixed").unwrap();
    fs::write(&transcoded_001, b"mon1-transcoded-v1").unwrap();
    fs::write(&cached_file, b"cached-fixed").unwrap();

    let fp_before =
        compute_wallpaper_fingerprint_from_paths(Some(&transcoded), Some(&cached), None);
    assert!(fp_before.is_some());

    // 仅更新 Themes/Transcoded_001，保持 TranscodedWallpaper 与 CachedFiles 完全不变
    fs::write(&transcoded_001, b"mon1-transcoded-v2-updated-length").unwrap();
    let fp_after = compute_wallpaper_fingerprint_from_paths(Some(&transcoded), Some(&cached), None);
    assert_ne!(
        fp_before, fp_after,
        "仅更新 Themes/Transcoded_001 时多屏壁纸指纹必须变化"
    );

    let _ = fs::remove_dir_all(&base);
}


#[test]
fn strip_mapping_single_monitor_exact_bitblt() {
    // 单屏 1920x1080：右侧 620 宽窄条精确映射，源/目标尺寸一致走 BitBlt
    let m = compute_strip_capture_mapping(
        (0, 0, 1920, 1080),
        (1300, 0, 1920, 1080),
        (1920, 1080),
        (620, 1080),
    )
    .expect("屏内窄条应可映射");
    assert_eq!((m.src_x, m.src_y, m.src_w, m.src_h), (1300, 0, 620, 1080));
    assert_eq!((m.dst_x, m.dst_y, m.dst_w, m.dst_h), (0, 0, 620, 1080));

    // 左侧窄条
    let left = compute_strip_capture_mapping(
        (0, 0, 1920, 1080),
        (0, 0, 620, 1080),
        (1920, 1080),
        (620, 1080),
    )
    .unwrap();
    assert_eq!((left.src_x, left.src_y, left.src_w, left.src_h), (0, 0, 620, 1080));
    assert_eq!((left.dst_x, left.dst_y, left.dst_w, left.dst_h), (0, 0, 620, 1080));
}

#[test]
fn strip_mapping_multi_monitor_negative_coordinates() {
    // 副屏位于主屏左侧 (-1920..0)：物理矩形负坐标偏移后相对宿主仍从 0 开始
    let m = compute_strip_capture_mapping(
        (-1920, 0, 0, 1080),
        (-1920, 0, -1300, 1080),
        (1920, 1080),
        (620, 1080),
    )
    .unwrap();
    assert_eq!((m.src_x, m.src_y, m.src_w, m.src_h), (0, 0, 620, 1080));
    assert_eq!((m.dst_x, m.dst_y, m.dst_w, m.dst_h), (0, 0, 620, 1080));

    let right = compute_strip_capture_mapping(
        (-1920, 0, 0, 1080),
        (-620, 0, 0, 1080),
        (1920, 1080),
        (620, 1080),
    )
    .unwrap();
    assert_eq!((right.src_x, right.src_y, right.src_w, right.src_h), (1300, 0, 620, 1080));
    assert_eq!((right.dst_x, right.dst_y, right.dst_w, right.dst_h), (0, 0, 620, 1080));
}

#[test]
fn strip_mapping_clamps_to_host_bounds_and_rejects_fully_outside() {
    // 右侧超出宿主 120px：源裁剪到宿主内，目标按比例只绘制前 120 列
    let partial = compute_strip_capture_mapping(
        (0, 0, 1920, 1080),
        (1800, 0, 2420, 1080),
        (1920, 1080),
        (620, 1080),
    )
    .unwrap();
    assert_eq!((partial.src_x, partial.src_y, partial.src_w, partial.src_h), (1800, 0, 120, 1080));
    assert_eq!((partial.dst_x, partial.dst_y, partial.dst_w, partial.dst_h), (0, 0, 120, 1080));

    // 底部超出宿主：垂直方向同样钳制
    let bottom = compute_strip_capture_mapping(
        (0, 0, 1920, 1080),
        (1300, 1000, 1920, 1180),
        (1920, 1080),
        (620, 180),
    )
    .unwrap();
    assert_eq!((bottom.src_y, bottom.src_h), (1000, 80));
    assert_eq!((bottom.dst_y, bottom.dst_h), (0, 80));

    // 完全落在宿主之外返回 None
    assert!(compute_strip_capture_mapping(
        (0, 0, 1920, 1080),
        (2000, 0, 2620, 1080),
        (1920, 1080),
        (620, 1080),
    )
    .is_none());
    assert!(compute_strip_capture_mapping(
        (0, 0, 1920, 1080),
        (0, 0, 0, 1080),
        (1920, 1080),
        (620, 1080),
    )
    .is_none());
}

#[test]
fn strip_mapping_scales_source_proportionally_when_pixel_budget_triggers() {
    // 7680x4320 触发动态抓帧像素预算 -> 抓帧位图 7680x2160；窄条源高度按 0.5 比例映射
    let host = (0, 0, 7680, 4320);
    let (cap_w, cap_h) = clamp_dynamic_capture_size(7680, 4320);
    assert_eq!((cap_w, cap_h), (7680, 2160));
    let m = compute_strip_capture_mapping(
        host,
        (1300, 0, 1920, 4320),
        (cap_w, cap_h),
        (620, 4320),
    )
    .unwrap();
    assert_eq!((m.src_x, m.src_y, m.src_w, m.src_h), (1300, 0, 620, 2160));
    assert_eq!((m.dst_x, m.dst_y, m.dst_w, m.dst_h), (0, 0, 620, 4320));

    // 半高裁剪也按比例缩放
    let half = compute_strip_capture_mapping(
        host,
        (1300, 2160, 1920, 4320),
        (cap_w, cap_h),
        (620, 2160),
    )
    .unwrap();
    assert_eq!((half.src_y, half.src_h), (1080, 1080));
    assert_eq!((half.dst_y, half.dst_h), (0, 2160));
}

#[test]
fn strip_mapping_rejects_zero_width_or_height_after_budget_scaling() {
    // 纵向：7680x4320 抓帧预算缩放 0.5，1px 极窄交集取整后退化为零高
    let (cap_w, cap_h) = clamp_dynamic_capture_size(7680, 4320);
    assert_eq!((cap_w, cap_h), (7680, 2160));
    assert!(compute_strip_capture_mapping(
        (0, 0, 7680, 4320),
        (1300, 0, 1920, 1),
        (cap_w, cap_h),
        (620, 1),
    )
    .is_none());

    // 横向：15360x2160 抓帧预算缩放 0.5，1px 极窄交集取整后退化为零宽
    let (cap_w, cap_h) = clamp_dynamic_capture_size(15360, 2160);
    assert_eq!((cap_w, cap_h), (7680, 2160));
    assert!(compute_strip_capture_mapping(
        (0, 0, 15360, 2160),
        (15358, 0, 15359, 2160),
        (cap_w, cap_h),
        (1, 2160),
    )
    .is_none());
}

#[test]
fn live_strip_cache_rebuild_and_hwnd_rect_guards() {
    use super::live_strip::{
        is_valid_cached_hwnd_rect, release_live_strip_cache, should_rebuild_full_buffer,
        should_rebuild_out_buffer, LIVE_STRIP_IDLE_TIMEOUT,
    };
    assert_eq!(LIVE_STRIP_IDLE_TIMEOUT, Duration::from_secs(5));
    assert!(is_valid_cached_hwnd_rect((0, 0, 2560, 1600)));
    assert!(is_valid_cached_hwnd_rect((0, 0, 200, 200)));
    assert!(!is_valid_cached_hwnd_rect((0, 0, 199, 1600)));
    assert!(!is_valid_cached_hwnd_rect((0, 0, 2560, 199)));
    assert!(!is_valid_cached_hwnd_rect((100, 100, 100, 100)));

    assert!(should_rebuild_full_buffer(None, (2560, 1600)));
    assert!(!should_rebuild_full_buffer(Some((2560, 1600)), (2560, 1600)));
    assert!(should_rebuild_full_buffer(Some((2560, 1600)), (1920, 1080)));

    assert!(should_rebuild_out_buffer(None, (1240, 1600)));
    assert!(!should_rebuild_out_buffer(Some((1240, 1600)), (1240, 1600)));
    assert!(should_rebuild_out_buffer(Some((1240, 1600)), (930, 1080)));

    // 冷态未启动抓帧线程时显式释放必须幂等安全且零副作用
    release_live_strip_cache();
    release_live_strip_cache();
}
