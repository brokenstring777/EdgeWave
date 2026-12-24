//! 设置面板极简纯色深/浅色板 Token 与排版尺寸规范（零 Direct2D / Windows 依赖）。
//!
//! 所有表面色均为预混合不透明纯色（`a = 1.0`），可直接按字段映射为 `D2D1_COLOR_F`，
//! 不含任何背景抓屏、透明度叠层或折射参数。

/// 纯 Rust RGBA 颜色值（各通道范围 `0.0..=1.0`，供 F2 渲染层零转换成本映射到 `D2D1_COLOR_F`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RgbaColor {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl RgbaColor {
    /// 从 `0xRRGGBB` 十六进制与透明度构造颜色。
    pub const fn from_hex(hex: u32, a: f32) -> Self {
        let r = ((hex >> 16) & 0xFF) as u8;
        let g = ((hex >> 8) & 0xFF) as u8;
        let b = (hex & 0xFF) as u8;
        Self::from_rgb(r, g, b, a)
    }

    /// 从 8 位 sRGB 分量与透明度构造颜色。
    pub const fn from_rgb(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self {
            r: (r as f32) / 255.0,
            g: (g as f32) / 255.0,
            b: (b as f32) / 255.0,
            a,
        }
    }

    /// 返回 `[r, g, b, a]` 数组。
    #[cfg(test)]
    pub const fn to_array(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }

    /// 计算 WCAG 2.1 sRGB 相对亮度（假定不透明前景色）。
    #[cfg(test)]
    pub fn relative_luminance(self) -> f32 {
        fn linearize(c: f32) -> f32 {
            let v = c.clamp(0.0, 1.0);
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * linearize(self.r) + 0.7152 * linearize(self.g) + 0.0722 * linearize(self.b)
    }

    /// 计算与另一不透明颜色之间的 WCAG 2.1 对比度（范围 `1.0..=21.0`）。
    #[cfg(test)]
    pub fn contrast_ratio(self, other: Self) -> f32 {
        let l1 = self.relative_luminance();
        let l2 = other.relative_luminance();
        let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }
}

/// Windows 11 原生克制风格的纯色高对比度设置面板色板。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SettingsTheme {
    pub is_light: bool,
    pub window_bg: RgbaColor,
    pub sidebar_bg: RgbaColor,
    pub sidebar_border: RgbaColor,
    pub nav_hover: RgbaColor,
    pub nav_active: RgbaColor,
    pub nav_indicator: RgbaColor,
    pub card_bg: RgbaColor,
    pub card_border: RgbaColor,
    pub divider: RgbaColor,
    pub footer_bg: RgbaColor,
    pub footer_border: RgbaColor,
    pub text_primary: RgbaColor,
    pub text_secondary: RgbaColor,
    pub text_disabled: RgbaColor,
    pub text_on_accent: RgbaColor,
    pub text_on_danger: RgbaColor,
    pub accent: RgbaColor,
    pub accent_hover: RgbaColor,
    pub accent_soft: RgbaColor,
    pub control_bg: RgbaColor,
    pub control_hover: RgbaColor,
    pub control_border: RgbaColor,
    pub control_disabled_bg: RgbaColor,
    pub control_disabled_border: RgbaColor,
    pub toggle_off_track: RgbaColor,
    pub toggle_off_border: RgbaColor,
    pub toggle_off_knob: RgbaColor,
    pub toggle_on_track: RgbaColor,
    pub toggle_on_knob: RgbaColor,
    pub danger: RgbaColor,
    pub danger_soft: RgbaColor,
    pub warning: RgbaColor,
    pub warning_soft: RgbaColor,
    pub focus_ring: RgbaColor,
    pub scroll_track: RgbaColor,
    pub scroll_thumb: RgbaColor,
}

