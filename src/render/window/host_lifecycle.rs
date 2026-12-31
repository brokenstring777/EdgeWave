use super::msg_handlers::wnd_proc;
use super::{
    anchor_x, WindowHost, TIMER_SMOKE_EXIT, WM_APP_SHOW_EXISTING, WM_APP_WAKE,
};
use crate::core::config::AppConfig;
use crate::core::layout::{PanelSide, BASE_PANEL_WIDTH_DIP};
use crate::core::logger;
use crate::platform::launcher;
use crate::platform::monitor;
use crate::platform::session_watch::{
    SessionWatchGuard, PBT_APMPOWERSTATUSCHANGE, PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND,
    WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use std::cell::{Cell, UnsafeCell};
use std::mem::size_of;
use std::ops::{Deref, DerefMut};
use std::ptr::null_mut;
use std::sync::OnceLock;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{GetLastError, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{InvalidateRect, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::DragAcceptFiles;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, FindWindowW, GetMessageW,
    GetSystemMetrics, GetWindowLongPtrW, IsWindow, LoadCursorW, LoadImageW, PostMessageW,
    RegisterClassExW, RegisterWindowMessageW, SetTimer, SetWindowLongPtrW, TranslateMessage,
    CS_HREDRAW, CS_VREDRAW,
    GWLP_USERDATA, HICON, IDC_ARROW, IMAGE_ICON, LR_DEFAULTCOLOR, LR_SHARED, MSG, SM_CXICON,
    SM_CXSMICON, SM_CYICON, SM_CYSMICON, SPI_SETDESKWALLPAPER, SPI_SETWORKAREA, WM_DISPLAYCHANGE,
    WM_SETTINGCHANGE, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

pub fn run_app(config: AppConfig, smoke_ms: Option<u32>, show_on_start: bool) -> Result<(), String> {
    // SAFETY: 主 UI 线程创建无焦点置顶 DirectComposition 窗口与系统托盘并运行消息循环。
    unsafe {
        let hinstance =
            GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW 失败: {e}"))?;
        let class_name = w!("EdgeWaveOverlayWindow");
        if smoke_ms.is_none() {
            if let Ok(existing) = FindWindowW(class_name, w!("EdgeWave")) {
                if !existing.0.is_null() {
                    let _ = PostMessageW(existing, WM_APP_SHOW_EXISTING, WPARAM(0), LPARAM(0));
                    logger::info("检测到已有 EdgeWave 实例，已唤醒现有面板并退出重复进程");
                    return Ok(());
                }
            }
        }
        let cursor = LoadCursorW(None, IDC_ARROW).ok().unwrap_or_default();
        let icon_flags = LR_DEFAULTCOLOR | LR_SHARED;
        let icon_lg = LoadImageW(
            hinstance,
            PCWSTR(std::ptr::without_provenance::<u16>(1)),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXICON).max(32),
            GetSystemMetrics(SM_CYICON).max(32),
            icon_flags,
        )
        .ok()
        .map(|h| HICON(h.0))
        .unwrap_or_default();
        let icon_sm = LoadImageW(
            hinstance,
            PCWSTR(std::ptr::without_provenance::<u16>(1)),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON).max(16),
            GetSystemMetrics(SM_CYSMICON).max(16),
            icon_flags,
        )
        .ok()
        .map(|h| HICON(h.0))
        .unwrap_or_default();

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            hIcon: icon_lg,
            hIconSm: icon_sm,
            hCursor: cursor,
            hbrBackground: HBRUSH(null_mut()),
            lpszClassName: class_name,
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            return Err("RegisterClassExW 注册窗口类失败".to_string());
        }

        let monitors = monitor::enumerate_monitors();
        let primary_idx = monitor::primary_index(&monitors);
        let mon = monitors[primary_idx];
        let side = PanelSide::from_config(&config.edge.side);

        let ex_style =
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;

        let width_px = (BASE_PANEL_WIDTH_DIP * (mon.dpi / 96.0)).round().max(1.0) as u32;
        let height_px = mon.height_px() as u32;
        let pos_x = anchor_x(mon, side, width_px as i32);

        let hwnd = CreateWindowExW(
            ex_style,
            class_name,
            w!("EdgeWave"),
            WS_POPUP,
            pos_x,
            mon.top,
            width_px as i32,
            height_px as i32,
            None,
            None,
            hinstance,
            None,
        )
        .map_err(|e| format!("CreateWindowExW 失败: {e}"))?;
        DragAcceptFiles(hwnd, true);
        let session_watch = SessionWatchGuard::register(hwnd);

        let dpi = (GetDpiForWindow(hwnd) as f32).max(mon.dpi).max(96.0);
        // M6：WindowHost::new 不再提前创建 GPU 资源，直接传入合理初始宽高像素推算逻辑 DIP，
        // 避免隐藏冷启动期间以 1x1 产生异常布局；窗口仍保持隐藏直至首次展开。
        let mut host = WindowHost::new(
            hwnd,
            config,
            monitors,
            primary_idx,
            width_px,
            height_px,
            dpi,
            session_watch,
        )?;

        if smoke_ms.is_none() {
            host.arm_update_auto_check_timer();
        }

        if show_on_start {
            host.show_panel_on_monitor(primary_idx, true);
        } else if smoke_ms.is_none() && !host.app.config.onboarding_completed {
            host.show_onboarding_on_start();
        }

        let slot_ptr = Box::into_raw(Box::new(HostSlot::new(host)));
        let host_drop_guard = DeferredHostDrop {
            hwnd,
            ptr: slot_ptr,
        };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, slot_ptr as isize);

        let rx_found = launcher::detect_rust_explorer().is_some();
        logger::info(&format!(
            "V1.0 运行态就绪: {}x{} px @ {:.0} DPI, side={:?}, 桌面实时同步+热键拼音搜索+壁纸欣赏+主题色联动已就绪, rust-explorer联动={}",
            width_px, height_px, dpi, side, rx_found
        ));

        if let Some(ms) = smoke_ms {
            let _ = SetTimer(hwnd, TIMER_SMOKE_EXIT, ms, None);
        }

        let mut msg = MSG::default();
        let mut loop_err: Option<String> = None;
        loop {
            match classify_get_message_result(GetMessageW(&mut msg, None, 0, 0).0) {
                GetMessageOutcome::Quit => break,
                GetMessageOutcome::Error => {
                    let err = GetLastError();
                    let detail = format!("GetMessageW 返回错误 -1 (Win32 error={})", err.0);
                    logger::error(&detail);
                    loop_err = Some(detail);
                    break;
                }
                GetMessageOutcome::Message => {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                    if (*slot_ptr).take_exit_requested() && IsWindow(hwnd).as_bool() {
                        let _ = DestroyWindow(hwnd);
                    }
                }
            }
        }

        // 消息循环完全退出后再统一 drop 宿主，确保任何 wnd_proc 栈帧存续期间都不会释放宿主。
        drop(host_drop_guard);
        if let Some(err) = loop_err {
            return Err(err);
        }
        Ok(())
    }
}

