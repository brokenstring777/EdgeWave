use super::*;

#[test]
fn host_slot_blocks_reentrant_borrow_and_preserves_deferred_flags() {
    let slot = HostSlot::new(10u32);
    let slot_ptr: *const HostSlot<u32> = &slot;

    // SAFETY: slot 在本测试栈帧内存活，且传入空 HWND 跳过 Win32 PostMessageW。
    unsafe {
        assert!(!slot.is_borrowed());
        let mut guard =
            HostSlot::try_borrow_ptr(slot_ptr, HWND::default()).expect("首次借用应成功");
        assert!(slot.is_borrowed());
        assert!(
            HostSlot::try_borrow_ptr(slot_ptr, HWND::default()).is_none(),
            "重入期间必须拒绝第二次可变借用"
        );

        // 重入期间记录的延后唤醒、电源状态/挂起-唤醒、锁屏-解锁与退出标志应被保留，且不与外层 &mut 别名冲突
        use super::host_lifecycle::{
            DEFERRED_POWER_NONE, DEFERRED_POWER_RESUME, DEFERRED_POWER_STATUS,
            DEFERRED_POWER_SUSPEND, DEFERRED_SESSION_LOCK, DEFERRED_SESSION_NONE,
            DEFERRED_SESSION_UNLOCK,
        };
        slot.mark_deferred(DEFERRED_WAKE | DEFERRED_REPAINT | DEFERRED_POWER_STATUS);
        slot.mark_deferred_power(DEFERRED_POWER_SUSPEND);
        slot.mark_deferred_power(DEFERRED_POWER_RESUME);
        slot.mark_deferred_session(DEFERRED_SESSION_LOCK);
        slot.mark_deferred_session(DEFERRED_SESSION_UNLOCK);
        slot.request_exit();
        *guard += 5;
        drop(guard);

        assert!(!slot.is_borrowed());
        assert_eq!(
            slot.take_deferred(),
            0,
            "guard 析构应消费并清空 deferred 标志"
        );
        assert_eq!(slot.take_deferred_power(), DEFERRED_POWER_NONE);
        assert_eq!(slot.take_deferred_session(), DEFERRED_SESSION_NONE);
        assert!(slot.take_exit_requested());
        assert!(!slot.take_exit_requested());

        let guard2 =
            HostSlot::try_borrow_ptr(slot_ptr, HWND::default()).expect("释放后应可再次借用");
        assert_eq!(*guard2, 15);
    }
}

#[test]
fn host_slot_deferred_power_and_session_converge_to_last_state() {
    use super::host_lifecycle::{
        DEFERRED_POWER_NONE, DEFERRED_POWER_RESUME, DEFERRED_POWER_SUSPEND,
        DEFERRED_SESSION_LOCK, DEFERRED_SESSION_NONE, DEFERRED_SESSION_UNLOCK,
    };

    let slot = HostSlot::new(0u32);
    // 连续 Lock -> Unlock 仅保留最终状态 Unlock
    slot.mark_deferred_session(DEFERRED_SESSION_LOCK);
    slot.mark_deferred_session(DEFERRED_SESSION_UNLOCK);
    assert_eq!(slot.take_deferred_session(), DEFERRED_SESSION_UNLOCK);
    assert_eq!(slot.take_deferred_session(), DEFERRED_SESSION_NONE);

    // 反向 Unlock -> Lock 仅保留最终状态 Lock
    slot.mark_deferred_session(DEFERRED_SESSION_UNLOCK);
    slot.mark_deferred_session(DEFERRED_SESSION_LOCK);
    assert_eq!(slot.take_deferred_session(), DEFERRED_SESSION_LOCK);
    assert_eq!(slot.take_deferred_session(), DEFERRED_SESSION_NONE);

    // 连续 Suspend -> Resume 仅保留最终状态 Resume
    slot.mark_deferred_power(DEFERRED_POWER_SUSPEND);
    slot.mark_deferred_power(DEFERRED_POWER_RESUME);
    assert_eq!(slot.take_deferred_power(), DEFERRED_POWER_RESUME);
    assert_eq!(slot.take_deferred_power(), DEFERRED_POWER_NONE);

    // 反向 Resume -> Suspend 仅保留最终状态 Suspend
    slot.mark_deferred_power(DEFERRED_POWER_RESUME);
    slot.mark_deferred_power(DEFERRED_POWER_SUSPEND);
    assert_eq!(slot.take_deferred_power(), DEFERRED_POWER_SUSPEND);
    assert_eq!(slot.take_deferred_power(), DEFERRED_POWER_NONE);
}