impl SettingsTheme {
    /// 浅色纯色高对比度 Token（接近 Windows 11 设置页中性分层底色）。
    pub const fn light() -> Self {
        Self {
            is_light: true,
            window_bg: RgbaColor::from_hex(0xF3F3F3, 1.0),
            sidebar_bg: RgbaColor::from_hex(0xEBEBEB, 1.0),
            sidebar_border: RgbaColor::from_hex(0xDCDCE0, 1.0),
            nav_hover: RgbaColor::from_hex(0xE1E1E6, 1.0),
            nav_active: RgbaColor::from_hex(0xDCE7F7, 1.0),
            nav_indicator: RgbaColor::from_hex(0x0F5CBD, 1.0),
            card_bg: RgbaColor::from_hex(0xFFFFFF, 1.0),
            card_border: RgbaColor::from_hex(0xE0E0E5, 1.0),
            divider: RgbaColor::from_hex(0xE8E8EC, 1.0),
            footer_bg: RgbaColor::from_hex(0xF7F7F9, 1.0),
            footer_border: RgbaColor::from_hex(0xDCDCE0, 1.0),
            text_primary: RgbaColor::from_hex(0x18181B, 1.0),
            text_secondary: RgbaColor::from_hex(0x52525B, 1.0),
            text_disabled: RgbaColor::from_hex(0x76767F, 1.0),
            text_on_accent: RgbaColor::from_hex(0xFFFFFF, 1.0),
            text_on_danger: RgbaColor::from_hex(0xFFFFFF, 1.0),
            accent: RgbaColor::from_hex(0x0F5CBD, 1.0),
            accent_hover: RgbaColor::from_hex(0x0B4A99, 1.0),
            accent_soft: RgbaColor::from_hex(0xE6EFFA, 1.0),
            control_bg: RgbaColor::from_hex(0xF8F8FA, 1.0),
            control_hover: RgbaColor::from_hex(0xEDEDF2, 1.0),
            control_border: RgbaColor::from_hex(0xC9C9D1, 1.0),
            control_disabled_bg: RgbaColor::from_hex(0xEFEFF2, 1.0),
            control_disabled_border: RgbaColor::from_hex(0xDCDCE2, 1.0),
            toggle_off_track: RgbaColor::from_hex(0xF4F4F6, 1.0),
            toggle_off_border: RgbaColor::from_hex(0x6E6E77, 1.0),
            toggle_off_knob: RgbaColor::from_hex(0x52525B, 1.0),
            toggle_on_track: RgbaColor::from_hex(0x0F5CBD, 1.0),
            toggle_on_knob: RgbaColor::from_hex(0xFFFFFF, 1.0),
            danger: RgbaColor::from_hex(0xB91C1C, 1.0),
            danger_soft: RgbaColor::from_hex(0xFDECEC, 1.0),
            warning: RgbaColor::from_hex(0x9A3412, 1.0),
            warning_soft: RgbaColor::from_hex(0xFEF2E6, 1.0),
            focus_ring: RgbaColor::from_hex(0x0F5CBD, 1.0),
            scroll_track: RgbaColor::from_hex(0xEBEBEF, 1.0),
            scroll_thumb: RgbaColor::from_hex(0x8E8E98, 1.0),
        }
    }

    /// 深色纯色高对比度 Token（柔和深炭灰分层，避免纯黑刺眼）。
    pub const fn dark() -> Self {
        Self {
            is_light: false,
            window_bg: RgbaColor::from_hex(0x202020, 1.0),
            sidebar_bg: RgbaColor::from_hex(0x191919, 1.0),
            sidebar_border: RgbaColor::from_hex(0x343438, 1.0),
            nav_hover: RgbaColor::from_hex(0x28282C, 1.0),
            nav_active: RgbaColor::from_hex(0x24344A, 1.0),
            nav_indicator: RgbaColor::from_hex(0x60A5FA, 1.0),
            card_bg: RgbaColor::from_hex(0x2B2B2E, 1.0),
            card_border: RgbaColor::from_hex(0x3F3F45, 1.0),
            divider: RgbaColor::from_hex(0x39393F, 1.0),
            footer_bg: RgbaColor::from_hex(0x1B1B1E, 1.0),
            footer_border: RgbaColor::from_hex(0x343438, 1.0),
            text_primary: RgbaColor::from_hex(0xF4F4F6, 1.0),
            text_secondary: RgbaColor::from_hex(0xB8B8C2, 1.0),
            text_disabled: RgbaColor::from_hex(0x82828C, 1.0),
            text_on_accent: RgbaColor::from_hex(0x0B1220, 1.0),
            text_on_danger: RgbaColor::from_hex(0x1F0808, 1.0),
            accent: RgbaColor::from_hex(0x60A5FA, 1.0),
            accent_hover: RgbaColor::from_hex(0x7DB8FC, 1.0),
            accent_soft: RgbaColor::from_hex(0x20324A, 1.0),
            control_bg: RgbaColor::from_hex(0x343439, 1.0),
            control_hover: RgbaColor::from_hex(0x414148, 1.0),
            control_border: RgbaColor::from_hex(0x52525B, 1.0),
            control_disabled_bg: RgbaColor::from_hex(0x27272B, 1.0),
            control_disabled_border: RgbaColor::from_hex(0x39393F, 1.0),
            toggle_off_track: RgbaColor::from_hex(0x2B2B2E, 1.0),
            toggle_off_border: RgbaColor::from_hex(0x9CA3AF, 1.0),
            toggle_off_knob: RgbaColor::from_hex(0xE4E4E7, 1.0),
            toggle_on_track: RgbaColor::from_hex(0x60A5FA, 1.0),
            toggle_on_knob: RgbaColor::from_hex(0x0B1220, 1.0),
            danger: RgbaColor::from_hex(0xF87171, 1.0),
            danger_soft: RgbaColor::from_hex(0x3F2224, 1.0),
            warning: RgbaColor::from_hex(0xFBBF24, 1.0),
            warning_soft: RgbaColor::from_hex(0x3B2F18, 1.0),
            focus_ring: RgbaColor::from_hex(0x93C5FD, 1.0),
            scroll_track: RgbaColor::from_hex(0x242427, 1.0),
            scroll_thumb: RgbaColor::from_hex(0x6E6E78, 1.0),
        }
    }

