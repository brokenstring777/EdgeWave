use super::{WindowHost, WM_APP_WAKE};
use crate::core::music::{MusicCommand, PlaybackStatus};
use crate::core::power_mode::RuntimePowerTier;
use crate::core::spectrum::{SpectrumRenderState, SPECTRUM_BANDS};
use crate::platform::audio_loopback::AudioLoopbackHandle;
use crate::platform::smtc::SmtcHandle;
use std::time::{Duration, Instant};

const AUDIO_PAUSE_DECAY_MAX: Duration = Duration::from_millis(2000);
/// 静止展开态音乐丝带刷新节流间隔（避免 120 Hz 空刷整窗）。
///
/// 取 29 ms 而非 33 ms：Windows 系统定时器节拍为 15.625 ms，33 ms 会被量化到
/// `3 x 15.625 = 46.8 ms`（实际约 21 Hz 掉速）；29 ms 落在 2 个节拍内（31.25 ms，约 32 Hz）。
pub(super) const SPECTRUM_RENDER_INTERVAL: Duration = Duration::from_millis(29);

impl WindowHost {
    /// 按需拉起 SMTC 音乐服务：仅当音乐功能启用且尚未启动时才创建，返回本次是否新启动
    /// （隐藏冷启动不预热 WinRT `Media_Control`，首次展开面板时才启动 `edgewave-smtc` 线程）。
    pub(super) fn ensure_music_service_started(&mut self) -> bool {
        if !self.app.config.music.enabled || self.smtc.is_some() {
            return false;
        }
        self.smtc = Some(SmtcHandle::spawn(
            self.hwnd.0 as isize,
            WM_APP_WAKE,
            self.event_tx.clone(),
            self.app.config.music.clone(),
        ));
        true
    }

    pub(super) fn sync_music_service(&mut self) {
        if self.app.config.music.enabled {
            // 隐藏态且此前从未启动过 SMTC 时不拉起 WinRT：避免配置热重载在隐藏态提前初始化。
            if self.smtc.is_some() || self.app.is_visible() {
                if let Some(handle) = &self.smtc {
                    handle.update_config(self.app.config.music.clone());
                } else {
                    self.smtc = Some(SmtcHandle::spawn(
                        self.hwnd.0 as isize,
                        WM_APP_WAKE,
                        self.event_tx.clone(),
                        self.app.config.music.clone(),
                    ));
                }
            }
        } else {
            self.stop_music_service();
            self.bitmaps.invalidate_music_cover();
            self.app.music_cover = None;
        }
        self.sync_audio_loopback();
    }

    pub(super) fn stop_music_service(&mut self) {
        self.stop_audio_loopback();
        if let Some(mut handle) = self.smtc.take() {
            handle.shutdown();
        }
    }

    pub(super) fn send_music_command(&mut self, command: MusicCommand) {
        if let Some(handle) = &self.smtc {
            handle.send_command(command);
        }
    }

    pub(super) fn refresh_music_sessions(&self) {
        if let Some(handle) = &self.smtc {
            handle.refresh_sessions();
        }
    }

    fn spectrum_feature_allowed(&self) -> bool {
        self.app.config.music.enabled
            && self.app.config.music.spectrum_enabled
            && self.app.is_expanded
            && !self.app.is_ambient
            && !self.app.glass_style.reduce_motion
            && self.app.power_tier != RuntimePowerTier::EnergySaver
    }

    /// 根据面板可见态、播放状态、节能模式与减弱动效按需启停 WASAPI 回环线程。
    pub(super) fn sync_audio_loopback(&mut self) {
        if !self.spectrum_feature_allowed() || self.audio_loopback_degraded {
            self.stop_audio_loopback();
            return;
        }
        let Some(status) = self.app.music.visible_snapshot().map(|s| s.status) else {
            self.stop_audio_loopback();
            return;
        };

        match status {
            PlaybackStatus::Playing => {
                self.spectrum_pause_since = None;
                if self.audio_loopback.is_none() {
                    self.audio_loopback = Some(AudioLoopbackHandle::spawn());
                    self.spectrum_render.ribbon_active = true;
                    self.spectrum_last_render = None;
                }
                self.request_frame();
            }
            PlaybackStatus::Paused | PlaybackStatus::Stopped => {
                // 暂停/停止后最多继续喂零衰减 2 秒；一旦收敛或已停采，彻底关闭采集并停帧。
                let running = self.audio_loopback.is_some();
                let has_energy = self.spectrum_render.is_visible_wave();
                if running && has_energy {
                    let since = *self.spectrum_pause_since.get_or_insert_with(Instant::now);
                    if since.elapsed() >= AUDIO_PAUSE_DECAY_MAX {
                        self.stop_audio_loopback();
                    } else {
                        self.request_frame();
                    }
                } else {
                    self.stop_audio_loopback();
                }
            }
            PlaybackStatus::Closed | PlaybackStatus::Unknown => {
                self.stop_audio_loopback();
            }
        }
    }

