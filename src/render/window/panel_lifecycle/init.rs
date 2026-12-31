use crate::app::AppState;
use crate::core::config::AppConfig;
use crate::core::gpu_lifecycle::{DeviceRecoveryGuard, GpuHibernationState};
use crate::core::model::WorkerTask;
use crate::core::recent_launches::RecentLaunches;
use crate::core::spectrum::SpectrumRenderState;
use crate::core::theme_luminance::PerMonitorThemeCache;
use crate::core::theme_transition::ThemeTransitionState;
use crate::core::updater::UpdateStatus;
use crate::core::workspace_launch::WorkspaceLaunchQueue;
use crate::platform::app_scanner;
use crate::platform::desktop_watcher::DesktopWatcherHandle;
use crate::platform::edge_watcher::EdgeWatcherHandle;
use crate::platform::monitor::MonitorInfo;
use crate::platform::session_watch::SessionWatchGuard;
use crate::platform::smtc::SmtcHandle;
use crate::platform::tray::TrayIcon;
use crate::platform::updater::UpdaterHandle;
use crate::platform::worker::StaWorker;
use crate::render::bitmap_cache::BitmapCache;
use crate::render::palette::Palette;
use crate::render::window::graphics_init::{clamp_dpi, px_to_dip};
use crate::render::window::{query_system_reduce_motion, WindowHost, WM_APP_TRAY, WM_APP_WAKE};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::time::Instant;
use windows::Win32::Foundation::HWND;

impl WindowHost {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::render::window) fn new(
        hwnd: HWND,
        config: AppConfig,
        monitors: Vec<MonitorInfo>,
        active_monitor: usize,
        width_px: u32,
        height_px: u32,
        dpi: f32,
        session_watch: Option<SessionWatchGuard>,
    ) -> Result<Self, String> {
        // M6：隐藏冷启动不创建 DComp/D2D、DirectWrite 与 ScrimOverlay，首次展示时按需初始化。
        let system_lang = crate::platform::detect_system_ui_lang();
        let ui_lang = config.resolved_language_pref().resolve(system_lang);
        let palette = Palette::from_theme_name(&config.appearance.theme);
        let tray = TrayIcon::new(hwnd, WM_APP_TRAY, ui_lang);
        let last_known_dpi = clamp_dpi(dpi);
        let (w_dip, h_dip) = px_to_dip(width_px, height_px, last_known_dpi);
        let (event_tx, event_rx) = mpsc::channel();
        let hwnd_raw = hwnd.0 as isize;
        let smtc = if config.music.enabled {
            Some(SmtcHandle::spawn(
                hwnd_raw,
                WM_APP_WAKE,
                event_tx.clone(),
                config.music.clone(),
            ))
        } else {
            None
        };

        let worker = StaWorker::spawn(hwnd_raw, WM_APP_WAKE, event_tx.clone());
        let desktop_watcher = DesktopWatcherHandle::spawn(
            hwnd_raw,
            WM_APP_WAKE,
            event_tx.clone(),
            app_scanner::collect_desktop_dirs(),
        );
        let watcher = EdgeWatcherHandle::spawn(
            hwnd_raw,
            WM_APP_WAKE,
            event_tx.clone(),
            config.clone(),
            monitors.clone(),
        );
        let need_wallpaper_sample = config.appearance.theme.eq_ignore_ascii_case("auto")
            || config.appearance.follow_wallpaper_accent;
        let is_right = config.edge.side.eq_ignore_ascii_case("right");
        let scan_generation = 1u64;
        worker.send(WorkerTask::ScanApps {
            generation: scan_generation,
            config: Box::new(config.clone()),
        });
        let wallpaper_sample_req_id = if need_wallpaper_sample {
            let targets = monitors.iter().map(|m| m.to_sample_target()).collect();
            worker.send(WorkerTask::SampleWallpaper {
                request_id: 1,
                is_right,
                monitors: targets,
            });
            1u64
        } else {
            0u64
        };

        let now = Instant::now();
        let mut app = AppState::new(config, w_dip, h_dip, system_lang);
        app.recent_launches = RecentLaunches::load_or_default();
        app.set_system_reduce_motion(query_system_reduce_motion());
        // 启动期读取真实电源快照：若系统已在节能模式，立即按运行态降级并武装首次展开轻 Toast。
        let power_snapshot = crate::platform::power::query_system_power();
        let prev_power_tier = app.power_tier;
        app.set_power_snapshot(power_snapshot);
        let next_power_tier = app.power_tier;
        let mut host = Self {
            hwnd,
            app,
            device: None,
            glass: None,
            glass_init_attempted: false,
            scrim: None,
            scrim_init_attempted: false,
            gpu_hibernation: GpuHibernationState::new(),
            gpu_hibernate_timer_running: false,
            device_recovery: DeviceRecoveryGuard::new(),
            pending_recovery_backdrop_refresh: false,
            in_recovery_backdrop_refresh: false,
            session_watch,
            smtc,
            audio_loopback: None,
            audio_loopback_degraded: false,
            spectrum_render: SpectrumRenderState::default(),
            spectrum_pause_since: None,
            spectrum_last_render: None,
            last_known_dpi,
            last_region_rects: Vec::new(),
            last_interactive_rects: Vec::new(),
            last_region_origin: None,
            text: None,
            bitmaps: BitmapCache::new(),
            pending_predecoded_icons: HashMap::new(),
            pending_bitmap_invalidations: HashSet::new(),
            palette,
            palette_from: palette,
            palette_target: palette,
            theme_transition: ThemeTransitionState::new(palette.is_light(), None),
            theme_cache: PerMonitorThemeCache::new(),
            last_live_theme_samples: HashMap::new(),
            desktop_exposed: false,
            ambient_clock_running: false,
            wallpaper_poll_running: false,
            wallpaper_poll_interval_ms: None,
            live_backdrop_interval_ms: None,
            live_backdrop_req_id: 0,
            live_backdrop_in_flight_since: None,
            live_backdrop_last_occluded: false,
            live_backdrop_consecutive_failures: 0,
            last_scene_refresh_at: None,
            pending_energy_saver_toast: false,
            pending_workspace_toast: None,
            tray,
            monitors,
            active_monitor,
            anim_running: false,
            dirty: false,
            tracking_mouse: false,
            activatable_mode: false,
            drag_auto_hide_locked: false,
            suppress_next_rbutton_up: false,
            hotkey_conflict: false,
            exit_requested: false,
            pending_hide: None,
            workspace_launch: WorkspaceLaunchQueue::default(),
            prev_foreground_hwnd: HWND::default(),
            pending_high_surrogate: None,
            start_instant: now,
            last_tick: now,
            event_tx,
            event_rx,
            settings_window: None,
            settings_preview_baseline: None,
            scan_generation,
            wallpaper_sample_req_id,
            worker,
            watcher,
            _desktop_watcher: desktop_watcher,
            updater: UpdaterHandle::new(),
            update_status: UpdateStatus::Idle,
            update_manual_active: false,
            pending_update_toast: None,
        };
        host.sync_global_hotkey();
        host.apply_power_tier_transition(prev_power_tier, next_power_tier);
        Ok(host)
    }
}
