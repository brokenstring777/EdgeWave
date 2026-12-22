use super::scrim_layer::ScrimOverlay;
use super::{
    format_local_clock_date, WindowHost, TIMER_AMBIENT_CLOCK, TIMER_LIVE_BACKDROP,
    TIMER_WALLPAPER_BACKDROP, TIMER_WALLPAPER_POLL,
};
use crate::core::layout::{PanelSide, POPOVER_PANEL_WIDTH_DIP};
use crate::core::model::WorkerTask;
use crate::core::theme_luminance::{decide_light_theme, sample_edge_theme_bgra};
use crate::platform::{fullscreen, monitor};
use crate::render::glass::downsample_bgra_64x36;
use crate::render::palette::Palette;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{SetWindowRgn, HRGN};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    IsWindowVisible, KillTimer, SetForegroundWindow, SetTimer, SetWindowDisplayAffinity,
    SetWindowPos, ShowWindow, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HiddenCaptureAction {
    ClearBackdrop,
    SkipVisible,
    CaptureNow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RefreshBackdropAction {
    SkipHidden,
    ClearAndRedraw,
    RedrawOnly,
    HideFlushCaptureRenderShow,
    CaptureDirectly,
}

pub(super) fn decide_hidden_capture(
    allows_capture: bool,
    window_visible: bool,
    _has_backdrop: bool,
) -> HiddenCaptureAction {
    if !allows_capture {
        HiddenCaptureAction::ClearBackdrop
    } else if window_visible {
        HiddenCaptureAction::SkipVisible
    } else {
        HiddenCaptureAction::CaptureNow
    }
}

pub(super) fn decide_visible_refresh(
    app_visible: bool,
    has_glass: bool,
    allows_capture: bool,
    window_visible: bool,
    has_backdrop: bool,
) -> RefreshBackdropAction {
    if !app_visible {
        RefreshBackdropAction::SkipHidden
    } else if !allows_capture {
        RefreshBackdropAction::ClearAndRedraw
    } else if !has_glass || has_backdrop {
        RefreshBackdropAction::RedrawOnly
    } else if window_visible {
        RefreshBackdropAction::HideFlushCaptureRenderShow
    } else {
        RefreshBackdropAction::CaptureDirectly
    }
}

impl WindowHost {
    pub(super) fn resolve_palette(&self) -> Palette {
        let theme = self.app.config.appearance.theme.trim();
        let is_light = if theme.eq_ignore_ascii_case("light") {
            true
        } else if theme.eq_ignore_ascii_case("dark") {
            false
        } else {
            self.auto_is_light == Some(true)
        };
        let base = if is_light {
            Palette::light()
        } else {
            Palette::dark()
        };
        if self.app.config.appearance.follow_wallpaper_accent {
            if let Some(rgb) = self.wallpaper_accent {
                return base.with_wallpaper_accent(rgb, is_light);
            }
        }
        base
    }

    pub(super) fn transition_palette_to(&mut self, target: Palette, animate: bool) {
        self.palette_target = target;
        if animate && self.app.is_visible() {
            self.palette_from = self.palette;
            self.palette_blend_t = 0.0;
            self.dirty = true;
            self.request_frame();
        } else {
            self.palette_from = target;
            self.palette = target;
            self.palette_blend_t = 1.0;
        }
    }

    pub(super) fn request_wallpaper_sample(&self) {
        if self.app.config.appearance.theme.eq_ignore_ascii_case("auto")
            || self.app.config.appearance.follow_wallpaper_accent
        {
            self.worker.send(WorkerTask::SampleWallpaper {
                is_right: self.app.side == PanelSide::Right,
                prev_is_light: self.auto_is_light,
            });
        }
    }

    pub(super) fn update_wallpaper_poll_timer(&mut self) {
        let should_poll = self.app.is_visible()
            && self.wallpaper_is_dynamic
            && (self.app.config.appearance.theme.eq_ignore_ascii_case("auto")
                || self.app.config.appearance.follow_wallpaper_accent);
        if should_poll && !self.wallpaper_poll_running {
            // SAFETY: 仅在展开或壁纸欣赏态且存在动态壁纸时按 700ms 刷新动态取色，隐藏后即停。
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_WALLPAPER_POLL, 700, None);
            }
            self.wallpaper_poll_running = true;
        } else if !should_poll && self.wallpaper_poll_running {
            // SAFETY: 停用低频动态壁纸取色定时器。
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_WALLPAPER_POLL);
            }
            self.wallpaper_poll_running = false;
        }
    }

    pub(super) fn update_live_backdrop_timer(&mut self) {
        let should_run = self.app.is_visible()
            && self.app.config.appearance.live_backdrop_refresh
            && self
                .app
                .config
                .resolved_glass_density()
                .allows_backdrop_capture()
            && self.glass.is_some();
        if should_run && !self.live_backdrop_running {
            // SAFETY: 仅在展开或壁纸欣赏态且用户显式开启动态壁纸实时跟随时按 850ms 刷新。
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_LIVE_BACKDROP, 850, None);
            }
            self.live_backdrop_running = true;
        } else if !should_run && self.live_backdrop_running {
            // SAFETY: 停止动态壁纸实时跟随定时器。
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_LIVE_BACKDROP);
            }
            self.live_backdrop_running = false;
        }
    }

    pub(super) fn on_live_backdrop_tick(&mut self) {
        if self.anim_running
            || self.app.context_menu.is_some()
            || !self.app.is_visible()
            || !self.app.config.appearance.live_backdrop_refresh
            || !self
                .app
                .config
                .resolved_glass_density()
                .allows_backdrop_capture()
            || self.glass.is_none()
        {
            return;
        }
        let Some((w, h, bgra)) = self.refresh_backdrop_if_visible_ex(false, true) else {
            return;
        };
        let want_theme = self.app.config.appearance.theme.eq_ignore_ascii_case("auto")
            || self.app.config.appearance.follow_wallpaper_accent;
        if !want_theme {
            return;
        }
        let (strip_x, strip_y, strip_w_px, strip_h_px, _, _) = self.backdrop_strip_params();
        let panel_rect = (
            strip_x,
            strip_y,
            strip_x + strip_w_px as i32,
            strip_y + strip_h_px as i32,
        );
        if fullscreen::has_external_window_intersecting(panel_rect) {
            return;
        }
        let Some(thumb) = downsample_bgra_64x36(w, h, &bgra) else {
            return;
        };
        let Some(metrics) =
            sample_edge_theme_bgra(64, 36, &thumb, self.app.side == PanelSide::Right)
        else {
            return;
        };
        let is_light = decide_light_theme(metrics.luminance, self.auto_is_light);
        if self.auto_is_light != Some(is_light) || self.wallpaper_accent != metrics.accent_rgb {
            self.auto_is_light = Some(is_light);
            self.wallpaper_accent = metrics.accent_rgb;
            let next_pal = self.resolve_palette();
            self.transition_palette_to(next_pal, true);
        }
    }

    pub(super) fn schedule_wallpaper_backdrop_refresh(&self) {
        if self.app.is_visible()
            && self
                .app
                .config
                .resolved_glass_density()
                .allows_backdrop_capture()
            && self.glass.is_some()
        {
            // SAFETY: 同 ID 定时器自动防抖合并 WM_SETTINGCHANGE 与轮询重复触发，等待 Windows 壁纸淡入完成。
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_WALLPAPER_BACKDROP, 320, None);
            }
        }
    }

    pub(super) fn cancel_wallpaper_backdrop_timer(&self) {
        // SAFETY: 取消待执行的壁纸更换折射刷新定时器。
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_WALLPAPER_BACKDROP);
        }
    }

    pub(super) fn start_ambient_clock_timer(&mut self) {
        if !self.ambient_clock_running {
            // SAFETY: 仅壁纸欣赏态下每秒校验本地时间，仅分钟跳变时触发重绘。
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_AMBIENT_CLOCK, 1000, None);
            }
            self.ambient_clock_running = true;
        }
    }

    pub(super) fn stop_ambient_clock_timer(&mut self) {
        if self.ambient_clock_running {
            // SAFETY: 离开壁纸欣赏态后立即停用时钟定时器。
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_AMBIENT_CLOCK);
            }
            self.ambient_clock_running = false;
        }
    }

    fn backdrop_strip_params(&self) -> (i32, i32, u32, u32, f32, bool) {
        let mon = self.current_monitor();
        let dpi = mon.dpi.max(96.0);
        let strip_w_px = (POPOVER_PANEL_WIDTH_DIP * (dpi / 96.0))
            .round()
            .clamp(1.0, mon.width_px() as f32) as u32;
        let strip_h_px = mon.height_px() as u32;
        let anchor_right = self.app.side == PanelSide::Right;
        let strip_x = if anchor_right {
            (mon.right - strip_w_px as i32).max(mon.left)
        } else {
            mon.left
        };
        (strip_x, mon.top, strip_w_px, strip_h_px, dpi, anchor_right)
    }

    fn capture_backdrop_now(&mut self) -> Option<(u32, u32, Vec<u8>)> {
        let (strip_x, strip_y, strip_w_px, strip_h_px, dpi, anchor_right) =
            self.backdrop_strip_params();
        self.glass.as_mut()?.capture_screen_backdrop(
            &self.device,
            strip_x,
            strip_y,
            strip_w_px,
            strip_h_px,
            dpi,
            anchor_right,
        )
    }

    pub(super) fn capture_backdrop_if_hidden(&mut self) {
        let allows = self
            .app
            .config
            .resolved_glass_density()
            .allows_backdrop_capture();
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
                let _ = self.capture_backdrop_now();
            }
        }
    }

    pub(super) fn refresh_backdrop_if_visible(&mut self) {
        let _ = self.refresh_backdrop_if_visible_ex(true, false);
    }

    pub(super) fn refresh_backdrop_if_visible_ex(
        &mut self,
        allow_hide_fallback: bool,
        force_recapture: bool,
    ) -> Option<(u32, u32, Vec<u8>)> {
        let app_visible = self.app.is_visible();
        let allows = self
            .app
            .config
            .resolved_glass_density()
            .allows_backdrop_capture();
        // SAFETY: 查询窗口或羽化幕可见状态以决定是否需要零闪烁排除捕获或回退临时隐藏。
        let window_visible = unsafe { IsWindowVisible(self.hwnd).as_bool() }
            || self.scrim.as_ref().is_some_and(ScrimOverlay::is_visible);
        let has_glass = self.glass.is_some();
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
                let captured = self.capture_backdrop_now();
                self.dirty = true;
                self.request_frame();
                captured
            }
            RefreshBackdropAction::HideFlushCaptureRenderShow => {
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
                    let captured = self.capture_backdrop_now();
                    drop(guard);
                    self.dirty = false;
                    self.render();
                    if !self.anim_running
                        && (self.palette_blend_t < 1.0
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
                let captured = self.capture_backdrop_now();
                self.dirty = false;
                self.render();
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
                    && (self.palette_blend_t < 1.0
                        || !self.app.wave.is_settled()
                        || !self.app.entrance.is_settled())
                {
                    self.request_frame();
                }
                captured
            }
        }
    }

    pub(super) fn show_ambient_on_primary(&mut self) {
        if self.app.is_expanded || !self.app.config.appearance.desktop_ambient {
            return;
        }
        self.cancel_record_done_timer();
        self.set_window_activatable(false);
        self.active_monitor = monitor::primary_index(&self.monitors);
        if let Some(scrim) = &mut self.scrim {
            scrim.hide();
        }
        self.last_region_rects.clear();
        // SAFETY: 壁纸欣赏模式清除可能残留的展开态裁剪区域，以完整透明窗口贴附壁纸。
        unsafe {
            let _ = SetWindowRgn(self.hwnd, HRGN::default(), false);
        }
        self.capture_backdrop_if_hidden();
        let (t_str, d_str) = format_local_clock_date(self.app.ui_lang);
        self.app.enter_ambient(t_str, d_str);
        self.sync_panel_geometry(false, None);
        self.render();
        // SAFETY: 壁纸欣赏模式以非置顶无焦点方式安静贴附在桌面壁纸之上。
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        self.sync_panel_geometry(true, None);
        self.start_ambient_clock_timer();
        self.request_wallpaper_sample();
        self.update_wallpaper_poll_timer();
        self.update_live_backdrop_timer();
        self.request_frame();
    }

    pub(super) fn hide_ambient(&mut self) {
        if !self.app.is_ambient {
            return;
        }
        self.stop_anim_timer();
        self.stop_ambient_clock_timer();
        self.cancel_wallpaper_backdrop_timer();
        self.dirty = false;
        self.tracking_mouse = false;
        self.app.on_hide();
        self.update_wallpaper_poll_timer();
        self.update_live_backdrop_timer();
        if let Some(scrim) = &mut self.scrim {
            scrim.hide();
        }
        self.last_region_rects.clear();
        // SAFETY: 退出壁纸欣赏态立刻 SW_HIDE 休眠。
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        // 隐藏后立即释放抓屏纹理；下次展示时 capture_backdrop_if_hidden 会按档位重新抓取。
        if let Some(glass) = &mut self.glass {
            glass.clear_backdrop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::qyin_glass::GlassDensity;

    #[test]
    fn hidden_capture_matrix_never_captures_when_visible_or_minimal() {
        for density in [
            GlassDensity::Minimal,
            GlassDensity::Balanced,
            GlassDensity::Crystal,
        ] {
            let allows = density.allows_backdrop_capture();
            for window_visible in [false, true] {
                for has_backdrop in [false, true] {
                    let expected = if !allows {
                        HiddenCaptureAction::ClearBackdrop
                    } else if window_visible {
                        HiddenCaptureAction::SkipVisible
                    } else {
                        HiddenCaptureAction::CaptureNow
                    };
                    assert_eq!(
                        decide_hidden_capture(allows, window_visible, has_backdrop),
                        expected,
                        "density={density:?}, window_visible={window_visible}, has_backdrop={has_backdrop}"
                    );
                }
            }
        }
    }

    #[test]
    fn visible_refresh_matrix_enforces_privacy_and_hides_before_capture() {
        for density in [
            GlassDensity::Minimal,
            GlassDensity::Balanced,
            GlassDensity::Crystal,
        ] {
            let allows = density.allows_backdrop_capture();
            for app_visible in [false, true] {
                for has_glass in [false, true] {
                    for window_visible in [false, true] {
                        for has_backdrop in [false, true] {
                            let expected = if !app_visible {
                                RefreshBackdropAction::SkipHidden
                            } else if !allows {
                                RefreshBackdropAction::ClearAndRedraw
                            } else if !has_glass || has_backdrop {
                                RefreshBackdropAction::RedrawOnly
                            } else if window_visible {
                                RefreshBackdropAction::HideFlushCaptureRenderShow
                            } else {
                                RefreshBackdropAction::CaptureDirectly
                            };
                            assert_eq!(
                                decide_visible_refresh(
                                    app_visible,
                                    has_glass,
                                    allows,
                                    window_visible,
                                    has_backdrop,
                                ),
                                expected,
                                "density={density:?}, app_visible={app_visible}, has_glass={has_glass}, window_visible={window_visible}, has_backdrop={has_backdrop}"
                            );
                        }
                    }
                }
            }
        }
        assert_eq!(
            decide_visible_refresh(
                true,
                true,
                GlassDensity::Balanced.allows_backdrop_capture(),
                true,
                true,
            ),
            RefreshBackdropAction::RedrawOnly
        );
        assert_eq!(
            decide_visible_refresh(
                true,
                true,
                GlassDensity::Crystal.allows_backdrop_capture(),
                true,
                true,
            ),
            RefreshBackdropAction::RedrawOnly
        );
        assert_eq!(
            decide_visible_refresh(
                true,
                false,
                GlassDensity::Crystal.allows_backdrop_capture(),
                true,
                false,
            ),
            RefreshBackdropAction::RedrawOnly
        );
    }
}
