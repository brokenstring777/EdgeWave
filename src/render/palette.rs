use crate::core::theme_luminance::tune_accent_for_theme;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D1_GRADIENT_STOP};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub scrim_rgb: (u8, u8, u8),
    pub text_primary: D2D1_COLOR_F,
    pub text_secondary: D2D1_COLOR_F,
    pub text_shadow: D2D1_COLOR_F,
    pub text_danger: D2D1_COLOR_F,
    pub pill_fill: D2D1_COLOR_F,
    pub pill_fill_hover: D2D1_COLOR_F,
    pub pill_border: D2D1_COLOR_F,
    pub glass_top: D2D1_COLOR_F,
    pub glass_bottom: D2D1_COLOR_F,
    pub glass_sheen: D2D1_COLOR_F,
    pub glass_rim_bright: D2D1_COLOR_F,
    pub glass_rim_soft: D2D1_COLOR_F,
    pub glass_cursor_glow: D2D1_COLOR_F,
    pub glass_cursor_rim: D2D1_COLOR_F,
    pub menu_top: D2D1_COLOR_F,
    pub menu_bottom: D2D1_COLOR_F,
    pub menu_hover: D2D1_COLOR_F,
    pub menu_shadow: D2D1_COLOR_F,
    pub folder_back: D2D1_COLOR_F,
    pub folder_front_top: D2D1_COLOR_F,
    pub folder_front_bottom: D2D1_COLOR_F,
    pub folder_glyph: D2D1_COLOR_F,
    pub divider: D2D1_COLOR_F,
    pub accent: D2D1_COLOR_F,
    pub scroll_thumb: D2D1_COLOR_F,
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: (r as f32) / 255.0,
        g: (g as f32) / 255.0,
        b: (b as f32) / 255.0,
        a,
    }
}

pub fn with_alpha(mut c: D2D1_COLOR_F, factor: f32) -> D2D1_COLOR_F {
    c.a = (c.a * factor).clamp(0.0, 1.0);
    c
}

fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    lerp_f32(f32::from(a), f32::from(b), t)
        .round()
        .clamp(0.0, 255.0) as u8
}

fn lerp_color(a: D2D1_COLOR_F, b: D2D1_COLOR_F, t: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: lerp_f32(a.r, b.r, t),
        g: lerp_f32(a.g, b.g, t),
        b: lerp_f32(a.b, b.b, t),
        a: lerp_f32(a.a, b.a, t),
    }
}

fn mix_rgb(a: [f32; 3], b: [f32; 3], factor_b: f32) -> [f32; 3] {
    [
        lerp_f32(a[0], b[0], factor_b).clamp(0.0, 1.0),
        lerp_f32(a[1], b[1], factor_b).clamp(0.0, 1.0),
        lerp_f32(a[2], b[2], factor_b).clamp(0.0, 1.0),
    ]
}

impl Palette {
    pub const fn dark() -> Self {
        Self {
            scrim_rgb: (12, 14, 20),
            text_primary: rgba(245, 247, 252, 0.96),
            text_secondary: rgba(226, 232, 242, 0.72),
            text_shadow: rgba(0, 0, 0, 0.52),
            text_danger: rgba(248, 113, 113, 0.96),
            pill_fill: rgba(255, 255, 255, 0.10),
            pill_fill_hover: rgba(255, 255, 255, 0.16),
            pill_border: rgba(255, 255, 255, 0.22),
            glass_top: rgba(42, 50, 68, 0.78),
            glass_bottom: rgba(20, 24, 35, 0.86),
            glass_sheen: rgba(255, 255, 255, 0.22),
            glass_rim_bright: rgba(255, 255, 255, 0.52),
            glass_rim_soft: rgba(147, 197, 253, 0.20),
            glass_cursor_glow: rgba(255, 255, 255, 0.14),
            glass_cursor_rim: rgba(255, 255, 255, 0.82),
            menu_top: rgba(34, 40, 56, 0.90),
            menu_bottom: rgba(18, 22, 32, 0.95),
            menu_hover: rgba(255, 255, 255, 0.14),
            menu_shadow: rgba(0, 0, 0, 0.36),
            folder_back: rgba(74, 144, 226, 0.76),
            folder_front_top: rgba(164, 212, 255, 0.72),
            folder_front_bottom: rgba(72, 134, 216, 0.66),
            folder_glyph: rgba(255, 255, 255, 0.94),
            divider: rgba(255, 255, 255, 0.14),
            accent: rgba(147, 197, 253, 0.96),
            scroll_thumb: rgba(245, 247, 252, 0.68),
        }
    }

