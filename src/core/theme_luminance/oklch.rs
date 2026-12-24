//! 纯 Rust OKLab / OKLCH 色彩空间转换、保色相色域二分裁剪与主题强调色微调。

/// OKLab 感知均匀色彩空间坐标。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklab {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

/// OKLCH 感知极坐标（明度、彩度、0°..360° 色相角）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklch {
    pub l: f32,
    pub c: f32,
    pub h_deg: f32,
}

const GAMUT_BISECT_STEPS: usize = 16;
const GAMUT_EPS: f32 = 1e-5;
const ACHROMATIC_CHROMA_EPS: f32 = 1e-6;
const TUNE_GRAY_CHROMA_THRESHOLD: f32 = 0.015;
const TUNE_DARK_GRAY_L: f32 = 0.78;
const TUNE_LIGHT_GRAY_L: f32 = 0.46;

#[inline]
fn clamp_unit(c: f32) -> f32 {
    if c.is_nan() {
        0.0
    } else {
        c.clamp(0.0, 1.0)
    }
}

/// 将任意角度归一化至半开区间 `0.0..360.0`（非有限值回退 `0.0`）。
#[inline]
pub fn normalize_hue_deg(h_deg: f32) -> f32 {
    if !h_deg.is_finite() {
        return 0.0;
    }
    let h = h_deg.rem_euclid(360.0);
    if h >= 360.0 {
        0.0
    } else {
        h
    }
}

/// 标准 IEC 61966-2-1 sRGB 去 gamma 线性化，输入与输出均夹紧至 `0.0..=1.0`。
#[inline]
pub fn srgb_to_linear(c: f32) -> f32 {
    let x = clamp_unit(c);
    let out = if x <= 0.040_45 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    };
    clamp_unit(out)
}

/// 标准 IEC 61966-2-1 线性 RGB 编码回 sRGB，输入与输出均夹紧至 `0.0..=1.0`。
#[inline]
pub fn linear_to_srgb(c: f32) -> f32 {
    let x = clamp_unit(c);
    let out = if x <= 0.003_130_8 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    };
    clamp_unit(out)
}

/// 将线性 sRGB `(r, g, b)` 转换为标准 Björn Ottosson OKLab。
#[inline]
pub fn linear_srgb_to_oklab(r: f32, g: f32, b: f32) -> Oklab {
    let l = 0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b;
    let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
    let s = 0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b;

    let l_ = l.cbrt();
    let m_ = m.cbrt();
    let s_ = s.cbrt();

    Oklab {
        l: 0.210_454_26 * l_ + 0.793_617_8 * m_ - 0.004_072_047 * s_,
        a: 1.977_998_5 * l_ - 2.428_592_2 * m_ + 0.450_593_7 * s_,
        b: 0.025_904_037 * l_ + 0.782_771_77 * m_ - 0.808_675_77 * s_,
    }
}

