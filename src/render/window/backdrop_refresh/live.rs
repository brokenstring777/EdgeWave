//! 动态壁纸实时折射跟随（节拍定时器、可见面板矩形遮挡、在途防饿死与弹出层防穿帮）。

use super::decision::{
    decide_live_backdrop_tick, panel_rect_px, should_refresh_on_panel_expand,
    should_yield_wallpaper_poll, visible_panel_width_px, LiveBackdropTickAction,
};
use super::super::TIMER_LIVE_BACKDROP;
use super::WindowHost;
use crate::core::logger;
use crate::core::model::{MonitorKey, WorkerTask};
use crate::platform::{fullscreen, wallpaper};
use std::time::Instant;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

impl WindowHost {
    /// 递增实时底图请求代数并复位在途/遮挡/失败瞬态（隐藏、切屏、停用定时、切 minimal 或进节能时调用）。
    pub(in crate::render::window) fn invalidate_live_backdrop_requests(&mut self) {
        self.live_backdrop_req_id = self.live_backdrop_req_id.wrapping_add(1);
        self.live_backdrop_in_flight_since = None;
        self.live_backdrop_last_occluded = false;
        self.live_backdrop_consecutive_failures = 0;
    }

    /// 按当前真实可见面板宽度（`360 DIP` / `620 DIP`）计算主面板物理像素矩形 `(l, t, r, b)`。
    pub(in crate::render::window) fn visible_panel_rect_px(&self) -> (i32, i32, i32, i32) {
        let mon = self.current_monitor();
        let dpi = mon.dpi.max(96.0);
        let width_px = visible_panel_width_px(self.app.desired_panel_width_dip(), dpi);
        let pos_x = crate::render::window::resolve_window_anchor_x(
            mon,
            self.app.side,
            self.app.is_ambient && !self.app.is_expanded,
            self.app.config.resolved_ambient_position(),
            width_px,
        );
        panel_rect_px(pos_x, mon.top, width_px, mon.height_px())
    }

    /// 判断 `TIMER_WALLPAPER_POLL` 是否应向实时折射窄条让路，消除双线争抢 `PrintWindow` 单飞锁。
    pub(in crate::render::window) fn should_yield_wallpaper_poll_to_live(&self) -> bool {
        should_yield_wallpaper_poll(
            self.live_backdrop_interval_ms.is_some(),
            self.live_backdrop_last_occluded,
            self.live_backdrop_consecutive_failures,
        )
    }

    /// 弹出层打开使面板从 `360 DIP` 扩到 `620 DIP` 且扩展矩形下方有真实窗口时，立即零闪烁重抓防穿帮。
    pub(in crate::render::window) fn maybe_refresh_backdrop_on_panel_expand(
        &mut self,
        prev_width_dip: f32,
    ) {
        let live_active = self.live_backdrop_interval_ms.is_some();
        let next_width_dip = self.app.desired_panel_width_dip();
        if !live_active || next_width_dip <= prev_width_dip + 1.0 {
            return;
        }
        let occluded = fullscreen::has_external_window_intersecting(self.visible_panel_rect_px());
        if should_refresh_on_panel_expand(live_active, prev_width_dip, next_width_dip, occluded) {
            self.live_backdrop_last_occluded = true;
            let _ = self.refresh_backdrop_if_visible_ex(false, true, false);
        }
    }

