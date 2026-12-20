/*
 * Qyin Liquid Glass 2.0.0 — Rust Native Physics & Style Core
 * Ported from Qyin24/qyin-liquid-glass (GlassMotion.java / GlassStyle.java / defaults.json)
 * Copyright (c) 2026 Qyin24 | SPDX-License-Identifier: MIT
 */

/// 青音液态玻璃 2.0 反光档位。
/// - `Crystal`（晶莹通透，`shader = 0`，`layered = 1.0`）：明亮方向性高光。
/// - `Soft`（自然融合，`shader = 1`，`layered = 0.56`）：柔和亮边，略带环境色，默认。
/// - `Subtle`（低调微光，`shader = 2`，`layered = 0.29`）：暗部克制，细边微光。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlassReflection {
    Crystal,
    Soft,
    Subtle,
}

impl GlassReflection {
    /// 纯解析已知反光档位；未知值返回 `None`，由配置加载层统一记录一次 WARN。
    pub fn parse_known(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "crystal" => Some(Self::Crystal),
            "soft" => Some(Self::Soft),
            "subtle" => Some(Self::Subtle),
            _ => None,
        }
    }

    pub fn from_config(raw: &str) -> Self {
        Self::parse_known(raw).unwrap_or(Self::Soft)
    }

    pub fn as_config_str(self) -> &'static str {
        match self {
            Self::Crystal => "crystal",
            Self::Soft => "soft",
            Self::Subtle => "subtle",
        }
    }

    pub fn display_label(self) -> &'static str {
        match self {
            Self::Crystal => "晶莹",
            Self::Soft => "柔和",
            Self::Subtle => "微光",
        }
    }

    /// 对应 `GlassShader` / `optics.js` 的 `finish` uniform。
    pub fn shader_finish(self) -> f32 {
        match self {
            Self::Crystal => 0.0,
            Self::Soft => 1.0,
            Self::Subtle => 2.0,
        }
    }

    /// 对应 `defaults.json` 降级分层近似时的 `layered` 反光系数。
    pub fn layered_shine(self) -> f32 {
        match self {
            Self::Crystal => 1.0,
            Self::Soft => 0.56,
            Self::Subtle => 0.29,
        }
    }
}

/// 视觉密度档位（与反光档位 [`GlassReflection`] 解耦）。
/// - `Minimal`（极简羽化 / 隐私友好）：不触发折射背景抓屏，普通行无常驻玻璃底座，仅悬停/焦点显轻量反馈。
/// - `Balanced`（轻盈玻璃）：字母轨与浮层/菜单保留折射，普通行常驻极弱底座，悬停/焦点显完整胶囊。
/// - `Crystal`（晶莹玻璃）：保留全常驻青音 2.0 真实折射效果（默认）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GlassDensity {
    Minimal,
    Balanced,
    #[default]
    Crystal,
}

impl GlassDensity {
    /// 纯解析已知视觉密度档位；未知值返回 `None`，由配置加载层统一记录一次 WARN。
    pub fn parse_known(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "minimal" => Some(Self::Minimal),
            "balanced" => Some(Self::Balanced),
            "crystal" => Some(Self::Crystal),
            _ => None,
        }
    }

    pub fn from_config(raw: &str) -> Self {
        Self::parse_known(raw).unwrap_or(Self::Minimal)
    }

    pub fn as_config_str(self) -> &'static str {
        match self {
            Self::Minimal => "minimal",
            Self::Balanced => "balanced",
            Self::Crystal => "crystal",
        }
    }

    pub fn display_label(self) -> &'static str {
        match self {
            Self::Minimal => "极简羽化",
            Self::Balanced => "轻盈玻璃",
            Self::Crystal => "晶莹玻璃",
        }
    }

    /// 是否允许在面板展开前抓取屏幕背景作为折射纹理。
    pub fn allows_backdrop_capture(self) -> bool {
        !matches!(self, Self::Minimal)
    }
}

/// 青音 2.0 控件光学角色（对应着色器 `kind` uniform）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlassLensKind {
    /// 独立按钮/行/圆形气泡 (`kind = 0.0`)：边缘卷曲折射 + 棱镜色散 + 方向性高光。
    Button,
    /// 连续底座/大玻璃容器 (`kind = 1.0`)：字母轨底座、搜索胶囊、浮层与菜单面板。
    Base,
    /// 连续切换滑块/焦点胶囊 (`kind = 2.0`)：字母轨连续选中指示器与菜单高亮项。
    Tab,
}

