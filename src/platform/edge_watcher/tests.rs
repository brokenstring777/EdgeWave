use super::watcher_loop::{
    apply_ambient_recheck_request, classify_expanded_pointer, effective_trigger_width_px,
    extend_deadline, find_triggered_monitor, should_emit_config_change,
    should_emit_config_change_if_idle, should_suppress_expanded_auto_hide,
    should_trigger_outside_click, wallpaper_check_interval,
};
use super::EdgeWatcherHandle;
use crate::platform::monitor::MonitorInfo;
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::POINT;

#[test]
fn self_saved_mtime_is_suppressed_once_then_external_change_emits() {
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
    let t1 = t0 + Duration::from_secs(5);
    let t2 = t1 + Duration::from_secs(5);
    let (mut last, mut self_saved) = (Some(t0), Some(t1));

    // 自写 mtime 相同：更新 last、清除 self_saved、不发 ConfigFileChanged
    assert!(!should_emit_config_change(Some(t1), &mut last, &mut self_saved));
    assert_eq!((last, self_saved), (Some(t1), None));
    // 随后 mtime 未再变化：不触发
    assert!(!should_emit_config_change(Some(t1), &mut last, &mut self_saved));
    // 外部修改产生不同 mtime：正常触发
    assert!(should_emit_config_change(Some(t2), &mut last, &mut self_saved));
    assert_eq!((last, self_saved), (Some(t2), None));
}

#[test]
fn external_edit_with_different_mtime_beats_stale_self_saved_marker() {
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
    let t1 = t0 + Duration::from_secs(5);
    let t2 = t1 + Duration::from_secs(2);
    let (mut last, mut self_saved) = (Some(t0), Some(t1));

    // 轮询前用户外部改写导致 mtime != self_saved：必须放行并清掉旧标记
    assert!(should_emit_config_change(Some(t2), &mut last, &mut self_saved));
    assert_eq!((last, self_saved), (Some(t2), None));
}

#[test]
fn deleting_config_file_with_no_self_save_emits_change() {
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
    let (mut last, mut self_saved) = (Some(t0), None);
    assert!(should_emit_config_change(None, &mut last, &mut self_saved));
    assert_eq!((last, self_saved), (None, None));
}

#[test]
fn same_mtime_clears_matching_self_saved_marker() {
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
    let (mut last, mut self_saved) = (Some(t0), Some(t0));
    assert!(!should_emit_config_change(Some(t0), &mut last, &mut self_saved));
    assert_eq!(self_saved, None);
}

#[test]
fn extend_deadline_never_shortens_existing_longer_grace() {
    let now = Instant::now();
    let short = now + Duration::from_millis(200);
    let long = now + Duration::from_millis(900);
    assert_eq!(extend_deadline(None, now, Duration::from_millis(500)), now + Duration::from_millis(500));
    assert_eq!(extend_deadline(Some(short), now, Duration::from_millis(500)), now + Duration::from_millis(500));
    assert_eq!(extend_deadline(Some(long), now, Duration::from_millis(500)), long);
}

#[test]
fn wallpaper_check_interval_is_faster_when_expanded() {
    assert_eq!(wallpaper_check_interval(true), Duration::from_millis(400));
    assert_eq!(wallpaper_check_interval(false), Duration::from_secs(2));
}

#[test]
fn find_triggered_monitor_respects_primary_only_and_internal_seam() {
    // [副屏 (-1920..0)][主屏 (0..1920)]
    let monitors = vec![
        MonitorInfo {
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
            device_hash: 0,
        },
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
    ];
    let vrange = [0.16, 0.84];

    // primary_only = false：屏蔽主屏拼接内侧左边，允许副屏外侧左边
    assert_eq!(
        find_triggered_monitor(&monitors, POINT { x: 0, y: 500 }, false, 2, vrange, false),
        None
    );
    assert_eq!(
        find_triggered_monitor(
            &monitors,
            POINT { x: -1920, y: 500 },
            false,
            2,
            vrange,
            false
        ),
        Some(0)
    );

    // primary_only = true：即使主屏在右侧，主屏左边仍可触发，副屏外侧左边被屏蔽
    assert_eq!(
        find_triggered_monitor(&monitors, POINT { x: 0, y: 500 }, false, 2, vrange, true),
        Some(1)
    );
    assert_eq!(
        find_triggered_monitor(
            &monitors,
            POINT { x: -1920, y: 500 },
            false,
            2,
            vrange,
            true
        ),
        None
    );
    assert_eq!(
        find_triggered_monitor(&monitors, POINT { x: 1919, y: 500 }, true, 2, vrange, true),
        Some(1)
    );
}

