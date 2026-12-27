//! 按需创建的独立纯色 Direct2D 设置窗口（`WS_OVERLAPPEDWINDOW`）。
//!
//! - 独立 `GWLP_USERDATA` 槽位（`SettingsSlot`），不与主面板 `WindowHost` 共享借用；
//! - 所有副作用经 `Sender<AppEvent>` + `PostMessageW(WM_APP_WAKE)` 异步回传主窗口，零重入可变借用；
//! - 关闭窗口仅销毁本窗并释放全部 D2D / DirectWrite COM 对象，绝不发送 `PostQuitMessage`。

mod metrics;
mod painter;
mod surface;
mod text;
mod wnd_proc;

#[cfg(test)]
mod tests;

use self::metrics::{centered_window_rect_on_work_area, px_to_dip, resolve_window_dpi};
use self::painter::paint_settings_frame;
use self::surface::{apply_dwm_dark_mode, SettingsSurface};
use self::text::SettingsTextCache;
use self::wnd_proc::settings_wnd_proc;
use crate::core::config::AppConfig;
use crate::core::i18n::UiLang;
use crate::core::logger;
use crate::core::model::AppEvent;
use crate::core::settings_ui::{
    build_layout, settings_texts, SettingsAction, SettingsEffect, SettingsExternalState, SettingsHitId,
    SettingsLayoutFrame, SettingsSession, SettingsTheme, DEFAULT_WINDOW_H_DIP,
    DEFAULT_WINDOW_W_DIP,
};
use crate::core::settings_ui::state::SettingsPage;
use crate::platform::monitor::MonitorInfo;
use std::cell::{Cell, UnsafeCell};
use std::mem::size_of;
use std::ptr::null_mut;
use std::sync::mpsc::Sender;
use std::sync::OnceLock;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{GetLastError, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{InvalidateRect, HBRUSH, HDC};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetClientRect, GetSystemMetrics, GetWindowLongPtrW, IsWindow,
    LoadCursorW, LoadImageW, PostMessageW, RegisterClassExW, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowTextW, ShowWindow, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, HICON,
    IDC_ARROW, IMAGE_ICON, LR_DEFAULTCOLOR, LR_SHARED, SM_CXICON, SM_CXSMICON, SM_CYICON,
    SM_CYSMICON, SW_RESTORE, SW_SHOW, WINDOW_EX_STYLE, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
};

const SETTINGS_WINDOW_CLASS: PCWSTR = w!("EdgeWaveSettingsWindow");
const ERROR_CLASS_ALREADY_EXISTS: u32 = 1410;

static CLASS_REGISTERED: OnceLock<Result<(), String>> = OnceLock::new();

fn ensure_window_class() -> Result<(), String> {
    CLASS_REGISTERED
        .get_or_init(|| unsafe {
            let hinstance =
                GetModuleHandleW(None).map_err(|e| format!("设置窗 GetModuleHandleW 失败: {e}"))?;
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
                lpfnWndProc: Some(settings_wnd_proc),
                hInstance: hinstance.into(),
                hIcon: icon_lg,
                hIconSm: icon_sm,
                hCursor: cursor,
                hbrBackground: HBRUSH(null_mut()),
                lpszClassName: SETTINGS_WINDOW_CLASS,
                ..Default::default()
            };
            if RegisterClassExW(&wc) == 0 {
                let err = GetLastError().0;
                if err != ERROR_CLASS_ALREADY_EXISTS {
                    return Err(format!("RegisterClassExW 注册设置窗口类失败 (err={err})"));
                }
            }
            Ok(())
        })
        .clone()
}

fn non_client_extra_px(dpi: f32) -> (i32, i32) {
    let mut rc = RECT::default();
    // SAFETY: AdjustWindowRectExForDpi 计算 WS_OVERLAPPEDWINDOW 在目标 DPI 下的非客户区边框差值。
    let ok = unsafe {
        AdjustWindowRectExForDpi(
            &mut rc,
            WS_OVERLAPPEDWINDOW,
            false,
            WINDOW_EX_STYLE(0),
            dpi.max(96.0).round() as u32,
        )
        .is_ok()
    };
    if ok {
        ((rc.right - rc.left).max(0), (rc.bottom - rc.top).max(0))
    } else {
        (16, 39)
    }
}