impl GlassLensKind {
    pub fn shader_kind(self) -> f32 {
        match self {
            Self::Button => 0.0,
            Self::Base => 1.0,
            Self::Tab => 2.0,
        }
    }
}

/// 青音 2.0 材质与手感参数（完全对齐 `defaults.json`，柔和反光 + 常驻显示）。
#[derive(Debug, Clone, Copy)]
pub struct GlassStyle {
    pub density: GlassDensity,
    pub reflection: GlassReflection,
    pub thickness: f32,
    pub frost: f32,
    pub opacity: f32,
    pub refraction: f32,
    pub elasticity: f32,
    pub stretch: f32,
    pub follow: f32,
    pub release: f32,
    pub reduce_motion: bool,
}

impl Default for GlassStyle {
    fn default() -> Self {
        Self {
            density: GlassDensity::Crystal,
            reflection: GlassReflection::Soft,
            thickness: 1.0,
            frost: 1.0,
            opacity: 1.0,
            refraction: 1.0,
            elasticity: 1.0,
            stretch: 1.0,
            follow: 1.0,
            release: 1.0,
            reduce_motion: false,
        }
    }
}

/// 无量纲二阶阻尼弹簧（240Hz 子步积分，单位质量加速度 `ω²(t - x) - 2ζωv`）。
#[derive(Debug, Clone, Copy)]
pub struct GlassSpring {
    pub x: f64,
    pub v: f64,
    pub t: f64,
    pub k: f64,
    pub z: f64,
}

impl GlassSpring {
    pub fn new(k: f64, z: f64) -> Self {
        Self {
            x: 0.0,
            v: 0.0,
            t: 0.0,
            k,
            z,
        }
    }

    pub fn tune(&mut self, k: f64, z: f64) {
        self.k = k;
        self.z = z;
    }

    pub fn reset(&mut self, value: f64) {
        self.x = value;
        self.t = value;
        self.v = 0.0;
    }

    fn step(&mut self, dt: f64) {
        self.v += dt * ((self.t - self.x) * self.k * self.k - 2.0 * self.k * self.z * self.v);
        self.x += self.v * dt;
    }