    pub const fn light() -> Self {
        Self {
            scrim_rgb: (246, 248, 252),
            text_primary: rgba(20, 24, 34, 0.95),
            text_secondary: rgba(42, 48, 64, 0.72),
            text_shadow: rgba(255, 255, 255, 0.45),
            text_danger: rgba(220, 38, 38, 0.95),
            pill_fill: rgba(255, 255, 255, 0.46),
            pill_fill_hover: rgba(255, 255, 255, 0.64),
            pill_border: rgba(255, 255, 255, 0.82),
            glass_top: rgba(255, 255, 255, 0.86),
            glass_bottom: rgba(235, 241, 250, 0.82),
            glass_sheen: rgba(255, 255, 255, 0.56),
            glass_rim_bright: rgba(255, 255, 255, 0.96),
            glass_rim_soft: rgba(59, 130, 246, 0.24),
            glass_cursor_glow: rgba(255, 255, 255, 0.44),
            glass_cursor_rim: rgba(255, 255, 255, 1.0),
            menu_top: rgba(255, 255, 255, 0.92),
            menu_bottom: rgba(238, 243, 251, 0.94),
            menu_hover: rgba(37, 99, 235, 0.11),
            menu_shadow: rgba(15, 23, 42, 0.18),
            folder_back: rgba(59, 130, 246, 0.84),
            folder_front_top: rgba(147, 197, 253, 0.88),
            folder_front_bottom: rgba(59, 130, 246, 0.80),
            folder_glyph: rgba(255, 255, 255, 0.96),
            divider: rgba(20, 24, 34, 0.11),
            accent: rgba(37, 99, 235, 0.95),
            scroll_thumb: rgba(20, 24, 34, 0.68),
        }
    }

    pub fn is_light(&self) -> bool {
        self.scrim_rgb.0 > 128
    }

    pub fn from_theme_name(theme: &str) -> Self {
        if theme.eq_ignore_ascii_case("light") {
            Self::light()
        } else {
            Self::dark()
        }
    }

    /// 将壁纸动态提取的主题色和谐注入到强调色、玻璃折射柔边、文件夹玻璃色调与悬停微染中。
    pub fn with_wallpaper_accent(mut self, raw_rgb: [u8; 3], is_light: bool) -> Self {
        let tuned = tune_accent_for_theme(raw_rgb, is_light);
        let a = [
            f32::from(tuned[0]) / 255.0,
            f32::from(tuned[1]) / 255.0,
            f32::from(tuned[2]) / 255.0,
        ];
        self.accent = D2D1_COLOR_F {
            r: a[0],
            g: a[1],
            b: a[2],
            a: if is_light { 0.96 } else { 0.97 },
        };
        self.scroll_thumb = with_alpha(self.accent, 0.82);
        self.glass_rim_soft = D2D1_COLOR_F {
            r: a[0],
            g: a[1],
            b: a[2],
            a: if is_light { 0.26 } else { 0.24 },
        };

        let back = if is_light {
            mix_rgb(a, [0.18, 0.22, 0.28], 0.15)
        } else {
            mix_rgb(a, [0.16, 0.20, 0.28], 0.30)
        };
        let top = mix_rgb(a, [1.0, 1.0, 1.0], if is_light { 0.36 } else { 0.28 });
        let bot = mix_rgb(a, [0.12, 0.16, 0.24], if is_light { 0.08 } else { 0.26 });

        self.folder_back = D2D1_COLOR_F {
            r: back[0],
            g: back[1],
            b: back[2],
            a: if is_light { 0.84 } else { 0.76 },
        };
        self.folder_front_top = D2D1_COLOR_F {
            r: top[0],
            g: top[1],
            b: top[2],
            a: if is_light { 0.88 } else { 0.74 },
        };
        self.folder_front_bottom = D2D1_COLOR_F {
            r: bot[0],
            g: bot[1],
            b: bot[2],
            a: if is_light { 0.80 } else { 0.68 },
        };
        if is_light {
            self.menu_hover = D2D1_COLOR_F {
                r: a[0],
                g: a[1],
                b: a[2],
                a: 0.12,
            };
        } else {
            let glass_tint_top = mix_rgb([0.16, 0.20, 0.27], a, 0.16);
            let glass_tint_bot = mix_rgb([0.08, 0.10, 0.14], a, 0.10);
            self.glass_top = D2D1_COLOR_F {
                r: glass_tint_top[0],
                g: glass_tint_top[1],
                b: glass_tint_top[2],
                a: self.glass_top.a,
            };
            self.glass_bottom = D2D1_COLOR_F {
                r: glass_tint_bot[0],
                g: glass_tint_bot[1],
                b: glass_tint_bot[2],
                a: self.glass_bottom.a,
            };
        }
        self
    }