    /// 按明暗标志获取对应色板。
    pub const fn for_mode(is_light: bool) -> Self {
        if is_light {
            Self::light()
        } else {
            Self::dark()
        }
    }

    /// 返回所有 Token 列表，供单测校验全部为纯色不透明（`a == 1.0`）。
    #[cfg(test)]
    pub(crate) fn all_colors(self) -> [RgbaColor; 36] {
        [
            self.window_bg,
            self.sidebar_bg,
            self.sidebar_border,
            self.nav_hover,
            self.nav_active,
            self.nav_indicator,
            self.card_bg,
            self.card_border,
            self.divider,
            self.footer_bg,
            self.footer_border,
            self.text_primary,
            self.text_secondary,
            self.text_disabled,
            self.text_on_accent,
            self.text_on_danger,
            self.accent,
            self.accent_hover,
            self.accent_soft,
            self.control_bg,
            self.control_hover,
            self.control_border,
            self.control_disabled_bg,
            self.control_disabled_border,
            self.toggle_off_track,
            self.toggle_off_border,
            self.toggle_off_knob,
            self.toggle_on_track,
            self.toggle_on_knob,
            self.danger,
            self.danger_soft,
            self.warning,
            self.warning_soft,
            self.focus_ring,
            self.scroll_track,
            self.scroll_thumb,
        ]
    }
}

/// 字体层级规范（逻辑 DIP 字号，F2 映射至 DirectWrite TextFormat）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SettingsTypography {
    pub page_title_dip: f32,
    pub section_title_dip: f32,
    pub control_title_dip: f32,
    pub control_desc_dip: f32,
    pub nav_item_dip: f32,
    pub button_dip: f32,
    pub badge_dip: f32,
    pub footer_status_dip: f32,
}

pub const SETTINGS_TYPOGRAPHY: SettingsTypography = SettingsTypography {
    page_title_dip: 22.0,
    section_title_dip: 14.0,
    control_title_dip: 13.5,
    control_desc_dip: 12.0,
    nav_item_dip: 13.5,
    button_dip: 13.0,
    badge_dip: 12.0,
    footer_status_dip: 12.5,
};

/// 窗口默认/最小逻辑尺寸与圆角/间距常量（DIP）。
pub const DEFAULT_WINDOW_W_DIP: f32 = 760.0;
pub const DEFAULT_WINDOW_H_DIP: f32 = 580.0;
pub const MIN_WINDOW_W_DIP: f32 = 640.0;
pub const MIN_WINDOW_H_DIP: f32 = 460.0;
pub const SIDEBAR_W_WIDE_DIP: f32 = 188.0;
pub const SIDEBAR_W_COMPACT_DIP: f32 = 172.0;
pub const SIDEBAR_BREAKPOINT_W_DIP: f32 = 720.0;
pub const FOOTER_H_DIP: f32 = 60.0;
pub const CARD_RADIUS_DIP: f32 = 8.0;
pub const CONTROL_RADIUS_DIP: f32 = 6.0;
pub const FOCUS_RING_STROKE_DIP: f32 = 2.0;
pub const SCROLL_BAR_W_DIP: f32 = 6.0;
pub const SCROLL_BAR_MARGIN_DIP: f32 = 4.0;
pub const SCROLL_STEP_DIP: f32 = 48.0;
