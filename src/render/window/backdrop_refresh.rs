use super::scrim_layer::ScrimOverlay;
use super::{
    WindowHost, TIMER_LIVE_BACKDROP, TIMER_WALLPAPER_BACKDROP, WALLPAPER_CHANGE_DEBOUNCE_MS,
};
use crate::core::logger;
use crate::platform::fullscreen;
use crate::render::glass_renderer::QyinGlassRenderer;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    IsWindowVisible, KillTimer, SetForegroundWindow, SetTimer, SetWindowDisplayAffinity,
    SetWindowPos, ShowWindow, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
};

struct ExcludeCaptureGuard {
    hwnds: [Option<HWND>; 2],
}

impl ExcludeCaptureGuard {
    fn acquire(main_hwnd: HWND, scrim_hwnd: Option<HWND>) -> Option<Self> {
        // SAFETY: 临时为本进程主窗与可见羽化幕设置 WDA_EXCLUDEFROMCAPTURE，使抓屏排除自身且零闪烁；
        // 任一步失败立刻回滚已设置窗口的标签为 WDA_NONE 并返回 None。
        unsafe {
            if SetWindowDisplayAffinity(main_hwnd, WDA_EXCLUDEFROMCAPTURE).is_err() {
                return None;
            }
            if let Some(sh) = scrim_hwnd {
                if SetWindowDisplayAffinity(sh, WDA_EXCLUDEFROMCAPTURE).is_err() {
                    let _ = SetWindowDisplayAffinity(main_hwnd, WDA_NONE);
                    return None;
                }
            }
        }
        Some(Self {
            hwnds: [Some(main_hwnd), scrim_hwnd],
        })
    }
}

impl Drop for ExcludeCaptureGuard {
    fn drop(&mut self) {
        // SAFETY: 无论正常返回还是 panic 展开，均无条件摘除 WDA_EXCLUDEFROMCAPTURE 标签。
        unsafe {
            for h in self.hwnds.into_iter().flatten() {
                let _ = SetWindowDisplayAffinity(h, WDA_NONE);
            }
        }
    }
}

mod decision;

use self::decision::{
    decide_hidden_capture, decide_visible_refresh, HiddenCaptureAction, RefreshBackdropAction,
};

impl WindowHost {
    /// 按需延迟初始化青音 D3D11 折射着色器；`minimal` 档位下永不触发 `D3DCompile`。
    pub(super) fn ensure_glass_ready(&mut self) -> bool {
        if !self.app.effective_glass_density().allows_backdrop_capture() {
            return false;
        }
        if self.glass.is_some() {
            return true;
        }
        let Some(dev) = self.device.as_ref() else {
            return false;
        };
        if self.glass_init_attempted {
            return false;
        }
        self.glass_init_attempted = true;
        match QyinGlassRenderer::new(dev.d3d_device()) {
            Ok(g) => {
                self.glass = Some(g);
                true
            }
            Err(err) => {
                logger::warn(&format!("青音 D3D11 折射着色器初始化失败，自动降级为分层玻璃: {err}"));
                false
            }
        }
    }

    pub(super) fn update_live_backdrop_timer(&mut self) {
        // 运行态有效节拍：省电档位可能抬到 1500ms 或直接暂停（None）。
        let desired_ms = self.app.effective_live_backdrop_interval_ms();
        let should_run =
            desired_ms.is_some() && self.app.is_visible() && self.ensure_glass_ready();
        let target = if should_run { desired_ms } else { None };
        match (target, self.live_backdrop_interval_ms) {
            (Some(ms), Some(current)) if ms == current => {}
            (Some(ms), _) => {
                // SAFETY: 仅在展开或壁纸欣赏态且用户显式开启动态壁纸实时跟随时按运行态节拍刷新。
                unsafe {
                    let _ = SetTimer(self.hwnd, TIMER_LIVE_BACKDROP, ms as u32, None);
                }
                self.live_backdrop_interval_ms = Some(ms);
            }
            (None, Some(_)) => {
                // SAFETY: 停止动态壁纸实时跟随定时器。
                unsafe {
                    let _ = KillTimer(self.hwnd, TIMER_LIVE_BACKDROP);
                }
                self.live_backdrop_interval_ms = None;
            }
            (None, None) => {}
        }
    }

