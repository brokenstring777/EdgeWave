//! 动态壁纸色相迟滞、瞬态黑帧保底与轮询退避状态机。

use super::oklch::{circular_hue_diff_deg, oklab_distance, srgb_u8_to_oklch};
use super::{decide_light_theme, EdgeThemeMetrics};

const HUE_SAME_FAMILY_DEG: f32 = 18.0;
const HUE_PENDING_MATCH_DEG: f32 = 22.0;
const HUE_DOMINANCE_RATIO: f32 = 1.25;
const HUE_STABLE_TICKS: u8 = 2;
const NEUTRAL_STABLE_TICKS: u8 = 2;
const MICRO_DELTA_E: f32 = 0.035;
const MAX_TRANSIENT_BLACK_STREAK: u32 = 6;
const BACKOFF_MEDIUM_STREAK: u32 = 3;
const BACKOFF_SLOW_STREAK: u32 = 6;
const SCORE_EPS: f32 = 1e-6;

/// 动态壁纸采样轮询健康档位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DynamicPollHealth {
    #[default]
    Normal,
    BackoffMedium,
    BackoffSlow,
}

/// 按动态壁纸轮询健康档位计算实际轮询间隔（毫秒）。
pub fn adjusted_dynamic_poll_interval_ms(base_ms: u32, health: DynamicPollHealth) -> u32 {
    match health {
        DynamicPollHealth::Normal => base_ms,
        DynamicPollHealth::BackoffMedium => base_ms.max(3000),
        DynamicPollHealth::BackoffSlow => base_ms.max(8000),
    }
}

/// 判断最近一次实时折射窄条采样是否仍足够新鲜，可用于跳过冗余 WorkerW 抓帧。
pub fn is_live_thumb_fresh(elapsed_ms: u64, live_interval_ms: u64) -> bool {
    live_interval_ms > 0 && elapsed_ms <= live_interval_ms.saturating_mul(2).max(1500)
}

/// 稳定器单次观测输入。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemeStabilizeInput {
    pub metrics: Option<EdgeThemeMetrics>,
    pub is_dynamic: bool,
    pub fallback_is_light: bool,
    pub fallback_accent: Option<[u8; 3]>,
}

/// 稳定器单次观测输出。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeStabilizeOutput {
    pub is_light: bool,
    pub accent_rgb: Option<[u8; 3]>,
    pub used_fallback: bool,
    pub retained_previous: bool,
    pub poll_health: DynamicPollHealth,
}

/// 动态壁纸取色迟滞与黑帧容错状态机。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WallpaperThemeStabilizer {
    has_valid_sample: bool,
    committed_is_light: Option<bool>,
    committed_accent: Option<[u8; 3]>,
    pending_hue_deg: Option<f32>,
    pending_streak: u8,
    neutral_streak: u8,
    black_frame_streak: u32,
}

impl WallpaperThemeStabilizer {
    pub fn new() -> Self {
        Self::default()
    }

    /// 清理候选切换与黑帧计数等瞬态状态，保留已提交的历史主题。
    pub fn reset_transient(&mut self) {
        self.pending_hue_deg = None;
        self.pending_streak = 0;
        self.neutral_streak = 0;
        self.black_frame_streak = 0;
    }

    /// 提交一次壁纸采样结果并返回防抖、保底后的稳定主题状态。
    pub fn observe(&mut self, input: ThemeStabilizeInput) -> ThemeStabilizeOutput {
        match input.metrics {
            Some(metrics) => self.observe_valid(metrics, input.is_dynamic),
            None => self.observe_missing(input),
        }
    }

    fn clear_pending(&mut self) {
        self.pending_hue_deg = None;
        self.pending_streak = 0;
        self.neutral_streak = 0;
    }

    fn observe_valid(&mut self, metrics: EdgeThemeMetrics, is_dynamic: bool) -> ThemeStabilizeOutput {
        self.black_frame_streak = 0;
        let is_first_sample = self.committed_is_light.is_none();
        let next_is_light = decide_light_theme(metrics.luminance, self.committed_is_light);
        self.committed_is_light = Some(next_is_light);
        self.has_valid_sample = true;

        if !is_dynamic || is_first_sample {
            self.committed_accent = metrics.accent_rgb;
            self.clear_pending();
        } else {
            self.update_dynamic_accent(metrics);
        }

        ThemeStabilizeOutput {
            is_light: next_is_light,
            accent_rgb: self.committed_accent,
            used_fallback: false,
            retained_previous: false,
            poll_health: DynamicPollHealth::Normal,
        }
    }

