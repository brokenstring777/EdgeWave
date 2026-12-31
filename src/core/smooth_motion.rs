//! M9 纯逻辑动效引擎：惯性阻尼平滑滚动（`SmoothScroll`）与弹出层进出动画（`PopoverAnim`）。
//! 严格零 `unsafe`、零 `windows::` 导入，确保核心数学与状态机可脱离 GUI 独立单测。

use crate::core::layout::PanelSide;
use crate::core::model::RectF;
use crate::core::spring::JellySpring;

/// 平滑滚动收敛吸附阈值（DIP）：差值落入该范围后精准吸附并停帧休眠。
pub const SETTLE_EPSILON_DIP: f32 = 0.05;
/// 指数阻尼收敛率（1/s）：`alpha = 1 - exp(-lambda * dt)`，帧率无关。
pub const DAMPING_LAMBDA: f32 = 18.0;

/// 弹出层进场透明度淡入时长（秒）。
pub const POPOVER_ENTER_SEC: f32 = 0.13;
/// 弹出层退场时长（秒）。
pub const POPOVER_EXIT_SEC: f32 = 0.10;
/// 弹出层进场水平滑动距离（DIP）。
pub const POPOVER_ENTER_SLIDE_DIP: f32 = 14.0;
/// 弹出层退场水平滑动距离（DIP）。
pub const POPOVER_EXIT_SLIDE_DIP: f32 = 6.0;
/// 弹出层果冻进场初速度脉冲。
const POPOVER_OPEN_KICK_VEL: f32 = 5.5;

#[inline]
fn sanitize_max(max_scroll: f32) -> f32 {
    if max_scroll.is_finite() { max_scroll.max(0.0) } else { 0.0 }
}

#[inline]
fn clamp_finite(value: f32, max_scroll: f32) -> f32 {
    if value.is_finite() { value.clamp(0.0, max_scroll) } else { 0.0 }
}

#[inline]
fn ease_out_quad(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u
}

#[inline]
fn ease_in_quad(t: f32) -> f32 {
    let u = t.clamp(0.0, 1.0);
    u * u
}

/// 帧率无关指数阻尼平滑滚动器：持续维护有限、非负的 `current` 与 `target`。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SmoothScroll {
    current: f32,
    target: f32,
}

impl SmoothScroll {
    pub fn new() -> Self { Self { current: 0.0, target: 0.0 } }
    pub fn value(&self) -> f32 { self.current }
    pub fn target(&self) -> f32 { self.target }
    pub fn is_moving(&self) -> bool { (self.target - self.current).abs() > SETTLE_EPSILON_DIP }

    /// 立即将 `current` 与 `target` 同步夹紧至 `[0.0, max_scroll.max(0.0)]`。
    pub fn snap_to(&mut self, offset: f32, max_scroll: f32) {
        let max_s = sanitize_max(max_scroll);
        let v = clamp_finite(offset, max_s);
        self.current = v;
        self.target = v;
    }

    /// 布局高度或列表条数变化时夹紧 `current` 与 `target` 到最新 `max_scroll`，不制造抖动。
    pub fn clamp_max(&mut self, max_scroll: f32) {
        let max_s = sanitize_max(max_scroll);
        self.current = clamp_finite(self.current, max_s);
        self.target = clamp_finite(self.target, max_s);
        if (self.target - self.current).abs() <= SETTLE_EPSILON_DIP {
            self.current = self.target;
        }
    }

    /// 在目标值上累加 `delta_dip` 并夹紧至 `[0.0, max_scroll]`；
    /// `reduce_motion` 为 `true` 时直接吸附 `current = target`。
    pub fn add_delta(&mut self, delta_dip: f32, max_scroll: f32, reduce_motion: bool) -> bool {
        let max_s = sanitize_max(max_scroll);
        self.current = clamp_finite(self.current, max_s);
        self.target = clamp_finite(self.target, max_s);
        let prev_target = self.target;
        let delta = if delta_dip.is_finite() { delta_dip } else { 0.0 };
        let new_target = clamp_finite(self.target + delta, max_s);
        self.target = new_target;
        if reduce_motion {
            self.current = self.target;
        }
        (new_target - prev_target).abs() > 0.01
            || (self.target - self.current).abs() > SETTLE_EPSILON_DIP
    }