pub(super) const DEFERRED_WAKE: u16 = 1 << 0;
pub(super) const DEFERRED_DISPLAY_CHANGE: u16 = 1 << 1;
pub(super) const DEFERRED_SETTING_CHANGE: u16 = 1 << 2;
pub(super) const DEFERRED_REPAINT: u16 = 1 << 3;
pub(super) const DEFERRED_POWER_STATUS: u16 = 1 << 4;
pub(super) const DEFERRED_WORKAREA_CHANGE: u16 = 1 << 9;
pub(super) const DEFERRED_WALLPAPER_CHANGE: u16 = 1 << 10;
pub(super) const DEFERRED_TASKBAR_CREATED: u16 = 1 << 11;
pub(super) const DEFERRED_POWER_NONE: u8 = 0;
pub(super) const DEFERRED_POWER_SUSPEND: u8 = 1;
pub(super) const DEFERRED_POWER_RESUME: u8 = 2;
pub(super) const DEFERRED_SESSION_NONE: u8 = 0;
pub(super) const DEFERRED_SESSION_LOCK: u8 = 1;
pub(super) const DEFERRED_SESSION_UNLOCK: u8 = 2;

/// 缓存 `RegisterWindowMessageW("TaskbarCreated")` 的进程唯一消息号；0 表示注册失败。
pub(super) fn taskbar_created_msg() -> u32 {
    static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();
    *TASKBAR_CREATED.get_or_init(|| {
        // SAFETY: 仅注册系统广播消息名，不触碰窗口或全局状态。
        unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GetMessageOutcome {
    Quit,
    Error,
    Message,
}

pub(super) fn classify_get_message_result(ret: i32) -> GetMessageOutcome {
    match ret {
        0 => GetMessageOutcome::Quit,
        -1 => GetMessageOutcome::Error,
        _ => GetMessageOutcome::Message,
    }
}

/// `GWLP_USERDATA` 指向的单线程宿主槽位。
/// 借用/延后/退出标志放在 `UnsafeCell<T>` 之外，重入时经裸指针读取这些 `Cell` 与外层 `&mut T` 区域完全不相交。
pub(super) struct HostSlot<T> {
    borrowed: Cell<bool>,
    deferred: Cell<u16>,
    deferred_power: Cell<u8>,
    deferred_session: Cell<u8>,
    exit_requested: Cell<bool>,
    host: UnsafeCell<T>,
}

impl<T> HostSlot<T> {
    pub(super) fn new(host: T) -> Self {
        Self {
            borrowed: Cell::new(false),
            deferred: Cell::new(0),
            deferred_power: Cell::new(DEFERRED_POWER_NONE),
            deferred_session: Cell::new(DEFERRED_SESSION_NONE),
            exit_requested: Cell::new(false),
            host: UnsafeCell::new(host),
        }
    }

    pub(super) fn is_borrowed(&self) -> bool {
        self.borrowed.get()
    }

    pub(super) fn mark_deferred(&self, flag: u16) {
        self.deferred.set(self.deferred.get() | flag);
    }

    pub(super) fn take_deferred(&self) -> u16 {
        self.deferred.replace(0)
    }

    pub(super) fn mark_deferred_power(&self, state: u8) {
        self.deferred_power.set(state);
    }

    pub(super) fn take_deferred_power(&self) -> u8 {
        self.deferred_power.replace(DEFERRED_POWER_NONE)
    }

    pub(super) fn mark_deferred_session(&self, state: u8) {
        self.deferred_session.set(state);
    }

    pub(super) fn take_deferred_session(&self) -> u8 {
        self.deferred_session.replace(DEFERRED_SESSION_NONE)
    }

    pub(super) fn request_exit(&self) {
        self.exit_requested.set(true);
    }

    pub(super) fn take_exit_requested(&self) -> bool {
        self.exit_requested.replace(false)
    }

    /// 必须在造出 `&mut T` 之前通过裸指针检查 `borrowed`，已借用时返回 `None` 杜绝第二个 `&mut`。
    ///
    /// # Safety
    /// `slot` 若非空，必须指向当前 UI 线程上存活的 `HostSlot<T>`（由 `run_app` 持有直至消息循环退出）。
    pub(super) unsafe fn try_borrow_ptr(slot: *const Self, hwnd: HWND) -> Option<HostBorrowGuard<T>> {
        if slot.is_null() || (*slot).is_borrowed() {
            return None;
        }
        (*slot).borrowed.set(true);
        Some(HostBorrowGuard { slot, hwnd })
    }
}

pub(super) struct HostBorrowGuard<T> {
    slot: *const HostSlot<T>,
    hwnd: HWND,
}

impl<T> Deref for HostBorrowGuard<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        // SAFETY: 本守卫独占 `borrowed == true` 期间对 `host` 的访问，且 `slot` 存活至消息循环结束。
        unsafe { &*(*self.slot).host.get() }
    }
}

impl<T> DerefMut for HostBorrowGuard<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        // SAFETY: 本守卫独占 `borrowed == true` 期间对 `host` 的可变访问，重入路径已阻断第二个 `&mut`。
        unsafe { &mut *(*self.slot).host.get() }
    }
}

