use super::{
    format_local_clock_date, WindowHost, TIMER_AMBIENT_CLOCK, TIMER_WALLPAPER_POLL,
};
use crate::core::layout::PanelSide;
use crate::core::model::WorkerTask;
use crate::platform::monitor;
use crate::render::palette::Palette;
use windows::Win32::Graphics::Gdi::{SetWindowRgn, HRGN};
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, SetTimer, ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE,
};

impl WindowHost {
    /// 按当前配置的时钟制式与系统 12/24h 设置生成空桌面时钟与日期文本。
    pub(crate) fn current_ambient_clock_text(&self) -> (String, String) {
        format_local_clock_date(
            self.app.ui_lang,
            self.app.config.resolved_ambient_clock_format(),
        )
    }

    /// 空桌面欣赏态下立即按最新配置重算时钟文本并请求重绘。
    pub(super) fn refresh_ambient_clock_if_active(&mut self) {
        if self.app.is_ambient {
            let (t_str, d_str) = self.current_ambient_clock_text();
            self.app.update_ambient_clock(t_str, d_str);
            self.dirty = true;
            self.request_frame();
        }
    }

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
        // 运行态有效轮询间隔：插电 700ms、电池降级 1500ms、节能态暂停（None）。
        let interval = if should_poll {
            self.app.effective_wallpaper_poll_ms()
        } else {
            None
        };
        match interval {
            Some(ms) => {
                if self.wallpaper_poll_interval_ms != Some(ms) || !self.wallpaper_poll_running {
                    // SAFETY: 仅在展开或壁纸欣赏态且存在动态壁纸时按运行态节拍刷新动态取色，隐藏后即停。
                    unsafe {
                        let _ = SetTimer(self.hwnd, TIMER_WALLPAPER_POLL, ms, None);
                    }
                    self.wallpaper_poll_interval_ms = Some(ms);
                    self.wallpaper_poll_running = true;
                }
            }
            None => {
                if self.wallpaper_poll_running || self.wallpaper_poll_interval_ms.is_some() {
                    // SAFETY: 停用低频动态壁纸取色定时器。
                    unsafe {
                        let _ = KillTimer(self.hwnd, TIMER_WALLPAPER_POLL);
                    }
                }
                self.wallpaper_poll_interval_ms = None;
                self.wallpaper_poll_running = false;
            }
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

    pub(super) fn show_ambient_on_primary(&mut self) {
        if self.app.is_expanded || !self.app.config.appearance.desktop_ambient {
            return;
        }
        self.cancel_record_done_timer();
        self.cancel_toast_dismiss_timer();
        self.cancel_list_scroll_cue_timer();
        self.set_window_activatable(false);
        self.active_monitor = monitor::primary_index(&self.monitors);
        if let Some(scrim) = &mut self.scrim {
            scrim.hide();
        }
        self.last_region_rects.clear();
        self.last_interactive_rects.clear();
        self.last_region_origin = None;
        // SAFETY: 壁纸欣赏模式清除可能残留的展开态裁剪区域，以完整透明窗口贴附壁纸。
        unsafe {
            let _ = SetWindowRgn(self.hwnd, HRGN::default(), false);
        }
        self.capture_backdrop_if_hidden();
        let (t_str, d_str) = self.current_ambient_clock_text();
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
        self.cancel_list_scroll_cue_timer();
        self.dirty = false;
        self.tracking_mouse = false;
        self.app.on_hide();
        self.update_wallpaper_poll_timer();
        self.update_live_backdrop_timer();
        if let Some(scrim) = &mut self.scrim {
            scrim.hide_and_release();
        }
        self.last_region_rects.clear();
        self.last_interactive_rects.clear();
        self.last_region_origin = None;
        // SAFETY: 退出壁纸欣赏态立刻 SW_HIDE 休眠。
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        // 隐藏后立即释放抓屏纹理并缩容 SwapChain；下次展示时按档位重建。
        if let Some(glass) = &mut self.glass {
            glass.clear_backdrop();
        }
        self.device.shrink_for_hidden();
    }
}
