use super::*;
use crate::core::model::MonitorKey;

fn make_scan_task(generation: u64, side: &str) -> WorkerTask {
    let mut cfg = AppConfig::default();
    cfg.edge.side = side.to_string();
    WorkerTask::ScanApps {
        generation,
        config: Box::new(cfg),
    }
}

fn make_target(id: u64, left: i32, right: i32, is_primary: bool) -> MonitorSampleTarget {
    MonitorSampleTarget {
        key: MonitorKey::DeviceHash(id),
        left,
        top: 0,
        right,
        bottom: 1080,
        is_primary,
    }
}

#[test]
fn coalescing_queue_keeps_only_latest_per_kind_and_bounds_capacity() {
    let mut q = CoalescingQueue::default();

    for i in 0..10 {
        q.push(make_scan_task((i + 1) as u64, if i % 2 == 0 { "left" } else { "right" }));
        q.push(WorkerTask::ReadFolder {
            folder_id: format!("f{i}"),
            request_id: (i + 1) as u64,
            path: format!(r"C:\Dir{i}"),
            max_items: i + 1,
            sort_by: if i % 2 == 0 {
                FolderSort::Modified
            } else {
                FolderSort::Name
            },
            icon_style: IconStyle::LiquidGlass,
        });
        q.push(WorkerTask::SampleWallpaper {
            request_id: (i + 101) as u64,
            is_right: i % 2 == 1,
            monitors: vec![
                make_target(100 + i as u64, 0, 1920, true),
                make_target(200 + i as u64, -1920, 0, false),
            ],
        });
    }

    // 三类任务各自只保留最新一份，队列总长恒有界 (<= 3)
    assert_eq!(q.len(), 3);

    match q.pop().expect("应取出最新 ScanApps") {
        WorkerTask::ScanApps { generation, config } => {
            assert_eq!(generation, 10);
            assert_eq!(config.edge.side, "right");
        }
        other => panic!("预期 ScanApps，实际 {other:?}"),
    }
    match q.pop().expect("应取出最新 ReadFolder") {
        WorkerTask::ReadFolder {
            folder_id,
            request_id,
            path,
            max_items,
            sort_by,
            ..
        } => {
            assert_eq!(folder_id, "f9");
            assert_eq!(request_id, 10);
            assert_eq!(path, r"C:\Dir9");
            assert_eq!(max_items, 10);
            assert_eq!(sort_by, FolderSort::Name);
        }
        other => panic!("预期 ReadFolder，实际 {other:?}"),
    }
    match q.pop().expect("应取出最新 SampleWallpaper") {
        WorkerTask::SampleWallpaper {
            request_id,
            is_right,
            monitors,
        } => {
            assert_eq!(request_id, 110);
            assert!(is_right);
            assert_eq!(monitors.len(), 2);
            assert_eq!(monitors[0].key, MonitorKey::DeviceHash(109));
            assert_eq!(monitors[1].key, MonitorKey::DeviceHash(209));
        }
        other => panic!("预期 SampleWallpaper，实际 {other:?}"),
    }
    assert!(q.pop().is_none());
    assert!(q.is_empty());
}

#[test]
fn coalescing_queue_shutdown_clears_pending_and_rejects_further_pushes() {
    let mut q = CoalescingQueue::default();
    q.push(make_scan_task(1, "left"));
    q.push(WorkerTask::SampleWallpaper {
        request_id: 2,
        is_right: false,
        monitors: vec![make_target(1, 0, 1920, true)],
    });
    assert_eq!(q.len(), 2);

    q.push(WorkerTask::Shutdown);
    assert!(q.is_empty());
    assert!(q.pop().is_none());

    q.push(make_scan_task(3, "right"));
    assert!(q.is_empty());
    assert!(q.pop().is_none());
}

