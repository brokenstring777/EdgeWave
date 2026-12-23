//! D1 微交互纯逻辑：字母轨滑选悬浮气泡与主列表滚动位置指示条。
//! 纯 Rust 逻辑，仅负责状态机、透明度与几何计算，不触碰任何平台调用。

use crate::core::layout::{clamp_rail_wave_offset, PanelSide};
use crate::core::model::RectF;
use crate::core::wave_physics::{RAIL_COUNT, RAIL_LABELS};

pub const RAIL_BUBBLE_DIAMETER_DIP: f32 = 36.0;
pub const RAIL_BUBBLE_RADIUS_DIP: f32 = 18.0;
pub const RAIL_BUBBLE_OFFSET_DIP: f32 = 30.0;
pub const RAIL_BUBBLE_FADE_IN_SEC: f32 = 0.10;
pub const RAIL_BUBBLE_FADE_OUT_SEC: f32 = 0.14;
pub const RAIL_BUBBLE_MIN_ALPHA: f32 = 0.01;
const RAIL_BUBBLE_EDGE_MARGIN_DIP: f32 = 4.0;

pub const LIST_SCROLL_CUE_HOLD_MS: u32 = 2000;
pub const LIST_SCROLL_CUE_FADE_IN_SEC: f32 = 0.10;
pub const LIST_SCROLL_CUE_FADE_OUT_SEC: f32 = 0.25;
pub const LIST_SCROLL_CUE_WIDTH_DIP: f32 = 2.5;
pub const LIST_SCROLL_CUE_RADIUS_DIP: f32 = 1.25;
const LIST_SCROLL_CUE_INSET_DIP: f32 = 2.0;
const LIST_SCROLL_CUE_TRACK_INSET_Y_DIP: f32 = 6.0;
const LIST_SCROLL_CUE_MIN_THUMB_DIP: f32 = 20.0;
const LIST_SCROLL_ACTIVE_EPS: f32 = 0.5;

/// 激活槽位对应的轨道标签（`★`、`A`–`Z`、`#`）。
pub fn rail_bubble_label(slot: usize) -> &'static str {
    RAIL_LABELS[slot.min(RAIL_COUNT - 1)]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RailBubbleTickOutcome {
    pub animating: bool,
    pub changed: bool,
}

/// 悬浮大字母气泡：按固定速率淡入/淡出，重入时从当前 alpha 连续过渡。
#[derive(Debug, Clone)]
pub struct RailBubbleState {
    alpha: f32,
    label: &'static str,
}

impl Default for RailBubbleState {
    fn default() -> Self {
        Self::new()
    }
}

impl RailBubbleState {
    pub fn new() -> Self {
        Self {
            alpha: 0.0,
            label: RAIL_LABELS[0],
        }
    }

    pub fn alpha(&self) -> f32 {
        self.alpha
    }

    pub fn label(&self) -> &'static str {
        self.label
    }

    #[cfg(test)]
    pub fn is_visible(&self) -> bool {
        self.alpha > RAIL_BUBBLE_MIN_ALPHA
    }

    pub fn reset(&mut self) {
        self.alpha = 0.0;
    }

    /// `active` 由面板展开态、非欣赏态、无右键菜单与 `wave.is_scrubbing` 共同决定。
    pub fn tick(
        &mut self,
        dt_sec: f32,
        active: bool,
        label: &'static str,
        reduce_motion: bool,
    ) -> RailBubbleTickOutcome {
        let old_alpha = self.alpha;
        if active {
            self.label = label;
        }
        if reduce_motion {
            self.alpha = if active { 1.0 } else { 0.0 };
        } else {
            let dt = dt_sec.max(0.0);
            if active {
                self.alpha = (self.alpha + dt / RAIL_BUBBLE_FADE_IN_SEC).min(1.0);
            } else {
                self.alpha = (self.alpha - dt / RAIL_BUBBLE_FADE_OUT_SEC).max(0.0);
            }
        }
        let animating = if active {
            self.alpha < 1.0
        } else {
            self.alpha > 0.0
        };
        RailBubbleTickOutcome {
            animating,
            changed: (self.alpha - old_alpha).abs() > f32::EPSILON,
        }
    }
}

