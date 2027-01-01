pub mod hysteresis;
pub mod log_gate;
pub mod oklch;
pub mod per_monitor;

pub use hysteresis::{
    adjusted_dynamic_poll_interval_ms, is_live_thumb_fresh, DynamicPollHealth, ThemeStabilizeInput,
};
pub use log_gate::{
    now_unix_ms, ThemeLogGate, ThemeLogLevel,
};
pub use oklch::lerp_srgb_oklab;
pub use per_monitor::{
    colorref_to_rgb, crop_bgra_normalized, match_wallpaper_entries, normalized_crop_in_bounds,
    solid_color_theme_metrics, virtual_desktop_bounds, MonitorThemeOutput, PerMonitorThemeCache,
};

/// 浅色主题进入阈值（高于此感知明度切换为浅色主题）
const LIGHT_ENTER_THRESHOLD: f32 = 0.70;
/// 浅色主题退出阈值（低于此感知明度切换回深色主题），形成迟滞带防止临界壁纸闪烁
const LIGHT_EXIT_THRESHOLD: f32 = 0.60;
/// 首次采样无历史状态时的中点阈值
const LIGHT_INITIAL_THRESHOLD: f32 = 0.66;

const HUE_BINS: usize = 36;
const MIN_CHROMATIC_AREA_RATIO: f64 = 0.06;
const MIN_PEAK_HUE_SHARE: f32 = 0.04;
const MIN_PIXEL_LIGHTNESS: f32 = 0.16;
const MAX_PIXEL_LIGHTNESS: f32 = 0.96;
const MIN_PIXEL_CHROMA: f32 = 0.032;
const PALE_HIGHLIGHT_LIGHTNESS: f32 = 0.92;
const PALE_HIGHLIGHT_CHROMA: f32 = 0.05;
const MIN_ACCENT_CHROMA: f32 = 0.035;
const NEIGHBOR_WEIGHT_RATIO: f64 = 0.25;
const NEIGHBOR_BLEND_FACTOR: f64 = 0.45;
const TRIM_LOW_FRACTION: f64 = 0.10;
const TRIM_HIGH_FRACTION: f64 = 0.85;
const TRIMMED_MEAN_WEIGHT: f32 = 0.65;
const MEDIAN_WEIGHT: f32 = 0.35;
const CIE_Y_EPSILON: f32 = 0.008_856_452;
const CIE_KAPPA_DIV_100: f32 = 9.032_963;

/// 36 桶（每桶 10°）环状平滑后的色相面积占比分布。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HueProfile {
    pub bins: [f32; HUE_BINS],
}

impl Default for HueProfile {
    fn default() -> Self {
        Self {
            bins: [0.0; HUE_BINS],
        }
    }
}

impl HueProfile {
    /// 返回指定色相角度（度）所在桶的平滑得分。
    pub fn score_at_hue(&self, hue_deg: f32) -> f32 {
        let bin = hue_to_bin(hue_deg);
        self.bins[bin]
    }

