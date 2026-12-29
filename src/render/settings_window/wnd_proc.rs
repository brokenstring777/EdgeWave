//! 设置窗口独立消息过程（与主面板 `WindowHost` 槽位完全隔离，严禁 `PostQuitMessage`）。

use super::metrics::{
    min_track_size_px, px_to_dip, resolve_window_dpi, scrollbar_drag_to_scroll_y,
    wheel_delta_to_scroll_dip,
};
use super::{non_client_extra_px, SettingsSlot};
use crate::core::settings_ui::{handle_key, SettingsAction, SettingsKey};
use std::mem::size_of;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_DOWN,
    VK_ESCAPE, VK_RETURN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, GetClientRect, SetWindowLongPtrW, SetWindowPos, GWLP_USERDATA,
    MINMAXINFO, SWP_NOACTIVATE, SWP_NOZORDER, WM_CAPTURECHANGED, WM_CLOSE, WM_DPICHANGED,
    WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT, WM_SIZE,
};

const SIZE_MINIMIZED: usize = 1;
const WM_MOUSELEAVE: u32 = 0x02A3;

#[inline]
fn lparam_point_px(lparam: LPARAM) -> (i32, i32) {
    let x = (lparam.0 & 0xFFFF) as u16 as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
    (x, y)
}

unsafe fn request_repaint(hwnd: HWND) {
    let _ = InvalidateRect(hwnd, None, false);
}

