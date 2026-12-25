use super::hysteresis::{DynamicPollHealth, ThemeStabilizeInput};
use super::per_monitor::{
    colorref_to_rgb, crop_bgra_normalized, match_rect_entry, match_wallpaper_entries,
    normalized_crop_in_bounds, solid_color_theme_metrics, virtual_desktop_bounds, NormalizedCrop,
    PerMonitorThemeCache,
};
use super::{hue_to_bin, sample_edge_theme_bgra, EdgeThemeMetrics, HueProfile};
use crate::core::model::{hash_monitor_device_name, MonitorKey, MonitorSampleTarget};

fn make_target(
    key: MonitorKey,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    is_primary: bool,
) -> MonitorSampleTarget {
    MonitorSampleTarget {
        key,
        left,
        top,
        right,
        bottom,
        is_primary,
    }
}

fn metrics_with_hue(luminance: f32, accent: [u8; 3], hue_deg: f32, score: f32) -> EdgeThemeMetrics {
    let mut profile = HueProfile::default();
    profile.bins[hue_to_bin(hue_deg)] = score;
    EdgeThemeMetrics {
        luminance,
        accent_rgb: Some(accent),
        hue_profile: profile,
    }
}

#[test]
fn monitor_key_and_device_hash_normalize_case_and_nul_and_fallback_to_rect() {
    let h_lower = hash_monitor_device_name("\\\\.\\display1\0\0");
    let h_upper = hash_monitor_device_name("  \\\\.\\DISPLAY1  ");
    let h_other = hash_monitor_device_name("\\\\.\\DISPLAY2");
    assert_ne!(h_lower, 0);
    assert_eq!(h_lower, h_upper);
    assert_ne!(h_lower, h_other);
    assert_eq!(hash_monitor_device_name(""), 0);
    assert_eq!(hash_monitor_device_name("\0\0  "), 0);

    // 非零设备哈希构成稳定 DeviceHash 键，分辨率变化时键保持一致
    let k_1080 = MonitorKey::from_device_hash_or_rect(h_upper, 0, 0, 1920, 1080);
    let k_1440 = MonitorKey::from_device_hash_or_rect(h_upper, 0, 0, 2560, 1440);
    assert_eq!(k_1080, MonitorKey::DeviceHash(h_upper));
    assert_eq!(k_1080, k_1440);

    // 零哈希回退物理矩形键
    let k_rect = MonitorKey::from_device_hash_or_rect(0, -1920, 0, 0, 1080);
    assert_eq!(
        k_rect,
        MonitorKey::Rect {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        }
    );
}

#[test]
fn match_wallpaper_entries_handles_positive_negative_overlap_and_i64_overflow() {
    let primary = make_target(MonitorKey::DeviceHash(1), 0, 0, 2560, 1440, true);
    let left_neg = make_target(MonitorKey::DeviceHash(2), -1920, 0, 0, 1080, false);
    let top_neg = make_target(MonitorKey::DeviceHash(3), 0, -1080, 1920, 0, false);
    let disjoint = make_target(MonitorKey::DeviceHash(4), 5000, 0, 6920, 1080, false);

    let entries = vec![
        (0, (-1920, 0, 0, 1080)),
        (1, (0, 0, 2560, 1440)),
        (2, (0, -1080, 1920, 0)),
    ];
    let matched = match_wallpaper_entries(&entries, &[primary, left_neg, top_neg, disjoint]);
    assert_eq!(matched, vec![Some(1), Some(0), Some(2), None]);

    // 非精确匹配时选择最大正交集面积（负坐标偏移场景）
    let shifted_left = make_target(MonitorKey::DeviceHash(5), -1920, 200, 100, 1280, false);
    let overlap_entries = vec![
        (10, (0, 0, 2560, 1440)),       // 交集宽 100 * 高 1080 = 108_000
        (20, (-1920, 0, 0, 1080)),      // 交集宽 1920 * 高 880 = 1_689_600（更大）
    ];
    assert_eq!(match_rect_entry(&overlap_entries, &shifted_left), Some(20));

    // 大坐标防 i32 溢出测试：100_000 * 100_000 = 10_000_000_000 > i32::MAX
    let huge_target = make_target(
        MonitorKey::DeviceHash(6),
        -100_000,
        -100_000,
        100_000,
        100_000,
        false,
    );
    let huge_entries = vec![
        (0, (-100_000, -100_000, -50_000, 100_000)), // 50_000 * 200_000 = 10^10
        (1, (-50_000, -100_000, 100_000, 100_000)),  // 150_000 * 200_000 = 3 * 10^10
    ];
    assert_eq!(match_rect_entry(&huge_entries, &huge_target), Some(1));

    // 无效空矩形目标不匹配任何条目
    let empty_target = make_target(MonitorKey::DeviceHash(7), 0, 0, 0, 1080, false);
    assert_eq!(match_rect_entry(&entries, &empty_target), None);
}

