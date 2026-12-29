use super::*;

#[test]
fn outer_edge_filters_internal_seam() {
    let mons = vec![
        MonitorInfo {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
            work_left: 0,
            work_top: 0,
            work_right: 1920,
            work_bottom: 1032,
            dpi: 96.0,
            is_primary: true,
            device_hash: 0,
        },
        MonitorInfo {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1080,
            work_left: 1920,
            work_top: 0,
            work_right: 3840,
            work_bottom: 1032,
            dpi: 96.0,
            is_primary: false,
            device_hash: 0,
        },
    ];
    assert!(is_outer_edge(&mons, 0, false));
    assert!(!is_outer_edge(&mons, 0, true));
    assert!(!is_outer_edge(&mons, 1, false));
    assert!(is_outer_edge(&mons, 1, true));
}

#[test]
fn stacked_vertical_monitors_both_keep_outer_left_and_right_edges() {
    let mons = vec![
        MonitorInfo {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1440,
            work_left: 0,
            work_top: 0,
            work_right: 2560,
            work_bottom: 1392,
            dpi: 144.0,
            is_primary: true,
            device_hash: 0,
        },
        MonitorInfo {
            left: 0,
            top: -1080,
            right: 1920,
            bottom: 0,
            work_left: 0,
            work_top: -1080,
            work_right: 1920,
            work_bottom: -48,
            dpi: 96.0,
            is_primary: false,
            device_hash: 0,
        },
    ];
    // 上下拼接无水平交界边，两屏左右均为物理外边缘
    assert!(is_outer_edge(&mons, 0, false));
    assert!(is_outer_edge(&mons, 0, true));
    assert!(is_outer_edge(&mons, 1, false));
    assert!(is_outer_edge(&mons, 1, true));
}

#[test]
fn triple_horizontal_and_mixed_dpi_only_allows_far_outer_edges() {
    let mons = vec![
        MonitorInfo {
            left: -1920,
            top: 120,
            right: 0,
            bottom: 1200,
            work_left: -1920,
            work_top: 120,
            work_right: 0,
            work_bottom: 1152,
            dpi: 96.0,
            is_primary: false,
            device_hash: 0,
        },
        MonitorInfo {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1600,
            work_left: 0,
            work_top: 0,
            work_right: 2560,
            work_bottom: 1552,
            dpi: 192.0,
            is_primary: true,
            device_hash: 0,
        },
        MonitorInfo {
            left: 2560,
            top: 200,
            right: 4480,
            bottom: 1280,
            work_left: 2560,
            work_top: 200,
            work_right: 4480,
            work_bottom: 1232,
            dpi: 120.0,
            is_primary: false,
            device_hash: 0,
        },
    ];
    assert!(is_outer_edge(&mons, 0, false));
    assert!(!is_outer_edge(&mons, 0, true));
    assert!(!is_outer_edge(&mons, 1, false));
    assert!(!is_outer_edge(&mons, 1, true));
    assert!(!is_outer_edge(&mons, 2, false));
    assert!(is_outer_edge(&mons, 2, true));
    assert_eq!(primary_index(&mons), 1);
}

#[test]
fn work_rect_local_px_offsets_and_falls_back_when_invalid() {
    let mon = MonitorInfo {
        left: -1920,
        top: 100,
        right: 0,
        bottom: 1180,
        work_left: -1920,
        work_top: 140,
        work_right: -48,
        work_bottom: 1132,
        dpi: 96.0,
        is_primary: false,
        device_hash: 0,
    };
    assert_eq!(mon.work_rect_local_px(), (0, 40, 1872, 1032));

    let invalid = MonitorInfo {
        left: 100,
        top: 200,
        right: 2020,
        bottom: 1280,
        work_left: 500,
        work_top: 200,
        work_right: 500,
        work_bottom: 1280,
        dpi: 96.0,
        is_primary: true,
        device_hash: 0,
    };
    assert_eq!(invalid.work_rect_local_px(), (0, 0, 1920, 1080));
}

#[test]
fn match_monitor_index_preserves_exact_overlap_and_falls_back_to_primary() {
    let primary = MonitorInfo {
        left: 0,
        top: 0,
        right: 2560,
        bottom: 1600,
        work_left: 0,
        work_top: 0,
        work_right: 2560,
        work_bottom: 1552,
        dpi: 192.0,
        is_primary: true,
        device_hash: 0,
    };
    let secondary = MonitorInfo {
        left: 2560,
        top: 0,
        right: 4480,
        bottom: 1080,
        work_left: 2560,
        work_top: 0,
        work_right: 4480,
        work_bottom: 1032,
        dpi: 96.0,
        is_primary: false,
        device_hash: 0,
    };
    let mons = vec![primary, secondary];

    // 同矩形精确匹配（含混合 DPI 屏且 work rect / dpi 可能变化）
    let mut secondary_updated = secondary;
    secondary_updated.work_top = 48;
    secondary_updated.dpi = 120.0;
    assert_eq!(match_monitor_index(&mons, Some(secondary_updated)), 1);

    // 分辨率微变时按最大交集面积保留副屏
    let resized_secondary = MonitorInfo {
        left: 2560,
        top: 0,
        right: 5120,
        bottom: 1440,
        work_left: 2560,
        work_top: 0,
        work_right: 5120,
        work_bottom: 1392,
        dpi: 144.0,
        is_primary: false,
        device_hash: 0,
    };
    assert_eq!(match_monitor_index(&mons, Some(resized_secondary)), 1);

    // 副屏拔出无交集时安全回退主屏
    let only_primary = vec![primary];
    assert_eq!(match_monitor_index(&only_primary, Some(secondary)), 0);
    // 无历史快照时回退主屏
    assert_eq!(match_monitor_index(&[secondary, primary], None), 1);
}

#[test]
fn monitor_info_key_and_device_hash_matching_survive_resolution_change() {
    let h1 = hash_monitor_device_name(r"\\.\DISPLAY1");
    let h2 = hash_monitor_device_name(r"\\.\DISPLAY2");
    let m1 = MonitorInfo {
        left: 0,
        top: 0,
        right: 2560,
        bottom: 1440,
        work_left: 0,
        work_top: 0,
        work_right: 2560,
        work_bottom: 1392,
        dpi: 144.0,
        is_primary: true,
        device_hash: h1,
    };
    let m2_before = MonitorInfo {
        left: -1920,
        top: 0,
        right: 0,
        bottom: 1080,
        work_left: -1920,
        work_top: 0,
        work_right: 0,
        work_bottom: 1032,
        dpi: 96.0,
        is_primary: false,
        device_hash: h2,
    };
    // 分辨率与物理位置均改变，但 GDI 设备名哈希一致：键与索引仍稳定匹配
    let m2_after = MonitorInfo {
        left: 2560,
        top: 0,
        right: 5120,
        bottom: 1440,
        work_left: 2560,
        work_top: 0,
        work_right: 5120,
        work_bottom: 1392,
        dpi: 120.0,
        is_primary: false,
        device_hash: h2,
    };
    assert_eq!(m2_before.key(), MonitorKey::DeviceHash(h2));
    assert_eq!(m2_before.key(), m2_after.key());
    assert_eq!(m2_after.to_sample_target().key, MonitorKey::DeviceHash(h2));
    assert_eq!(match_monitor_index(&[m1, m2_after], Some(m2_before)), 1);
}
