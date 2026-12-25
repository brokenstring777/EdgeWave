//! M9 纯逻辑动效引擎：惯性阻尼平滑滚动（`SmoothScroll`）与弹出层进出动画（`PopoverAnim`）。
//! 严格零 `unsafe`、零 `windows::` 导入，确保核心数学与状态机可脱离 GUI 独立单测。

use crate::core::layout::PanelSide;
use crate::core::model::RectF;

/// 平滑滚动收敛吸附阈值（DIP）：差值落入该范围后精准吸附并停帧休眠。
pub const SETTLE_EPSILON_DIP: f32 = 0.05;
/// 指数阻尼收敛率（1/s）：`alpha = 1 - exp(-lambda * dt)`，帧率无关。
pub const DAMPING_LAMBDA: f32 = 18.0;

/// 弹出层进场时长（秒）。
pub const POPOVER_ENTER_SEC: f32 = 0.13;
/// 弹出层退场时长（秒）。
pub const POPOVER_EXIT_SEC: f32 = 0.10;
/// 弹出层进场水平滑动距离（DIP）。
pub const POPOVER_ENTER_SLIDE_DIP: f32 = 8.0;
/// 弹出层退场水平滑动距离（DIP）。
pub const POPOVER_EXIT_SLIDE_DIP: f32 = 6.0;

#[inline]
fn sanitize_max(max_scroll: f32) -> f32 {
    if max_scroll.is_finite() { max_scroll.max(0.0) } else { 0.0 }
}

#[inline]
fn clamp_finite(value: f32, max_scroll: f32) -> f32 {
    if value.is_finite() { value.clamp(0.0, max_scroll) } else { 0.0 }
}

#[inline]
fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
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
    Opening { progress: f32 },
    Open,
    Closing { progress: f32 },
}