#[test]
fn expanded_pointer_hit_splits_hover_bounds_from_pass_through_clicks() {
    let panel = (0, 0, 360, 800);
    let hit_rects = vec![(0, 100, 48, 700), (56, 200, 312, 242)];

    // 落在整窗 360x800 内部但不在精确控件矩形内：
    // 悬停不误触发离开倒计时（in_panel_bounds=true），但点击必须触发外部收起（in_hit_region=false）
    let blank_hit = classify_expanded_pointer(POINT { x: 180, y: 50 }, panel, &hit_rects);
    assert!(blank_hit.in_panel_bounds);
    assert!(!blank_hit.in_hit_region);
    assert!(should_trigger_outside_click(
        true,
        blank_hit.in_hit_region,
        false,
        false,
        false
    ));
    assert!(!should_trigger_outside_click(
        false,
        blank_hit.in_hit_region,
        false,
        false,
        false
    ));

    // 落在控件矩形内：点击不得触发外部收起
    let ctrl_hit = classify_expanded_pointer(POINT { x: 100, y: 220 }, panel, &hit_rects);
    assert!(ctrl_hit.in_panel_bounds);
    assert!(ctrl_hit.in_hit_region);
    assert!(!should_trigger_outside_click(
        true,
        ctrl_hit.in_hit_region,
        false,
        false,
        false
    ));

    // 精确矩形为空时（如单窗回退）：安全回退整窗包围盒
    let fallback_in = classify_expanded_pointer(POINT { x: 180, y: 50 }, panel, &[]);
    assert!(fallback_in.in_panel_bounds);
    assert!(fallback_in.in_hit_region);
    assert!(!should_trigger_outside_click(
        true,
        fallback_in.in_hit_region,
        false,
        false,
        false
    ));
    let fallback_out = classify_expanded_pointer(POINT { x: 500, y: 50 }, panel, &[]);
    assert!(!fallback_out.in_panel_bounds);
    assert!(!fallback_out.in_hit_region);
    assert!(should_trigger_outside_click(
        true,
        fallback_out.in_hit_region,
        false,
        false,
        false
    ));
}