#[test]
fn span_normalized_crop_and_bgra_slicing_handle_negative_coords_and_zero_bounds() {
    let left_rect = (-1920, 0, 0, 1080);
    let right_rect = (0, 0, 2560, 1440);
    let bounds = virtual_desktop_bounds(&[left_rect, right_rect]).unwrap();
    assert_eq!(bounds, (-1920, 0, 2560, 1440));

    let crop_left = normalized_crop_in_bounds(left_rect, bounds).unwrap();
    let crop_right = normalized_crop_in_bounds(right_rect, bounds).unwrap();
    assert!((crop_left.u0 - 0.0).abs() < 1e-5);
    assert!((crop_left.u1 - (1920.0 / 4480.0)).abs() < 1e-5);
    assert!((crop_left.v0 - 0.0).abs() < 1e-5);
    assert!((crop_left.v1 - (1080.0 / 1440.0)).abs() < 1e-5);
    assert!((crop_right.u0 - (1920.0 / 4480.0)).abs() < 1e-5);
    assert!((crop_right.u1 - 1.0).abs() < 1e-5);
    assert!((crop_right.v1 - 1.0).abs() < 1e-5);

    // 零尺寸/逆序包围盒与越界目标防护
    assert_eq!(normalized_crop_in_bounds(left_rect, (0, 0, 0, 1080)), None);
    assert_eq!(normalized_crop_in_bounds(left_rect, (100, 0, 50, 1080)), None);
    assert_eq!(normalized_crop_in_bounds((0, 0, 0, 1080), bounds), None);
    assert_eq!(
        normalized_crop_in_bounds((3000, 0, 4000, 1080), bounds),
        None
    );

    // 构造 160x80 全景图：左半深冷蓝、右半亮暖橙，按对称双屏裁剪并分别采样
    let w = 160u32;
    let h = 80u32;
    let mut pano = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            if x < w / 2 {
                // BGRA 深冷蓝 (RGB = 18, 42, 110)
                pano[idx..idx + 4].copy_from_slice(&[110, 42, 18, 255]);
            } else {
                // BGRA 亮暖橙 (RGB = 250, 210, 150)
                pano[idx..idx + 4].copy_from_slice(&[150, 210, 250, 255]);
            }
        }
    }
    let left_half = NormalizedCrop {
        u0: 0.0,
        u1: 0.5,
        v0: 0.0,
        v1: 1.0,
    };
    let right_half = NormalizedCrop {
        u0: 0.5,
        u1: 1.0,
        v0: 0.0,
        v1: 1.0,
    };
    let (lw, lh, left_buf) = crop_bgra_normalized(w, h, &pano, left_half).unwrap();
    let (rw, rh, right_buf) = crop_bgra_normalized(w, h, &pano, right_half).unwrap();
    let left_m = sample_edge_theme_bgra(lw, lh, &left_buf, false).unwrap();
    let right_m = sample_edge_theme_bgra(rw, rh, &right_buf, false).unwrap();
    assert!(left_m.luminance < 0.30, "左屏深蓝亮度={}", left_m.luminance);
    assert!(right_m.luminance > 0.80, "右屏亮橙亮度={}", right_m.luminance);
    let la = left_m.accent_rgb.expect("左屏应提取冷蓝强调色");
    let ra = right_m.accent_rgb.expect("右屏应提取暖橙强调色");
    assert!(la[2] > la[0], "左屏应偏蓝: {la:?}");
    assert!(ra[0] > ra[2], "右屏应偏橙红: {ra:?}");

    // 含 NaN 的归一化区间必须安全返回 None，不得穿透夹紧逻辑
    assert!(crop_bgra_normalized(
        w,
        h,
        &pano,
        NormalizedCrop {
            u0: f32::NAN,
            u1: 0.5,
            v0: 0.0,
            v1: 1.0,
        }
    )
    .is_none());
    assert!(crop_bgra_normalized(
        w,
        h,
        &pano,
        NormalizedCrop {
            u0: 0.0,
            u1: 0.5,
            v0: 0.0,
            v1: f32::NAN,
        }
    )
    .is_none());
}

