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
mod tests;
