use super::super::{format_local_clock_date, WindowHost, TIMER_AMBIENT_CLOCK};
use crate::core::ambient_clock::AmbientPosition;
use crate::platform::monitor;
use windows::Win32::Graphics::Dwm::DwmFlush;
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
    pub(in crate::render::window) fn refresh_ambient_clock_if_active(&mut self) {
        if self.app.is_ambient {
            let (t_str, d_str) = self.current_ambient_clock_text();
            self.app.update_ambient_clock(t_str, d_str);
            self.dirty = true;
            self.request_frame();
        }
    }

    pub(in crate::render::window) fn start_ambient_clock_timer(&mut self) {
        if !self.ambient_clock_running {
            // SAFETY: 仅壁纸欣赏态下每秒校验本地时间，仅分钟跳变时触发重绘。
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_AMBIENT_CLOCK, 1000, None);
            }
            self.ambient_clock_running = true;
        }
    }

    pub(in crate::render::window) fn stop_ambient_clock_timer(&mut self) {
        if self.ambient_clock_running {
            // SAFETY: 离开壁纸欣赏态后立即停用时钟定时器。
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_AMBIENT_CLOCK);
            }
            self.ambient_clock_running = false;
        }
    }

    /// 从居中或对侧欣赏态切往展开抽屉前先隐藏窗口并清除旧抓屏，确保随后重抓触发侧背景零错位。
    pub(in crate::render::window) fn prepare_transition_from_ambient(&mut self) {
        if self.app.is_ambient
            && !self.app.is_expanded
            && self.app.config.resolved_ambient_position() != AmbientPosition::Edge
        {
            self.app.is_ambient = false;
            if let Some(glass) = &mut self.glass {
                glass.clear_backdrop();
            }
            // SAFETY: 先隐藏欣赏态窗口并等待 DWM 提交，避免后续触发侧抓屏自捕获或串用居中/对侧纹理。
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
                let _ = DwmFlush();
                let _ = DwmFlush();
            }
        }
    }

    pub(in crate::render::window) fn show_ambient_on_primary(&mut self) {
        if self.app.is_expanded || !self.app.config.appearance.desktop_ambient {
            return;
        }
        self.cancel_record_done_timer();
        self.cancel_toast_dismiss_timer();
        self.cancel_list_scroll_cue_timer();
        self.notify_visible_for_gpu_hibernation();
        self.set_window_activatable(false);
        self.active_monitor = monitor::primary_index(&self.monitors);
        self.snap_palette_for_active_monitor();
        if !self.ensure_graphics_ready() {
            return;
        }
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
        let (t_str, d_str) = self.current_ambient_clock_text();
        self.app.enter_ambient(t_str, d_str);
        // 壁纸欣赏态仅在显式开启 `music.show_in_ambient` 时才按需启动 SMTC 音乐服务。
        if self.app.config.music.show_in_ambient {
            let _ = self.ensure_music_service_started();
        }
        self.capture_backdrop_if_hidden();
        self.sync_panel_geometry(false, None);
        self.render();
        if !self.has_graphics_ready() || !self.app.is_visible() {
            return;
        }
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

    pub(in crate::render::window) fn hide_ambient(&mut self) {
        self.hide_ambient_internal(false);
    }

    pub(in crate::render::window) fn hide_ambient_internal(
        &mut self,
        suppress_gpu_hibernation: bool,
    ) {
        if !self.app.is_ambient {
            return;
        }
        self.stop_anim_timer();
        self.stop_ambient_clock_timer();
        self.cancel_wallpaper_backdrop_timer();
        self.cancel_list_scroll_cue_timer();
        self.dirty = false;
        self.last_live_theme_samples.clear();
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
        self.snap_palette_transition_to_target();
        if !suppress_gpu_hibernation {
            let lost = self
                .device
                .as_mut()
                .is_some_and(crate::render::dcomp_device::DCompDevice::shrink_for_hidden);
            if lost {
                self.teardown_graphics_pipeline("欣赏态收起缩容设备丢失");
            } else {
                self.notify_hidden_for_gpu_hibernation();
            }
        }
    }
}