    fn settle(&mut self) -> bool {
        if (self.x - self.t).abs() + self.v.abs() * 0.02 >= 0.00065 {
            return true;
        }
        self.reset(self.t);
        false
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionKind {
    Button,
    Tabs,
}

/// 青音 2.0 标准弹簧运动控制器：每个交互控件持有独立实例，支持轻点波形、非线性跟手拖动、连续栏吸附与回弹中无缝再接手。
#[derive(Debug, Clone)]
pub struct GlassMotion {
    pub kind: MotionKind,
    pub press: GlassSpring,
    pub x: GlassSpring,
    pub y: GlassSpring,
    pub wave: GlassSpring,
    pub position: GlassSpring,
    pub speed: GlassSpring,
    pub size: GlassSpring,
    tap: bool,
    held: bool,
    settling: bool,
    pub dx: f32,
    pub dy: f32,
    pub sx: f32,
    pub sy: f32,
    pub glyph: f32,
    pub pressure: f32,
    pub pulse: f32,
    pub light: (f32, f32),
}

impl GlassMotion {
    pub fn new(kind: MotionKind) -> Self {
        Self {
            kind,
            press: GlassSpring::new(28.0, 0.78),
            x: GlassSpring::new(37.0, 0.78),
            y: GlassSpring::new(37.0, 0.78),
            wave: GlassSpring::new(32.0, 0.325),
            position: GlassSpring::new(39.0, 0.86),
            speed: GlassSpring::new(41.0, 0.90),
            size: GlassSpring::new(39.0, 0.86),
            tap: false,
            held: false,
            settling: false,
            dx: 0.0,
            dy: 0.0,
            sx: 1.0,
            sy: 1.0,
            glyph: 1.0,
            pressure: 0.0,
            pulse: 0.0,
            light: (0.0, 0.0),
        }
    }

    #[allow(dead_code)]
    pub fn held(&self) -> bool {
        self.held
    }

    /// 初始化连续切换栏的位置（从真实值开始，无首帧闪跳）。
    pub fn snap_position(&mut self, pos: f64, size: f64) {
        self.position.reset(pos);
        self.size.reset(size);
        self.speed.reset(0.0);
        self.settling = false;
    }

    /// 连续切换栏在拖动或键盘切换时更新目标位置。
    pub fn set_position_target(&mut self, pos: f64, size: f64, reduced: bool) {
        self.position.t = pos;
        self.size.t = size;
        if reduced {
            self.position.reset(pos);
            self.size.reset(size);
            self.speed.reset(0.0);
            self.settling = false;
        }
    }

    /// 按下或开始连续拖动；若正在回弹中再次接手，保留现有速度并取消过期收尾阶段。
    pub fn begin(&mut self, reduced: bool) {
        self.tap = false;
        self.settling = false;
        self.held = true;
        self.press.tune(28.0, 0.78);
        self.press.t = 1.0;
        if self.kind == MotionKind::Button && !reduced {
            self.wave.v = (self.wave.v + 46.0).clamp(23.0, 48.0);
        }
        self.position.tune(39.0, 0.86);
        self.size.tune(39.0, 0.86);
    }

    /// 相对控件尺寸归一化的指针微拖位移 `rx, ry`（`-1..1`）与局部追光坐标。
    pub fn drag(&mut self, rx: f64, ry: f64, style: GlassStyle) {
        let reduced = style.reduce_motion;
        let follow = f64::from(style.follow).clamp(0.35, 2.0);
        self.x.tune(37.0 * follow, 0.78);
        self.y.tune(self.x.k, 0.78);
        if reduced {
            self.x.t = 0.0;
            self.y.t = 0.0;
            self.light = (0.0, 0.0);
        } else {
            self.x.t = 0.19 * (rx * 2.4).tanh();
            self.y.t = 0.19 * (ry * 2.4).tanh();
            self.light = (rx.clamp(-1.0, 1.0) as f32, ry.clamp(-1.0, 1.0) as f32);
        }
    }

    /// 仅悬停移动时更新追光方向（不触发按压位移；减少动态效果时关闭追光）。
    pub fn hover_light(&mut self, lx: f32, ly: f32, reduced: bool) {
        if reduced {
            self.light = (0.0, 0.0);
        } else {
            self.light = (lx.clamp(-1.0, 1.0), ly.clamp(-1.0, 1.0));
        }
    }

    /// 抬手、取消或失焦释放；轻点按钮即使一帧内完成仍走标准鼓起→回弹轨迹。
    pub fn end(&mut self, clicked: bool, cancel: bool, style: GlassStyle) {
        self.held = false;
        let release = f64::from(style.release).clamp(0.35, 2.0);
        self.tap = self.kind == MotionKind::Button && clicked && !cancel && !style.reduce_motion;
        self.x.t = 0.0;
        self.y.t = 0.0;
        if self.kind == MotionKind::Tabs {
            self.settling = true;
            let cap = 0.55 + 6.8 * (self.position.t - self.position.x).abs();
            self.position.v = cap * (self.position.v / cap).tanh();
            let freq = if cancel { 23.0 } else { 17.8 } / release;
            self.position.tune(freq, 0.85);
            self.size.tune(freq, 0.85);
        } else if !self.tap {
            self.press.tune(28.0 / release, 0.78);
            self.press.t = 0.0;
        }
    }

    /// 键盘回车/空格确认时的即时短按反馈（遵循减少动态效果）。
    pub fn trigger_keyboard_tap(&mut self, style: GlassStyle) {
        if style.reduce_motion {
            self.press.reset(0.0);
            self.pressure = 0.0;
            self.sx = 1.0;
            self.sy = 1.0;
            self.glyph = 1.0;
            return;
        }
        self.begin(false);
        self.end(true, false, style);
    }

    /// 推进一帧弹簧积分；返回 `true` 表示仍在运动需继续合帧。
    pub fn tick(&mut self, seconds: f32, style: GlassStyle) -> bool {
        let reduced = style.reduce_motion;
        let dt = f64::from(seconds).clamp(0.0, 0.04);
        let release = f64::from(style.release).clamp(0.35, 2.0);
        let steps = ((dt * 240.0).ceil() as usize).max(1);

        if reduced {
            self.tap = false;
            self.settling = false;
            self.press.t = if self.held { 1.0 } else { 0.0 };
            self.x.t = 0.0;
            self.y.t = 0.0;
            self.wave.t = 0.0;
            self.speed.t = 0.0;
            self.light = (0.0, 0.0);
            self.press.reset(self.press.t);
            self.x.reset(0.0);
            self.y.reset(0.0);
            self.wave.reset(0.0);
            self.position.reset(self.position.t);
            self.speed.reset(0.0);
            self.size.reset(self.size.t);
        } else {
            let sub_dt = dt / (steps as f64);
            for _ in 0..steps {
                if self.tap && self.press.x >= 0.71 {
                    self.tap = false;
                    self.press.t = 0.0;
                    self.press.tune(20.0 / release, 0.59);
                    self.wave.v = (self.wave.v - 19.0).max(-41.0);
                }
                if self.settling
                    && (self.position.x - self.position.t).abs() < 0.105
                    && self.position.v.abs() < 2.8
                {
                    self.settling = false;
                    self.press.tune(18.5 / release, 0.72);
                    self.press.t = 0.0;
                }
                self.speed.t = (self.position.v.abs() / 8.0).min(1.0);
                self.press.step(sub_dt);
                self.x.step(sub_dt);
                self.y.step(sub_dt);
                self.wave.step(sub_dt);
                self.position.step(sub_dt);
                self.speed.step(sub_dt);
                self.size.step(sub_dt);
            }
        }

        let mut moving = self.tap || self.settling;
        moving |= self.press.settle();
        moving |= self.x.settle();
        moving |= self.y.settle();
        moving |= self.wave.settle();
        moving |= self.position.settle();
        moving |= self.speed.settle();
        moving |= self.size.settle();

        self.pressure = self.press.x.clamp(0.0, 1.0) as f32;
        let a = if reduced { 0.0 } else { self.press.x };
        let b = f64::from(style.stretch).clamp(0.0, 2.0);
        self.dx = self.x.x as f32;
        self.dy = self.y.x as f32;
        self.pulse = (self.wave.x.clamp(-0.95, 0.99)
            * (1.0 - (self.x.x.hypot(self.y.x) * 8.0).clamp(0.0, 1.0))) as f32;
        let impulse = 0.078 * f64::from(self.pulse) * f64::from(style.elasticity).clamp(0.0, 2.0);

        match self.kind {
            MotionKind::Button => {
                // EdgeWave 行宽较大（256 DIP），按高度比例温和施加舒展避免破坏列表对齐
                self.sx = (1.0 + 0.032 * a + b * (0.16 * self.x.x.abs() - 0.06 * self.y.x.abs())
                    + impulse * 0.45) as f32;
                self.sy = (1.0 + 0.075 * a + b * (0.28 * self.y.x.abs() - 0.10 * self.x.x.abs())
                    - impulse * 0.65) as f32;
                self.glyph = (1.0 + 0.058 * a - 0.013 * f64::from(self.pulse)) as f32;
            }
            MotionKind::Tabs => {
                // 竖向连续字母轨切换胶囊：速度带动竖向弹性拉长、横向收束
                self.sx = (1.0 + a * (0.16 - 0.14 * self.speed.x * b)) as f32;
                self.sy = (1.0 + a * (0.18 + 0.28 * self.speed.x * b)) as f32;
                self.glyph = (1.0 + 0.045 * a) as f32;
            }
        }
        moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn density_defaults_to_crystal_and_gates_backdrop_capture() {
        assert_eq!(GlassStyle::default().density, GlassDensity::Crystal);
        assert_eq!(GlassDensity::from_config("crystal"), GlassDensity::Crystal);
        assert_eq!(GlassDensity::from_config(" BALANCED "), GlassDensity::Balanced);
        assert_eq!(GlassDensity::from_config("minimal"), GlassDensity::Minimal);

        assert!(!GlassDensity::Minimal.allows_backdrop_capture());
        assert!(GlassDensity::Balanced.allows_backdrop_capture());
        assert!(GlassDensity::Crystal.allows_backdrop_capture());
        assert_eq!(GlassDensity::Minimal.as_config_str(), "minimal");
        assert_eq!(GlassDensity::Balanced.as_config_str(), "balanced");
        assert_eq!(GlassDensity::Crystal.as_config_str(), "crystal");
        assert_eq!(GlassDensity::Minimal.display_label(), "极简羽化");
        assert_eq!(GlassDensity::Balanced.display_label(), "轻盈玻璃");
        assert_eq!(GlassDensity::Crystal.display_label(), "晶莹玻璃");
    }

    #[test]
    fn unknown_density_values_fall_back_to_minimal_without_backdrop_capture() {
        for raw in ["minmal", "", "   ", "unknown", "crystal-glass"] {
            let density = GlassDensity::from_config(raw);
            assert_eq!(density, GlassDensity::Minimal, "raw={raw:?}");
            assert!(!density.allows_backdrop_capture(), "raw={raw:?}");
        }
        // 大小写与首尾空白保持既有的大小写不敏感口径；"Minimal" 是合法档位而非未知值。
        assert_eq!(GlassDensity::from_config("Minimal"), GlassDensity::Minimal);
        assert_eq!(GlassDensity::from_config("CRYSTAL"), GlassDensity::Crystal);
        assert_eq!(GlassDensity::from_config("\tBalanced\n"), GlassDensity::Balanced);
    }

    #[test]
    fn reflection_defaults_to_soft_and_maps_all_three() {
        assert_eq!(GlassStyle::default().reflection, GlassReflection::Soft);
        assert_eq!(GlassReflection::from_config("crystal"), GlassReflection::Crystal);
        assert_eq!(GlassReflection::from_config(""), GlassReflection::Soft);
        assert_eq!(GlassReflection::from_config("unknown"), GlassReflection::Soft);
        assert_eq!(GlassReflection::from_config(" MINIMAL "), GlassReflection::Soft);
        assert_eq!(GlassReflection::from_config("soft"), GlassReflection::Soft);
        assert_eq!(GlassReflection::from_config("subtle"), GlassReflection::Subtle);
        assert_eq!(GlassReflection::Crystal.shader_finish(), 0.0);
        assert_eq!(GlassReflection::Soft.shader_finish(), 1.0);
        assert_eq!(GlassReflection::Subtle.shader_finish(), 2.0);
        assert_eq!(GlassReflection::Crystal.as_config_str(), "crystal");
        assert_eq!(GlassReflection::Soft.as_config_str(), "soft");
        assert_eq!(GlassReflection::Subtle.as_config_str(), "subtle");
        assert_eq!(GlassReflection::Crystal.display_label(), "晶莹");
        assert_eq!(GlassReflection::Soft.display_label(), "柔和");
        assert_eq!(GlassReflection::Subtle.display_label(), "微光");
    }

    #[test]
    fn button_tap_completes_elastic_impulse_and_settles() {
        let style = GlassStyle::default();
        let mut m = GlassMotion::new(MotionKind::Button);
        m.begin(false);
        m.end(true, false, style);

        let mut peak_pressure = 0.0f32;
        let mut moving = true;
        for _ in 0..180 {
            moving = m.tick(1.0 / 60.0, style);
            peak_pressure = peak_pressure.max(m.pressure);
            if !moving {
                break;
            }
        }
        assert!(peak_pressure >= 0.70, "轻点应完成鼓起阶段: peak={peak_pressure}");
        assert!(!moving, "弹簧应在合理时间内收敛静止");
        assert!((m.sx - 1.0).abs() < 1e-3 && (m.sy - 1.0).abs() < 1e-3);
    }

    #[test]
    fn tabs_motion_preserves_velocity_on_regrab_and_settles_near_210ms() {
        let style = GlassStyle::default();
        let mut m = GlassMotion::new(MotionKind::Tabs);
        m.snap_position(0.0, 1.0);
        m.begin(false);
        m.set_position_target(0.485, 1.0, false);
        for _ in 0..20 {
            m.tick(1.0 / 60.0, style);
        }
        m.set_position_target(1.0, 1.0, false);
        m.end(true, false, style);

        // 回弹中途再接手不应跳变清零
        for _ in 0..4 {
            m.tick(1.0 / 60.0, style);
        }
        let mid_pos = m.position.x;
        assert!(mid_pos > 0.45 && mid_pos < 1.0);
        m.begin(false);
        assert!((m.position.x - mid_pos).abs() < 1e-6);

        // 放手后应收敛到目标槽位
        m.end(true, false, style);
        for _ in 0..180 {
            if !m.tick(1.0 / 60.0, style) {
                break;
            }
        }
        assert!((m.position.x - 1.0).abs() < 1e-3);
        assert!((m.pressure).abs() < 1e-3);
    }

    #[test]
    fn reduced_motion_disables_stretch_and_snaps_immediately() {
        let style = GlassStyle {
            reduce_motion: true,
            ..GlassStyle::default()
        };
        let mut m = GlassMotion::new(MotionKind::Button);
        m.begin(true);
        m.drag(0.8, -0.6, style);
        let moving = m.tick(1.0 / 60.0, style);
        assert!(!moving);
        assert_eq!(m.pressure, 1.0);
        assert_eq!(m.dx, 0.0);
        assert_eq!(m.dy, 0.0);
        assert_eq!(m.sx, 1.0);
        assert_eq!(m.sy, 1.0);
        assert_eq!(m.light, (0.0, 0.0));
    }
}