/// 计算 36×36 DIP 圆形气泡矩形：跟随激活槽位中心、同步轨道波浪位移，
/// 左右面板镜像偏移，并夹紧在窗口水平与 `rail_rect`/窗口垂直安全区内。
pub fn compute_rail_bubble_rect(
    rail_rect: RectF,
    slot_center_y: f32,
    active_wave_offset: f32,
    side: PanelSide,
    width_dip: f32,
    height_dip: f32,
) -> RectF {
    let rail_cx = rail_rect.x + rail_rect.w * 0.5;
    let desired_cx = rail_cx
        + clamp_rail_wave_offset(active_wave_offset)
        + side.dir() * RAIL_BUBBLE_OFFSET_DIP;
    let width = width_dip.max(RAIL_BUBBLE_DIAMETER_DIP);
    let margin = RAIL_BUBBLE_EDGE_MARGIN_DIP
        .min(((width - RAIL_BUBBLE_DIAMETER_DIP) * 0.5).max(0.0));
    let min_cx = RAIL_BUBBLE_RADIUS_DIP + margin;
    let max_cx = (width - RAIL_BUBBLE_RADIUS_DIP - margin).max(min_cx);
    let cx = desired_cx.clamp(min_cx, max_cx);

    let vertical_top = rail_rect.y.max(0.0);
    let vertical_bottom = (rail_rect.y + rail_rect.h)
        .min(height_dip.max(0.0))
        .max(vertical_top);
    let cy = if vertical_bottom - vertical_top >= RAIL_BUBBLE_DIAMETER_DIP {
        slot_center_y.clamp(
            vertical_top + RAIL_BUBBLE_RADIUS_DIP,
            vertical_bottom - RAIL_BUBBLE_RADIUS_DIP,
        )
    } else {
        (vertical_top + vertical_bottom) * 0.5
    };
    RectF {
        x: cx - RAIL_BUBBLE_RADIUS_DIP,
        y: cy - RAIL_BUBBLE_RADIUS_DIP,
        w: RAIL_BUBBLE_DIAMETER_DIP,
        h: RAIL_BUBBLE_DIAMETER_DIP,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListScrollCuePhase {
    Hidden,
    FadeIn,
    Holding,
    FadeOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ListScrollCueTickOutcome {
    pub animating: bool,
    pub entered_hold: bool,
    pub dismissed: bool,
}

/// 主列表滚动指示条状态机；`Holding` 由一次性定时器负责 2000ms 到期唤醒。
#[derive(Debug, Clone)]
pub struct ListScrollCueState {
    phase: ListScrollCuePhase,
    phase_elapsed_sec: f32,
}

impl Default for ListScrollCueState {
    fn default() -> Self {
        Self::new()
    }
}

impl ListScrollCueState {
    pub fn new() -> Self {
        Self {
            phase: ListScrollCuePhase::Hidden,
            phase_elapsed_sec: 0.0,
        }
    }

    #[cfg(test)]
    pub fn phase(&self) -> ListScrollCuePhase {
        self.phase
    }

    pub fn is_hidden(&self) -> bool {
        self.phase == ListScrollCuePhase::Hidden
    }

    #[cfg(test)]
    pub fn is_holding(&self) -> bool {
        self.phase == ListScrollCuePhase::Holding
    }

    pub fn cancel(&mut self) {
        self.phase = ListScrollCuePhase::Hidden;
        self.phase_elapsed_sec = 0.0;
    }

    pub fn alpha(&self, reduce_motion: bool) -> f32 {
        if reduce_motion {
            return match self.phase {
                ListScrollCuePhase::Hidden | ListScrollCuePhase::FadeOut => 0.0,
                ListScrollCuePhase::FadeIn | ListScrollCuePhase::Holding => 1.0,
            };
        }
        match self.phase {
            ListScrollCuePhase::Hidden => 0.0,
            ListScrollCuePhase::FadeIn => {
                let t = (self.phase_elapsed_sec / LIST_SCROLL_CUE_FADE_IN_SEC).clamp(0.0, 1.0);
                1.0 - (1.0 - t).powi(3)
            }
            ListScrollCuePhase::Holding => 1.0,
            ListScrollCuePhase::FadeOut => {
                let t = (self.phase_elapsed_sec / LIST_SCROLL_CUE_FADE_OUT_SEC).clamp(0.0, 1.0);
                (1.0 - t).powi(2)
            }
        }
    }

    /// 主列表滚动位置实际变化时调用。返回 `true` 表示需立即（重新）挂载 2000ms 定时器；
    /// 非减少动态效果且尚未进入 `Holding` 时，由后续动画帧进入保持期后再挂载。
    pub fn note_scroll(&mut self, max_scroll: f32, reduce_motion: bool) -> bool {
        if max_scroll <= LIST_SCROLL_ACTIVE_EPS {
            self.cancel();
            return false;
        }
        if reduce_motion {
            self.phase = ListScrollCuePhase::Holding;
            self.phase_elapsed_sec = 0.0;
            return true;
        }
        match self.phase {
            ListScrollCuePhase::Hidden => {
                self.phase = ListScrollCuePhase::FadeIn;
                self.phase_elapsed_sec = 0.0;
                false
            }
            ListScrollCuePhase::FadeIn => false,
            ListScrollCuePhase::Holding => {
                self.phase_elapsed_sec = 0.0;
                true
            }
            ListScrollCuePhase::FadeOut => {
                let current = self.alpha(false);
                let t_in = 1.0 - (1.0 - current).max(0.0).cbrt();
                self.phase = ListScrollCuePhase::FadeIn;
                self.phase_elapsed_sec = t_in * LIST_SCROLL_CUE_FADE_IN_SEC;
                false
            }
        }
    }

    /// 推进一帧；`Holding` 返回 `animating = false` 让主渲染定时器立即停帧。
    pub fn tick(&mut self, dt_sec: f32, reduce_motion: bool) -> ListScrollCueTickOutcome {
        if reduce_motion {
            return match self.phase {
                ListScrollCuePhase::Hidden | ListScrollCuePhase::Holding => {
                    ListScrollCueTickOutcome::default()
                }
                ListScrollCuePhase::FadeIn => {
                    self.phase = ListScrollCuePhase::Holding;
                    self.phase_elapsed_sec = 0.0;
                    ListScrollCueTickOutcome {
                        entered_hold: true,
                        ..Default::default()
                    }
                }
                ListScrollCuePhase::FadeOut => {
                    self.phase = ListScrollCuePhase::Hidden;
                    self.phase_elapsed_sec = 0.0;
                    ListScrollCueTickOutcome {
                        dismissed: true,
                        ..Default::default()
                    }
                }
            };
        }
        let dt = dt_sec.max(0.0);
        match self.phase {
            ListScrollCuePhase::Hidden => ListScrollCueTickOutcome::default(),
            ListScrollCuePhase::FadeIn => {
                self.phase_elapsed_sec += dt;
                if self.phase_elapsed_sec >= LIST_SCROLL_CUE_FADE_IN_SEC {
                    self.phase = ListScrollCuePhase::Holding;
                    self.phase_elapsed_sec = 0.0;
                    ListScrollCueTickOutcome {
                        entered_hold: true,
                        ..Default::default()
                    }
                } else {
                    ListScrollCueTickOutcome {
                        animating: true,
                        ..Default::default()
                    }
                }
            }
            ListScrollCuePhase::Holding => ListScrollCueTickOutcome::default(),
            ListScrollCuePhase::FadeOut => {
                self.phase_elapsed_sec += dt;
                if self.phase_elapsed_sec >= LIST_SCROLL_CUE_FADE_OUT_SEC {
                    self.phase = ListScrollCuePhase::Hidden;
                    self.phase_elapsed_sec = 0.0;
                    ListScrollCueTickOutcome {
                        dismissed: true,
                        ..Default::default()
                    }
                } else {
                    ListScrollCueTickOutcome {
                        animating: true,
                        ..Default::default()
                    }
                }
            }
        }
    }

    /// 2000ms 保持到期触发；返回 `true` 表示需要动画帧淡出，`false` 表示应直接隐藏。
    pub fn begin_fade_out(&mut self, reduce_motion: bool) -> bool {
        match self.phase {
            ListScrollCuePhase::Hidden => false,
            ListScrollCuePhase::Holding => {
                self.phase_elapsed_sec = 0.0;
                if reduce_motion {
                    self.phase = ListScrollCuePhase::Hidden;
                    false
                } else {
                    self.phase = ListScrollCuePhase::FadeOut;
                    true
                }
            }
            ListScrollCuePhase::FadeIn => {
                if reduce_motion {
                    self.cancel();
                    false
                } else {
                    let current = self.alpha(false);
                    let t_out = 1.0 - current.max(0.0).sqrt();
                    self.phase = ListScrollCuePhase::FadeOut;
                    self.phase_elapsed_sec = t_out * LIST_SCROLL_CUE_FADE_OUT_SEC;
                    true
                }
            }
            ListScrollCuePhase::FadeOut => true,
        }
    }
}

/// 计算主列表指示条滑块矩形：宽 2.5 DIP、圆角 1.25 DIP，置于远离字母轨的内缘，
/// 高度按视口占内容总高比例夹紧在 `20..=track_h`，位置随滚动比例线性移动。
pub fn compute_list_scroll_cue_rect(
    clip: RectF,
    side: PanelSide,
    scroll_offset: f32,
    max_scroll: f32,
) -> Option<RectF> {
    if max_scroll <= LIST_SCROLL_ACTIVE_EPS || clip.w <= 0.0 || clip.h <= 0.0 {
        return None;
    }
    let track_inset = LIST_SCROLL_CUE_TRACK_INSET_Y_DIP
        .min(((clip.h - LIST_SCROLL_CUE_MIN_THUMB_DIP) * 0.5).max(0.0));
    let track_top = clip.y + track_inset;
    let track_h = (clip.h - track_inset * 2.0).max(1.0);
    let min_thumb = LIST_SCROLL_CUE_MIN_THUMB_DIP.min(track_h);
    let total_h = clip.h + max_scroll;
    let thumb_h = ((clip.h / total_h) * track_h).clamp(min_thumb, track_h);
    let ratio = (scroll_offset / max_scroll).clamp(0.0, 1.0);
    let y = track_top + (track_h - thumb_h) * ratio;
    let x = match side {
        PanelSide::Left => clip.x + clip.w - LIST_SCROLL_CUE_INSET_DIP - LIST_SCROLL_CUE_WIDTH_DIP,
        PanelSide::Right => clip.x + LIST_SCROLL_CUE_INSET_DIP,
    };
    Some(RectF {
        x,
        y,
        w: LIST_SCROLL_CUE_WIDTH_DIP,
        h: thumb_h,
    })
}

#[cfg(test)]
mod tests;
