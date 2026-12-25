//! 纯逻辑壁纸主题色彩过渡状态机（零 `unsafe` / 零 `windows::`）。
//!
//! 驱动同屏壁纸轮换时的 420 ms 色彩演进：
//! - 表面/玻璃/遮罩走 Ease-Out Cubic（`surface_t`）；
//! - 跨深浅明暗切换时，文字/高对比前景色走 `[0.30, 0.70]` 中段快速跨越 S 曲线（`text_t`），
//!   避免中点附近出现“灰底灰字”低对比瞬间；同侧微调时 `text_t` 跟随 `surface_t`；
//! - 强调色在 OKLab 空间平滑插值，避免蓝→橙等跨色相过渡发灰，并支持 `None` ↔ `Some` 无跳变淡入淡出。

use crate::core::theme_luminance::lerp_srgb_oklab;

/// 同屏壁纸轮换的默认色彩过渡时长（420 ms）。
pub const DEFAULT_THEME_TRANSITION_SEC: f32 = 0.42;

const MIN_TRANSITION_SEC: f32 = 0.05;
const TEXT_STAGE_START: f32 = 0.30;
const TEXT_STAGE_END: f32 = 0.70;
const CROSS_POLARITY_MIN_SPAN: f32 = 0.25;
const SAME_LIGHT_EPS: f32 = 1e-4;
const COMPLETE_EPS_SEC: f32 = 1e-5;
const DARK_DEFAULT_ACCENT: [u8; 3] = [147, 197, 253];
const LIGHT_DEFAULT_ACCENT: [u8; 3] = [37, 99, 235];

/// 壁纸轮换与主题切换的纯逻辑过渡状态机。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemeTransitionState {
    /// 起始明暗因子（`0.0` = 深色，`1.0` = 浅色）。
    pub from_is_light: f32,
    /// 目标明暗因子（`0.0` = 深色，`1.0` = 浅色）。
    pub to_is_light: f32,
    /// 起始强调色 RGB；`None` 表示使用当前明暗默认强调色。
    pub from_accent: Option<[u8; 3]>,
    /// 目标强调色 RGB；`None` 表示使用目标明暗默认强调色。
    pub to_accent: Option<[u8; 3]>,
    /// 已推进时间（秒）。
    pub elapsed_sec: f32,
    /// 总过渡时长（秒），默认 `0.42`。
    pub duration_sec: f32,
    /// 是否正在进行过渡动画；到达终点后自动置 `false` 停帧。
    pub active: bool,
}

impl Default for ThemeTransitionState {
    fn default() -> Self {
        Self::new(false, None)
    }
}

impl ThemeTransitionState {
    /// 以已收敛状态初始化（无待播动画）。
    pub fn new(is_light: bool, accent: Option<[u8; 3]>) -> Self {
        let light_f = bool_to_light_factor(is_light);
        Self {
            from_is_light: light_f,
            to_is_light: light_f,
            from_accent: accent,
            to_accent: accent,
            elapsed_sec: DEFAULT_THEME_TRANSITION_SEC,
            duration_sec: DEFAULT_THEME_TRANSITION_SEC,
            active: false,
        }
    }

    /// 以默认 `420 ms` 时长平滑过渡至新目标；若正在过渡则从当前瞬时状态无缝衔接。
    #[allow(dead_code)]
    pub fn start_to(&mut self, target_is_light: bool, target_accent: Option<[u8; 3]>) {
        self.start_to_with_duration(target_is_light, target_accent, DEFAULT_THEME_TRANSITION_SEC);
    }

    /// 以指定时长平滑过渡至新目标；若正在过渡则以当前瞬时插值状态作为新起点，绝不回跳闪烁。
    pub fn start_to_with_duration(
        &mut self,
        target_is_light: bool,
        target_accent: Option<[u8; 3]>,
        duration_sec: f32,
    ) {
        let cur_light = self.current_light_factor();
        let cur_accent = self.current_accent_rgb();
        let target_light = bool_to_light_factor(target_is_light);
        let dur = sanitize_duration(duration_sec);

        self.from_is_light = cur_light;
        self.to_is_light = target_light;
        self.from_accent = cur_accent;
        self.to_accent = target_accent;
        self.duration_sec = dur;

        if (cur_light - target_light).abs() <= SAME_LIGHT_EPS && cur_accent == target_accent {
            self.from_is_light = target_light;
            self.elapsed_sec = dur;
            self.active = false;
        } else {
            self.elapsed_sec = 0.0;
            self.active = true;
        }
    }

