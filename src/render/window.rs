mod ambient_theme;
mod event_pump;
mod frame_render;
mod host_actions;
mod host_lifecycle;
mod msg_handlers;
mod panel_lifecycle;
mod scrim_layer;
mod tray_hotkey;

pub use self::host_lifecycle::run_app;

#[cfg(test)]
use self::host_lifecycle::{
    classify_get_message_result, GetMessageOutcome, HostSlot, DEFERRED_REPAINT, DEFERRED_WAKE,
};

use self::scrim_layer::ScrimOverlay;
use crate::app::AppState;
use crate::core::layout::PanelSide;
use crate::core::model::AppEvent;
use crate::platform::desktop_watcher::DesktopWatcherHandle;
use crate::platform::edge_watcher::EdgeWatcherHandle;
use crate::platform::monitor::MonitorInfo;
use crate::platform::tray::TrayIcon;
use crate::platform::worker::StaWorker;
use crate::render::bitmap_cache::BitmapCache;
use crate::render::dcomp_device::DCompDevice;
use crate::render::glass_renderer::QyinGlassRenderer;
use crate::render::palette::Palette;
use crate::render::text_cache::TextCache;
use std::sync::mpsc::Receiver;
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
const PALETTE_TRANSITION_SEC: f32 = 0.18;
const HOTKEY_ID_SEARCH: i32 = 1;
const WM_APP_WAKE: u32 = WM_APP + 1;
const WM_APP_TRAY: u32 = WM_APP + 2;
const WM_APP_SHOW_EXISTING: u32 = WM_APP + 3;
const WM_MOUSELEAVE: u32 = 0x02A3;

struct WindowHost {
    hwnd: HWND,
    app: AppState,
    device: DCompDevice,
    glass: Option<QyinGlassRenderer>,
    scrim: Option<ScrimOverlay>,
    last_region_rects: Vec<(i32, i32, i32, i32)>,
    text: TextCache,
    bitmaps: BitmapCache,
    palette: Palette,
    palette_from: Palette,
    palette_target: Palette,
    palette_blend_t: f32,
    auto_is_light: Option<bool>,
    wallpaper_accent: Option<[u8; 3]>,
    wallpaper_is_dynamic: bool,
    desktop_exposed: bool,
    ambient_clock_running: bool,
    wallpaper_poll_running: bool,
    live_backdrop_running: bool,
    tray: TrayIcon,
    monitors: Vec<MonitorInfo>,
    active_monitor: usize,
    anim_running: bool,
    dirty: bool,
    tracking_mouse: bool,
    activatable_mode: bool,
    hotkey_conflict: bool,
    exit_requested: bool,
    prev_foreground_hwnd: HWND,
    pending_high_surrogate: Option<u16>,
    start_instant: Instant,
    last_tick: Instant,
    event_rx: Receiver<AppEvent>,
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

fn format_local_clock_date() -> (String, String) {
    // SAFETY: GetLocalTime 是只读系统本地时间查询，零外部依赖。
    let st = unsafe { GetLocalTime() };
    let weekday = match st.wDayOfWeek {
        0 => "星期日",
        1 => "星期一",
        2 => "星期二",
        3 => "星期三",
        4 => "星期四",
        5 => "星期五",
        _ => "星期六",
    };
    let time_str = format!("{:02}:{:02}", st.wHour, st.wMinute);
    let date_str = format!("{}月{}日  {}", st.wMonth, st.wDay, weekday);
    (time_str, date_str)
}

fn anchor_x(mon: MonitorInfo, side: PanelSide, width_px: i32) -> i32 {
    match side {
        PanelSide::Left => mon.left,
        PanelSide::Right => (mon.right - width_px).max(mon.left),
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
}