#[test]
fn worker_sync_bounded_wait_succeeds_fast_and_times_out_when_stuck() {
    // 正常退出路径：立即唤醒并在远小于超时值内返回 true
    let fast = Arc::new(WorkerSync::new());
    let fast_bg = Arc::clone(&fast);
    let handle = thread::spawn(move || {
        let _guard = ExitSignalGuard(Arc::clone(&fast_bg));
        let _ = fast_bg.recv();
    });
    assert!(fast.close_and_wait_exit(Duration::from_millis(500)));
    handle.join().expect("正常退出线程应可立即 join");

    // 卡死路径：线程不标记退出时，应在有界时间内返回 false 而不无限阻塞
    let stuck = Arc::new(WorkerSync::new());
    let started = Instant::now();
    assert!(!stuck.close_and_wait_exit(Duration::from_millis(40)));
    assert!(stuck.is_shutting_down());
    assert!(started.elapsed() < Duration::from_millis(500));
}

#[test]
fn worker_sync_shutdown_flag_cancels_in_progress_work_quickly() {
    let sync = Arc::new(WorkerSync::new());
    let bg = Arc::clone(&sync);
    let handle = thread::spawn(move || {
        let _guard = ExitSignalGuard(Arc::clone(&bg));
        while !bg.is_shutting_down() {
            thread::sleep(Duration::from_millis(5));
        }
    });
    let started = Instant::now();
    assert!(sync.close_and_wait_exit(Duration::from_millis(500)));
    assert!(started.elapsed() < Duration::from_millis(200));
    handle.join().expect("协作取消线程应快速 join");
}


fn make_live_backdrop_task(request_id: u64, strip_x: i32) -> WorkerTask {
    WorkerTask::CaptureLiveBackdrop {
        request_id,
        monitor_key: MonitorKey::DeviceHash(77),
        strip_x,
        strip_y: 12,
        strip_w_px: 1240,
        strip_h_px: 2160,
        dpi_round: 192,
        anchor_right: true,
        want_thumb: true,
    }
}

#[test]
fn coalescing_queue_merges_capture_live_backdrop_to_latest_within_bound() {
    let mut q = CoalescingQueue::default();
    for i in 0..10u64 {
        q.push(make_live_backdrop_task(i + 1, i as i32 * 8));
        q.push(make_scan_task(i + 1, "left"));
        q.push(WorkerTask::SampleWallpaper {
            request_id: 500 + i,
            is_right: true,
            monitors: vec![make_target(30 + i, 0, 1920, true)],
        });
    }
    // 第四类槽位与前三类并存时总容量恒有界（<= 4），同槽位只保留最新一份
    assert_eq!(q.len(), 3);
    q.push(WorkerTask::ReadFolder {
        folder_id: "folder".to_string(),
        request_id: 9,
        path: r"C:\Dir".to_string(),
        max_items: 4,
        sort_by: FolderSort::Modified,
        icon_style: IconStyle::LiquidGlass,
    });
    assert_eq!(q.len(), 4);

    let mut got_live = None;
    while let Some(task) = q.pop() {
        if let WorkerTask::CaptureLiveBackdrop {
            request_id, monitor_key, strip_x, strip_y, strip_w_px, strip_h_px,
            dpi_round, anchor_right, want_thumb,
        } = task {
            got_live = Some((request_id, monitor_key, strip_x, strip_y, strip_w_px, strip_h_px, dpi_round, anchor_right, want_thumb));
        }
    }
    assert_eq!(
        got_live,
        Some((10, MonitorKey::DeviceHash(77), 72, 12, 1240, 2160, 192, true, true))
    );
    assert!(q.is_empty());
}

#[test]
fn coalescing_queue_shutdown_clears_capture_live_backdrop_slot() {
    let mut q = CoalescingQueue::default();
    q.push(make_live_backdrop_task(1, 0));
    q.push(make_live_backdrop_task(2, 16));
    assert_eq!(q.len(), 1);
    q.push(WorkerTask::Shutdown);
    assert!(q.is_empty());
    assert!(q.pop().is_none());
    q.push(make_live_backdrop_task(3, 32));
    assert!(q.is_empty());
    assert!(q.pop().is_none());
}