    /// 立即瞬切至目标并停帧（用于跨屏切换、隐藏态更新、`reduce_motion` 与省电模式）。
    pub fn snap_to(&mut self, is_light: bool, accent: Option<[u8; 3]>) {
        let light_f = bool_to_light_factor(is_light);
        let dur = sanitize_duration(self.duration_sec);
        self.from_is_light = light_f;
        self.to_is_light = light_f;
        self.from_accent = accent;
        self.to_accent = accent;
        self.duration_sec = dur;
        self.elapsed_sec = dur;
        self.active = false;
    }

    /// 推进一帧；返回过渡是否仍在进行（到达 `p >= 1.0` 时自动置 `active = false` 并返回 `false`）。
    pub fn tick(&mut self, dt_sec: f32) -> bool {
        if !self.active {
            return false;
        }
        let dur = sanitize_duration(self.duration_sec);
        self.duration_sec = dur;
        let dt = if dt_sec.is_finite() {
            dt_sec.max(0.0)
        } else {
            0.0
        };
        self.elapsed_sec = (self.elapsed_sec + dt).min(dur);
        if self.elapsed_sec + COMPLETE_EPS_SEC >= dur {
            self.elapsed_sec = dur;
            self.active = false;
        }
        self.active
    }

    /// 当前是否处于动画推进态。
    #[inline]
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// 线性归一化进度 `p ∈ [0.0, 1.0]`。
    #[inline]
    pub fn progress(&self) -> f32 {
        if !self.active {
            return 1.0;
        }
        let dur = sanitize_duration(self.duration_sec);
        (self.elapsed_sec / dur).clamp(0.0, 1.0)
    }

    /// 表面/玻璃/遮罩缓动进度：Ease-Out Cubic `1 - (1 - p)^3`。
    #[inline]
    pub fn surface_t(&self) -> f32 {
        let p = self.progress();
        let inv = 1.0 - p;
        (1.0 - inv * inv * inv).clamp(0.0, 1.0)
    }

    /// 当前过渡是否跨越深浅明暗边界。
    #[inline]
    pub fn is_cross_polarity(&self) -> bool {
        (self.from_is_light < 0.5) != (self.to_is_light < 0.5)
            && (self.from_is_light - self.to_is_light).abs() > CROSS_POLARITY_MIN_SPAN
    }

    /// 文字/高对比前景色进度：跨明暗时在 `[0.30, 0.70]` 中段以 `smoothstep` 快速跨越，同侧跟随 `surface_t`。
    #[inline]
    pub fn text_t(&self) -> f32 {
        if self.is_cross_polarity() {
            smoothstep(TEXT_STAGE_START, TEXT_STAGE_END, self.progress())
        } else {
            self.surface_t()
        }
    }

    /// 当前瞬时明暗因子（`0.0..=1.0`），供连续换图中断衔接复用。
    #[inline]
    pub fn current_light_factor(&self) -> f32 {
        let t = self.surface_t();
        (self.from_is_light + (self.to_is_light - self.from_is_light) * t).clamp(0.0, 1.0)
    }

    /// 当前强调色有效权重（`0.0..=1.0`）：在 `None` ↔ `Some` 之间随 `surface_t` 平滑过渡。
    #[allow(dead_code)]
    #[inline]
    pub fn current_accent_weight(&self) -> f32 {
        let t = self.surface_t();
        match (self.from_accent, self.to_accent) {
            (None, None) => 0.0,
            (Some(_), Some(_)) => 1.0,
            (None, Some(_)) => t,
            (Some(_), None) => (1.0 - t).clamp(0.0, 1.0),
        }
    }

    /// 当前瞬时强调色 RGB（OKLab 空间平滑插值；`None` ↔ `Some` 经默认强调色锚点无缝过渡）。
    pub fn current_accent_rgb(&self) -> Option<[u8; 3]> {
        let t = self.surface_t();
        match (self.from_accent, self.to_accent) {
            (None, None) => None,
            (Some(a), Some(b)) => Some(lerp_rgb_u8_oklab(a, b, t)),
            (None, Some(b)) => {
                if t <= 0.0 {
                    None
                } else if t >= 1.0 {
                    Some(b)
                } else {
                    let anchor = default_accent_for_light(self.from_is_light);
                    Some(lerp_rgb_u8_oklab(anchor, b, t))
                }
            }
            (Some(a), None) => {
                if t <= 0.0 {
                    Some(a)
                } else if t >= 1.0 {
                    None
                } else {
                    let anchor = default_accent_for_light(self.to_is_light);
                    Some(lerp_rgb_u8_oklab(a, anchor, t))
                }
            }
        }
    }
}

#[inline]
fn bool_to_light_factor(is_light: bool) -> f32 {
    if is_light { 1.0 } else { 0.0 }
}