#[test]
fn effective_trigger_width_scales_with_dpi_and_mixed_dpi_trigger() {
    assert_eq!(effective_trigger_width_px(2, 96.0), 2);
    assert_eq!(effective_trigger_width_px(2, 144.0), 3);
    assert_eq!(effective_trigger_width_px(2, 192.0), 4);
    assert_eq!(effective_trigger_width_px(2, 72.0), 2);
    assert_eq!(effective_trigger_width_px(20, 192.0), 24);

    let monitors = vec![
        MonitorInfo {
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
    ];
    let vrange = [0.16, 0.84];
    // 96 DPI 左外边：有效宽度 2px（-1918 命中，-1917 未命中）
    assert_eq!(
        find_triggered_monitor(&monitors, POINT { x: -1918, y: 500 }, false, 2, vrange, false),
        Some(0)
    );
    assert_eq!(
        find_triggered_monitor(&monitors, POINT { x: -1917, y: 500 }, false, 2, vrange, false),
        None
    );
    // 192 DPI 右外边：有效宽度 4px（2556 命中，2555 未命中）
    assert_eq!(
        find_triggered_monitor(&monitors, POINT { x: 2556, y: 800 }, true, 2, vrange, false),
        Some(1)
    );
    assert_eq!(
        find_triggered_monitor(&monitors, POINT { x: 2555, y: 800 }, true, 2, vrange, false),
        None
    );
}

#[test]
fn panel_pinned_is_orthogonal_to_pause_auto_hide_and_resets_on_collapse() {
    let watcher = EdgeWatcherHandle::new_for_test();
    watcher.update_expanded(true, (0, 0, 360, 800), 0, None);

    watcher.set_panel_pinned(true);
    {
        let g = watcher.shared.lock().expect("watcher lock");
        assert!(g.panel_pinned);
        assert!(!g.pause_auto_hide);
        assert!(should_suppress_expanded_auto_hide(g.pause_auto_hide, g.panel_pinned));
    }

    // 模态菜单/拖拽排序反复切换 pause_auto_hide，绝不得冲掉 panel_pinned。
    watcher.set_pause_auto_hide(true);
    watcher.set_pause_auto_hide(false);
    {
        let g = watcher.shared.lock().expect("watcher lock");
        assert!(g.panel_pinned);
        assert!(!g.pause_auto_hide);
        assert!(should_suppress_expanded_auto_hide(g.pause_auto_hide, g.panel_pinned));
    }

    // 反向正交：取消钉住也不得冲掉仍活跃的 pause_auto_hide。
    watcher.set_pause_auto_hide(true);
    watcher.set_panel_pinned(false);
    {
        let g = watcher.shared.lock().expect("watcher lock");
        assert!(!g.panel_pinned);
        assert!(g.pause_auto_hide);
        assert!(should_suppress_expanded_auto_hide(g.pause_auto_hide, g.panel_pinned));
    }

    // 面板收起时自动复位 panel_pinned，且均关闭后恢复正常自动收起检测。
    watcher.set_pause_auto_hide(false);
    watcher.set_panel_pinned(true);
    watcher.update_expanded(false, (0, 0, 0, 0), 0, Some(false));
    {
        let g = watcher.shared.lock().expect("watcher lock");
        assert!(!g.is_expanded);
        assert!(!g.panel_pinned);
        assert!(!should_suppress_expanded_auto_hide(g.pause_auto_hide, g.panel_pinned));
    }
}

#[test]
fn reset_ambient_exposed_sets_and_consumes_recheck_flag_without_forcing_exposed() {
    let watcher = EdgeWatcherHandle::new_for_test();
    assert!(!watcher.shared.lock().expect("lock").ambient_recheck_requested);

    watcher.reset_ambient_exposed();
    assert!(watcher.shared.lock().expect("lock").ambient_recheck_requested);

    // 消费后标记清零，last_ambient_exposed 复位为 false 并触发本轮重新检查
    let consumed = {
        let mut g = watcher.shared.lock().expect("lock");
        std::mem::take(&mut g.ambient_recheck_requested)
    };
    assert!(consumed);
    assert!(!watcher.shared.lock().expect("lock").ambient_recheck_requested);

    let mut last_exposed = true;
    assert!(apply_ambient_recheck_request(consumed, &mut last_exposed));
    assert!(!last_exposed);

    // 无请求时不重置既有 last_ambient_exposed 状态
    let mut keep_exposed = true;
    assert!(!apply_ambient_recheck_request(false, &mut keep_exposed));
    assert!(keep_exposed);
}

#[test]
fn self_config_save_guard_nests_and_suppresses_mtime_check() {
    let watcher = EdgeWatcherHandle::new_for_test();
    assert_eq!(watcher.shared.lock().expect("lock").self_save_depth, 0);

    let g1 = watcher.begin_self_config_save();
    assert_eq!(watcher.shared.lock().expect("lock").self_save_depth, 1);
    let g2 = watcher.begin_self_config_save();
    assert_eq!(watcher.shared.lock().expect("lock").self_save_depth, 2);

    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(10);
    let t1 = t0 + Duration::from_secs(5);
    let (mut last, mut self_saved) = (Some(t0), None);
    assert!(!should_emit_config_change_if_idle(2, Some(t1), &mut last, &mut self_saved));
    assert_eq!(last, Some(t0), "自保存进行中不得提前推进 last_cfg_mtime");

    drop(g2);
    assert_eq!(watcher.shared.lock().expect("lock").self_save_depth, 1);
    assert!(!should_emit_config_change_if_idle(1, Some(t1), &mut last, &mut self_saved));

    drop(g1);
    assert_eq!(watcher.shared.lock().expect("lock").self_save_depth, 0);
    assert!(should_emit_config_change_if_idle(0, Some(t1), &mut last, &mut self_saved));
    assert_eq!(last, Some(t1));
}