    fn update_dynamic_accent(&mut self, metrics: EdgeThemeMetrics) {
        match (metrics.accent_rgb, self.committed_accent) {
            (Some(cand), Some(cur)) => {
                self.neutral_streak = 0;
                let cand_hue = srgb_u8_to_oklch(cand).h_deg;
                let cur_hue = srgb_u8_to_oklch(cur).h_deg;
                let dh = circular_hue_diff_deg(cand_hue, cur_hue);
                if dh <= HUE_SAME_FAMILY_DEG {
                    self.pending_hue_deg = None;
                    self.pending_streak = 0;
                    if oklab_distance(cand, cur) >= MICRO_DELTA_E {
                        self.committed_accent = Some(cand);
                    }
                } else {
                    let new_score = metrics.hue_profile.score_at_hue(cand_hue);
                    let old_score = metrics.hue_profile.score_at_hue(cur_hue);
                    if old_score <= SCORE_EPS || new_score >= old_score * HUE_DOMINANCE_RATIO {
                        self.advance_pending_hue(cand_hue, cand);
                    } else {
                        self.pending_hue_deg = None;
                        self.pending_streak = 0;
                    }
                }
            }
            (Some(cand), None) => {
                self.neutral_streak = 0;
                let cand_hue = srgb_u8_to_oklch(cand).h_deg;
                self.advance_pending_hue(cand_hue, cand);
            }
            (None, Some(_)) => {
                self.pending_hue_deg = None;
                self.pending_streak = 0;
                self.neutral_streak = self.neutral_streak.saturating_add(1);
                if self.neutral_streak >= NEUTRAL_STABLE_TICKS {
                    self.committed_accent = None;
                    self.neutral_streak = 0;
                }
            }
            (None, None) => {
                self.clear_pending();
            }
        }
    }

    fn advance_pending_hue(&mut self, cand_hue: f32, cand: [u8; 3]) {
        let same_pending = self
            .pending_hue_deg
            .is_some_and(|ph| circular_hue_diff_deg(cand_hue, ph) <= HUE_PENDING_MATCH_DEG);
        if same_pending {
            self.pending_streak = self.pending_streak.saturating_add(1);
        } else {
            self.pending_hue_deg = Some(cand_hue);
            self.pending_streak = 1;
        }
        if self.pending_streak >= HUE_STABLE_TICKS {
            self.committed_accent = Some(cand);
            self.pending_hue_deg = None;
            self.pending_streak = 0;
        }
    }

    fn observe_missing(&mut self, input: ThemeStabilizeInput) -> ThemeStabilizeOutput {
        if !input.is_dynamic {
            return ThemeStabilizeOutput {
                is_light: input.fallback_is_light,
                accent_rgb: input.fallback_accent,
                used_fallback: true,
                retained_previous: false,
                poll_health: DynamicPollHealth::Normal,
            };
        }

        self.black_frame_streak = self.black_frame_streak.saturating_add(1);
        let poll_health = if self.black_frame_streak >= BACKOFF_SLOW_STREAK {
            DynamicPollHealth::BackoffSlow
        } else if self.black_frame_streak >= BACKOFF_MEDIUM_STREAK {
            DynamicPollHealth::BackoffMedium
        } else {
            DynamicPollHealth::Normal
        };

        if self.has_valid_sample && self.black_frame_streak < MAX_TRANSIENT_BLACK_STREAK {
            return ThemeStabilizeOutput {
                is_light: self.committed_is_light.unwrap_or(input.fallback_is_light),
                accent_rgb: self.committed_accent,
                used_fallback: false,
                retained_previous: true,
                poll_health,
            };
        }

        ThemeStabilizeOutput {
            is_light: input.fallback_is_light,
            accent_rgb: input.fallback_accent,
            used_fallback: true,
            retained_previous: false,
            poll_health,
        }
    }
}