    /// 返回平滑得分最高的桶索引与得分；全零时返回 `None`。
    pub fn peak(&self) -> Option<(usize, f32)> {
        self.bins
            .iter()
            .copied()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|(_, score)| *score > 0.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeThemeMetrics {
    pub luminance: f32,
    pub accent_rgb: Option<[u8; 3]>,
    pub hue_profile: HueProfile,
}

struct SampleRegion {
    luma_x0: usize,
    luma_x1: usize,
    luma_y0: usize,
    luma_y1: usize,
    accent_x0: usize,
    accent_x1: usize,
    accent_y0: usize,
    accent_y1: usize,
    trigger_boost: f64,
}

#[inline]
fn hue_to_bin(hue_deg: f32) -> usize {
    ((oklch::normalize_hue_deg(hue_deg) / 10.0).floor() as usize).min(HUE_BINS - 1)
}

#[inline]
fn linear_rgb_to_cie_lightness(rl: f32, gl: f32, bl: f32) -> f32 {
    let y = (0.2126 * rl + 0.7152 * gl + 0.0722 * bl).clamp(0.0, 1.0);
    let l_star = if y > CIE_Y_EPSILON {
        1.16 * y.cbrt() - 0.16
    } else {
        CIE_KAPPA_DIV_100 * y
    };
    l_star.clamp(0.0, 1.0)
}

fn summarize_perceived_luminance(samples: &mut [f32]) -> Option<f32> {
    if samples.is_empty() {
        return None;
    }
    samples.sort_by(f32::total_cmp);
    let n = samples.len();
    let lo = ((n as f64) * TRIM_LOW_FRACTION).floor() as usize;
    let hi = ((n as f64) * TRIM_HIGH_FRACTION).ceil() as usize;
    let trimmed = if n >= 4 && hi > lo && hi <= n {
        &samples[lo..hi]
    } else {
        &samples[..]
    };
    let trimmed_mean =
        (trimmed.iter().map(|&v| f64::from(v)).sum::<f64>() / (trimmed.len() as f64)) as f32;
    let median = if n % 2 == 1 {
        samples[n / 2]
    } else {
        0.5 * (samples[n / 2 - 1] + samples[n / 2])
    };
    Some((TRIMMED_MEAN_WEIGHT * trimmed_mean + MEDIAN_WEIGHT * median).clamp(0.0, 1.0))
}

fn sample_theme_with_region(
    width: u32,
    height: u32,
    bgra: &[u8],
    region: SampleRegion,
) -> Option<EdgeThemeMetrics> {
    let w = width as usize;
    let h = height as usize;
    let luma_cap = (region.luma_x1.saturating_sub(region.luma_x0))
        .saturating_mul(region.luma_y1.saturating_sub(region.luma_y0));
    let mut luma_samples = Vec::with_capacity(luma_cap);

    let mut raw_weight = [0.0f64; HUE_BINS];
    let mut l_sum = [0.0f64; HUE_BINS];
    let mut a_sum = [0.0f64; HUE_BINS];
    let mut b_sum = [0.0f64; HUE_BINS];
    let mut total_area_weight = 0.0f64;
    let mut chromatic_area_weight = 0.0f64;

    for y in 0..h {
        let row_offset = y * w * 4;
        let in_luma_y = y >= region.luma_y0 && y < region.luma_y1;
        let in_accent_y = y >= region.accent_y0 && y < region.accent_y1;
        if !in_luma_y && !in_accent_y {
            continue;
        }
        for x in 0..w {
            let in_trigger = in_luma_y && x >= region.luma_x0 && x < region.luma_x1;
            let in_accent = in_accent_y && x >= region.accent_x0 && x < region.accent_x1;
            if !in_trigger && !in_accent {
                continue;
            }
            let idx = row_offset + x * 4;
            let bl = oklch::srgb_to_linear(f32::from(bgra[idx]) / 255.0);
            let gl = oklch::srgb_to_linear(f32::from(bgra[idx + 1]) / 255.0);
            let rl = oklch::srgb_to_linear(f32::from(bgra[idx + 2]) / 255.0);

            if in_trigger {
                luma_samples.push(linear_rgb_to_cie_lightness(rl, gl, bl));
            }
            if !in_accent {
                continue;
            }

            let region_boost = if in_trigger {
                region.trigger_boost
            } else {
                1.0
            };
            total_area_weight += region_boost;

            let lab = oklch::linear_srgb_to_oklab(rl, gl, bl);
            let lch = oklch::oklab_to_oklch(lab);
            let is_pale_highlight =
                lab.l > PALE_HIGHLIGHT_LIGHTNESS && lch.c < PALE_HIGHLIGHT_CHROMA;
            if (MIN_PIXEL_LIGHTNESS..=MAX_PIXEL_LIGHTNESS).contains(&lab.l)
                && lch.c >= MIN_PIXEL_CHROMA
                && !is_pale_highlight
            {
                chromatic_area_weight += region_boost;
                let chroma_bonus = 1.0 + 1.8 * (lch.c / 0.18).min(1.2);
                let lightness_bonus = 1.0 - ((lab.l - 0.58).abs() * 0.7).min(0.45);
                let weight = region_boost * f64::from(chroma_bonus) * f64::from(lightness_bonus);
                let bin = hue_to_bin(lch.h_deg);
                raw_weight[bin] += weight;
                l_sum[bin] += f64::from(lab.l) * weight;
                a_sum[bin] += f64::from(lab.a) * weight;
                b_sum[bin] += f64::from(lab.b) * weight;
            }
        }
    }

    let luminance = summarize_perceived_luminance(&mut luma_samples)?;
    let inv_total = if total_area_weight > 0.0 {
        1.0 / total_area_weight
    } else {
        0.0
    };

    let mut profile_bins = [0.0f32; HUE_BINS];
    for (i, slot) in profile_bins.iter_mut().enumerate() {
        let prev = (i + HUE_BINS - 1) % HUE_BINS;
        let next = (i + 1) % HUE_BINS;
        let smoothed = 0.25 * raw_weight[prev] + 0.50 * raw_weight[i] + 0.25 * raw_weight[next];
        *slot = (smoothed * inv_total) as f32;
    }
    let hue_profile = HueProfile { bins: profile_bins };

    let accent_rgb = if total_area_weight <= 0.0
        || chromatic_area_weight / total_area_weight < MIN_CHROMATIC_AREA_RATIO
    {
        None
    } else {
        hue_profile
            .peak()
            .filter(|(_, peak_share)| *peak_share >= MIN_PEAK_HUE_SHARE)
            .and_then(|(b, _)| {
                let center_raw = raw_weight[b];
                let mut tw = center_raw;
                let mut sl = l_sum[b];
                let mut sa = a_sum[b];
                let mut sb = b_sum[b];
                for nb in [(b + HUE_BINS - 1) % HUE_BINS, (b + 1) % HUE_BINS] {
                    if raw_weight[nb] > center_raw * NEIGHBOR_WEIGHT_RATIO {
                        tw += raw_weight[nb] * NEIGHBOR_BLEND_FACTOR;
                        sl += l_sum[nb] * NEIGHBOR_BLEND_FACTOR;
                        sa += a_sum[nb] * NEIGHBOR_BLEND_FACTOR;
                        sb += b_sum[nb] * NEIGHBOR_BLEND_FACTOR;
                    }
                }
                if tw <= 0.0 {
                    return None;
                }
                let avg_lab = oklch::Oklab {
                    l: (sl / tw) as f32,
                    a: (sa / tw) as f32,
                    b: (sb / tw) as f32,
                };
                let avg_lch = oklch::oklab_to_oklch(avg_lab);
                if avg_lch.c < MIN_ACCENT_CHROMA {
                    None
                } else {
                    Some(oklch::oklch_to_srgb_gamut_mapped(
                        avg_lch.l,
                        avg_lch.c,
                        avg_lch.h_deg,
                    ))
                }
            })
    };

    Some(EdgeThemeMetrics {
        luminance,
        accent_rgb,
        hue_profile,
    })
}

fn validate_bgra_dims(width: u32, height: u32, bgra: &[u8]) -> Option<(usize, usize)> {
    if width == 0 || height == 0 {
        return None;
    }
    let expected = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    if bgra.len() < expected {
        return None;
    }
    Some((width as usize, height as usize))
}

/// 对整屏 32-bit BGRA 壁纸缩略图采样触发侧感知明度与 36 桶平滑主题色。
/// 亮度聚焦触发侧 0%..25%（左）或 75%..100%（右）且垂直 12%..88% 的面板主体区；
/// 提色覆盖全图，触发侧面积权重 1.6×、其余区域 1.0×。
pub fn sample_edge_theme_bgra(
    width: u32,
    height: u32,
    bgra: &[u8],
    is_right: bool,
) -> Option<EdgeThemeMetrics> {
    let (w, h) = validate_bgra_dims(width, height, bgra)?;
    let (luma_x0, luma_x1) = if is_right {
        let start = ((w as f32) * 0.75).floor() as usize;
        (start.min(w - 1), w)
    } else {
        let end = ((w as f32) * 0.25).ceil().max(1.0) as usize;
        (0, end.min(w))
    };
    let luma_y0 = (((h as f32) * 0.12).floor() as usize).min(h - 1);
    let luma_y1 = (((h as f32) * 0.88).ceil() as usize).clamp(luma_y0 + 1, h);

    sample_theme_with_region(
        width,
        height,
        bgra,
        SampleRegion {
            luma_x0,
            luma_x1,
            luma_y0,
            luma_y1,
            accent_x0: 0,
            accent_x1: w,
            accent_y0: 0,
            accent_y1: h,
            trigger_boost: 1.6,
        },
    )
}

/// 对已裁剪的触发侧窄条 32-bit BGRA 缩略图（如实时折射抓屏）采样感知明度与 36 桶平滑主题色。
/// 亮度与提色均使用全宽 `x: 0%..100%`、垂直 `y: 8%..92%`，`region_boost = 1.0`，绝不二次裁边。
pub fn sample_strip_theme_bgra(width: u32, height: u32, bgra: &[u8]) -> Option<EdgeThemeMetrics> {
    let (w, h) = validate_bgra_dims(width, height, bgra)?;
    let y0 = (((h as f32) * 0.08).floor() as usize).min(h - 1);
    let y1 = (((h as f32) * 0.92).ceil() as usize).clamp(y0 + 1, h);

    sample_theme_with_region(
        width,
        height,
        bgra,
        SampleRegion {
            luma_x0: 0,
            luma_x1: w,
            luma_y0: y0,
            luma_y1: y1,
            accent_x0: 0,
            accent_x1: w,
            accent_y0: y0,
            accent_y1: y1,
            trigger_boost: 1.0,
        },
    )
}

/// 兼容旧接口：仅返回触发侧平均相对亮度。
#[allow(dead_code)]
pub fn sample_edge_luminance_bgra(
    width: u32,
    height: u32,
    bgra: &[u8],
    is_right: bool,
) -> Option<f32> {
    sample_edge_theme_bgra(width, height, bgra, is_right).map(|m| m.luminance)
}

/// 检测抓取到的帧是否为全黑无效帧（例如动态壁纸处于受保护硬件层/独占 DXGI 导致 PrintWindow 失效）。
pub fn is_likely_black_frame_bgra(bgra: &[u8]) -> bool {
    if bgra.len() < 4 {
        return true;
    }
    let mut sum = 0u64;
    let mut max_ch = 0u8;
    let mut pixels = 0u64;
    for px in bgra.as_chunks::<4>().0 {
        let m = px[0].max(px[1]).max(px[2]);
        if m > max_ch {
            max_ch = m;
        }
        sum += u64::from(px[0]) + u64::from(px[1]) + u64::from(px[2]);
        pixels += 1;
    }
    if pixels == 0 {
        return true;
    }
    let avg = (sum as f64) / (pixels as f64 * 3.0);
    max_ch <= 8 || avg < 2.0
}

/// 将原始提取的壁纸主题色按深色/浅色模式在 OKLCH 空间微调到高可读、柔和高级的 UI 强调色区间。
pub fn tune_accent_for_theme(rgb: [u8; 3], is_light: bool) -> [u8; 3] {
    oklch::tune_accent_for_theme_oklch(rgb, is_light)
}

/// 根据采样亮度与上一状态决定是否使用浅色主题，内置迟滞防抖避免频繁切换。
pub fn decide_light_theme(luminance: f32, prev_is_light: Option<bool>) -> bool {
    match prev_is_light {
        None => luminance >= LIGHT_INITIAL_THRESHOLD,
        Some(true) => luminance >= LIGHT_EXIT_THRESHOLD,
        Some(false) => luminance >= LIGHT_ENTER_THRESHOLD,
    }
}

/// 判断 `FOLDERID_AppsFolder` 枚举出的 `SIGDN_PARENTRELATIVEPARSING` 是否属于真实 UWP / 商店应用 AUMID。
/// 过滤掉经典 Win32 文件路径（含 `\` 或 `.exe`/`.lnk`）与 `{GUID}` 路径。
pub fn is_uwp_aumid(parsing_name: &str) -> bool {
    let trimmed = parsing_name.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('{')
        || trimmed.contains('\\')
        || trimmed.contains('/')
    {
        return false;
    }
    let Some((pkg, app_id)) = trimmed.split_once('!') else {
        return false;
    };
    !pkg.is_empty() && !app_id.is_empty()
}

#[cfg(test)]
mod per_monitor_tests;
#[cfg(test)]
mod tests;