#[test]
fn colorref_to_rgb_unpacks_bbggrr_order_and_builds_solid_metrics() {
    // Win32 COLORREF = 0x00BBGGRR，严格防止 R/B 通道写反
    assert_eq!(colorref_to_rgb(0x00_33_88_EE), [0xEE, 0x88, 0x33]);
    assert_eq!(colorref_to_rgb(0x00_00_00_FF), [255, 0, 0]);
    assert_eq!(colorref_to_rgb(0x00_00_FF_00), [0, 255, 0]);
    assert_eq!(colorref_to_rgb(0x00_FF_00_00), [0, 0, 255]);

    let dark_blue = solid_color_theme_metrics(colorref_to_rgb(0x00_A0_30_18));
    assert!(dark_blue.luminance < 0.35);
    let accent = dark_blue.accent_rgb.expect("深蓝纯色应保留蓝色强调色");
    assert!(accent[2] > accent[0]);

    let pure_white = solid_color_theme_metrics([250, 250, 250]);
    assert!(pure_white.luminance > 0.95);
    assert_eq!(pure_white.accent_rgb, None);
}

#[test]
fn per_monitor_cache_isolates_hysteresis_between_dark_blue_and_light_orange_screens() {
    let mut cache = PerMonitorThemeCache::new();
    let m1 = MonitorKey::DeviceHash(0x1111);
    let m2 = MonitorKey::DeviceHash(0x2222);

    let cool_blue = [40, 120, 235];
    let warm_orange = [245, 165, 65];
    let emerald = [40, 195, 120];

    // 首帧写入：主屏深冷蓝，副屏浅暖橙
    let out1 = cache.observe_monitor(
        m1,
        ThemeStabilizeInput {
            metrics: Some(metrics_with_hue(0.22, cool_blue, 255.0, 0.35)),
            is_dynamic: true,
            fallback_is_light: false,
            fallback_accent: None,
        },
        true,
    );
    let out2 = cache.observe_monitor(
        m2,
        ThemeStabilizeInput {
            metrics: Some(metrics_with_hue(0.84, warm_orange, 65.0, 0.35)),
            is_dynamic: true,
            fallback_is_light: false,
            fallback_accent: None,
        },
        true,
    );
    assert!(!out1.stabilize.is_light && out1.stabilize.accent_rgb == Some(cool_blue));
    assert!(out2.stabilize.is_light && out2.stabilize.accent_rgb == Some(warm_orange));

    // 主屏收到 1 帧绿色候选（未满 2 帧迟滞不应切换），同时副屏连续 3 帧黑帧进入 BackoffMedium
    let m1_spike = cache.observe_monitor(
        m1,
        ThemeStabilizeInput {
            metrics: Some(metrics_with_hue(0.24, emerald, 145.0, 0.40)),
            is_dynamic: true,
            fallback_is_light: false,
            fallback_accent: None,
        },
        true,
    );
    assert_eq!(m1_spike.stabilize.accent_rgb, Some(cool_blue));
    for _ in 0..3 {
        let m2_black = cache.observe_monitor(
            m2,
            ThemeStabilizeInput {
                metrics: None,
                is_dynamic: true,
                fallback_is_light: false,
                fallback_accent: Some([10, 10, 10]),
            },
            true,
        );
        // 副屏在 3 帧瞬态黑帧内仍保底沿用浅色暖橙
        assert!(m2_black.stabilize.retained_previous);
        assert!(m2_black.stabilize.is_light);
        assert_eq!(m2_black.stabilize.accent_rgb, Some(warm_orange));
    }

    // 验证两屏健康档位与已提交色完全独立、零跨屏污染
    assert_eq!(cache.poll_health_for(m1, Some(m1)), DynamicPollHealth::Normal);
    assert_eq!(
        cache.poll_health_for(m2, Some(m1)),
        DynamicPollHealth::BackoffMedium
    );
    assert_eq!(
        cache.effective_for(m1, Some(m1)),
        (Some(false), Some(cool_blue), true)
    );
    assert_eq!(
        cache.effective_for(m2, Some(m1)),
        (Some(true), Some(warm_orange), true)
    );

    // 主屏第二帧绿色到来后独立提交绿色，副屏仍为浅色暖橙
    let m1_commit = cache.observe_monitor(
        m1,
        ThemeStabilizeInput {
            metrics: Some(metrics_with_hue(0.25, emerald, 145.0, 0.40)),
            is_dynamic: true,
            fallback_is_light: false,
            fallback_accent: None,
        },
        true,
    );
    assert_eq!(m1_commit.stabilize.accent_rgb, Some(emerald));
    assert_eq!(
        cache.effective_for(m2, Some(m1)),
        (Some(true), Some(warm_orange), true)
    );
}