    pub(super) fn stop_audio_loopback(&mut self) {
        if let Some(mut handle) = self.audio_loopback.take() {
            handle.shutdown();
        }
        self.spectrum_pause_since = None;
        self.spectrum_last_render = None;
        self.spectrum_render = SpectrumRenderState::default();
    }

    /// 帧循环中拉取最新频谱快照、平滑交互让渡系数并决定是否到达 30 Hz 刷新拍点。
    /// 返回 `(still_animating, due_for_render)`。
    pub(super) fn tick_music_spectrum(&mut self, dt_sec: f32) -> (bool, bool) {
        if !self.spectrum_feature_allowed() {
            if self.audio_loopback.is_some() || self.spectrum_render.ribbon_active {
                self.stop_audio_loopback();
                return (false, true);
            }
            return (false, false);
        }
        if self.app.layout.music_strip.is_none() {
            return (false, false);
        }
        let Some(handle) = self.audio_loopback.as_ref() else {
            return (false, false);
        };

        let prev_visible = self.spectrum_render.is_visible_wave();
        if let Some(snap) = handle.try_read_snapshot() {
            if snap.degraded {
                self.audio_loopback_degraded = true;
                self.stop_audio_loopback();
                return (false, prev_visible);
            }
            self.spectrum_render.bands = snap.bands;
            self.spectrum_render.ribbon_active = snap.active;
        }

        // 交互视觉让渡：字母轨滑选或拖拽重排时，丝带平滑压低振幅至 30%、不透明度降至 40%。
        let ducking = self.app.wave.is_scrubbing || self.app.drag.is_active();
        let target_amp = if ducking { 0.30 } else { 1.0 };
        let target_alpha = if ducking { 0.40 } else { 1.0 };
        let k = 1.0 - (-12.0 * dt_sec.clamp(0.001, 0.05)).exp();
        self.spectrum_render.amp_scale += (target_amp - self.spectrum_render.amp_scale) * k;
        self.spectrum_render.alpha_scale += (target_alpha - self.spectrum_render.alpha_scale) * k;

        let status = self.app.music.visible_snapshot().map(|s| s.status);
        match status {
            Some(PlaybackStatus::Playing) => {
                self.spectrum_pause_since = None;
            }
            Some(PlaybackStatus::Paused | PlaybackStatus::Stopped) => {
                let since = *self.spectrum_pause_since.get_or_insert_with(Instant::now);
                let settled = crate::core::spectrum::SpectrumSnapshot {
                    bands: self.spectrum_render.bands,
                    active: self.spectrum_render.ribbon_active,
                    degraded: false,
                }
                .is_settled();
                if settled || since.elapsed() >= AUDIO_PAUSE_DECAY_MAX {
                    self.stop_audio_loopback();
                    return (false, prev_visible);
                }
            }
            _ => {
                self.stop_audio_loopback();
                return (false, prev_visible);
            }
        }

        let now = Instant::now();
        let next_visible = self.spectrum_render.is_visible_wave();
        let due = if next_visible != prev_visible {
            true
        } else if next_visible {
            self.spectrum_last_render
                .is_none_or(|last| now.duration_since(last) >= SPECTRUM_RENDER_INTERVAL)
        } else {
            false
        };
        (true, due)
    }

    pub(super) fn mark_spectrum_rendered(&mut self) {
        if self.audio_loopback.is_some() {
            self.spectrum_last_render = Some(Instant::now());
        }
    }

    /// 当用户手动切换配置重新开启频谱时，允许重新尝试初始化 WASAPI（避免永久锁死在旧降级状态）。
    pub(super) fn reset_audio_loopback_degraded_if_reenabled(
        &mut self,
        prev_enabled: bool,
        next_enabled: bool,
    ) {
        if next_enabled && !prev_enabled {
            self.audio_loopback_degraded = false;
            self.spectrum_render.bands = [0.0; SPECTRUM_BANDS];
        }
    }
}