impl<T> Drop for HostBorrowGuard<T> {
    fn drop(&mut self) {
        // SAFETY: 先归还借用标志，再异步重投递期间延后的唤醒/变更消息，避免事件丢失与忙等。
        unsafe {
            (*self.slot).borrowed.set(false);
            let pending = (*self.slot).take_deferred();
            let pending_power = (*self.slot).take_deferred_power();
            let pending_session = (*self.slot).take_deferred_session();
            if (pending != 0
                || pending_power != DEFERRED_POWER_NONE
                || pending_session != DEFERRED_SESSION_NONE)
                && !self.hwnd.0.is_null()
                && IsWindow(self.hwnd).as_bool()
            {
                flush_deferred_messages(self.hwnd, pending, pending_power, pending_session);
            }
        }
    }
}

struct DeferredHostDrop {
    hwnd: HWND,
    ptr: *mut HostSlot<WindowHost>,
}

impl Drop for DeferredHostDrop {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            // SAFETY: 仅在 run_app 消息循环完全退出后析构；若因 GetMessageW 返回 -1 提前退出，
            // 先摘除 GWLP_USERDATA 并销毁窗口，再释放唯一持有的 Box<HostSlot<WindowHost>>。
            unsafe {
                if IsWindow(self.hwnd).as_bool() {
                    let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                    let _ = DestroyWindow(self.hwnd);
                }
                drop(Box::from_raw(self.ptr));
            }
            self.ptr = null_mut();
        }
    }
}

