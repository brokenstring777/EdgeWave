use super::{
    format_local_clock_date, WindowHost, TIMER_AMBIENT_CLOCK, TIMER_WALLPAPER_POLL,
};
use crate::core::layout::{PanelSide, POPOVER_PANEL_WIDTH_DIP};
use crate::core::model::WorkerTask;
use crate::platform::monitor;
use crate::render::glass_renderer::QyinGlassRenderer;
use crate::render::palette::Palette;
use windows::Win32::UI::WindowsAndMessaging::{
    IsWindowVisible, KillTimer, SetTimer, ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE,
};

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
            // SAFETY: 仅在展开或壁纸欣赏态且存在动态壁纸时低频（2s）刷新动态取色，隐藏后即停。
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_WALLPAPER_POLL, 2000, None);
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

    pub(super) fn capture_backdrop_if_hidden(&mut self) {
        if !self
            .app
            .config
            .resolved_glass_density()
            .allows_backdrop_capture()
        {
            if let Some(glass) = &mut self.glass {
                glass.clear_backdrop();
            }
            return;
        }
        // SAFETY: 仅在主窗口尚未显示（SW_HIDE 态）时抓取背后真实桌面/应用画面，彻底杜绝自捕获递归。
        let already_visible = unsafe { IsWindowVisible(self.hwnd).as_bool() };
        if already_visible && self.glass.as_ref().is_some_and(QyinGlassRenderer::has_backdrop) {
            return;
        }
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
        if let Some(glass) = &mut self.glass {
            glass.capture_screen_backdrop(
                &self.device,
                strip_x,
                mon.top,
                strip_w_px,
                strip_h_px,
                dpi,
                anchor_right,
            );
        }
    }

    pub(super) fn show_ambient_on_primary(&mut self) {
        if self.app.is_expanded || !self.app.config.appearance.desktop_ambient {
            return;
        }
        self.cancel_record_done_timer();
        self.set_window_activatable(false);
        self.active_monitor = monitor::primary_index(&self.monitors);
        self.capture_backdrop_if_hidden();
        let (t_str, d_str) = format_local_clock_date();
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
        self.request_frame();
    }

    pub(super) fn hide_ambient(&mut self) {
        if !self.app.is_ambient {
            return;
        }
        self.stop_anim_timer();
        self.stop_ambient_clock_timer();
        self.dirty = false;
        self.tracking_mouse = false;
        self.app.on_hide();
        self.update_wallpaper_poll_timer();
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