struct SettingsWindowInner {
    main_hwnd: HWND,
    wake_msg: u32,
    event_tx: Sender<AppEvent>,
    session: SettingsSession,
    theme: SettingsTheme,
    surface: SettingsSurface,
    text: SettingsTextCache,
    width_dip: f32,
    height_dip: f32,
    dpi: f32,
    tracking_mouse: bool,
    dragging_scrollbar: Option<f32>,
    pressed_id: Option<SettingsHitId>,
    last_frame: Option<SettingsLayoutFrame>,
}

impl SettingsWindowInner {
    fn rebuild_frame(&mut self) -> &SettingsLayoutFrame {
        let lang = self.session.ui_lang();
        let frame = build_layout(
            self.width_dip,
            self.height_dip,
            self.session.active_page,
            self.session.scroll_y,
            &self.session,
            lang,
        );
        self.session.scroll_y = frame.scroll_y;
        self.last_frame.insert(frame)
    }

    fn post_effects(&self, effects: Vec<SettingsEffect>) -> bool {
        if effects.is_empty() {
            return true;
        }
        if self.event_tx.send(AppEvent::SettingsEffects(effects)).is_err() {
            return false;
        }
        // SAFETY: 异步唤醒主窗口消息循环处理副作用，严禁同步交叉借用 WindowHost。
        unsafe {
            let _ = PostMessageW(self.main_hwnd, self.wake_msg, WPARAM(0), LPARAM(0));
        }
        true
    }

    fn paint(&mut self, hwnd: HWND, hdc: HDC) {
        self.rebuild_frame();
        let Some(frame) = self.last_frame.clone() else {
            return;
        };
        let draw_res = self.surface.draw(hdc, |target, brush| {
            paint_settings_frame(target, brush, &self.text, &frame, &self.theme, &self.session);
        });
        if matches!(draw_res, Ok(false)) {
            // SAFETY: 捕获 D2DERR_RECREATE_TARGET 后请求下一次 WM_PAINT 重建渲染目标。
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
    }
}

struct SettingsSlot {
    borrowed: Cell<bool>,
    inner: UnsafeCell<SettingsWindowInner>,
}

impl SettingsSlot {
    fn new(inner: SettingsWindowInner) -> Self {
        Self {
            borrowed: Cell::new(false),
            inner: UnsafeCell::new(inner),
        }
    }

    unsafe fn try_borrow(hwnd: HWND) -> Option<SettingsBorrowGuard> {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const SettingsSlot;
        if ptr.is_null() || (*ptr).borrowed.get() {
            return None;
        }
        (*ptr).borrowed.set(true);
        Some(SettingsBorrowGuard { slot: ptr })
    }
}

struct SettingsBorrowGuard {
    slot: *const SettingsSlot,
}

impl std::ops::Deref for SettingsBorrowGuard {
    type Target = SettingsWindowInner;
    fn deref(&self) -> &Self::Target {
        // SAFETY: 借用标志保证同一 UI 线程上无并发可变引用。
        unsafe { &*(*self.slot).inner.get() }
    }
}

impl std::ops::DerefMut for SettingsBorrowGuard {
    fn deref_mut(&mut self) -> &mut Self::Target {
        // SAFETY: 借用标志保证同一 UI 线程上独占可变访问。
        unsafe { &mut *(*self.slot).inner.get() }
    }
}

impl Drop for SettingsBorrowGuard {
    fn drop(&mut self) {
        // SAFETY: 守卫退出时归还借用标志；slot 生命周期由 SettingsWindow 持有。
        unsafe {
            (*self.slot).borrowed.set(false);
        }
    }
}

/// 按需创建的独立纯色 Direct2D 设置窗口句柄封装。
pub struct SettingsWindow {
    hwnd: HWND,
    slot_ptr: *mut SettingsSlot,
}

impl SettingsWindow {
    /// 按需创建并居中显示设置窗口（零常驻资源，关闭即销毁）。
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        main_hwnd: HWND,
        wake_msg: u32,
        event_tx: Sender<AppEvent>,
        baseline: AppConfig,
        external: SettingsExternalState,
        is_light: bool,
        accent_rgb: Option<[u8; 3]>,
        mon: MonitorInfo,
    ) -> Result<Self, String> {
        ensure_window_class()?;
        let ui_lang = baseline.resolved_language_pref().resolve(external.system_lang);
        let title = HSTRING::from(settings_texts(ui_lang).window_title);
        let (extra_w, extra_h) = non_client_extra_px(mon.dpi);
        let (x, y, w, h) = centered_window_rect_on_work_area(
            DEFAULT_WINDOW_W_DIP,
            DEFAULT_WINDOW_H_DIP,
            extra_w,
            extra_h,
            mon,
        );

        // SAFETY: 标准可缩放桌面窗口，不加 WS_EX_TOPMOST 或 WS_EX_NOACTIVATE。
        let hwnd = unsafe {
            let hinstance =
                GetModuleHandleW(None).map_err(|e| format!("设置窗 GetModuleHandleW 失败: {e}"))?;
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                SETTINGS_WINDOW_CLASS,
                &title,
                WS_OVERLAPPEDWINDOW,
                x,
                y,
                w,
                h,
                None,
                None,
                hinstance,
                None,
            )
            .map_err(|e| format!("设置窗 CreateWindowExW 失败: {e}"))?
        };