/// 弹出层丝滑进出动画状态机：支持中途无跳变打断回弹与左右侧镜像滑动。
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
        self.phase = if reduce_motion { PopoverPhase::Open } else { PopoverPhase::Opening { progress: 0.0 } };
    }

    /// 打开或打断回弹：同文件夹处于 `Closing` 时从等价进度平滑回弹，已打开/打开中保持不闪跳。
    pub fn interrupt_or_open(&mut self, same_folder: bool, reduce_motion: bool) {
        if reduce_motion {
            self.start_open(true);
            return;
        }
        if same_folder {
            match self.phase {
                PopoverPhase::Closing { progress } => {
                    self.phase = PopoverPhase::Opening { progress: (1.0 - progress).clamp(0.0, 1.0) };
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
            PopoverPhase::Opening { progress } => {
                self.phase = PopoverPhase::Closing { progress: (1.0 - progress).clamp(0.0, 1.0) };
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
            PopoverPhase::Opening { progress } => {
                let next = progress + dt / POPOVER_ENTER_SEC;
                if reduce_motion || next >= 1.0 {
                    self.phase = PopoverPhase::Open;
                    PopoverTickOutcome::default()
                } else {
                    self.phase = PopoverPhase::Opening { progress: next };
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

    /// 透明度曲线（`0.0..=1.0`）：采用 `ease_out_quad` 与 `1 - ease_in_quad` 对偶，
    /// 保证在任意进度 `p` 处按 `1 - p` 打断切换时透明度零跳变。
    pub fn alpha(&self) -> f32 {
        match self.phase {
            PopoverPhase::Hidden => 0.0,
            PopoverPhase::Opening { progress } => ease_out_quad(progress),
            PopoverPhase::Open => 1.0,
            PopoverPhase::Closing { progress } => (1.0 - ease_in_quad(progress)).clamp(0.0, 1.0),
        }
    }

    /// 缩放曲线：进场 `ease_out_cubic` 从 `0.95 -> 1.0`，退场 `ease_in_quad` 从 `1.0 -> 0.96`。
    pub fn scale(&self) -> f32 {
        match self.phase {
            PopoverPhase::Hidden => 0.95,
            PopoverPhase::Opening { progress } => 0.95 + 0.05 * ease_out_cubic(progress),
            PopoverPhase::Open => 1.0,
            PopoverPhase::Closing { progress } => 1.0 - 0.04 * ease_in_quad(progress),
        }
    }

    /// 水平滑动偏移（DIP）：左侧面板进场 `-8 -> 0`、退场 `0 -> -6`；右侧面板严格镜像反转。
    pub fn slide_x_dip(&self, side: PanelSide) -> f32 {
        match self.phase {
            PopoverPhase::Hidden | PopoverPhase::Open => 0.0,
            PopoverPhase::Opening { progress } => {
                -side.dir() * POPOVER_ENTER_SLIDE_DIP * (1.0 - ease_out_cubic(progress))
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
mod tests {
    use super::*;

    #[test]
    fn smooth_scroll_accumulates_clamps_and_settles_within_finite_frames() {
        let mut sc = SmoothScroll::new();
        assert!(!sc.is_moving());
        assert!(sc.add_delta(42.0, 100.0, false));
        assert!(sc.add_delta(42.0, 100.0, false));
        assert!((sc.target() - 84.0).abs() < 1e-4);
        assert!(sc.add_delta(80.0, 100.0, false));
        assert!((sc.target() - 100.0).abs() < 1e-4);
        assert!(sc.is_moving());

        let mut prev = sc.value();
        let mut frames = 0usize;
        while sc.tick(0.008, 100.0, false) {
            frames += 1;
            assert!(sc.value() > prev, "scroll must advance monotonically");
            assert!(sc.value() <= 100.0);
            prev = sc.value();
            assert!(frames < 120, "must converge within finite 8ms frames");
        }
        assert!(frames > 5 && frames < 120);
        assert!((sc.value() - 100.0).abs() <= f32::EPSILON);
        assert!(!sc.is_moving());
        assert!(!sc.tick(0.008, 100.0, false));

        // 边界外滚轮不触发多余动画，且负方向不会越界到负数
        assert!(!sc.add_delta(42.0, 100.0, false));
        assert!(sc.add_delta(-300.0, 100.0, false));
        assert_eq!(sc.target(), 0.0);
        sc.clamp_max(50.0);
        assert!(sc.value() <= 50.0 && sc.target() == 0.0);
    }

    #[test]
    fn smooth_scroll_reduce_motion_snaps_immediately_with_zero_animation() {
        let mut sc = SmoothScroll::new();
        assert!(sc.add_delta(42.0, 200.0, true));
        assert!((sc.value() - 42.0).abs() < 1e-4);
        assert!(!sc.is_moving());
        assert!(!sc.tick(0.016, 200.0, true));

        assert!(sc.set_target(120.0, 200.0, true));
        assert!((sc.value() - 120.0).abs() < 1e-4);
        assert!(!sc.is_moving());
        assert!(!sc.set_target(120.0, 200.0, true));
    }

    #[test]
    fn popover_anim_open_and_close_curves_are_monotonic_and_mirror_symmetric() {
        let mut anim = PopoverAnim::new();
        assert!(!anim.is_visible());
        assert_eq!(anim.alpha(), 0.0);
        assert_eq!(anim.slide_x_dip(PanelSide::Left), 0.0);
        assert_eq!(anim.slide_x_dip(PanelSide::Right), 0.0);

        anim.start_open(false);
        assert!(anim.is_visible() && anim.is_animating() && !anim.is_closing());
        assert!((anim.scale() - 0.95).abs() < 1e-5);
        assert!((anim.slide_x_dip(PanelSide::Left) + POPOVER_ENTER_SLIDE_DIP).abs() < 1e-5);
        assert!((anim.slide_x_dip(PanelSide::Right) - POPOVER_ENTER_SLIDE_DIP).abs() < 1e-5);

        let (mut prev_a, mut prev_s, mut prev_xl) = (
            anim.alpha(),
            anim.scale(),
            anim.slide_x_dip(PanelSide::Left),
        );
        for _ in 0..20 {
            let out = anim.tick(0.01, false);
            let a = anim.alpha();
            let s = anim.scale();
            let xl = anim.slide_x_dip(PanelSide::Left);
            let xr = anim.slide_x_dip(PanelSide::Right);
            assert!(a >= prev_a && s >= prev_s && xl >= prev_xl);
            assert!((xl + xr).abs() < 1e-5, "left/right slide must mirror");
            prev_a = a;
            prev_s = s;
            prev_xl = xl;
            if !out.animating {
                break;
            }
        }
        assert!(!anim.is_animating() && anim.is_visible());
        assert_eq!(anim.alpha(), 1.0);
        assert_eq!(anim.scale(), 1.0);
        assert_eq!(anim.slide_x_dip(PanelSide::Left), 0.0);

        assert!(anim.start_close(false));
        assert!(anim.is_closing() && anim.is_animating());
        let (mut prev_a, mut prev_s, mut prev_xl) = (
            anim.alpha(),
            anim.scale(),
            anim.slide_x_dip(PanelSide::Left),
        );
        let mut finished = false;
        for _ in 0..20 {
            let out = anim.tick(0.01, false);
            if out.finished_closing {
                finished = true;
                break;
            }
            let a = anim.alpha();
            let s = anim.scale();
            let xl = anim.slide_x_dip(PanelSide::Left);
            let xr = anim.slide_x_dip(PanelSide::Right);
            assert!(a <= prev_a && s <= prev_s && xl <= prev_xl);
            assert!((xl + xr).abs() < 1e-5, "closing slide must mirror");
            prev_a = a;
            prev_s = s;
            prev_xl = xl;
        }
        assert!(finished);
        assert!(!anim.is_visible() && !anim.is_animating() && !anim.is_closing());
    }

    #[test]
    fn popover_anim_interrupt_rebound_and_early_close_avoid_alpha_jumps() {
        // 打开中途关闭不跳变
        let mut anim = PopoverAnim::new();
        anim.start_open(false);
        let _ = anim.tick(0.065, false); // progress = 0.5
        let alpha_before_close = anim.alpha();
        assert!(alpha_before_close > 0.2 && alpha_before_close < 0.9);
        assert!(anim.start_close(false));
        assert!(anim.is_closing());
        assert!((anim.alpha() - alpha_before_close).abs() < 1e-5);

        // 关闭中途同文件夹中断回弹不跳变
        let _ = anim.tick(0.02, false);
        let alpha_before_rebound = anim.alpha();
        anim.interrupt_or_open(true, false);
        assert!(anim.is_animating() && !anim.is_closing());
        assert!((anim.alpha() - alpha_before_rebound).abs() < 1e-5);

        // 已处于 Opening/Open 时同文件夹再次调用保持状态不重置回 0
        let alpha_keep = anim.alpha();
        anim.interrupt_or_open(true, false);
        assert!((anim.alpha() - alpha_keep).abs() < 1e-5);
    }

    #[test]
    fn popover_anim_reduce_motion_completes_instantly_and_rect_transform_identity() {
        let mut anim = PopoverAnim::new();
        anim.start_open(true);
        assert!(anim.is_visible() && !anim.is_animating());
        assert_eq!(anim.alpha(), 1.0);
        assert!(!anim.start_close(true));
        assert!(!anim.is_visible());

        let rect = RectF {
            x: 340.0,
            y: 120.0,
            w: 252.0,
            h: 360.0,
        };
        let cx = rect.x + rect.w * 0.5;
        let cy = rect.y + rect.h * 0.5;
        let same = transform_rect_around(rect, cx, cy, 1.0, 0.0);
        assert!((same.x - rect.x).abs() < 1e-5);
        assert!((same.y - rect.y).abs() < 1e-5);
        assert!((same.w - rect.w).abs() < 1e-5);
        assert!((same.h - rect.h).abs() < 1e-5);

        let moved = transform_rect_around(rect, cx, cy, 0.95, -8.0);
        assert!((moved.w - rect.w * 0.95).abs() < 1e-4);
        assert!((moved.h - rect.h * 0.95).abs() < 1e-4);
        assert!(((moved.x + moved.w * 0.5) - (cx - 8.0)).abs() < 1e-4);
        assert!(((moved.y + moved.h * 0.5) - cy).abs() < 1e-4);
    }
}