pub(super) unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_NCDESTROY => {
            // 仅摘除指针，内存由 SettingsWindow::drop 统一释放，绝不在 wnd_proc 栈帧内 drop Box。
            let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            return LRESULT(0);
        }
        WM_GETMINMAXINFO => {
            let dpi = (GetDpiForWindow(hwnd) as f32).max(96.0);
            let (ew, eh) = non_client_extra_px(dpi);
            let (min_w, min_h) = min_track_size_px(dpi, ew, eh);
            let info = &mut *(lparam.0 as *mut MINMAXINFO);
            info.ptMinTrackSize.x = min_w;
            info.ptMinTrackSize.y = min_h;
            return LRESULT(0);
        }
        _ => {}
    }

    if !matches!(
        msg,
        WM_PAINT
            | WM_SIZE
            | WM_DPICHANGED
            | WM_MOUSEMOVE
            | WM_MOUSELEAVE
            | WM_LBUTTONDOWN
            | WM_CAPTURECHANGED
            | WM_LBUTTONUP
            | WM_MOUSEWHEEL
            | WM_KEYDOWN
            | WM_KILLFOCUS
            | WM_CLOSE
    ) {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let Some(mut inner) = SettingsSlot::try_borrow(hwnd) else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };

    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.0.is_null() {
                inner.paint(hwnd, hdc);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SIZE => {
            if wparam.0 != SIZE_MINIMIZED {
                let cw = (lparam.0 & 0xFFFF) as u32;
                let ch = ((lparam.0 >> 16) & 0xFFFF) as u32;
                if cw > 0 && ch > 0 {
                    let dpi = resolve_window_dpi(GetDpiForWindow(hwnd), inner.dpi);
                    inner.dpi = dpi;
                    inner.width_dip = px_to_dip(cw as i32, dpi);
                    inner.height_dip = px_to_dip(ch as i32, dpi);
                    inner.surface.resize(cw, ch, dpi);
                    inner.rebuild_frame();
                    request_repaint(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = ((wparam.0 & 0xFFFF) as f32).max(96.0);
            let suggested = &*(lparam.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                suggested.left,
                suggested.top,
                (suggested.right - suggested.left).max(1),
                (suggested.bottom - suggested.top).max(1),
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let mut client = RECT::default();
            let _ = GetClientRect(hwnd, &mut client);
            let cw = (client.right - client.left).max(1) as u32;
            let ch = (client.bottom - client.top).max(1) as u32;
            inner.dpi = new_dpi;
            inner.width_dip = px_to_dip(cw as i32, new_dpi);
            inner.height_dip = px_to_dip(ch as i32, new_dpi);
            inner.surface.resize(cw, ch, new_dpi);
            inner.rebuild_frame();
            request_repaint(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if !inner.tracking_mouse {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut tme).is_ok() {
                    inner.tracking_mouse = true;
                }
            }
            let (px, py) = lparam_point_px(lparam);
            let x_dip = px_to_dip(px, inner.dpi);
            let y_dip = px_to_dip(py, inner.dpi);
            if let Some(grab) = inner.dragging_scrollbar {
                if let Some(frame) = inner.last_frame.clone() {
                    if let (Some(track), Some(thumb)) =
                        (frame.scrollbar_track_rect, frame.scrollbar_thumb_rect)
                    {
                        let target_y = scrollbar_drag_to_scroll_y(
                            y_dip,
                            grab,
                            track,
                            thumb.h,
                            frame.max_scroll,
                        );
                        let _ = inner.session.dispatch(SettingsAction::SetScrollY {
                            scroll_y: target_y,
                            max_scroll: frame.max_scroll,
                        });
                        inner.rebuild_frame();
                        request_repaint(hwnd);
                    }
                }
            } else {
                let hit_id = inner
                    .last_frame
                    .as_ref()
                    .and_then(|f| f.hit_test(x_dip, y_dip))
                    .map(|h| h.id);
                if inner.session.hovered_id != hit_id {
                    let _ = inner.session.dispatch(SettingsAction::SetHover(hit_id));
                    request_repaint(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            inner.tracking_mouse = false;
            inner.pressed_id = None;
            if inner.session.hovered_id.is_some() {
                let _ = inner.session.dispatch(SettingsAction::SetHover(None));
                request_repaint(hwnd);
            }
            LRESULT(0)
        }
        WM_KILLFOCUS => {
            inner.dragging_scrollbar = None;
            inner.pressed_id = None;
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (px, py) = lparam_point_px(lparam);
            let x_dip = px_to_dip(px, inner.dpi);
            let y_dip = px_to_dip(py, inner.dpi);
            if let Some(frame) = inner.last_frame.clone() {
                if let (Some(track), Some(thumb)) =
                    (frame.scrollbar_track_rect, frame.scrollbar_thumb_rect)
                {
                    if thumb.contains(x_dip, y_dip) {
                        inner.dragging_scrollbar = Some(y_dip - thumb.y);
                        let _ = SetCapture(hwnd);
                        return LRESULT(0);
                    }
                    if track.contains(x_dip, y_dip) {
                        let target_y = scrollbar_drag_to_scroll_y(
                            y_dip,
                            thumb.h * 0.5,
                            track,
                            thumb.h,
                            frame.max_scroll,
                        );
                        let _ = inner.session.dispatch(SettingsAction::SetScrollY {
                            scroll_y: target_y,
                            max_scroll: frame.max_scroll,
                        });
                        inner.rebuild_frame();
                        request_repaint(hwnd);
                        return LRESULT(0);
                    }
                }
                inner.pressed_id = frame.hit_test(x_dip, y_dip).map(|h| h.id);
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            inner.dragging_scrollbar = None;
            inner.pressed_id = None;
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if inner.dragging_scrollbar.take().is_some() {
                let _ = ReleaseCapture();
                return LRESULT(0);
            }
            let pressed = inner.pressed_id.take();
            let (px, py) = lparam_point_px(lparam);
            let x_dip = px_to_dip(px, inner.dpi);
            let y_dip = px_to_dip(py, inner.dpi);
            let hit_id = inner
                .last_frame
                .as_ref()
                .and_then(|f| f.hit_test(x_dip, y_dip))
                .map(|h| h.id);
            if let Some(id) = hit_id {
                if pressed.as_ref() == Some(&id) {
                    let _ = inner
                        .session
                        .dispatch(SettingsAction::SetFocus(Some(id.clone())));
                    let effects = inner.session.dispatch(SettingsAction::ClickControl(id));
                    inner.rebuild_frame();
                    let _ = inner.post_effects(effects);
                    request_repaint(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16;
            let dy = wheel_delta_to_scroll_dip(delta);
            if let Some(max_scroll) = inner.last_frame.as_ref().map(|f| f.max_scroll) {
                let _ = inner.session.dispatch(SettingsAction::ScrollBy {
                    delta_y: dy,
                    max_scroll,
                });
                inner.rebuild_frame();
                request_repaint(hwnd);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let key = match wparam.0 as u16 {
                k if k == VK_TAB.0 => {
                    if GetKeyState(i32::from(VK_SHIFT.0)) < 0 {
                        Some(SettingsKey::ShiftTab)
                    } else {
                        Some(SettingsKey::Tab)
                    }
                }
                k if k == VK_UP.0 => Some(SettingsKey::Up),
                k if k == VK_DOWN.0 => Some(SettingsKey::Down),
                k if k == VK_SPACE.0 => Some(SettingsKey::Space),
                k if k == VK_RETURN.0 => Some(SettingsKey::Enter),
                k if k == VK_ESCAPE.0 => Some(SettingsKey::Escape),
                _ => None,
            };
            if let Some(k) = key {
                let frame = inner.rebuild_frame().clone();
                let effects = handle_key(&mut inner.session, &frame, k);
                inner.rebuild_frame();
                let _ = inner.post_effects(effects);
                request_repaint(hwnd);
                return LRESULT(0);
            }
            drop(inner);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            // 严禁调用 PostQuitMessage：先产出 RequestClose 副作用异步交由主窗口安全销毁并还原预览。
            let effects = inner.session.dispatch(SettingsAction::RequestClose);
            let sent = inner.post_effects(effects);
            drop(inner);
            if !sent {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        _ => {
            drop(inner);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}