unsafe fn flush_deferred_messages(
    hwnd: HWND,
    pending: u16,
    pending_power: u8,
    pending_session: u8,
) {
    if (pending & DEFERRED_WAKE) != 0 {
        let _ = PostMessageW(hwnd, WM_APP_WAKE, WPARAM(0), LPARAM(0));
    }
    if (pending & DEFERRED_TASKBAR_CREATED) != 0 {
        let tc = taskbar_created_msg();
        if tc != 0 {
            let _ = PostMessageW(hwnd, tc, WPARAM(0), LPARAM(0));
        }
    }
    if (pending & DEFERRED_DISPLAY_CHANGE) != 0 {
        let _ = PostMessageW(hwnd, WM_DISPLAYCHANGE, WPARAM(0), LPARAM(0));
    }
    if (pending & DEFERRED_WORKAREA_CHANGE) != 0 {
        let _ = PostMessageW(
            hwnd,
            WM_SETTINGCHANGE,
            WPARAM(SPI_SETWORKAREA.0 as usize),
            LPARAM(0),
        );
    }
    if (pending & DEFERRED_WALLPAPER_CHANGE) != 0 {
        let _ = PostMessageW(
            hwnd,
            WM_SETTINGCHANGE,
            WPARAM(SPI_SETDESKWALLPAPER.0 as usize),
            LPARAM(0),
        );
    }
    if (pending & DEFERRED_SETTING_CHANGE) != 0 {
        let _ = PostMessageW(hwnd, WM_SETTINGCHANGE, WPARAM(0), LPARAM(0));
    }
    if (pending & DEFERRED_POWER_STATUS) != 0 {
        let _ = PostMessageW(hwnd, WM_POWERBROADCAST, WPARAM(PBT_APMPOWERSTATUSCHANGE), LPARAM(0));
    }
    match pending_power {
        DEFERRED_POWER_SUSPEND => {
            let _ = PostMessageW(hwnd, WM_POWERBROADCAST, WPARAM(PBT_APMSUSPEND), LPARAM(0));
        }
        DEFERRED_POWER_RESUME => {
            let _ = PostMessageW(hwnd, WM_POWERBROADCAST, WPARAM(PBT_APMRESUMEAUTOMATIC), LPARAM(0));
        }
        _ => {}
    }
    match pending_session {
        DEFERRED_SESSION_LOCK => {
            let _ = PostMessageW(hwnd, WM_WTSSESSION_CHANGE, WPARAM(WTS_SESSION_LOCK), LPARAM(0));
        }
        DEFERRED_SESSION_UNLOCK => {
            let _ = PostMessageW(hwnd, WM_WTSSESSION_CHANGE, WPARAM(WTS_SESSION_UNLOCK), LPARAM(0));
        }
        _ => {}
    }
    if (pending & DEFERRED_REPAINT) != 0 {
        let _ = InvalidateRect(hwnd, None, false);
    }
}

pub(super) unsafe fn host_slot_ptr(hwnd: HWND) -> *const HostSlot<WindowHost> {
    GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const HostSlot<WindowHost>
}

pub(super) unsafe fn try_borrow_host(hwnd: HWND) -> Option<HostBorrowGuard<WindowHost>> {
    HostSlot::try_borrow_ptr(host_slot_ptr(hwnd), hwnd)
}
