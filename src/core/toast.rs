//! 轻量非阻塞操作 Toast 纯逻辑状态机与定位计算（零 `unsafe` / 零 `windows::`）。
//!
//! 生命周期分为三段：
//! 1. `FadeIn`（0.14s）：由主动画循环驱动柔和浮入；
//! 2. `Holding`（1.60s）：静止期返回 `animating = false`，主动画定时器立即停帧，
//!    仅依赖一次性低开销 Win32 定时器唤醒淡出；
//! 3. `FadeOut`（0.24s）：柔和淡出至 0 后自动销毁并回收窗口绘制区域。

use crate::core::layout::{PanelSide, LIST_WIDTH_DIP, RAIL_WIDTH_DIP};
use crate::core::model::RectF;

/// Toast 静止保持时长（毫秒），供一次性定时器触发淡出。
pub const TOAST_HOLD_MS: u32 = 1600;
const TOAST_FADE_IN_SEC: f32 = 0.14;
const TOAST_FADE_OUT_SEC: f32 = 0.24;
pub const TOAST_HEIGHT_DIP: f32 = 30.0;
const TOAST_MIN_WIDTH_DIP: f32 = 112.0;
const TOAST_PAD_X_DIP: f32 = 16.0;
const TOAST_SLIDE_OFFSET_DIP: f32 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToastPhase {
    FadeIn,
    Holding,
    FadeOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ToastTickOutcome {
    pub animating: bool,
    pub entered_hold: bool,
    pub dismissed: bool,
}

#[derive(Debug, Clone)]
pub struct ToastState {
    pub text: String,
    pub text_width_dip: f32,
    phase: ToastPhase,
    phase_elapsed_sec: f32,
}

impl ToastState {
    pub fn new(text: impl Into<String>, text_width_dip: f32, reduce_motion: bool) -> Self {
        Self {
            text: text.into(),
            text_width_dip: text_width_dip.max(0.0),
            phase: if reduce_motion {
                ToastPhase::Holding
            } else {
                ToastPhase::FadeIn
            },
            phase_elapsed_sec: 0.0,
        }
    }

    pub fn is_holding(&self) -> bool {
        self.phase == ToastPhase::Holding
    }

    /// 推进一帧；静止保持期返回 `animating = false` 以便主渲染定时器停帧休眠。
    pub fn tick(&mut self, dt_sec: f32, reduce_motion: bool) -> ToastTickOutcome {
        let dt = dt_sec.max(0.0);
        match self.phase {
            ToastPhase::FadeIn => {
                if reduce_motion {
                    self.phase = ToastPhase::Holding;
                    self.phase_elapsed_sec = 0.0;
                    return ToastTickOutcome {
                        animating: false,
                        entered_hold: true,
                        dismissed: false,
                    };
                }
                self.phase_elapsed_sec += dt;
                if self.phase_elapsed_sec >= TOAST_FADE_IN_SEC {
                    self.phase = ToastPhase::Holding;
                    self.phase_elapsed_sec = 0.0;
                    ToastTickOutcome {
                        animating: false,
                        entered_hold: true,
                        dismissed: false,
                    }
                } else {
                    ToastTickOutcome {
                        animating: true,
                        entered_hold: false,
                        dismissed: false,
                    }
                }
            }
            ToastPhase::Holding => ToastTickOutcome::default(),
            ToastPhase::FadeOut => {
                if reduce_motion {
                    return ToastTickOutcome {
                        animating: false,
                        entered_hold: false,
                        dismissed: true,
                    };
                }
                self.phase_elapsed_sec += dt;
                if self.phase_elapsed_sec >= TOAST_FADE_OUT_SEC {
                    ToastTickOutcome {
                        animating: false,
                        entered_hold: false,
                        dismissed: true,
                    }
                } else {
                    ToastTickOutcome {
                        animating: true,
                        entered_hold: false,
                        dismissed: false,
                    }
                }
            }
        }
    }

    /// 开始淡出；若 `reduce_motion` 开启则返回 `false` 表示应直接移除。
    pub fn begin_fade_out(&mut self, reduce_motion: bool) -> bool {
        if reduce_motion {
            return false;
        }
        self.phase = ToastPhase::FadeOut;
        self.phase_elapsed_sec = 0.0;
        true
    }

    pub fn alpha(&self, reduce_motion: bool) -> f32 {
        if reduce_motion {
            return match self.phase {
                ToastPhase::FadeOut => 0.0,
                ToastPhase::FadeIn | ToastPhase::Holding => 1.0,
            };
        }
        match self.phase {
            ToastPhase::FadeIn => {
                let t = (self.phase_elapsed_sec / TOAST_FADE_IN_SEC).clamp(0.0, 1.0);
                1.0 - (1.0 - t).powi(3)
            }
            ToastPhase::Holding => 1.0,
            ToastPhase::FadeOut => {
                let t = (self.phase_elapsed_sec / TOAST_FADE_OUT_SEC).clamp(0.0, 1.0);
                (1.0 - t).powi(2)
            }
        }
    }

    pub fn slide_y_dip(&self, reduce_motion: bool) -> f32 {
        if reduce_motion {
            return 0.0;
        }
        match self.phase {
            ToastPhase::FadeIn => {
                let t = (self.phase_elapsed_sec / TOAST_FADE_IN_SEC).clamp(0.0, 1.0);
                let ease = 1.0 - (1.0 - t).powi(3);
                TOAST_SLIDE_OFFSET_DIP * (1.0 - ease)
            }
            ToastPhase::Holding => 0.0,
            ToastPhase::FadeOut => {
                let t = (self.phase_elapsed_sec / TOAST_FADE_OUT_SEC).clamp(0.0, 1.0);
                -3.0 * t
            }
        }
    }
}

/// 计算 Toast 胶囊在主列表列安全区内的逻辑矩形（绝不侵入顶部/底部任务栏）。
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn compute_toast_rect(
    width_dip: f32,
    height_dip: f32,
    side: PanelSide,
    work_inset_top_dip: f32,
    work_inset_bottom_dip: f32,
    text_width_dip: f32,
    slide_y_dip: f32,
) -> RectF {
    compute_toast_rect_with_gap(
        width_dip,
        height_dip,
        side,
        work_inset_top_dip,
        work_inset_bottom_dip,
        text_width_dip,
        slide_y_dip,
        crate::core::layout::RAIL_LIST_GAP_DIP,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn compute_toast_rect_with_gap(
    width_dip: f32,
    height_dip: f32,
    side: PanelSide,
    work_inset_top_dip: f32,
    work_inset_bottom_dip: f32,
    text_width_dip: f32,
    slide_y_dip: f32,
    rail_list_gap_dip: f32,
) -> RectF {
    let list_x = match side {
        PanelSide::Left => RAIL_WIDTH_DIP + rail_list_gap_dip,
        PanelSide::Right => (width_dip - RAIL_WIDTH_DIP - rail_list_gap_dip - LIST_WIDTH_DIP).max(0.0),
    };
    let max_w = LIST_WIDTH_DIP.min((width_dip - 16.0).max(TOAST_MIN_WIDTH_DIP));
    let w = (text_width_dip + TOAST_PAD_X_DIP * 2.0).clamp(TOAST_MIN_WIDTH_DIP, max_w);
    let x = list_x + (LIST_WIDTH_DIP - w) * 0.5;

    let top_limit = 48.0_f32.max(work_inset_top_dip.max(0.0) + 8.0);
    let bottom_limit = (height_dip - work_inset_bottom_dip.max(0.0) - 16.0)
        .min(height_dip * 0.94);
    let base_y = (bottom_limit - TOAST_HEIGHT_DIP).max(height_dip * 0.5);
    let y = (base_y + slide_y_dip).clamp(top_limit, (bottom_limit - TOAST_HEIGHT_DIP).max(top_limit));

    RectF {
        x,
        y,
        w,
        h: TOAST_HEIGHT_DIP,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toast_transitions_fade_in_to_silent_hold_then_fade_out_to_dismiss() {
        let mut toast = ToastState::new("已复制路径", 72.0, false);
        assert!(!toast.is_holding());
        assert!(toast.alpha(false) < 0.05);

        // 淡入前半程处于动画态
        let mid = toast.tick(0.07, false);
        assert!(mid.animating);
        assert!(!mid.entered_hold);
        assert!(!mid.dismissed);
        assert!(toast.alpha(false) > 0.5);

        // 淡入完成后切入静止保持态，通知外部挂一次性定时器并停帧
        let done_in = toast.tick(0.10, false);
        assert!(!done_in.animating);
        assert!(done_in.entered_hold);
        assert!(!done_in.dismissed);
        assert!(toast.is_holding());
        assert!((toast.alpha(false) - 1.0).abs() < 1e-4);

        // 保持期间持续返回 animating = false，绝不空转渲染
        let hold = toast.tick(0.50, false);
        assert!(!hold.animating);
        assert!(!hold.entered_hold);
        assert!(!hold.dismissed);

        // 定时器触发淡出
        assert!(toast.begin_fade_out(false));
        let mid_out = toast.tick(0.12, false);
        assert!(mid_out.animating);
        assert!(!mid_out.dismissed);
        assert!(toast.alpha(false) < 0.5);

        let end_out = toast.tick(0.20, false);
        assert!(!end_out.animating);
        assert!(end_out.dismissed);
    }

    #[test]
    fn reduce_motion_toast_skips_fade_frames() {
        let mut toast = ToastState::new("Path copied", 80.0, true);
        assert!(toast.is_holding());
        assert!((toast.alpha(true) - 1.0).abs() < 1e-4);
        assert_eq!(toast.slide_y_dip(true), 0.0);
        assert!(!toast.begin_fade_out(true));
    }

    #[test]
    fn compute_toast_rect_stays_within_list_column_and_above_taskbar() {
        use crate::core::layout::RAIL_LIST_GAP_DIP;
        let left = compute_toast_rect(360.0, 900.0, PanelSide::Left, 0.0, 48.0, 90.0, 0.0);
        assert!(left.x >= RAIL_WIDTH_DIP + RAIL_LIST_GAP_DIP - 0.1);
        assert!(left.x + left.w <= RAIL_WIDTH_DIP + RAIL_LIST_GAP_DIP + LIST_WIDTH_DIP + 0.1);
        assert!(left.y + left.h <= 900.0 - 48.0 - 15.0);

        let right = compute_toast_rect(360.0, 900.0, PanelSide::Right, 0.0, 48.0, 90.0, 0.0);
        assert!(right.x + right.w <= 360.0 - RAIL_WIDTH_DIP - RAIL_LIST_GAP_DIP + 0.1);
        assert!((left.w - right.w).abs() < 0.01);
    }

    #[test]
    fn compute_toast_rect_respects_top_inset_on_short_high_dpi_viewports() {
        let extreme_short =
            compute_toast_rect(360.0, 110.0, PanelSide::Left, 60.0, 0.0, 90.0, -3.0);
        assert!(extreme_short.y >= 68.0 - 0.01);

        let cases = [
            (1080.0_f32 / 1.75, 60.0_f32, 0.0_f32),
            (1080.0 / 1.75, 0.0, 60.0),
            (1600.0 / 2.0, 48.0, 48.0),
        ];
        for (h_dip, top_in, bot_in) in cases {
            for side in [PanelSide::Left, PanelSide::Right] {
                let r = compute_toast_rect(360.0, h_dip, side, top_in, bot_in, 120.0, 0.0);
                assert!(r.y >= top_in + 8.0 - 0.01);
                assert!(r.y + r.h <= h_dip - bot_in - 16.0 + 0.01);
                assert!(r.x >= 0.0 && r.x + r.w <= 360.0 + 0.01);
            }
        }
    }
}