#[test]
fn host_slot_null_ptr_returns_none() {
    // SAFETY: 空指针分支必须在解引用前返回 None。
    unsafe {
        assert!(HostSlot::<u32>::try_borrow_ptr(std::ptr::null(), HWND::default()).is_none());
    }
}

#[test]
fn host_slot_tracks_setting_change_subtypes_independently_and_combined() {
    use super::host_lifecycle::{
        DEFERRED_SETTING_CHANGE, DEFERRED_WALLPAPER_CHANGE, DEFERRED_WORKAREA_CHANGE,
    };

    // 三者位标志必须互不重叠
    assert_eq!(DEFERRED_WORKAREA_CHANGE & DEFERRED_WALLPAPER_CHANGE, 0);
    assert_eq!(DEFERRED_WORKAREA_CHANGE & DEFERRED_SETTING_CHANGE, 0);
    assert_eq!(DEFERRED_WALLPAPER_CHANGE & DEFERRED_SETTING_CHANGE, 0);

    let slot = HostSlot::new(0u32);

    // 独立置位与清零
    slot.mark_deferred(DEFERRED_WORKAREA_CHANGE);
    assert_eq!(slot.take_deferred(), DEFERRED_WORKAREA_CHANGE);
    assert_eq!(slot.take_deferred(), 0);

    slot.mark_deferred(DEFERRED_WALLPAPER_CHANGE);
    assert_eq!(slot.take_deferred(), DEFERRED_WALLPAPER_CHANGE);
    assert_eq!(slot.take_deferred(), 0);

    slot.mark_deferred(DEFERRED_SETTING_CHANGE);
    assert_eq!(slot.take_deferred(), DEFERRED_SETTING_CHANGE);
    assert_eq!(slot.take_deferred(), 0);

    // 组合置位与一次性 take_deferred 清零
    slot.mark_deferred(DEFERRED_WORKAREA_CHANGE);
    slot.mark_deferred(DEFERRED_WALLPAPER_CHANGE);
    slot.mark_deferred(DEFERRED_SETTING_CHANGE);
    assert_eq!(
        slot.take_deferred(),
        DEFERRED_WORKAREA_CHANGE | DEFERRED_WALLPAPER_CHANGE | DEFERRED_SETTING_CHANGE
    );
    assert_eq!(slot.take_deferred(), 0);
}

#[test]
fn host_slot_tracks_taskbar_created_flag_without_overlap() {
    use super::host_lifecycle::{
        DEFERRED_DISPLAY_CHANGE, DEFERRED_POWER_STATUS, DEFERRED_REPAINT,
        DEFERRED_SETTING_CHANGE, DEFERRED_TASKBAR_CREATED, DEFERRED_WAKE,
        DEFERRED_WALLPAPER_CHANGE, DEFERRED_WORKAREA_CHANGE,
    };

    let existing = [
        DEFERRED_WAKE,
        DEFERRED_DISPLAY_CHANGE,
        DEFERRED_SETTING_CHANGE,
        DEFERRED_REPAINT,
        DEFERRED_POWER_STATUS,
        DEFERRED_WORKAREA_CHANGE,
        DEFERRED_WALLPAPER_CHANGE,
    ];
    for flag in existing {
        assert_eq!(
            DEFERRED_TASKBAR_CREATED & flag,
            0,
            "bit 11 不得与既有延后位标志重叠"
        );
    }
    assert_eq!(DEFERRED_TASKBAR_CREATED, 1 << 11);

    let slot = HostSlot::new(0u32);
    // 独立置位与一次性清零
    slot.mark_deferred(DEFERRED_TASKBAR_CREATED);
    assert_eq!(slot.take_deferred(), DEFERRED_TASKBAR_CREATED);
    assert_eq!(slot.take_deferred(), 0);

    // 与既有标志组合置位与清零
    slot.mark_deferred(DEFERRED_TASKBAR_CREATED | DEFERRED_WAKE | DEFERRED_WALLPAPER_CHANGE);
    assert_eq!(
        slot.take_deferred(),
        DEFERRED_TASKBAR_CREATED | DEFERRED_WAKE | DEFERRED_WALLPAPER_CHANGE
    );
    assert_eq!(slot.take_deferred(), 0);
}