/// 将标准 Björn Ottosson OKLab 转换回线性 sRGB（可能超出 `0.0..=1.0` 色域）。
#[inline]
pub fn oklab_to_linear_srgb(lab: Oklab) -> [f32; 3] {
    let l_ = lab.l + 0.396_337_78 * lab.a + 0.215_803_76 * lab.b;
    let m_ = lab.l - 0.105_561_346 * lab.a - 0.063_854_17 * lab.b;
    let s_ = lab.l - 0.089_484_18 * lab.a - 1.291_485_5 * lab.b;

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

/// OKLab 转 OKLCH，`h_deg` 规范化至 `0.0..360.0`。
#[inline]
pub fn oklab_to_oklch(lab: Oklab) -> Oklch {
    let c = lab.a.hypot(lab.b);
    let h_deg = if !c.is_finite() || c <= ACHROMATIC_CHROMA_EPS {
        0.0
    } else {
        normalize_hue_deg(lab.b.atan2(lab.a).to_degrees())
    };
    Oklch {
        l: lab.l,
        c: if c.is_finite() { c } else { 0.0 },
        h_deg,
    }
}

/// OKLCH 转 OKLab。
#[inline]
pub fn oklch_to_oklab(lch: Oklch) -> Oklab {
    let c = if lch.c.is_finite() {
        lch.c.max(0.0)
    } else {
        0.0
    };
    let h_rad = normalize_hue_deg(lch.h_deg).to_radians();
    Oklab {
        l: lch.l,
        a: c * h_rad.cos(),
        b: c * h_rad.sin(),
    }
}

/// 将 8-bit sRGB 像素直接转换为 OKLab。
#[inline]
pub fn srgb_u8_to_oklab(rgb: [u8; 3]) -> Oklab {
    linear_srgb_to_oklab(
        srgb_to_linear(f32::from(rgb[0]) / 255.0),
        srgb_to_linear(f32::from(rgb[1]) / 255.0),
        srgb_to_linear(f32::from(rgb[2]) / 255.0),
    )
}

/// 将 8-bit sRGB 像素直接转换为 OKLCH。
#[inline]
pub fn srgb_u8_to_oklch(rgb: [u8; 3]) -> Oklch {
    oklab_to_oklch(srgb_u8_to_oklab(rgb))
}

#[inline]
fn in_srgb_gamut(lin: [f32; 3]) -> bool {
    lin.iter()
        .all(|&v| v.is_finite() && (-GAMUT_EPS..=(1.0 + GAMUT_EPS)).contains(&v))
}

#[inline]
fn linear_rgb_from_lch(l: f32, c: f32, h_deg: f32) -> [f32; 3] {
    oklab_to_linear_srgb(oklch_to_oklab(Oklch { l, c, h_deg }))
}

fn oklch_to_srgb_f32_gamut_mapped(l: f32, c: f32, h_deg: f32) -> [f32; 3] {
    let target_l = clamp_unit(l);
    let target_c = if c.is_finite() { c.max(0.0) } else { 0.0 };
    let target_h = normalize_hue_deg(h_deg);

    let direct = linear_rgb_from_lch(target_l, target_c, target_h);
    let lin = if in_srgb_gamut(direct) {
        direct
    } else {
        // 固定明度与色相，在 [0, c] 内二分查找最大合法彩度，避免通道截断导致偏色
        let mut lo = 0.0_f32;
        let mut hi = target_c;
        for _ in 0..GAMUT_BISECT_STEPS {
            let mid = 0.5 * (lo + hi);
            let candidate = linear_rgb_from_lch(target_l, mid, target_h);
            if in_srgb_gamut(candidate) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        linear_rgb_from_lch(target_l, lo, target_h)
    };

    [
        linear_to_srgb(lin[0]),
        linear_to_srgb(lin[1]),
        linear_to_srgb(lin[2]),
    ]
}

/// 将 OKLCH 经保色相二分色域映射转换回 8-bit sRGB。
pub fn oklch_to_srgb_gamut_mapped(l: f32, c: f32, h_deg: f32) -> [u8; 3] {
    let rgb = oklch_to_srgb_f32_gamut_mapped(l, c, h_deg);
    [
        (rgb[0] * 255.0).round().clamp(0.0, 255.0) as u8,
        (rgb[1] * 255.0).round().clamp(0.0, 255.0) as u8,
        (rgb[2] * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

/// 在 OKLab 空间线性插值两个归一化 sRGB 颜色，并安全映射回归一化 sRGB。
pub fn lerp_srgb_oklab(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    if t.is_nan() || t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let t = t.clamp(0.0, 1.0);
    let lab_a = linear_srgb_to_oklab(
        srgb_to_linear(a[0]),
        srgb_to_linear(a[1]),
        srgb_to_linear(a[2]),
    );
    let lab_b = linear_srgb_to_oklab(
        srgb_to_linear(b[0]),
        srgb_to_linear(b[1]),
        srgb_to_linear(b[2]),
    );
    let mixed = Oklab {
        l: lab_a.l + (lab_b.l - lab_a.l) * t,
        a: lab_a.a + (lab_b.a - lab_a.a) * t,
        b: lab_a.b + (lab_b.b - lab_a.b) * t,
    };
    let lch = oklab_to_oklch(mixed);
    oklch_to_srgb_f32_gamut_mapped(lch.l, lch.c, lch.h_deg)
}

/// 计算两个 8-bit sRGB 颜色在 OKLab 空间的欧氏距离。
pub fn oklab_distance(a: [u8; 3], b: [u8; 3]) -> f32 {
    let la = srgb_u8_to_oklab(a);
    let lb = srgb_u8_to_oklab(b);
    let dl = la.l - lb.l;
    let da = la.a - lb.a;
    let db = la.b - lb.b;
    (dl * dl + da * da + db * db).sqrt()
}

/// 计算两个色相角（度）的最短圆周夹角，返回值位于 `0.0..=180.0`。
pub fn circular_hue_diff_deg(h1: f32, h2: f32) -> f32 {
    let diff = (normalize_hue_deg(h1) - normalize_hue_deg(h2)).abs();
    diff.min(360.0 - diff).clamp(0.0, 180.0)
}

/// 在 OKLCH 空间将原始壁纸强调色微调至深色/浅色模式高可读、柔和高级区间。
pub fn tune_accent_for_theme_oklch(rgb: [u8; 3], is_light: bool) -> [u8; 3] {
    let lch = srgb_u8_to_oklch(rgb);
    if lch.c < TUNE_GRAY_CHROMA_THRESHOLD {
        let gray_l = if is_light {
            TUNE_LIGHT_GRAY_L
        } else {
            TUNE_DARK_GRAY_L
        };
        return oklch_to_srgb_gamut_mapped(gray_l, 0.0, 0.0);
    }

    let (target_l, target_c) = if is_light {
        (lch.l.clamp(0.46, 0.55), lch.c.clamp(0.11, 0.165))
    } else {
        (lch.l.clamp(0.74, 0.82), lch.c.clamp(0.09, 0.145))
    };
    oklch_to_srgb_gamut_mapped(target_l, target_c, lch.h_deg)
}