    pub(super) fn on_live_backdrop_tick(&mut self) {
        if self.anim_running
            || self.app.context_menu.is_some()
            || !self.app.is_visible()
            || self.app.effective_live_backdrop_interval_ms().is_none()
            || !self.ensure_glass_ready()
        {
            return;
        }
        let want_theme = self.app.config.appearance.theme.eq_ignore_ascii_case("auto")
            || self.app.config.appearance.follow_wallpaper_accent;
        let want_thumb = if want_theme {
            let (strip_x, strip_y, strip_w_px, strip_h_px, _, _) = self.backdrop_strip_params();
            let panel_rect = (
                strip_x,
                strip_y,
                strip_x + strip_w_px as i32,
                strip_y + strip_h_px as i32,
            );
            !fullscreen::has_external_window_intersecting(panel_rect)
        } else {
            false
        };
        let mon_key = self.active_monitor_key();
        let Some(thumb) = self.refresh_backdrop_if_visible_ex(false, true, want_thumb) else {
            return;
        };
        self.apply_live_backdrop_thumb(mon_key, &thumb);
    }

    pub(super) fn schedule_wallpaper_backdrop_refresh(&mut self) {
        if self.app.is_visible() && self.ensure_glass_ready() {
            // SAFETY: 同 ID 定时器自动防抖合并 WM_SETTINGCHANGE 与轮询重复触发，等待 Windows 壁纸淡入完成。
            unsafe {
                let _ = SetTimer(
                    self.hwnd,
                    TIMER_WALLPAPER_BACKDROP,
                    WALLPAPER_CHANGE_DEBOUNCE_MS,
                    None,
                );
            }
        }
    }

