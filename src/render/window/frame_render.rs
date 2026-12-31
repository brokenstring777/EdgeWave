use super::scrim_layer::{
    apply_window_region, compute_interactive_rects_px, compute_window_region_rects_px,
};
use super::{anchor_x, WindowHost, TIMER_ANIM};
use crate::core::layout::BASE_PANEL_WIDTH_DIP;
use crate::core::logger;
use crate::core::model::MonitorKey;
use crate::platform::monitor;
use crate::render::dcomp_device::DCompDevice;
use crate::render::painter::render_launcher_frame;
use crate::render::palette::Palette;
use std::mem::size_of;
use std::time::Instant;
use windows::Win32::Foundation::LPARAM;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::{IsWindowVisible, KillTimer, SetTimer};

impl WindowHost {
    pub(super) fn refresh_monitors(&mut self) {
        let prev_monitors = self.monitors.clone();
        let prev = prev_monitors.get(self.active_monitor).copied();
        let prev_effective = self.effective_theme_state();
        self.monitors = monitor::enumerate_monitors();
        self.active_monitor = monitor::match_monitor_index(&self.monitors, prev);
        let active_keys: Vec<MonitorKey> = self.monitors.iter().map(|m| m.key()).collect();
        let pruned = self.theme_cache.prune_disconnected(&active_keys);
        self.last_live_theme_samples
            .retain(|k, _| active_keys.contains(k));
        self.watcher
            .update_config_and_monitors(self.app.config.clone(), self.monitors.clone());

        let topology_needs_sample = self.monitors.iter().any(|m| {
            let key = m.key();
            if !self.theme_cache.has_cached(key) {
                return true;
            }
            prev_monitors
                .iter()
                .find(|pm| pm.key() == key)
                .is_none_or(|pm| {
                    pm.left != m.left
                        || pm.top != m.top
                        || pm.right != m.right
                        || pm.bottom != m.bottom
                })
        });
        if topology_needs_sample {
            self.request_wallpaper_sample();
        }
        let next_effective = self.effective_theme_state();
        if prev_effective.0 != next_effective.0 || prev_effective.1 != next_effective.1 {
            let target_pal = self.resolve_palette();
            self.transition_palette_to(target_pal, false);
            self.sync_settings_theme_from_host();
        }
        self.update_wallpaper_poll_timer();
        logger::info(&format!(
            "显示器列表已刷新: {} 块屏 (active={}, 清理离线主题缓存={pruned})",
            self.monitors.len(),
            self.active_monitor
        ));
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

    pub(super) fn sync_interactive_region(&mut self) {
        if self.scrim.is_none() || !self.app.is_expanded || self.app.layout.ambient.is_some() {
            return;
        }
        let mon = self.current_monitor();
        let dpi = self.current_dpi();
        let scale = dpi / 96.0;
        let win_w_px = (self.app.width_dip * scale).round().max(1.0) as i32;
        let win_h_px = (self.app.height_dip * scale).round().max(1.0) as i32;
        let pos_x = anchor_x(mon, self.app.side, win_w_px);
        let (wl, wt, wr, wb) = mon.work_rect_local_px();
        let offset_x = pos_x - mon.left;
        let win_work_clip = (wl - offset_x, wt, wr - offset_x, wb);
        let interactive =
            compute_interactive_rects_px(&self.app, dpi, win_w_px, win_h_px, win_work_clip);
        let region = compute_window_region_rects_px(
            &self.app,
            &interactive,
            dpi,
            win_w_px,
            win_h_px,
            win_work_clip,
        );
        let origin = (pos_x, mon.top);
        if region != self.last_region_rects {
            apply_window_region(self.hwnd, &region);
            self.last_region_rects = region;
        }
        let (_, sync_watcher) = region_sync_flags(
            &self.last_interactive_rects,
            &interactive,
            self.last_region_origin,
            origin,
        );
        if sync_watcher {
            self.last_interactive_rects = interactive;
            let screen_rects: Vec<(i32, i32, i32, i32)> = self
                .last_interactive_rects
                .iter()
                .map(|&(l, t, r, b)| (l + pos_x, t + mon.top, r + pos_x, b + mon.top))
                .collect();
            self.watcher.update_interactive_hit_rects(screen_rects);
            self.last_region_origin = Some(origin);
        }
    }

    pub(super) fn sync_scrim_overlay(&mut self) {
        if self.scrim.is_none() {
            return;
        }
        let panel_alpha = self.app.entrance.panel_alpha();
        if !self.app.is_expanded || self.app.layout.ambient.is_some() || panel_alpha <= 0.002 {
            if let Some(scrim) = &mut self.scrim {
                scrim.hide();
            }
            return;
        }
        let mon = self.current_monitor();
        let dpi = self.current_dpi();
        let scrim_w_dip = BASE_PANEL_WIDTH_DIP.min(self.app.width_dip);
        let scrim_w_px = (scrim_w_dip * (dpi / 96.0)).round().max(1.0) as u32;
        let scrim_h_px = mon.height_px() as u32;
        let scrim_x = anchor_x(mon, self.app.side, scrim_w_px as i32);
        let hwnd = self.hwnd;
        let side = self.app.side;
        let scrim_rgb = self.palette.scrim_rgb;
        let max_opacity = self.app.config.appearance.scrim_max_opacity;
        if let Some(scrim) = &mut self.scrim {
            scrim.sync(
                hwnd,
                scrim_x,
                mon.top,
                scrim_w_px,
                scrim_h_px,
                side,
                scrim_rgb,
                max_opacity,
                panel_alpha,
            );
        }
    }

    pub(super) fn render(&mut self) {
        if !self.ensure_graphics_ready() {
            self.stop_anim_timer();
            if let Some(pending) = self.pending_hide.take() {
                self.finish_hide_panel_now(pending.cooldown_ms, pending.restore_focus);
            } else if self.app.is_visible() {
                self.abort_visible_on_graphics_unavailable();
            }
            return;
        }
        let draw_scrim = self.scrim.is_none();
        let spectrum = self
            .spectrum_render
            .is_visible_wave()
            .then_some(&self.spectrum_render);
        let res = {
            let (Some(dev), Some(text)) = (self.device.as_ref(), self.text.as_ref()) else {
                return;
            };
            render_launcher_frame(
                dev,
                self.glass.as_ref(),
                &self.app,
                self.palette,
                text,
                &mut self.bitmaps,
                draw_scrim,
                spectrum,
            )
            .and_then(|_| dev.present())
        };

        match res {
            Ok(()) => {
                self.device_recovery.on_render_succeeded();
                self.flush_recovery_backdrop_refresh();
            }
            Err(err) if DCompDevice::is_device_lost(&err) => {
                if !self.recover_from_device_lost("渲染/Present 设备丢失") {
                    self.stop_anim_timer();
                    if let Some(pending) = self.pending_hide.take() {
                        self.finish_hide_panel_now(pending.cooldown_ms, pending.restore_focus);
                    } else if self.app.is_visible() {
                        self.abort_visible_on_graphics_unavailable();
                    }
                    return;
                }
                let retry_draw_scrim = self.scrim.is_none();
                let retry_spectrum = self
                    .spectrum_render
                    .is_visible_wave()
                    .then_some(&self.spectrum_render);
                let retry_res = {
                    let (Some(dev), Some(text)) = (self.device.as_ref(), self.text.as_ref()) else {
                        return;
                    };
                    render_launcher_frame(
                        dev,
                        self.glass.as_ref(),
                        &self.app,
                        self.palette,
                        text,
                        &mut self.bitmaps,
                        retry_draw_scrim,
                        retry_spectrum,
                    )
                    .and_then(|_| dev.present())
                };
                match retry_res {
                    Ok(()) => {
                        self.device_recovery.on_render_succeeded();
                        self.flush_recovery_backdrop_refresh();
                    }
                    Err(retry_err) => {
                        logger::error(&format!("设备自愈后重绘仍失败: {retry_err}"));
                        if DCompDevice::is_device_lost(&retry_err) {
                            self.stop_anim_timer();
                            if let Some(pending) = self.pending_hide.take() {
                                self.finish_hide_panel_now(
                                    pending.cooldown_ms,
                                    pending.restore_focus,
                                );
                            } else if self.app.is_visible() {
                                self.abort_visible_on_graphics_unavailable();
                            }
                        }
                        return;
                    }
                }
            }
            Err(err) => {
                logger::error(&format!("Direct2D/D3D11 渲染失败: {err}"));
                return;
            }
        }

        if self.scrim.is_some() && self.app.is_expanded && self.app.layout.ambient.is_none() {
            self.sync_interactive_region();
        }
        // SAFETY: 仅在主窗口已可见时同步底层羽化幕，防止显示前抢跑或隐藏刷新期间闪烁。
        let host_visible = unsafe { IsWindowVisible(self.hwnd).as_bool() };
        if host_visible {
            self.sync_scrim_overlay();
        } else if let Some(scrim) = &mut self.scrim {
            scrim.hide();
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
        if self.theme_transition.is_active() {
            if !self.allows_theme_motion() {
                self.snap_palette_transition_to_target();
            } else {
                palette_animating = self.theme_transition.tick(dt);
                if palette_animating {
                    // palette_from / palette_target 已含各自端点强调色与滚动条色，走 None 在 OKLab 空间平滑插值，避免 None ↔ Some 切换时 scroll_thumb 跳变。
                    self.palette = Palette::lerp_staged(
                        &self.palette_from,
                        &self.palette_target,
                        self.theme_transition.surface_t(),
                        self.theme_transition.text_t(),
                        None,
                    );
                } else {
                    self.palette_from = self.palette_target;
                    self.palette = self.palette_target;
                }
            }
            self.dirty = true;
        }

        let mut backdrop_animating = false;
        if self.is_backdrop_crossfading() {
            if !self.allows_theme_motion() {
                if let Some(glass) = &mut self.glass {
                    glass.snap_backdrop_crossfade();
                }
            } else if let Some(glass) = &mut self.glass {
                backdrop_animating = glass.tick_backdrop_crossfade(dt);
            }
            self.dirty = true;
        }

        let had_toast = self.app.toast.is_some();
        let other_needs_more = self.app.tick(dt) || palette_animating || backdrop_animating;
        let (spectrum_animating, spectrum_due) = self.tick_music_spectrum(dt);
        if self.app.entrance.is_exit_finished() {
            if let Some(pending) = self.pending_hide.take() {
                self.finish_hide_panel_now(pending.cooldown_ms, pending.restore_focus);
                return;
            }
        }
        if self.app.take_toast_entered_hold() {
            self.arm_toast_dismiss_timer();
            self.dirty = true;
        }
        if had_toast && self.app.toast.is_none() {
            self.cancel_toast_dismiss_timer();
            self.dirty = true;
        }
        if self.app.take_rail_bubble_render_pending() {
            self.dirty = true;
        }
        if self.app.take_list_scroll_cue_arm_request() {
            self.arm_list_scroll_cue_timer();
            self.dirty = true;
        }
        if self.app.take_list_scroll_cue_cancel_request() {
            self.cancel_list_scroll_cue_timer();
            self.dirty = true;
        }
        if self.app.take_popover_geometry_sync_request() {
            self.sync_panel_geometry(false, None);
            self.dirty = true;
        }
        if self.app.take_motion_render_pending() {
            self.dirty = true;
        }
        let was_dirty = self.dirty;
        self.dirty = false;
        if other_needs_more || was_dirty {
            self.render();
            self.mark_spectrum_rendered();
        } else if spectrum_due {
            // 静止展开态仅有音乐丝带在呼吸时，按 ~33 ms (30 Hz) 节流重绘。
            self.render();
            self.mark_spectrum_rendered();
        }
        if !other_needs_more && !spectrum_animating && !self.dirty {
            self.stop_anim_timer();
        }
    }

    pub(super) fn cursor_dip(&self, lparam: LPARAM) -> (f32, f32) {
        let scale = self.current_dpi() / 96.0;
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

fn region_sync_flags(
    last_rects: &[(i32, i32, i32, i32)],
    next_rects: &[(i32, i32, i32, i32)],
    last_origin: Option<(i32, i32)>,
    next_origin: (i32, i32),
) -> (bool, bool) {
    let rgn_changed = next_rects != last_rects;
    let origin_changed = last_origin != Some(next_origin);
    (rgn_changed, rgn_changed || origin_changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_sync_flags_updates_watcher_when_only_origin_changes() {
        let r = vec![(0, 100, 48, 700)];
        assert_eq!(region_sync_flags(&r, &r, Some((0, 0)), (1920, 0)), (false, true));
        assert_eq!(region_sync_flags(&r, &r, Some((0, 0)), (0, 0)), (false, false));
        let r2 = vec![(0, 120, 48, 700)];
        assert_eq!(region_sync_flags(&r, &r2, Some((0, 0)), (0, 0)), (true, true));
        assert_eq!(region_sync_flags(&[], &[], None, (0, 0)), (false, true));
    }
}
