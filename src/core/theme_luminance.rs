/// 浅色主题进入阈值（高于此亮度切换为浅色主题）
const LIGHT_ENTER_THRESHOLD: f32 = 0.62;
/// 浅色主题退出阈值（低于此亮度切换回深色主题），形成迟滞带防止临界壁纸闪烁
const LIGHT_EXIT_THRESHOLD: f32 = 0.54;
/// 首次采样无历史状态时的中点阈值
const LIGHT_INITIAL_THRESHOLD: f32 = 0.58;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeThemeMetrics {
    pub luminance: f32,
    pub accent_rgb: Option<[u8; 3]>,
}

/// 对 32-bit BGRA 壁纸缩略图采样触发侧亮度与全局加权主题色。
/// 亮度仅聚焦触发侧 0%..25%（左）或 75%..100%（右）且垂直 12%..88% 的面板主体区；
/// 主题色按饱和度平方加权提取（触发侧权重 1.8×），过滤极暗/极亮/低饱和灰阶噪声。
pub fn sample_edge_theme_bgra(
    width: u32,
    height: u32,
    bgra: &[u8],
    is_right: bool,
) -> Option<EdgeThemeMetrics> {
    if width == 0 || height == 0 {
        return None;
    }
    let expected = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    if bgra.len() < expected {
        return None;
    }

    let w = width as usize;
    let h = height as usize;

    let (x0, x1) = if is_right {
        let start = ((w as f32) * 0.75).floor() as usize;
        (start.min(w - 1), w)
    } else {
        let end = ((w as f32) * 0.25).ceil().max(1.0) as usize;
        (0, end.min(w))
    };

    let y0 = (((h as f32) * 0.12).floor() as usize).min(h - 1);
    let y1 = (((h as f32) * 0.88).ceil() as usize).clamp(y0 + 1, h);

    let mut sum_luma = 0.0f64;
    let mut luma_count = 0u64;

    // 12 个色相桶（每桶 30°），避免互补色直接平均后坍缩成泥灰色
    let mut hue_weight = [0.0f64; 12];
    let mut hue_r = [0.0f64; 12];
    let mut hue_g = [0.0f64; 12];
    let mut hue_b = [0.0f64; 12];

    for y in 0..h {
        let row_offset = y * w * 4;
        let in_y = y >= y0 && y < y1;
        for x in 0..w {
            let idx = row_offset + x * 4;
            let b = f64::from(bgra[idx]) / 255.0;
            let g = f64::from(bgra[idx + 1]) / 255.0;
            let r = f64::from(bgra[idx + 2]) / 255.0;

            // ITU-R BT.709 相对感知亮度
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let in_trigger = in_y && x >= x0 && x < x1;
            if in_trigger {
                sum_luma += luma;
                luma_count += 1;
            }

            let (hue_deg, sat, val) = rgb_to_hsv(r as f32, g as f32, b as f32);
            if sat >= 0.16 && val >= 0.12 && !(sat < 0.22 && val > 0.92) {
                let bucket = ((hue_deg / 30.0).floor() as usize) % 12;
                let region_boost = if in_trigger { 1.8 } else { 1.0 };
                let mid_val_bonus = 1.0 - ((val - 0.62).abs() as f64 * 0.65).min(0.55);
                let weight = (f64::from(sat) * f64::from(sat) + 0.06) * mid_val_bonus * region_boost;
                hue_weight[bucket] += weight;
                hue_r[bucket] += r * weight;
                hue_g[bucket] += g * weight;
                hue_b[bucket] += b * weight;
            }
        }
    }

    if luma_count == 0 {
        return None;
    }

    let luminance = (sum_luma / (luma_count as f64)) as f32;

    let best_bucket = hue_weight
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .filter(|(_, &w)| w > 0.35)
        .map(|(i, _)| i);

    let accent_rgb = best_bucket.map(|b| {
        let mut tw = hue_weight[b];
        let mut sr = hue_r[b];
        let mut sg = hue_g[b];
        let mut sb = hue_b[b];
        // 轻微融合相邻 1 个色相桶，减少色相边界抖动
        let prev = (b + 11) % 12;
        let next = (b + 1) % 12;
        for nb in [prev, next] {
            if hue_weight[nb] > hue_weight[b] * 0.35 {
                let f = 0.35;
                tw += hue_weight[nb] * f;
                sr += hue_r[nb] * f;
                sg += hue_g[nb] * f;
                sb += hue_b[nb] * f;
            }
        }
        [
            ((sr / tw).clamp(0.0, 1.0) * 255.0).round() as u8,
            ((sg / tw).clamp(0.0, 1.0) * 255.0).round() as u8,
            ((sb / tw).clamp(0.0, 1.0) * 255.0).round() as u8,
        ]
    });

    Some(EdgeThemeMetrics {
        luminance,
        accent_rgb,
    })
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

/// 将原始提取的壁纸主题色按深色/浅色模式钳位到高可读、柔和高级的 UI 强调色区间。
pub fn tune_accent_for_theme(rgb: [u8; 3], is_light: bool) -> [u8; 3] {
    let (h, s, v) = rgb_to_hsv(
        f32::from(rgb[0]) / 255.0,
        f32::from(rgb[1]) / 255.0,
        f32::from(rgb[2]) / 255.0,
    );
    let (ns, nv) = if is_light {
        // 浅色壁纸上压深保对比度，同时避免过灰
        (s.clamp(0.42, 0.86), v.clamp(0.32, 0.62))
    } else {
        // 深色壁纸上柔和提亮，避免刺眼荧光或沉暗不可见
        (s.clamp(0.34, 0.78), v.clamp(0.68, 0.94))
    };
    let (r, g, b) = hsv_to_rgb(h, ns, nv);
    [
        (r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (b.clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let delta = max_c - min_c;
    let h = if delta <= 1e-5 {
        0.0
    } else if (max_c - r).abs() <= 1e-5 {
        60.0 * (((g - b) / delta).rem_euclid(6.0))
    } else if (max_c - g).abs() <= 1e-5 {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };
    let s = if max_c <= 1e-5 { 0.0 } else { delta / max_c };
    (h, s, max_c)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let c = v * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - ((hp % 2.0) - 1.0).abs());
    let (r1, g1, b1) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    (r1 + m, g1 + m, b1 + m)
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
mod tests {
    use super::*;

    fn make_split_bgra(w: u32, h: u32, left_val: u8, right_val: u8) -> Vec<u8> {
        let mut buf = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let v = if x < w / 2 { left_val } else { right_val };
                let idx = ((y * w + x) * 4) as usize;
                buf[idx] = v;
                buf[idx + 1] = v;
                buf[idx + 2] = v;
                buf[idx + 3] = 255;
            }
        }
        buf
    }

    #[test]
    fn samples_only_trigger_side_quarter() {
        let buf = make_split_bgra(64, 36, 240, 20);
        let left_luma = sample_edge_luminance_bgra(64, 36, &buf, false).unwrap();
        let right_luma = sample_edge_luminance_bgra(64, 36, &buf, true).unwrap();
        assert!(left_luma > 0.90);
        assert!(right_luma < 0.12);
    }

    #[test]
    fn extracts_dominant_wallpaper_accent_without_muddy_averaging() {
        let mut buf = vec![0u8; (64 * 36 * 4) as usize];
        // 左侧 75% 饱和暖橙，右侧 25% 暗蓝；左边缘面板应提取暖橙而不是泥灰
        for y in 0..36 {
            for x in 0..64 {
                let idx = ((y * 64 + x) * 4) as usize;
                if x < 48 {
                    buf[idx..idx + 4].copy_from_slice(&[30, 145, 240, 255]); // BGRA 橙色
                } else {
                    buf[idx..idx + 4].copy_from_slice(&[200, 90, 30, 255]); // BGRA 蓝色
                }
            }
        }
        let metrics = sample_edge_theme_bgra(64, 36, &buf, false).unwrap();
        let accent = metrics.accent_rgb.expect("应提取出暖橙主色");
        assert!(accent[0] > 180 && accent[2] < 90, "got {accent:?}");

        let dark_tuned = tune_accent_for_theme([40, 20, 120], false);
        let light_tuned = tune_accent_for_theme([220, 235, 255], true);
        assert!(dark_tuned[2] > 170, "深色主题下暗紫应被提亮: {dark_tuned:?}");
        assert!(light_tuned[0] < 170, "浅色主题下过淡冰蓝应被压深: {light_tuned:?}");
    }

    #[test]
    fn detects_black_protected_video_frame() {
        let black = vec![0u8; 32 * 18 * 4];
        assert!(is_likely_black_frame_bgra(&black));
        let non_black = make_split_bgra(32, 18, 90, 40);
        assert!(!is_likely_black_frame_bgra(&non_black));
    }

    #[test]
    fn hysteresis_prevents_borderline_flicker() {
        assert!(!decide_light_theme(0.57, None));
        assert!(decide_light_theme(0.59, None));
        assert!(decide_light_theme(0.56, Some(true)));
        assert!(!decide_light_theme(0.50, Some(true)));
        assert!(!decide_light_theme(0.60, Some(false)));
        assert!(decide_light_theme(0.65, Some(false)));
    }

    #[test]
    fn uwp_aumid_filter_distinguishes_store_apps_from_win32_paths() {
        assert!(is_uwp_aumid("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"));
        assert!(is_uwp_aumid("Microsoft.WindowsStore_8wekyb3d8bbwe!App"));
        assert!(!is_uwp_aumid(r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\notepad.exe"));
        assert!(!is_uwp_aumid(r"C:\Program Files\App\app.exe"));
        assert!(!is_uwp_aumid("plain_without_bang"));
    }
}