#[test]
fn per_monitor_cache_fallback_prune_and_reset_all_transient_work_cleanly() {
    let mut cache = PerMonitorThemeCache::new();
    let m1 = MonitorKey::DeviceHash(1);
    let m2 = MonitorKey::DeviceHash(2);
    let m3 = MonitorKey::DeviceHash(3);

    let blue = [50, 120, 230];
    let orange = [245, 160, 60];
    let green = [50, 195, 115];

    // 初始空缓存返回 (None, None, false)
    assert_eq!(cache.effective_for(m1, Some(m1)), (None, None, false));

    // 主屏写入后，单屏模式与无缓存副屏均正确读取/回退主屏缓存
    cache.observe_monitor(
        m1,
        ThemeStabilizeInput {
            metrics: Some(metrics_with_hue(0.20, blue, 255.0, 0.35)),
            is_dynamic: false,
            fallback_is_light: false,
            fallback_accent: None,
        },
        false,
    );
    assert_eq!(
        cache.effective_for(m1, Some(m1)),
        (Some(false), Some(blue), false)
    );
    assert_eq!(
        cache.effective_for(m2, Some(m1)),
        (Some(false), Some(blue), false)
    );

    // 副屏写入独立浅暖橙后立刻命中自身槽位
    cache.observe_monitor(
        m2,
        ThemeStabilizeInput {
            metrics: Some(metrics_with_hue(0.85, orange, 65.0, 0.35)),
            is_dynamic: true,
            fallback_is_light: false,
            fallback_accent: None,
        },
        true,
    );
    assert_eq!(
        cache.effective_for(m2, Some(m1)),
        (Some(true), Some(orange), true)
    );

    // 推入瞬态候选与黑帧退避后执行 reset_all_transient：清空瞬态但保留已稳定结果
    cache.observe_monitor(
        m2,
        ThemeStabilizeInput {
            metrics: Some(metrics_with_hue(0.85, green, 145.0, 0.45)),
            is_dynamic: true,
            fallback_is_light: false,
            fallback_accent: None,
        },
        true,
    );
    for _ in 0..3 {
        cache.observe_monitor(
            m3,
            ThemeStabilizeInput {
                metrics: None,
                is_dynamic: true,
                fallback_is_light: false,
                fallback_accent: None,
            },
            true,
        );
    }
    assert_eq!(
        cache.poll_health_for(m3, Some(m1)),
        DynamicPollHealth::BackoffMedium
    );

    cache.reset_all_transient();
    assert_eq!(cache.poll_health_for(m3, Some(m1)), DynamicPollHealth::Normal);
    assert_eq!(
        cache.effective_for(m1, Some(m1)),
        (Some(false), Some(blue), false)
    );
    assert_eq!(
        cache.effective_for(m2, Some(m1)),
        (Some(true), Some(orange), true)
    );
    // 瞬态候选已被清空：再给 m2 单帧绿色仍不会立即切换，须重新累计两帧
    let after_reset = cache.observe_monitor(
        m2,
        ThemeStabilizeInput {
            metrics: Some(metrics_with_hue(0.85, green, 145.0, 0.45)),
            is_dynamic: true,
            fallback_is_light: false,
            fallback_accent: None,
        },
        true,
    );
    assert_eq!(after_reset.stabilize.accent_rgb, Some(orange));

    // prune_disconnected 仅回收已拔出的 m3，保留在线的 m1/m2
    assert_eq!(cache.len(), 3);
    let removed = cache.prune_disconnected(&[m1, m2]);
    assert_eq!(removed, 1);
    assert_eq!(cache.len(), 2);
    assert!(cache.get(m1).is_some());
    assert!(cache.get(m2).is_some());
    assert!(cache.get(m3).is_none());

    // 在途旧采样携带已离线屏 m3 时不得重新插回缓存
    let stale_out = cache.observe_if_active(
        &[m1, m2],
        m3,
        ThemeStabilizeInput {
            metrics: Some(metrics_with_hue(0.30, blue, 255.0, 0.35)),
            is_dynamic: false,
            fallback_is_light: false,
            fallback_accent: None,
        },
        false,
    );
    assert!(stale_out.is_none(), "离线屏在途采样应被忽略，不得回写缓存");
    assert!(cache.get(m3).is_none());
    assert_eq!(cache.len(), 2);
}