    pub(super) fn cancel_wallpaper_backdrop_timer(&self) {
        // SAFETY: 取消待执行的壁纸更换折射刷新定时器。
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_WALLPAPER_BACKDROP);
        }
    }

    fn backdrop_strip_params(&self) -> (i32, i32, u32, u32, f32, bool) {
        super::resolve_backdrop_strip_params(
            self.current_monitor(),
            self.app.side,
            self.app.is_ambient && !self.app.is_expanded,
            self.app.config.resolved_ambient_position(),
        )
    }

    pub(super) fn backdrop_matches_current_signature(&self) -> bool {
        let (sx, sy, sw, sh, dpi, anchor_right) = self.backdrop_strip_params();
        let (sw, sh) = crate::render::glass_renderer::clamp_capture_size_px(sw, sh);
        let sig = (sx, sy, sw, sh, dpi.max(96.0).round() as u32, anchor_right);
        self.glass
            .as_ref()
            .is_some_and(|g| g.has_backdrop() && g.last_capture_signature() == Some(sig))
    }

    fn allows_wallpaper_crossfade(&self) -> bool {
        self.allows_theme_motion() && self.app.effective_glass_density().allows_backdrop_capture()
    }

    pub(super) fn is_backdrop_crossfading(&self) -> bool {
        self.glass
            .as_ref()
            .is_some_and(QyinGlassRenderer::is_backdrop_crossfading)
    }

    fn capture_backdrop_now(&mut self, want_thumb_64x36: bool, crossfade: bool) -> Option<Vec<u8>> {
        if !self.ensure_glass_ready() {
            return None;
        }
        let (strip_x, strip_y, strip_w_px, strip_h_px, dpi, anchor_right) =
            self.backdrop_strip_params();
        let dev = self.device.as_ref()?;
        let (_ok, thumb) = self.glass.as_mut()?.capture_screen_backdrop_with_thumb(
            dev,
            strip_x,
            strip_y,
            strip_w_px,
            strip_h_px,
            dpi,
            anchor_right,
            want_thumb_64x36,
            crossfade,
        );
        thumb
    }

    pub(super) fn capture_backdrop_if_hidden(&mut self) {
        let allows = self.app.effective_glass_density().allows_backdrop_capture();
        // SAFETY: 仅查询窗口可见状态；可见态绝不执行 BitBlt，彻底杜绝自捕获。
        let window_visible = unsafe { IsWindowVisible(self.hwnd).as_bool() };
        let has_backdrop = self.glass.as_ref().is_some_and(|g| g.has_backdrop());
        match decide_hidden_capture(allows, window_visible, has_backdrop) {
            HiddenCaptureAction::ClearBackdrop => {
                if let Some(glass) = &mut self.glass {
                    glass.clear_backdrop();
                }
            }
            HiddenCaptureAction::SkipVisible => {}
            HiddenCaptureAction::CaptureNow => {
                let _ = self.capture_backdrop_now(false, false);
            }
        }
    }

    pub(super) fn refresh_backdrop_if_visible(&mut self) {
        let _ = self.refresh_backdrop_if_visible_inner(true, false, false, false);
    }

    /// 仅用于同屏壁纸轮换事件触发的重抓底图；面板可见且允许动效时启用 420 ms 双纹理 Crossfade。
    pub(super) fn refresh_backdrop_for_wallpaper_change(&mut self) {
        let crossfade = self.allows_wallpaper_crossfade();
        let _ = self.refresh_backdrop_if_visible_inner(true, true, false, crossfade);
    }

    pub(super) fn refresh_backdrop_if_visible_ex(
        &mut self,
        allow_hide_fallback: bool,
        force_recapture: bool,
        want_thumb_64x36: bool,
    ) -> Option<Vec<u8>> {
        self.refresh_backdrop_if_visible_inner(
            allow_hide_fallback,
            force_recapture,
            want_thumb_64x36,
            false,
        )
    }

    fn refresh_backdrop_if_visible_inner(
        &mut self,
        allow_hide_fallback: bool,
        force_recapture: bool,
        want_thumb_64x36: bool,
        crossfade: bool,
    ) -> Option<Vec<u8>> {
        let app_visible = self.app.is_visible();
        let allows = self.app.effective_glass_density().allows_backdrop_capture();
        // SAFETY: 查询窗口或羽化幕可见状态以决定是否需要零闪烁排除捕获或回退临时隐藏。
        let window_visible = unsafe { IsWindowVisible(self.hwnd).as_bool() }
            || self.scrim.as_ref().is_some_and(ScrimOverlay::is_visible);
        let has_glass = if app_visible && allows {
            self.ensure_glass_ready()
        } else {
            self.glass.is_some()
        };
        let has_backdrop = self.glass.as_ref().is_some_and(|g| g.has_backdrop());
        let effective_has_backdrop = !force_recapture && has_backdrop;
        match decide_visible_refresh(
            app_visible,
            has_glass,
            allows,
            window_visible,
            effective_has_backdrop,
        ) {
            RefreshBackdropAction::SkipHidden => None,
            RefreshBackdropAction::ClearAndRedraw => {
                if let Some(glass) = &mut self.glass {
                    glass.clear_backdrop();
                }
                self.dirty = true;
                self.request_frame();
                None
            }
            RefreshBackdropAction::RedrawOnly => {
                self.dirty = true;
                self.request_frame();
                None
            }
            RefreshBackdropAction::CaptureDirectly => {
                let captured = self.capture_backdrop_now(want_thumb_64x36, false);
                self.dirty = true;
                self.request_frame();
                captured
            }
            RefreshBackdropAction::HideFlushCaptureRenderShow => {
                let use_crossfade = crossfade && self.allows_wallpaper_crossfade();
                let scrim_hwnd = self
                    .scrim
                    .as_ref()
                    .filter(|s| s.is_visible())
                    .map(ScrimOverlay::hwnd);
                if let Some(guard) = ExcludeCaptureGuard::acquire(self.hwnd, scrim_hwnd) {
                    // SAFETY: 主窗与可见羽化幕已排除出屏幕捕获，等待两次 DwmFlush 后零闪烁抓屏。
                    unsafe {
                        let _ = DwmFlush();
                        let _ = DwmFlush();
                    }
                    let captured = self.capture_backdrop_now(want_thumb_64x36, use_crossfade);
                    drop(guard);
                    self.dirty = false;
                    self.render();
                    if !self.anim_running
                        && (self.theme_transition.is_active()
                            || self.is_backdrop_crossfading()
                            || !self.app.wave.is_settled()
                            || !self.app.entrance.is_settled())
                    {
                        self.request_frame();
                    }
                    return captured;
                }
                if !allow_hide_fallback {
                    return None;
                }
                if let Some(scrim) = &mut self.scrim {
                    scrim.hide();
                }
                // SAFETY: 不支持 WDA_EXCLUDEFROMCAPTURE 时回退隐藏窗口并等待两次 DwmFlush，
                // 渲染带折射新帧后再按 Z 序与可激活状态恢复显示（不触发多余 resize）。
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                    let _ = DwmFlush();
                    let _ = DwmFlush();
                }
                self.tracking_mouse = false;
                let captured = self.capture_backdrop_now(want_thumb_64x36, use_crossfade);
                self.dirty = false;
                self.render();
                if !self.has_graphics_ready() || !self.app.is_visible() {
                    return captured;
                }
                let z_insert = if self.app.is_ambient && !self.app.is_expanded {
                    HWND_NOTOPMOST
                } else {
                    HWND_TOPMOST
                };
                unsafe {
                    let _ = SetWindowPos(
                        self.hwnd,
                        z_insert,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    if self.activatable_mode {
                        let _ = SetForegroundWindow(self.hwnd);
                        let _ = SetFocus(self.hwnd);
                    }
                }
                if self.app.layout.ambient.is_none() {
                    self.sync_scrim_overlay();
                } else if let Some(scrim) = &mut self.scrim {
                    scrim.hide();
                }
                if !self.anim_running
                    && (self.theme_transition.is_active()
                        || self.is_backdrop_crossfading()
                        || !self.app.wave.is_settled()
                        || !self.app.entrance.is_settled())
                {
                    self.request_frame();
                }
                captured
            }
        }
    }
}

#[cfg(test)]
mod tests;