    /// 将目标夹紧后平滑追踪（`reduce_motion` 为 `true` 时直接吸附）；返回是否有变化或仍在运动。
    pub fn set_target(&mut self, target: f32, max_scroll: f32, reduce_motion: bool) -> bool {
        let max_s = sanitize_max(max_scroll);
        self.current = clamp_finite(self.current, max_s);
        self.target = clamp_finite(self.target, max_s);
        let prev_target = self.target;
        let prev_current = self.current;
        let new_target = clamp_finite(target, max_s);
        self.target = new_target;
        if reduce_motion {
            self.current = self.target;
        }
        (new_target - prev_target).abs() > 0.01
            || (self.current - prev_current).abs() > 0.01
            || self.is_moving()
    }

    /// 推进一帧；收敛进入 `SETTLE_EPSILON_DIP` 后精准吸附并返回 `false` 允许停帧休眠。
    pub fn tick(&mut self, dt_sec: f32, max_scroll: f32, reduce_motion: bool) -> bool {
        self.clamp_max(max_scroll);
        if !self.is_moving() || reduce_motion {
            self.current = self.target;
            return false;
        }
        let dt = if dt_sec.is_finite() { dt_sec.clamp(0.001, 0.05) } else { 0.008 };
        let alpha = 1.0 - (-DAMPING_LAMBDA * dt).exp();
        self.current += (self.target - self.current) * alpha;
        if (self.target - self.current).abs() <= SETTLE_EPSILON_DIP {
            self.current = self.target;
            false
        } else {
            true
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PopoverTickOutcome {
    pub animating: bool,
    pub finished_closing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum PopoverPhase {
    Hidden,
    Opening { elapsed: f32, spring: JellySpring },
    Open,
    Closing { progress: f32 },
}

/// 弹出层果冻弹簧进场与干脆退场状态机：支持中途无跳变打断回弹与左右侧镜像滑动。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PopoverAnim {
    phase: PopoverPhase,
}

impl Default for PopoverAnim {
    fn default() -> Self {
        Self::new()
    }
}

impl PopoverAnim {
    pub fn new() -> Self { Self { phase: PopoverPhase::Hidden } }

    pub fn start_open(&mut self, reduce_motion: bool) {
        if reduce_motion {
            self.phase = PopoverPhase::Open;
        } else {
            let mut spring = JellySpring::new(0.0);
            spring.set_state(0.0, POPOVER_OPEN_KICK_VEL, 1.0);
            self.phase = PopoverPhase::Opening { elapsed: 0.0, spring };
        }
    }

    /// 打开或打断回弹：同文件夹处于 `Closing` 时从当前等价位置连续接续至 `Opening` 弹簧，已打开/打开中保持不闪跳。
    pub fn interrupt_or_open(&mut self, same_folder: bool, reduce_motion: bool) {
        if reduce_motion {
            self.start_open(true);
            return;
        }
        if same_folder {
            match self.phase {
                PopoverPhase::Closing { progress } => {
                    let cont = (1.0 - progress).clamp(0.0, 1.0);
                    let mut spring = JellySpring::new(cont);
                    spring.set_target(1.0, false);
                    self.phase = PopoverPhase::Opening {
                        elapsed: cont * POPOVER_ENTER_SEC,
                        spring,
                    };
                    return;
                }
                PopoverPhase::Opening { .. } | PopoverPhase::Open => return,
                PopoverPhase::Hidden => {}
            }
        }
        self.start_open(false);
    }

    /// 发起退场关闭：返回 `true` 表示进入/保持退场动画；返回 `false` 表示已隐藏或需立即关闭。
    pub fn start_close(&mut self, reduce_motion: bool) -> bool {
        match self.phase {
            PopoverPhase::Hidden => false,
            _ if reduce_motion => { self.phase = PopoverPhase::Hidden; false }
            PopoverPhase::Closing { .. } => true,
            PopoverPhase::Open => { self.phase = PopoverPhase::Closing { progress: 0.0 }; true }
            PopoverPhase::Opening { elapsed, .. } => {
                let progress = (1.0 - (elapsed / POPOVER_ENTER_SEC).clamp(0.0, 1.0)).clamp(0.0, 1.0);
                self.phase = PopoverPhase::Closing { progress };
                true
            }
        }
    }

    pub fn reset_hidden(&mut self) { self.phase = PopoverPhase::Hidden; }
    pub fn is_closing(&self) -> bool { matches!(self.phase, PopoverPhase::Closing { .. }) }
    pub fn is_animating(&self) -> bool { matches!(self.phase, PopoverPhase::Opening { .. } | PopoverPhase::Closing { .. }) }
    pub fn is_visible(&self) -> bool { !matches!(self.phase, PopoverPhase::Hidden) }

    pub fn tick(&mut self, dt_sec: f32, reduce_motion: bool) -> PopoverTickOutcome {
        let dt = if dt_sec.is_finite() { dt_sec.max(0.0) } else { 0.0 };
        match self.phase {
            PopoverPhase::Hidden | PopoverPhase::Open => PopoverTickOutcome::default(),
            PopoverPhase::Opening { elapsed, mut spring } => {
                let next_elapsed = (elapsed + dt).min(POPOVER_ENTER_SEC);
                let spring_moving = spring.tick(dt, reduce_motion);
                if reduce_motion || (!spring_moving && next_elapsed >= POPOVER_ENTER_SEC) {
                    self.phase = PopoverPhase::Open;
                    PopoverTickOutcome::default()
                } else {
                    self.phase = PopoverPhase::Opening { elapsed: next_elapsed, spring };
                    PopoverTickOutcome { animating: true, finished_closing: false }
                }
            }
            PopoverPhase::Closing { progress } => {
                let next = progress + dt / POPOVER_EXIT_SEC;
                if reduce_motion || next >= 1.0 {
                    self.phase = PopoverPhase::Hidden;
                    PopoverTickOutcome { animating: false, finished_closing: true }
                } else {
                    self.phase = PopoverPhase::Closing { progress: next };
                    PopoverTickOutcome { animating: true, finished_closing: false }
                }
            }
        }
    }

    /// 透明度曲线（`0.0..=1.0`）：采用单调 `ease_out_quad` 与 `1 - ease_in_quad` 对偶，
    /// 保证在任意进度 `p` 处按 `1 - p` 打断切换时透明度零跳变、绝不闪跳。
    pub fn alpha(&self) -> f32 {
        match self.phase {
            PopoverPhase::Hidden => 0.0,
            PopoverPhase::Opening { elapsed, .. } => ease_out_quad(elapsed / POPOVER_ENTER_SEC),
            PopoverPhase::Open => 1.0,
            PopoverPhase::Closing { progress } => (1.0 - ease_in_quad(progress)).clamp(0.0, 1.0),
        }
    }

    /// 缩放曲线：进场由果冻弹簧驱动 `0.90 -> ~1.007+ -> 1.0`，退场 `ease_in_quad` 从 `1.0 -> 0.95`。
    pub fn scale(&self) -> f32 {
        match self.phase {
            PopoverPhase::Hidden => 0.90,
            PopoverPhase::Opening { spring, .. } => 0.90 + 0.10 * spring.value(),
            PopoverPhase::Open => 1.0,
            PopoverPhase::Closing { progress } => 1.0 - 0.05 * ease_in_quad(progress),
        }
    }

    /// 水平滑动偏移（DIP）：左侧面板进场由弹簧从 `-14 -> 0` 弹性回正、退场 `0 -> -6`；右侧面板严格镜像反转。
    pub fn slide_x_dip(&self, side: PanelSide) -> f32 {
        match self.phase {
            PopoverPhase::Hidden | PopoverPhase::Open => 0.0,
            PopoverPhase::Opening { spring, .. } => {
                -side.dir() * POPOVER_ENTER_SLIDE_DIP * (1.0 - spring.value())
            }
            PopoverPhase::Closing { progress } => {
                -side.dir() * POPOVER_EXIT_SLIDE_DIP * ease_in_quad(progress)
            }
        }
    }
}

/// 以 `(cx, cy)` 为缩放中心叠加水平平移 `slide_x` 变换矩形，
/// 与 Direct2D `popover_transform` 数学完全一致，保证 D3D11 折射透镜与 D2D 前景像素级锁步。
pub fn transform_rect_around(rect: RectF, cx: f32, cy: f32, scale: f32, slide_x: f32) -> RectF {
    let s = if scale.is_finite() { scale.max(0.0) } else { 1.0 };
    let dx = if slide_x.is_finite() { slide_x } else { 0.0 };
    RectF {
        x: cx + (rect.x - cx) * s + dx,
        y: cy + (rect.y - cy) * s,
        w: rect.w * s,
        h: rect.h * s,
    }
}

#[cfg(test)]
mod tests;
