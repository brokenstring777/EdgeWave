mod alias_editor;
mod ambient_theme;
mod backdrop_refresh;
mod backup_actions;
mod context_actions;
mod custom_app_editor;
mod drag_reorder;
mod drop_files;
mod event_pump;
mod frame_render;
mod graphics_init;
mod group_picker;
mod host_actions;
mod host_lifecycle;
mod icon_actions;
mod msg_handlers;
mod music_lifecycle;
mod panel_lifecycle;
mod power_mode;
mod quick_actions;
mod scrim_layer;
mod settings_actions;
mod text_input;
mod tray_actions;
mod tray_hotkey;
mod updater_actions;
mod workspace_launch;

pub use self::host_lifecycle::run_app;

#[cfg(test)]
use self::host_lifecycle::{
    classify_get_message_result, GetMessageOutcome, HostSlot, DEFERRED_REPAINT, DEFERRED_WAKE,
};

use self::scrim_layer::ScrimOverlay;
use crate::app::AppState;
use crate::core::ambient_clock::AmbientPosition;
use crate::core::config::AppConfig;
use crate::core::gpu_lifecycle::{DeviceRecoveryGuard, GpuHibernationState};
use crate::core::i18n::UiLang;
use crate::core::layout::{PanelSide, BASE_PANEL_WIDTH_DIP, POPOVER_PANEL_WIDTH_DIP};
use crate::core::model::{AppEvent, DecodedIcon, MonitorKey, WorkerTask};
use crate::core::spectrum::SpectrumRenderState;
use crate::core::theme_luminance::{PerMonitorThemeCache, ThemeLogGate};
use crate::core::theme_transition::{ThemeTransitionState, DEFAULT_THEME_TRANSITION_SEC};
use crate::core::updater::UpdateStatus;
use crate::core::workspace_launch::WorkspaceLaunchQueue;
use crate::platform::audio_loopback::AudioLoopbackHandle;
use crate::platform::desktop_watcher::DesktopWatcherHandle;
use crate::platform::edge_watcher::EdgeWatcherHandle;
use crate::platform::monitor::MonitorInfo;
use crate::platform::session_watch::SessionWatchGuard;
use crate::platform::smtc::SmtcHandle;
use crate::platform::tray::TrayIcon;
use crate::platform::updater::UpdaterHandle;
use crate::platform::worker::StaWorker;
use crate::render::bitmap_cache::BitmapCache;
use crate::render::dcomp_device::DCompDevice;
use crate::render::glass_renderer::QyinGlassRenderer;
use crate::render::palette::Palette;
use crate::render::settings_window::SettingsWindow;
use crate::render::text_cache::TextCache;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender};
use std::time::Instant;
use windows::Win32::Foundation::{BOOL, HWND};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    WM_APP,
};

const TIMER_SMOKE_EXIT: usize = 1;
const TIMER_ANIM: usize = 2;
const TIMER_FOLDER_HOVER: usize = 3;
const TIMER_RECORD_DONE_HIDE: usize = 4;
const TIMER_AMBIENT_CLOCK: usize = 5;
const TIMER_WALLPAPER_POLL: usize = 6;
const TIMER_WALLPAPER_BACKDROP: usize = 7;
const TIMER_LIVE_BACKDROP: usize = 8;
const TIMER_TOAST_DISMISS: usize = 9;
const TIMER_LIST_SCROLL_CUE: usize = 10;
const TIMER_WALLPAPER_DEBOUNCE: usize = 11;
const TIMER_WORKSPACE_LAUNCH: usize = 12;
const TIMER_GPU_HIBERNATE: usize = 13;
const TIMER_UPDATE_AUTO_CHECK: usize = 14;
const WALLPAPER_CHANGE_DEBOUNCE_MS: u32 = 450;
const PALETTE_TRANSITION_MANUAL_SEC: f32 = 0.22;
const PALETTE_TRANSITION_AUTO_SEC: f32 = DEFAULT_THEME_TRANSITION_SEC;
const HOTKEY_ID_SEARCH: i32 = 1;
const WM_APP_WAKE: u32 = WM_APP + 1;
const WM_APP_TRAY: u32 = WM_APP + 2;
const WM_APP_SHOW_EXISTING: u32 = WM_APP + 3;
const WM_MOUSELEAVE: u32 = 0x02A3;

#[derive(Debug, Clone, Copy)]
struct PendingHideState {
    cooldown_ms: u64,
    restore_focus: bool,
    cancelable_by_pointer_move: bool,
}

