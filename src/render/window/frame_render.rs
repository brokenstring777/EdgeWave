use super::{WindowHost, PALETTE_TRANSITION_SEC, TIMER_ANIM};
use crate::core::logger;
use crate::platform::monitor;
use crate::render::dcomp_device::DCompDevice;
use crate::render::glass_renderer::QyinGlassRenderer;
use crate::render::painter::render_launcher_frame;
use crate::render::palette::Palette;
use std::mem::size_of;
use std::time::Instant;
use windows::Win32::Foundation::LPARAM;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

impl WindowHost {
    pub(super) fn refresh_monitors(&mut self) {
        self.monitors = monitor::enumerate_monitors();
        self.active_monitor = monitor::primary_index(&self.monitors);
        self.watcher
            .update_config_and_monitors(self.app.config.clone(), self.monitors.clone());
        logger::info(&format!("显示器列表已刷新: {} 块屏", self.monitors.len()));
    }

    pub(super) fn request_frame(&mut self) {
        if !self.app.is_visible() {
            return;
        }
        if !self.anim_running {
            self.last_tick = Instant::now();
            // SAFETY: 展开或壁纸欣赏态有动画待渲染时启动 8ms 合帧定时器，静止后立即停帧。
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_ANIM, 8, None);
            }
            self.anim_running = true;
        }
    }

    pub(super) fn stop_anim_timer(&mut self) {
        if self.anim_running {
            // SAFETY: 停止动画定时器，静息期 0% CPU/GPU。
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_ANIM);
            }
            self.anim_running = false;
        }
    }

    pub(super) fn render(&mut self) {
        let res = render_launcher_frame(
            &self.device,
            self.glass.as_ref(),
            &self.app,
            self.palette,
            &self.text,
            &mut self.bitmaps,
        )
        .and_then(|_| self.device.present());

        if let Err(err) = res {
            if DCompDevice::is_device_lost(&err) {
                self.bitmaps.clear();
                if let Some(g) = &mut self.glass {
                    g.clear_backdrop();
                }
                if let Err(e) = self.device.recreate() {
                    logger::error(&format!("设备重建失败: {e}"));
                    return;
                }
                self.glass = QyinGlassRenderer::new(self.device.d3d_device()).ok();
                let _ = render_launcher_frame(
                    &self.device,
                    self.glass.as_ref(),
                    &self.app,
                    self.palette,
                    &self.text,
                    &mut self.bitmaps,
                )
                .and_then(|_| self.device.present());
            } else {
                logger::error(&format!("Direct2D/D3D11 渲染失败: {err}"));
            }
        }
    }

    pub(super) fn on_anim_tick(&mut self) {
        if !self.app.is_visible() {
            self.stop_anim_timer();
            return;
        }
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f32().clamp(0.001, 0.05);
        self.last_tick = now;

        let mut palette_animating = false;
        if self.palette_blend_t < 1.0 {
            self.palette_blend_t = (self.palette_blend_t + dt / PALETTE_TRANSITION_SEC).min(1.0);
            let eased = 1.0 - (1.0 - self.palette_blend_t).powi(3);
            self.palette = Palette::lerp(self.palette_from, self.palette_target, eased);
            palette_animating = self.palette_blend_t < 1.0;
            self.dirty = true;
        }

        let needs_more = self.app.tick(dt) || palette_animating;
        let was_dirty = self.dirty;
        self.dirty = false;
        if needs_more || was_dirty {
            self.render();
        }
        if !needs_more && !self.dirty {
            self.stop_anim_timer();
        }
    }

    pub(super) fn cursor_dip(&self, lparam: LPARAM) -> (f32, f32) {
        let scale = self.device.dpi() / 96.0;
        let x = ((lparam.0 & 0xFFFF) as i16) as f32 / scale;
        let y = (((lparam.0 >> 16) & 0xFFFF) as i16) as f32 / scale;
        (x, y)
    }

    pub(super) fn ensure_mouse_track(&mut self) {
        if !self.tracking_mouse {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: 注册 WM_MOUSELEAVE 以在滑出窗口时平滑回弹波浪。
            unsafe {
                if TrackMouseEvent(&mut tme).is_ok() {
                    self.tracking_mouse = true;
                }
            }
        }
    }
}