    pub(in crate::render::window) fn update_live_backdrop_timer(&mut self) {
        // 运行态有效节拍：省电档位可能抬到 1500ms 或直接暂停（None）。
        let desired_ms = self.app.effective_live_backdrop_interval_ms();
        let should_run =
            desired_ms.is_some() && self.app.is_visible() && self.ensure_glass_ready();
        let target = if should_run { desired_ms } else { None };
        if target.is_none()
            && (self.live_backdrop_interval_ms.is_some() || !self.app.is_visible())
        {
            self.invalidate_live_backdrop_requests();
            wallpaper::release_live_strip_cache();
        }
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

    /// 触发一次动态壁纸实时折射抓取；返回 `true` 表示本次已派发后台任务。
    pub(in crate::render::window) fn on_live_backdrop_tick(&mut self) -> bool {
        let ready = self.pending_hide.is_none()
            && self.app.context_menu.is_none()
            && self.app.is_visible()
            && self.app.effective_live_backdrop_interval_ms().is_some()
            && self.ensure_glass_ready();
        let occluded =
            ready && fullscreen::has_external_window_intersecting(self.visible_panel_rect_px());
        if ready {
            self.live_backdrop_last_occluded = occluded;
        }
        let in_flight_elapsed_ms = self
            .live_backdrop_in_flight_since
            .map(|at| at.elapsed().as_millis() as u64);
        if decide_live_backdrop_tick(ready, occluded, in_flight_elapsed_ms)
            != LiveBackdropTickAction::Dispatch
        {
            return false;
        }
        let (strip_x, strip_y, strip_w_px, strip_h_px, dpi, anchor_right) =
            self.backdrop_strip_params();
        let want_thumb = self.app.config.appearance.theme.eq_ignore_ascii_case("auto")
            || self.app.config.appearance.follow_wallpaper_accent;
        self.live_backdrop_req_id = self.live_backdrop_req_id.wrapping_add(1);
        let request_id = self.live_backdrop_req_id;
        self.live_backdrop_in_flight_since = Some(Instant::now());
        self.worker.send(WorkerTask::CaptureLiveBackdrop {
            request_id,
            monitor_key: self.active_monitor_key(),
            strip_x,
            strip_y,
            strip_w_px,
            strip_h_px,
            dpi_round: dpi.max(96.0).round() as u32,
            anchor_right,
            want_thumb,
        });
        true
    }

    /// 收到后台抓取结束（返回 `None`）回执：仅当请求代数匹配时清零在途时刻并累加失败计数。
    pub(in crate::render::window) fn on_live_backdrop_finished(&mut self, request_id: u64) {
        if request_id == self.live_backdrop_req_id {
            self.live_backdrop_in_flight_since = None;
            self.live_backdrop_consecutive_failures =
                self.live_backdrop_consecutive_failures.saturating_add(1);
        }
    }

    /// 消费后台 WorkerW 直采结果：请求代数、无退场、可见/签名/无遮挡校验全部通过才原地更新底图。
    #[allow(clippy::too_many_arguments)]
    pub(in crate::render::window) fn on_live_backdrop_ready(
        &mut self,
        request_id: u64,
        monitor_key: MonitorKey,
        strip_x: i32,
        strip_y: i32,
        strip_w_px: u32,
        strip_h_px: u32,
        dpi_round: u32,
        anchor_right: bool,
        bgra: Vec<u8>,
        thumb_64x36: Option<Vec<u8>>,
    ) {
        if request_id == self.live_backdrop_req_id {
            self.live_backdrop_in_flight_since = None;
        }
        // RAII 守卫：无论正常上传完 GPU 纹理，还是因过期/隐藏/遮挡/上传失败早退，
        // 帧缓冲都在作用域结束时归还回收池（杜绝「每帧申请/释放整块连续内存」）。
        let bgra_guard = wallpaper::LiveStripBgraGuard::new(bgra);
        if request_id != self.live_backdrop_req_id
            || self.pending_hide.is_some()
            || !self.app.is_visible()
            || !self.app.effective_glass_density().allows_backdrop_capture()
            || monitor_key != self.active_monitor_key()
        {
            return;
        }
        let (sx, sy, sw, sh, dpi, anchor) = self.backdrop_strip_params();
        let (cw, ch) = crate::render::glass_renderer::clamp_capture_size_px(sw, sh);
        let (ew, eh) = crate::render::glass_renderer::clamp_capture_size_px(strip_w_px, strip_h_px);
        let current_sig = (sx, sy, cw, ch, dpi.max(96.0).round() as u32, anchor);
        if current_sig != (strip_x, strip_y, ew, eh, dpi_round, anchor_right) {
            return;
        }
        let occluded = fullscreen::has_external_window_intersecting(self.visible_panel_rect_px());
        self.live_backdrop_last_occluded = occluded;
        if occluded {
            return;
        }
        let Some(dev) = self.device.as_ref() else {
            return;
        };
        let Some(glass) = self.glass.as_mut() else {
            return;
        };
        if let Err(err) =
            glass.upload_backdrop_bgra(dev, sx, sy, sw, sh, dpi, anchor, bgra_guard.as_slice())
        {
            logger::warn(&format!("上传动态壁纸实时折射底图失败: {err}"));
            return;
        }
        self.live_backdrop_consecutive_failures = 0;
        self.dirty = true;
        self.request_frame();
        if self.app.config.appearance.theme.eq_ignore_ascii_case("auto")
            || self.app.config.appearance.follow_wallpaper_accent
        {
            if let Some(thumb) = thumb_64x36.as_deref() {
                self.apply_live_backdrop_thumb(monitor_key, thumb);
            }
        }
    }
}