struct WindowHost {
    hwnd: HWND,
    app: AppState,
    device: Option<DCompDevice>,
    glass: Option<QyinGlassRenderer>,
    glass_init_attempted: bool,
    scrim: Option<ScrimOverlay>,
    scrim_init_attempted: bool,
    gpu_hibernation: GpuHibernationState,
    gpu_hibernate_timer_running: bool,
    device_recovery: DeviceRecoveryGuard,
    pending_recovery_backdrop_refresh: bool,
    in_recovery_backdrop_refresh: bool,
    session_watch: Option<SessionWatchGuard>,
    smtc: Option<SmtcHandle>,
    audio_loopback: Option<AudioLoopbackHandle>,
    audio_loopback_degraded: bool,
    spectrum_render: SpectrumRenderState,
    spectrum_pause_since: Option<Instant>,
    spectrum_last_render: Option<Instant>,
    last_known_dpi: f32,
    last_region_rects: Vec<(i32, i32, i32, i32)>,
    last_interactive_rects: Vec<(i32, i32, i32, i32)>,
    last_region_origin: Option<(i32, i32)>,
    text: Option<TextCache>,
    bitmaps: BitmapCache,
    pending_predecoded_icons: HashMap<String, DecodedIcon>,
    pending_bitmap_invalidations: HashSet<String>,
    palette: Palette,
    palette_from: Palette,
    palette_target: Palette,
    theme_transition: ThemeTransitionState,
    theme_cache: PerMonitorThemeCache,
    /// 壁纸自适应主题日志节流状态（按屏隔离的实时窄条强调色变化冷却窗口）。
    theme_log_gate: ThemeLogGate,
    last_live_theme_samples: HashMap<MonitorKey, Instant>,
    desktop_exposed: bool,
    ambient_clock_running: bool,
    wallpaper_poll_running: bool,
    /// 当前动态壁纸取色轮询间隔 (ms)；`None` 表示轮询已暂停。
    wallpaper_poll_interval_ms: Option<u32>,
    live_backdrop_interval_ms: Option<u64>,
    /// 动态壁纸实时底图请求代数：派发递增，隐藏/切屏/关闭实时跟随时递增使在途帧失效。
    live_backdrop_req_id: u64,
    /// 当前在途实时底图抓取的派发时刻；非空且未超保护阈值时节拍直接跳过，防废帧饥饿。
    live_backdrop_in_flight_since: Option<Instant>,
    /// 上一次可见面板矩形遮挡检测结果（与失败计数协同决定 `TIMER_WALLPAPER_POLL` 是否让路）。
    live_backdrop_last_occluded: bool,
    /// 连续实时直采失败次数；归零表示刚启动或最近成功，非零时由 `TIMER_WALLPAPER_POLL` 接管取色。
    live_backdrop_consecutive_failures: u32,
    /// 上次成功执行 `BackdropSceneChanged` 重抓的时刻，用于 1000ms 冷却保护。
    last_scene_refresh_at: Option<Instant>,
    /// 已武装「首次进入节能模式」轻 Toast，待面板下次展开时弹一次。
    pending_energy_saver_toast: bool,
    /// 待面板下次展开时补发的「工作区一键齐发」汇总 Toast。
    pending_workspace_toast: Option<String>,
    tray: TrayIcon,
    monitors: Vec<MonitorInfo>,
    active_monitor: usize,
    anim_running: bool,
    dirty: bool,
    tracking_mouse: bool,
    activatable_mode: bool,
    drag_auto_hide_locked: bool,
    suppress_next_rbutton_up: bool,
    hotkey_conflict: bool,
    exit_requested: bool,
    pending_hide: Option<PendingHideState>,
    workspace_launch: WorkspaceLaunchQueue,
    prev_foreground_hwnd: HWND,
    pending_high_surrogate: Option<u16>,
    start_instant: Instant,
    last_tick: Instant,
    event_tx: Sender<AppEvent>,
    event_rx: Receiver<AppEvent>,
    settings_window: Option<SettingsWindow>,
    settings_preview_baseline: Option<AppConfig>,
    scan_generation: u64,
    wallpaper_sample_req_id: u64,
    worker: StaWorker,
    watcher: EdgeWatcherHandle,
    _desktop_watcher: DesktopWatcherHandle,
    updater: UpdaterHandle,
    update_status: UpdateStatus,
    update_manual_active: bool,
    pending_update_toast: Option<String>,
}

impl WindowHost {
    pub(super) fn bump_scan_generation(&mut self) -> u64 {
        self.scan_generation = self.scan_generation.wrapping_add(1);
        self.scan_generation
    }

    pub(super) fn enqueue_scan_apps(&mut self, config: AppConfig) {
        let generation = self.bump_scan_generation();
        self.worker.send(WorkerTask::ScanApps {
            generation,
            config: Box::new(config),
        });
    }

    pub(super) fn bump_wallpaper_sample_req_id(&mut self) -> u64 {
        self.wallpaper_sample_req_id = self.wallpaper_sample_req_id.wrapping_add(1);
        self.wallpaper_sample_req_id
    }
}