        let init = (|| -> Result<Self, String> {
            let dpi = unsafe { resolve_window_dpi(GetDpiForWindow(hwnd), mon.dpi) };
            let mut client = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut client);
            }
            let cw_px = (client.right - client.left).max(1) as u32;
            let ch_px = (client.bottom - client.top).max(1) as u32;
            let surface = SettingsSurface::new(hwnd, cw_px, ch_px, dpi)?;
            let text = SettingsTextCache::new(ui_lang)?;
            let session = SettingsSession::new(baseline, external);
            let theme = SettingsTheme::for_mode_with_accent(is_light, accent_rgb);
            apply_dwm_dark_mode(hwnd, is_light);

            let mut inner = SettingsWindowInner {
                main_hwnd,
                wake_msg,
                event_tx,
                session,
                theme,
                surface,
                text,
                width_dip: px_to_dip(cw_px as i32, dpi),
                height_dip: px_to_dip(ch_px as i32, dpi),
                dpi,
                tracking_mouse: false,
                dragging_scrollbar: None,
                pressed_id: None,
                last_frame: None,
            };
            inner.rebuild_frame();
            let slot_ptr = Box::into_raw(Box::new(SettingsSlot::new(inner)));
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, slot_ptr as isize);
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
                let _ = InvalidateRect(hwnd, None, false);
            }
            logger::info(&format!(
                "设置面板已打开: {}x{} px @ {:.0} DPI, theme={}, accent={}",
                cw_px,
                ch_px,
                dpi,
                if is_light { "light" } else { "dark" },
                if accent_rgb.is_some() { "wallpaper" } else { "default" }
            ));
            Ok(Self { hwnd, slot_ptr })
        })();

        if init.is_err() {
            // SAFETY: 初始化失败时立即销毁刚创建的窗口，杜绝 HWND 泄漏。
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
        init
    }

    /// 若窗口已打开则恢复并置前。
    pub fn focus(&self) {
        if self.is_open() {
            // SAFETY: 仅恢复已存在且由本对象持有的设置窗口。
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(self.hwnd);
            }
        }
    }

    /// 切换设置页并重建布局（复用纯逻辑 `SelectPage`，零外部副作用）。
    pub fn select_page(&mut self, page: SettingsPage) {
        // SAFETY: 仅在借用空闲时更新会话页码、重建布局缓存并重绘窗口。
        unsafe {
            if let Some(mut inner) = SettingsSlot::try_borrow(self.hwnd) {
                let _ = inner.session.dispatch(SettingsAction::SelectPage(page));
                inner.rebuild_frame();
                let _ = InvalidateRect(self.hwnd, None, false);
            }
        }
    }

    pub fn apply_theme(&mut self, is_light: bool, accent_rgb: Option<[u8; 3]>) {
        // SAFETY: 仅在借用空闲且色板确有变化时更新主题与标题栏深浅色并请求重绘。
        unsafe {
            if let Some(mut inner) = SettingsSlot::try_borrow(self.hwnd) {
                let next_theme = SettingsTheme::for_mode_with_accent(is_light, accent_rgb);
                if inner.theme == next_theme {
                    return;
                }
                let mode_changed = inner.theme.is_light != next_theme.is_light;
                inner.theme = next_theme;
                if mode_changed {
                    apply_dwm_dark_mode(self.hwnd, is_light);
                }
                let _ = InvalidateRect(self.hwnd, None, false);
            }
        }
    }

    pub fn update_external(&mut self, external: SettingsExternalState) {
        // SAFETY: 仅在借用空闲时更新外部只读状态并重建布局缓存（保留未保存草稿）。
        unsafe {
            if let Some(mut inner) = SettingsSlot::try_borrow(self.hwnd) {
                inner.session.update_external(external);
                inner.rebuild_frame();
                let _ = InvalidateRect(self.hwnd, None, false);
            }
        }
    }

    pub fn sync_from_external_config(
        &mut self,
        live_cfg: AppConfig,
        external: SettingsExternalState,
        is_light: bool,
        accent_rgb: Option<[u8; 3]>,
    ) {
        // SAFETY: 外部流程修改磁盘配置后，同步基线/草稿、主题、语言文字缓存与窗口标题。
        unsafe {
            if let Some(mut inner) = SettingsSlot::try_borrow(self.hwnd) {
                let prev_lang = inner.session.ui_lang();
                inner.session.sync_from_external_config(live_cfg, external);
                let next_lang = inner.session.ui_lang();
                let next_theme = SettingsTheme::for_mode_with_accent(is_light, accent_rgb);
                if inner.theme != next_theme {
                    let mode_changed = inner.theme.is_light != next_theme.is_light;
                    inner.theme = next_theme;
                    if mode_changed {
                        apply_dwm_dark_mode(self.hwnd, is_light);
                    }
                }
                if next_lang != prev_lang {
                    if let Ok(text) = SettingsTextCache::new(next_lang) {
                        inner.text = text;
                    }
                    let title = HSTRING::from(settings_texts(next_lang).window_title);
                    let _ = SetWindowTextW(self.hwnd, &title);
                }
                inner.rebuild_frame();
                let _ = InvalidateRect(self.hwnd, None, false);
            }
        }
    }

    pub fn mark_committed(&mut self) {
        // SAFETY: 落盘成功后将当前草稿晋升为基线并重建布局缓存。
        unsafe {
            if let Some(mut inner) = SettingsSlot::try_borrow(self.hwnd) {
                inner.session.mark_committed();
                inner.rebuild_frame();
                let _ = InvalidateRect(self.hwnd, None, false);
            }
        }
    }

    pub fn is_open(&self) -> bool {
        // SAFETY: 只读查询窗口句柄有效性。
        unsafe { !self.hwnd.0.is_null() && IsWindow(self.hwnd).as_bool() }
    }

    pub fn refresh_lang(&mut self, lang: UiLang) {
        // SAFETY: 语言切换后重建 DirectWrite 格式缓存并同步更新窗口标题。
        unsafe {
            if let Some(mut inner) = SettingsSlot::try_borrow(self.hwnd) {
                if let Ok(text) = SettingsTextCache::new(lang) {
                    inner.text = text;
                }
                let title = HSTRING::from(settings_texts(lang).window_title);
                let _ = SetWindowTextW(self.hwnd, &title);
                inner.rebuild_frame();
                let _ = InvalidateRect(self.hwnd, None, false);
            }
        }
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        // SAFETY: 先摘除 GWLP_USERDATA 防止 DestroyWindow 期间再进入业务分支，销毁完成后释放唯一持有的 Box。
        unsafe {
            if !self.hwnd.0.is_null() && IsWindow(self.hwnd).as_bool() {
                let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
            }
            if !self.slot_ptr.is_null() {
                drop(Box::from_raw(self.slot_ptr));
                self.slot_ptr = null_mut();
            }
        }
    }
}