    /// 300ms 调色板平滑插值，避免幻灯片切图或动态壁纸变色时出现生硬跳变。
    pub fn lerp(from: Self, to: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            scrim_rgb: (
                lerp_u8(from.scrim_rgb.0, to.scrim_rgb.0, t),
                lerp_u8(from.scrim_rgb.1, to.scrim_rgb.1, t),
                lerp_u8(from.scrim_rgb.2, to.scrim_rgb.2, t),
            ),
            text_primary: lerp_color(from.text_primary, to.text_primary, t),
            text_secondary: lerp_color(from.text_secondary, to.text_secondary, t),
            text_shadow: lerp_color(from.text_shadow, to.text_shadow, t),
            text_danger: lerp_color(from.text_danger, to.text_danger, t),
            pill_fill: lerp_color(from.pill_fill, to.pill_fill, t),
            pill_fill_hover: lerp_color(from.pill_fill_hover, to.pill_fill_hover, t),
            pill_border: lerp_color(from.pill_border, to.pill_border, t),
            glass_top: lerp_color(from.glass_top, to.glass_top, t),
            glass_bottom: lerp_color(from.glass_bottom, to.glass_bottom, t),
            glass_sheen: lerp_color(from.glass_sheen, to.glass_sheen, t),
            glass_rim_bright: lerp_color(from.glass_rim_bright, to.glass_rim_bright, t),
            glass_rim_soft: lerp_color(from.glass_rim_soft, to.glass_rim_soft, t),
            glass_cursor_glow: lerp_color(from.glass_cursor_glow, to.glass_cursor_glow, t),
            glass_cursor_rim: lerp_color(from.glass_cursor_rim, to.glass_cursor_rim, t),
            menu_top: lerp_color(from.menu_top, to.menu_top, t),
            menu_bottom: lerp_color(from.menu_bottom, to.menu_bottom, t),
            menu_hover: lerp_color(from.menu_hover, to.menu_hover, t),
            menu_shadow: lerp_color(from.menu_shadow, to.menu_shadow, t),
            folder_back: lerp_color(from.folder_back, to.folder_back, t),
            folder_front_top: lerp_color(from.folder_front_top, to.folder_front_top, t),
            folder_front_bottom: lerp_color(from.folder_front_bottom, to.folder_front_bottom, t),
            folder_glyph: lerp_color(from.folder_glyph, to.folder_glyph, t),
            divider: lerp_color(from.divider, to.divider, t),
            accent: lerp_color(from.accent, to.accent, t),
            scroll_thumb: lerp_color(from.scroll_thumb, to.scroll_thumb, t),
        }
    }

    pub fn scrim_stops(&self, max_opacity: f32, alpha_scale: f32) -> [D2D1_GRADIENT_STOP; 4] {
        let base = max_opacity.clamp(0.20, 0.85) * alpha_scale.clamp(0.0, 1.0);
        let (r, g, b) = self.scrim_rgb;
        [
            D2D1_GRADIENT_STOP {
                position: 0.00,
                color: rgba(r, g, b, base),
            },
            D2D1_GRADIENT_STOP {
                position: 0.55,
                color: rgba(r, g, b, base * (0.34 / 0.56)),
            },
            D2D1_GRADIENT_STOP {
                position: 0.82,
                color: rgba(r, g, b, base * (0.10 / 0.56)),
            },
            D2D1_GRADIENT_STOP {
                position: 1.00,
                color: rgba(r, g, b, 0.0),
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luma(c: D2D1_COLOR_F) -> f32 {
        0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
    }

    #[test]
    fn scroll_thumb_distinguishes_themes_and_follows_wallpaper_accent() {
        let dark = Palette::dark();
        let light = Palette::light();
        assert!(dark.scroll_thumb.a >= 0.60);
        assert!(light.scroll_thumb.a >= 0.60);
        assert!(
            luma(dark.scroll_thumb) - luma(light.scroll_thumb) > 0.6,
            "dark={:?} light={:?}",
            dark.scroll_thumb,
            light.scroll_thumb
        );

        let raw_rgb = [235, 96, 64];
        let dark_acc = dark.with_wallpaper_accent(raw_rgb, false);
        assert!((dark_acc.scroll_thumb.r - dark_acc.accent.r).abs() < 1e-4);
        assert!((dark_acc.scroll_thumb.g - dark_acc.accent.g).abs() < 1e-4);
        assert!((dark_acc.scroll_thumb.b - dark_acc.accent.b).abs() < 1e-4);
        assert!(dark_acc.scroll_thumb.a >= 0.60);

        let light_acc = light.with_wallpaper_accent(raw_rgb, true);
        assert!((light_acc.scroll_thumb.r - light_acc.accent.r).abs() < 1e-4);
        assert!((light_acc.scroll_thumb.g - light_acc.accent.g).abs() < 1e-4);
        assert!((light_acc.scroll_thumb.b - light_acc.accent.b).abs() < 1e-4);

        let mid = Palette::lerp(dark, light_acc, 0.5);
        assert!(
            (mid.scroll_thumb.r - (dark.scroll_thumb.r + light_acc.scroll_thumb.r) * 0.5).abs()
                < 1e-4
        );
    }
}