fn query_system_reduce_motion() -> bool {
    let mut anim_enabled = BOOL(1);
    // SAFETY: SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION) 查询 Windows 减少动态效果开关。
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut anim_enabled as *mut BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
    };
    ok && !anim_enabled.as_bool()
}

fn format_local_clock_date(
    lang: UiLang,
    format: crate::core::ambient_clock::AmbientClockFormat,
) -> (String, String) {
    // SAFETY: GetLocalTime 是只读系统本地时间查询，零外部依赖。
    let st = unsafe { GetLocalTime() };
    crate::core::ambient_clock::format_ambient_clock_date(
        u32::from(st.wHour),
        u32::from(st.wMinute),
        u32::from(st.wMonth),
        u32::from(st.wDay),
        st.wDayOfWeek,
        format,
        crate::platform::detect_system_uses_12_hour_time(),
        lang,
    )
}

fn work_x_bounds(mon: MonitorInfo) -> (i32, i32) {
    if mon.work_right > mon.work_left {
        (mon.work_left, mon.work_right)
    } else {
        (mon.left, mon.right)
    }
}

fn anchor_x(mon: MonitorInfo, side: PanelSide, width_px: i32) -> i32 {
    let (wl, wr) = work_x_bounds(mon);
    match side {
        PanelSide::Left => wl,
        PanelSide::Right => (wr - width_px).max(wl),
    }
}

/// 统一计算主窗口水平像素原点：展开态恒定贴靠触发侧；纯空桌面欣赏态按 `AmbientPosition` 支持同侧、居中与对侧。
pub(super) fn resolve_window_anchor_x(
    mon: MonitorInfo,
    side: PanelSide,
    is_ambient_only: bool,
    ambient_pos: AmbientPosition,
    width_px: i32,
) -> i32 {
    if !is_ambient_only {
        return anchor_x(mon, side, width_px);
    }
    match ambient_pos {
        AmbientPosition::Edge => anchor_x(mon, side, width_px),
        AmbientPosition::Opposite => anchor_x(mon, side.opposite(), width_px),
        AmbientPosition::Center => {
            let (wl, wr) = work_x_bounds(mon);
            wl + ((wr - wl - width_px) / 2).max(0)
        }
    }
}

/// 计算 D3D11 折射抓屏矩形 `(strip_x, strip_y, strip_w_px, strip_h_px, dpi, anchor_right)`，
/// 与 `resolve_window_anchor_x` 及 `pipeline.rs` 的 `backdrop_origin_x_dip` 像素级锁步。
pub(super) fn resolve_backdrop_strip_params(
    mon: MonitorInfo,
    side: PanelSide,
    is_ambient_only: bool,
    ambient_pos: AmbientPosition,
) -> (i32, i32, u32, u32, f32, bool) {
    let dpi = mon.dpi.max(96.0);
    let strip_h_px = mon.height_px() as u32;
    let eff_side = if is_ambient_only {
        match ambient_pos {
            AmbientPosition::Center => {
                let win_w_px = (BASE_PANEL_WIDTH_DIP * (dpi / 96.0))
                    .round()
                    .clamp(1.0, mon.width_px() as f32) as i32;
                let strip_x =
                    resolve_window_anchor_x(mon, side, true, AmbientPosition::Center, win_w_px);
                let strip_w_px = (win_w_px as u32).min((mon.right - strip_x).max(1) as u32);
                return (strip_x, mon.top, strip_w_px, strip_h_px, dpi, false);
            }
            AmbientPosition::Opposite => side.opposite(),
            AmbientPosition::Edge => side,
        }
    } else {
        side
    };
    let strip_w_px = (POPOVER_PANEL_WIDTH_DIP * (dpi / 96.0))
        .round()
        .clamp(1.0, mon.width_px() as f32) as u32;
    let strip_x = anchor_x(mon, eff_side, strip_w_px as i32);
    (
        strip_x,
        mon.top,
        strip_w_px,
        strip_h_px,
        dpi,
        eff_side == PanelSide::Right,
    )
}

/// 当展开侧存在同侧任务栏/停靠栏时，面板锚定在工作区内侧而非物理屏幕边缘；
/// 贴边唤醒时鼠标仍在任务栏上，需等待指针进入面板后再启用自动收起。
pub(super) fn needs_wait_for_entry_on_edge(mon: MonitorInfo, side: PanelSide) -> bool {
    if mon.work_right <= mon.work_left {
        return false;
    }
    match side {
        PanelSide::Left => mon.work_left > mon.left + 8,
        PanelSide::Right => mon.work_right < mon.right - 8,
    }
}

#[cfg(test)]
mod tests;