#[test]
fn get_message_return_code_is_classified_explicitly() {
    assert_eq!(classify_get_message_result(0), GetMessageOutcome::Quit);
    assert_eq!(classify_get_message_result(-1), GetMessageOutcome::Error);
    assert_eq!(classify_get_message_result(1), GetMessageOutcome::Message);
    assert_eq!(classify_get_message_result(42), GetMessageOutcome::Message);
}

#[test]
fn anchor_x_respects_work_area_negative_coords_and_invalid_fallback() {
    // 常规底部任务栏
    let bottom = MonitorInfo {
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
    };
    assert_eq!(anchor_x(bottom, PanelSide::Left, 360), 0);
    assert_eq!(anchor_x(bottom, PanelSide::Right, 360), 1560);

    // 左侧任务栏 + Left
    let left_bar = MonitorInfo {
        work_left: 64,
        work_right: 1920,
        work_bottom: 1080,
        ..bottom
    };
    assert_eq!(anchor_x(left_bar, PanelSide::Left, 360), 64);
    assert_eq!(anchor_x(left_bar, PanelSide::Right, 360), 1560);

    // 右侧任务栏 + Right
    let right_bar = MonitorInfo {
        work_left: 0,
        work_right: 1856,
        work_bottom: 1080,
        ..bottom
    };
    assert_eq!(anchor_x(right_bar, PanelSide::Left, 360), 0);
    assert_eq!(anchor_x(right_bar, PanelSide::Right, 360), 1496);

    // 异位坐标副屏（负 X 坐标）+ 左侧任务栏
    let neg_secondary = MonitorInfo {
        left: -1920,
        top: 0,
        right: 0,
        bottom: 1080,
        work_left: -1872,
        work_top: 0,
        work_right: -48,
        work_bottom: 1080,
        dpi: 96.0,
        is_primary: false,
        device_hash: 0,
    };
    assert_eq!(anchor_x(neg_secondary, PanelSide::Left, 360), -1872);
    assert_eq!(anchor_x(neg_secondary, PanelSide::Right, 360), -408);

    // 无效工作区回退整屏边界
    let invalid_work = MonitorInfo {
        work_left: 500,
        work_right: 500,
        ..neg_secondary
    };
    assert_eq!(anchor_x(invalid_work, PanelSide::Left, 360), -1920);
    assert_eq!(anchor_x(invalid_work, PanelSide::Right, 360), -360);
}

#[test]
fn needs_wait_for_entry_only_for_same_side_taskbar() {
    let bottom = MonitorInfo {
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
    };
    assert!(!needs_wait_for_entry_on_edge(bottom, PanelSide::Left));
    assert!(!needs_wait_for_entry_on_edge(bottom, PanelSide::Right));

    let left_bar = MonitorInfo {
        work_left: 64,
        work_right: 1920,
        work_bottom: 1080,
        ..bottom
    };
    assert!(needs_wait_for_entry_on_edge(left_bar, PanelSide::Left));
    assert!(!needs_wait_for_entry_on_edge(left_bar, PanelSide::Right));

    let right_bar = MonitorInfo {
        work_left: 0,
        work_right: 1856,
        work_bottom: 1080,
        ..bottom
    };
    assert!(needs_wait_for_entry_on_edge(right_bar, PanelSide::Right));
    assert!(!needs_wait_for_entry_on_edge(right_bar, PanelSide::Left));

    let invalid = MonitorInfo {
        work_left: 500,
        work_right: 500,
        ..bottom
    };
    assert!(!needs_wait_for_entry_on_edge(invalid, PanelSide::Left));
    assert!(!needs_wait_for_entry_on_edge(invalid, PanelSide::Right));
}