#[inline]
fn sanitize_duration(duration_sec: f32) -> f32 {
    if duration_sec.is_finite() {
        duration_sec.max(MIN_TRANSITION_SEC)
    } else {
        DEFAULT_THEME_TRANSITION_SEC
    }
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let u = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

fn default_accent_for_light(light_factor: f32) -> [u8; 3] {
    lerp_rgb_u8_oklab(DARK_DEFAULT_ACCENT, LIGHT_DEFAULT_ACCENT, light_factor.clamp(0.0, 1.0))
}

/// 在 OKLab 空间插值两个 8-bit sRGB 颜色并无损保留 `t = 0.0` / `t = 1.0` 精确端点。
pub fn lerp_rgb_u8_oklab(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    if !t.is_finite() || t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let fa = [
        f32::from(a[0]) / 255.0,
        f32::from(a[1]) / 255.0,
        f32::from(a[2]) / 255.0,
    ];
    let fb = [
        f32::from(b[0]) / 255.0,
        f32::from(b[1]) / 255.0,
        f32::from(b[2]) / 255.0,
    ];
    let mixed = lerp_srgb_oklab(fa, fb, t);
    [
        (mixed[0] * 255.0).round().clamp(0.0, 255.0) as u8,
        (mixed[1] * 255.0).round().clamp(0.0, 255.0) as u8,
        (mixed[2] * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::theme_luminance::oklch::{
        linear_srgb_to_oklab, oklab_to_oklch, srgb_to_linear,
    };

    #[test]
    fn progress_420ms_is_monotonic_with_exact_endpoints() {
        let blue = [48, 132, 248];
        let orange = [245, 136, 42];
        let mut st = ThemeTransitionState::new(false, Some(blue));
        assert!(!st.is_active());
        assert_eq!(st.progress(), 1.0);

        st.start_to(true, Some(orange));
        assert!(st.is_active());
        assert!((st.duration_sec - 0.42).abs() < 1e-6);
        assert_eq!(st.progress(), 0.0);
        assert_eq!(st.surface_t(), 0.0);
        assert_eq!(st.text_t(), 0.0);
        assert_eq!(st.current_light_factor(), 0.0);
        assert_eq!(st.current_accent_rgb(), Some(blue));

        let mut prev_p = 0.0f32;
        let mut prev_s = 0.0f32;
        let mut prev_t = 0.0f32;
        for _ in 0..42 {
            st.tick(0.01);
            let p = st.progress();
            let s = st.surface_t();
            let t = st.text_t();
            assert!(p >= prev_p && s >= prev_s && t >= prev_t);
            prev_p = p;
            prev_s = s;
            prev_t = t;
        }
        assert!(!st.is_active(), "420 ms 结束时必须自动停帧");
        assert_eq!(st.progress(), 1.0);
        assert_eq!(st.surface_t(), 1.0);
        assert_eq!(st.text_t(), 1.0);
        assert_eq!(st.current_light_factor(), 1.0);
        assert_eq!(st.current_accent_rgb(), Some(orange));
    }

    #[test]
    fn cross_polarity_staggers_text_curve_to_avoid_mid_gray_washout() {
        let mut st = ThemeTransitionState::new(false, None);
        st.start_to(true, None);
        assert!(st.is_cross_polarity());

        // p = 0.25：表面已推进超半程，文字保持初始高对比极性
        st.tick(0.42 * 0.25);
        assert!(st.surface_t() > 0.55);
        assert_eq!(st.text_t(), 0.0);

        // p = 0.50：表面已达 0.875（贴近目标底色），文字处于中点 0.50，与表面拉开 0.375 相位差
        st.tick(0.42 * 0.25);
        assert!((st.surface_t() - 0.875).abs() < 1e-3);
        assert!((st.text_t() - 0.5).abs() < 1e-3);
        assert!((st.surface_t() - st.text_t()).abs() > 0.35);

        // p = 0.72：文字已锁定到目标极性 1.0
        st.tick(0.42 * 0.22);
        assert_eq!(st.text_t(), 1.0);

        // 同侧明暗仅换强调色：text_t 跟随 surface_t
        let mut same = ThemeTransitionState::new(false, Some([40, 120, 250]));
        same.start_to(false, Some([240, 120, 40]));
        assert!(!same.is_cross_polarity());
        same.tick(0.42 * 0.25);
        assert!((same.text_t() - same.surface_t()).abs() < 1e-6);
    }

    #[test]
    fn oklab_accent_interpolation_blue_to_orange_stays_luminous() {
        let blue = [30, 120, 255];
        let orange = [255, 130, 20];
        let mid_oklab = lerp_rgb_u8_oklab(blue, orange, 0.5);
        let mid_srgb = [
            ((u16::from(blue[0]) + u16::from(orange[0])) / 2) as u8,
            ((u16::from(blue[1]) + u16::from(orange[1])) / 2) as u8,
            ((u16::from(blue[2]) + u16::from(orange[2])) / 2) as u8,
        ];

        let to_l = |rgb: [u8; 3]| {
            linear_srgb_to_oklab(
                srgb_to_linear(f32::from(rgb[0]) / 255.0),
                srgb_to_linear(f32::from(rgb[1]) / 255.0),
                srgb_to_linear(f32::from(rgb[2]) / 255.0),
            )
            .l
        };
        assert!(
            to_l(mid_oklab) > to_l(mid_srgb),
            "OKLab 中点明度 ({:.4}) 应高于 sRGB 线性平均 ({:.4})，避免蓝→橙发灰",
            to_l(mid_oklab),
            to_l(mid_srgb)
        );
        let lab = linear_srgb_to_oklab(
            srgb_to_linear(f32::from(mid_oklab[0]) / 255.0),
            srgb_to_linear(f32::from(mid_oklab[1]) / 255.0),
            srgb_to_linear(f32::from(mid_oklab[2]) / 255.0),
        );
        assert!(oklab_to_oklch(lab).l > 0.65);
    }

    #[test]
    fn none_and_some_accent_transitions_smoothly_without_jump() {
        let target = [250, 110, 40];
        let mut st = ThemeTransitionState::new(false, None);
        st.start_to(false, Some(target));
        assert_eq!(st.current_accent_rgb(), None);
        assert_eq!(st.current_accent_weight(), 0.0);

        st.tick(0.21);
        let mid_w = st.current_accent_weight();
        let mid_rgb = st.current_accent_rgb().expect("中段应平滑生成中间色值");
        assert!(mid_w > 0.5 && mid_w < 1.0);
        assert_ne!(mid_rgb, target);

        st.tick(0.25);
        assert_eq!(st.current_accent_weight(), 1.0);
        assert_eq!(st.current_accent_rgb(), Some(target));

        // 反向 Some -> None 同样平滑回落至 None
        st.start_to(false, None);
        assert_eq!(st.current_accent_rgb(), Some(target));
        assert_eq!(st.current_accent_weight(), 1.0);
        st.tick(0.21);
        assert!(st.current_accent_weight() < 0.5 && st.current_accent_weight() > 0.0);
        assert!(st.current_accent_rgb().is_some());
        st.tick(0.25);
        assert_eq!(st.current_accent_weight(), 0.0);
        assert_eq!(st.current_accent_rgb(), None);
    }

    #[test]
    fn interrupt_mid_transition_chains_from_instantaneous_state_without_snapback() {
        let mut st = ThemeTransitionState::new(false, Some([30, 120, 255]));
        st.start_to(true, Some([255, 130, 20]));
        st.tick(0.21); // p = 0.5 -> surface_t = 0.875
        let captured_light = st.current_light_factor();
        let captured_accent = st.current_accent_rgb();
        assert!((captured_light - 0.875).abs() < 1e-3);
        assert!(captured_accent.is_some());

        // 过渡中途收到新目标（深色 + 绿色）
        let green = [40, 200, 120];
        st.start_to(false, Some(green));
        assert!(st.is_active());
        assert_eq!(st.elapsed_sec, 0.0);
        assert!(
            (st.current_light_factor() - captured_light).abs() < 1e-5,
            "中断衔接起点必须等于上一瞬时明暗值，禁止回跳"
        );
        assert_eq!(
            st.current_accent_rgb(),
            captured_accent,
            "中断衔接起点必须等于上一瞬时强调色，禁止回跳"
        );

        st.tick(0.42);
        assert!(!st.is_active());
        assert_eq!(st.current_light_factor(), 0.0);
        assert_eq!(st.current_accent_rgb(), Some(green));
    }

    #[test]
    fn snap_to_converges_immediately_and_deactivates() {
        let mut st = ThemeTransitionState::new(false, Some([10, 20, 30]));
        st.start_to(true, Some([240, 200, 100]));
        st.tick(0.10);
        assert!(st.is_active());

        st.snap_to(true, Some([90, 180, 250]));
        assert!(!st.is_active());
        assert_eq!(st.progress(), 1.0);
        assert_eq!(st.current_light_factor(), 1.0);
        assert_eq!(st.current_accent_rgb(), Some([90, 180, 250]));
        assert!(!st.tick(0.016));
    }
}
