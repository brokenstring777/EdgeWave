mod alias_editor;
mod ambient_theme;
mod backdrop_refresh;
mod backup_actions;
mod context_actions;
mod drag_reorder;
mod drop_files;
mod event_pump;
mod frame_render;
mod group_picker;
mod host_actions;
mod host_lifecycle;
mod icon_actions;
mod msg_handlers;
mod panel_lifecycle;
mod power_mode;
mod quick_actions;
mod scrim_layer;
mod settings_actions;
mod text_input;
mod tray_actions;
mod tray_hotkey;

pub use self::host_lifecycle::run_app;

#[cfg(test)]
use self::host_lifecycle::{
    classify_get_message_result, GetMessageOutcome, HostSlot, DEFERRED_REPAINT, DEFERRED_WAKE,
};

use self::scrim_layer::ScrimOverlay;
use crate::app::AppState;
use crate::core::config::AppConfig;
use crate::core::i18n::UiLang;
use crate::core::layout::PanelSide;
use crate::core::model::AppEvent;
use crate::core::theme_luminance::{DynamicPollHealth, WallpaperThemeStabilizer};
use crate::platform::desktop_watcher::DesktopWatcherHandle;
use crate::platform::edge_watcher::EdgeWatcherHandle;
use crate::platform::monitor::MonitorInfo;
use crate::platform::tray::TrayIcon;
use crate::platform::worker::StaWorker;
use crate::render::bitmap_cache::BitmapCache;
use crate::render::dcomp_device::DCompDevice;
use crate::render::glass_renderer::QyinGlassRenderer;
use crate::render::palette::Palette;
use crate::render::settings_window::SettingsWindow;
use crate::render::text_cache::TextCache;
use std::collections::HashSet;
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
const WALLPAPER_CHANGE_DEBOUNCE_MS: u32 = 450;
const PALETTE_TRANSITION_MANUAL_SEC: f32 = 0.22;
const PALETTE_TRANSITION_AUTO_SEC: f32 = 0.55;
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
    device: DCompDevice,
    glass: Option<QyinGlassRenderer>,
    glass_init_attempted: bool,
    scrim: Option<ScrimOverlay>,
    last_region_rects: Vec<(i32, i32, i32, i32)>,
    last_interactive_rects: Vec<(i32, i32, i32, i32)>,
    last_region_origin: Option<(i32, i32)>,
    text: TextCache,
    bitmaps: BitmapCache,
    pending_bitmap_invalidations: HashSet<String>,
    palette: Palette,
    palette_from: Palette,
    palette_target: Palette,
    palette_blend_t: f32,
    palette_transition_sec: f32,
    theme_stabilizer: WallpaperThemeStabilizer,
    dynamic_poll_health: DynamicPollHealth,
    last_live_theme_sample: Option<Instant>,
    auto_is_light: Option<bool>,
    wallpaper_accent: Option<[u8; 3]>,
    wallpaper_is_dynamic: bool,
    desktop_exposed: bool,
    ambient_clock_running: bool,
    wallpaper_poll_running: bool,
    /// 当前动态壁纸取色轮询间隔 (ms)；`None` 表示轮询已暂停。
    wallpaper_poll_interval_ms: Option<u32>,
    live_backdrop_interval_ms: Option<u64>,
    /// 已武装「首次进入节能模式」轻 Toast，待面板下次展开时弹一次。
    pending_energy_saver_toast: bool,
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
    prev_foreground_hwnd: HWND,
    pending_high_surrogate: Option<u16>,
    start_instant: Instant,
    last_tick: Instant,
    event_tx: Sender<AppEvent>,
    event_rx: Receiver<AppEvent>,
    settings_window: Option<SettingsWindow>,
    settings_preview_baseline: Option<AppConfig>,
    worker: StaWorker,
    watcher: EdgeWatcherHandle,
    _desktop_watcher: DesktopWatcherHandle,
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

fn anchor_x(mon: MonitorInfo, side: PanelSide, width_px: i32) -> i32 {
    let (wl, wr) = if mon.work_right > mon.work_left {
        (mon.work_left, mon.work_right)
    } else {
        (mon.left, mon.right)
    };
    match side {
        PanelSide::Left => wl,
        PanelSide::Right => (wr - width_px).max(wl),
    }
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
mod tests {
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

            // 重入期间记录的延后唤醒与退出标志应被保留，且不与外层 &mut 别名冲突
            slot.mark_deferred(DEFERRED_WAKE | DEFERRED_REPAINT);
            slot.request_exit();
            *guard += 5;
            drop(guard);

            assert!(!slot.is_borrowed());
            assert_eq!(
                slot.take_deferred(),
                0,
                "guard 析构应消费并清空 deferred 标志"
            );
            assert!(slot.take_exit_requested());
            assert!(!slot.take_exit_requested());

            let guard2 =
                HostSlot::try_borrow_ptr(slot_ptr, HWND::default()).expect("释放后应可再次借用");
            assert_eq!(*guard2, 15);
        }
    }

    #[test]
    fn host_slot_null_ptr_returns_none() {
        // SAFETY: 空指针分支必须在解引用前返回 None。
        unsafe {
            assert!(HostSlot::<u32>::try_borrow_ptr(std::ptr::null(), HWND::default()).is_none());
        }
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
}