#[test]
fn resolve_window_anchor_and_backdrop_align_for_ambient_positions() {
    let primary = MonitorInfo {
        left: 0, top: 0, right: 1920, bottom: 1080,
        work_left: 0, work_top: 0, work_right: 1920, work_bottom: 1032, dpi: 96.0, is_primary: true, device_hash: 0,
    };
    // 展开态无视 ambient_pos，恒定贴靠抽屉触发侧
    for pos in [AmbientPosition::Edge, AmbientPosition::Center, AmbientPosition::Opposite] {
        assert_eq!(resolve_window_anchor_x(primary, PanelSide::Left, false, pos, 360), 0);
        assert_eq!(resolve_window_anchor_x(primary, PanelSide::Right, false, pos, 360), 1560);
        let (sx, _, sw, _, _, ar) = resolve_backdrop_strip_params(primary, PanelSide::Left, false, pos);
        assert_eq!((sx, sw, ar), (0, 620, false));
    }
    // 纯欣赏态：Edge / Center / Opposite（左右触发侧镜像）
    assert_eq!(resolve_window_anchor_x(primary, PanelSide::Left, true, AmbientPosition::Edge, 360), 0);
    assert_eq!(resolve_window_anchor_x(primary, PanelSide::Left, true, AmbientPosition::Center, 360), 780);
    assert_eq!(resolve_window_anchor_x(primary, PanelSide::Left, true, AmbientPosition::Opposite, 360), 1560);
    assert_eq!(resolve_window_anchor_x(primary, PanelSide::Right, true, AmbientPosition::Edge, 360), 1560);
    assert_eq!(resolve_window_anchor_x(primary, PanelSide::Right, true, AmbientPosition::Center, 360), 780);
    assert_eq!(resolve_window_anchor_x(primary, PanelSide::Right, true, AmbientPosition::Opposite, 360), 0);
    // 抓屏原点与窗口原点像素级对齐
    assert_eq!(resolve_backdrop_strip_params(primary, PanelSide::Left, true, AmbientPosition::Center), (780, 0, 360, 1080, 96.0, false));
    assert_eq!(resolve_backdrop_strip_params(primary, PanelSide::Left, true, AmbientPosition::Opposite), (1300, 0, 620, 1080, 96.0, true));
    assert_eq!(resolve_backdrop_strip_params(primary, PanelSide::Right, true, AmbientPosition::Opposite), (0, 0, 620, 1080, 96.0, false));
    // 负坐标多屏偏移 + 窄屏夹紧
    let neg_sec = MonitorInfo {
        left: -1920, top: 40, right: 0, bottom: 1120,
        work_left: -1872, work_top: 40, work_right: -48, work_bottom: 1120, dpi: 144.0, is_primary: false, device_hash: 0,
    };
    assert_eq!(resolve_window_anchor_x(neg_sec, PanelSide::Left, true, AmbientPosition::Center, 540), -1230);
    assert_eq!(resolve_backdrop_strip_params(neg_sec, PanelSide::Left, true, AmbientPosition::Center), (-1230, 40, 540, 1080, 144.0, false));
    let narrow = MonitorInfo {
        left: 100, top: 0, right: 400, bottom: 800,
        work_left: 100, work_top: 0, work_right: 400, work_bottom: 760, dpi: 96.0, is_primary: false, device_hash: 0,
    };
    assert_eq!(resolve_window_anchor_x(narrow, PanelSide::Left, true, AmbientPosition::Center, 360), 100);
    assert_eq!(resolve_backdrop_strip_params(narrow, PanelSide::Left, true, AmbientPosition::Center), (100, 0, 300, 800, 96.0, false));
}
