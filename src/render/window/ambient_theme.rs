use super::{
    format_local_clock_date, WindowHost, PALETTE_TRANSITION_AUTO_SEC,
    PALETTE_TRANSITION_MANUAL_SEC, TIMER_AMBIENT_CLOCK, TIMER_WALLPAPER_DEBOUNCE,
    TIMER_WALLPAPER_POLL, WALLPAPER_CHANGE_DEBOUNCE_MS,
};
use crate::core::ambient_clock::AmbientPosition;
use crate::core::layout::PanelSide;
use crate::core::logger;
use crate::core::model::WorkerTask;
use crate::core::theme_luminance::{
    adjusted_dynamic_poll_interval_ms, is_likely_black_frame_bgra, is_live_thumb_fresh,
    sample_strip_theme_bgra, DynamicPollHealth, EdgeThemeMetrics, ThemeStabilizeInput,
};
use crate::platform::monitor;
use crate::render::palette::Palette;
use std::time::Instant;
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
            if self.auto_is_light.is_some() {
                return base.with_neutral_wallpaper_accent(is_light);
            }
        }
        base
    }

    pub(super) fn transition_palette_to(&mut self, target: Palette, animate: bool) {
        self.transition_palette_with_duration(target, animate, PALETTE_TRANSITION_MANUAL_SEC);
    }

    pub(super) fn transition_palette_with_duration(
        &mut self,
        target: Palette,
        animate: bool,
        duration_sec: f32,
    ) {
        self.palette_target = target;
        if animate && self.app.is_visible() && !self.app.glass_style.reduce_motion {
            self.palette_from = self.palette;
            self.palette_transition_sec = duration_sec.max(0.05);
            self.palette_blend_t = 0.0;
            self.dirty = true;
            self.request_frame();
        } else {
            self.palette_from = target;
            self.palette = target;
            self.palette_blend_t = 1.0;
            if self.app.is_visible() {
                self.dirty = true;
                self.request_frame();
            }
        }
    }

    pub(super) fn request_wallpaper_sample(&self) {
        if self.app.config.appearance.theme.eq_ignore_ascii_case("auto")
            || self.app.config.appearance.follow_wallpaper_accent
        {
            self.worker.send(WorkerTask::SampleWallpaper {
                is_right: self.app.side == PanelSide::Right,
            });
        }
    }

    pub(super) fn schedule_wallpaper_change_sample(&mut self) {
        self.theme_stabilizer.reset_transient();
        self.dynamic_poll_health = DynamicPollHealth::Normal;
        self.last_live_theme_sample = None;
        self.update_wallpaper_poll_timer();
        // SAFETY: 同 ID 定时器合并幻灯片与 WM_SETTINGCHANGE 重复通知，隐藏态也允许 450ms 后静默更新缓存主题。
        unsafe {
            let _ = SetTimer(
                self.hwnd,
                TIMER_WALLPAPER_DEBOUNCE,
                WALLPAPER_CHANGE_DEBOUNCE_MS,
                None,
            );
        }
    }

    pub(super) fn apply_wallpaper_observation(
        &mut self,
        metrics: Option<EdgeThemeMetrics>,
        fallback_is_light: bool,
        fallback_accent: Option<[u8; 3]>,
        is_dynamic: bool,
        source: &str,
        update_dynamic_flag: bool,
    ) {
        let out = self.theme_stabilizer.observe(ThemeStabilizeInput {
            metrics,
            is_dynamic,
            fallback_is_light,
            fallback_accent,
        });
        let prev_health = self.dynamic_poll_health;
        self.dynamic_poll_health = out.poll_health;
        if update_dynamic_flag {
            self.wallpaper_is_dynamic = is_dynamic;
            self.update_wallpaper_poll_timer();
        } else if self.dynamic_poll_health != prev_health {
            self.update_wallpaper_poll_timer();
        }

        let prev_light = self.auto_is_light;
        let prev_accent = self.wallpaper_accent;
        self.auto_is_light = Some(out.is_light);
        self.wallpaper_accent = out.accent_rgb;

        let changed = prev_light != self.auto_is_light || prev_accent != self.wallpaper_accent;
        if changed || prev_light.is_none() {
            let mode_label = if out.is_light {
                "浅色(light)"
            } else {
                "深色(dark)"
            };
            let accent_desc = out
                .accent_rgb
                .map(|[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}"))
                .unwrap_or_else(|| "中性".to_string());
            let source_shown = logger::redact_path(source);
            let detail = if let Some(m) = metrics {
                format!("触发侧亮度={:.3}", m.luminance)
            } else if out.retained_previous {
                "黑帧保底沿用上次".to_string()
            } else {
                "系统/DWM回退".to_string()
            };
            logger::info(&format!(
                "壁纸自适应主题: {mode_label}, 主题色={accent_desc} ({detail}, 动态={is_dynamic}, 来源={source_shown})"
            ));
        }

        if changed {
            let next_pal = self.resolve_palette();
            self.transition_palette_with_duration(next_pal, true, PALETTE_TRANSITION_AUTO_SEC);
            self.sync_settings_theme_from_host();
        }
    }

    pub(super) fn apply_live_backdrop_thumb(&mut self, thumb: &[u8]) {
        if is_likely_black_frame_bgra(thumb) {
            self.last_live_theme_sample = None;
            let (fb_light, fb_accent) = crate::platform::wallpaper::query_fallback_theme();
            self.apply_wallpaper_observation(
                None,
                fb_light,
                fb_accent,
                true,
                "实时折射窄条(黑帧)",
                false,
            );
            return;
        }
        if let Some(metrics) = sample_strip_theme_bgra(64, 36, thumb) {
            self.last_live_theme_sample = Some(Instant::now());
            self.apply_wallpaper_observation(
                Some(metrics),
                false,
                None,
                true,
                "实时折射窄条",
                false,
            );
        }
    }

    pub(super) fn on_wallpaper_poll_tick(&mut self) {
        if !self.app.is_visible() {
            return;
        }
        if let (Some(live_ms), Some(ts)) =
            (self.live_backdrop_interval_ms, self.last_live_theme_sample)
        {
            if is_live_thumb_fresh(ts.elapsed().as_millis() as u64, live_ms) {
                return;
            }
        }
        self.request_wallpaper_sample();
    }

    pub(super) fn update_wallpaper_poll_timer(&mut self) {
        let should_poll = self.app.is_visible()
            && self.wallpaper_is_dynamic
            && (self.app.config.appearance.theme.eq_ignore_ascii_case("auto")
                || self.app.config.appearance.follow_wallpaper_accent);
        // 运行态有效轮询间隔：插电 700ms、电池降级 1500ms、节能态暂停（None），并叠加连续黑帧退避。
        let interval = if should_poll {
            self.app.effective_wallpaper_poll_ms().map(|base_ms| {
                adjusted_dynamic_poll_interval_ms(base_ms, self.dynamic_poll_health)
            })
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

    /// 从居中或对侧欣赏态切往展开抽屉前先隐藏窗口并清除旧抓屏，确保随后重抓触发侧背景零错位。
    pub(super) fn prepare_transition_from_ambient(&mut self) {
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

    pub(super) fn show_ambient_on_primary(&mut self) {
        if self.app.is_expanded || !self.app.config.appearance.desktop_ambient {
            return;
        }
        self.cancel_record_done_timer();
        self.cancel_toast_dismiss_timer();
        self.cancel_list_scroll_cue_timer();
        self.set_window_activatable(false);
        self.active_monitor = monitor::primary_index(&self.monitors);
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
        self.capture_backdrop_if_hidden();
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
        self.last_live_theme_sample = None;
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
        if let Some(dev) = &mut self.device {
            dev.shrink_for_hidden();
        }
    }
}
