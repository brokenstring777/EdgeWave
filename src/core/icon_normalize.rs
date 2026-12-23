use std::fs::File;
use std::path::Path;

/// 高清图标缓存边长（在 200% / 192 DPI 屏幕上对 28 DIP 图标实现近 2× 超采样，圆角与玻璃高光极其细腻）。
pub const NORMALIZED_SIZE: u32 = 96;
const SQUIRCLE_SAFE_SPAN: f32 = 80.0;
const GLASS_PLATE_HALF: f32 = 41.0;
const GLASS_INNER_ICON_SPAN: f32 = 56.0;
const SQUIRCLE_EXP: f32 = 4.6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconStyle {
    /// 光学液态玻璃超椭圆底座 + 主色内染色 + 顶部曲面镜面光 + 菲涅尔亮边
    LiquidGlass,
    /// 简洁连续曲率超椭圆裁切 + 柔和顶光投影（无外置玻璃底座）
    Squircle,
    /// 保持原图轮廓（仅幽灵 Alpha 修复与 96×96 居中）
    Original,
}

impl IconStyle {
    pub fn from_config(style: &str, normalize_icons: bool) -> Self {
        if !normalize_icons {
            return Self::Original;
        }
        match style.trim().to_ascii_lowercase().as_str() {
            "original" | "raw" | "none" => Self::Original,
            "squircle" | "clean" | "classic" => Self::Squircle,
            _ => Self::LiquidGlass,
        }
    }

    pub fn cache_tag(self) -> &'static str {
        match self {
            Self::LiquidGlass => "lg96v2",
            Self::Squircle => "sq96v2",
            Self::Original => "orig96v2",
        }
    }
}

/// 将直通 RGBA 像素执行高清 `96×96` 光学归一化，输出直通 RGBA（用于磁盘 PNG 缓存）。
pub fn normalize_icon_with_style(
    width: u32,
    height: u32,
    mut rgba: Vec<u8>,
    style: IconStyle,
) -> Vec<u8> {
    let expected = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    if width == 0 || height == 0 || rgba.len() < expected {
        return vec![0u8; (NORMALIZED_SIZE * NORMALIZED_SIZE * 4) as usize];
    }
    rgba.truncate(expected);

    // 1. 幽灵 Alpha 修复：若全图 Alpha 为 0 但存在非零 RGB，补回不透明通道
    fix_ghost_alpha(&mut rgba);

    let Some((min_x, min_y, max_x, max_y)) = alpha_bounds(width, height, &rgba, 16) else {
        return vec![0u8; (NORMALIZED_SIZE * NORMALIZED_SIZE * 4) as usize];
    };

    let apply_crop = style != IconStyle::Original;
    let (crop_x, crop_y, crop_w, crop_h) = if apply_crop {
        (min_x, min_y, max_x - min_x + 1, max_y - min_y + 1)
    } else {
        (0, 0, width, height)
    };

    let mut cropped = crop_rgba(width, &rgba, crop_x, crop_y, crop_w, crop_h);
    let solid_square = is_solid_square(crop_w, crop_h, &cropped);

    match style {
        IconStyle::Original => {
            let fg_premul = scale_into_canvas_premul(
                crop_w,
                crop_h,
                &cropped,
                NORMALIZED_SIZE,
                NORMALIZED_SIZE as f32,
            );
            unpremultiply_to_straight_rgba(&fg_premul)
        }
        IconStyle::Squircle => {
            if solid_square {
                apply_squircle_mask(crop_w, crop_h, &mut cropped);
            }
            let fg_premul = scale_into_canvas_premul(
                crop_w,
                crop_h,
                &cropped,
                NORMALIZED_SIZE,
                SQUIRCLE_SAFE_SPAN,
            );
            let with_shadow = composite_soft_shadow_premul(NORMALIZED_SIZE, &fg_premul, 0.26, 1);
            unpremultiply_to_straight_rgba(&with_shadow)
        }
        IconStyle::LiquidGlass => {
            let tint = extract_dominant_tint(&cropped);
            let out_premul = if solid_square {
                // 满幅实心方形图标：直接按超椭圆蒙版填满玻璃底座并叠加液态高光与菲涅尔亮边
                let scaled = scale_into_canvas_premul(
                    crop_w,
                    crop_h,
                    &cropped,
                    NORMALIZED_SIZE,
                    GLASS_PLATE_HALF * 2.0,
                );
                compose_liquid_glass_fullbleed(NORMALIZED_SIZE, &scaled, tint)
            } else {
                // 异形/透明图标：悬浮于带主色内染色的通透超椭圆液态玻璃底座正中央
                let fg_scaled = scale_into_canvas_premul(
                    crop_w,
                    crop_h,
                    &cropped,
                    NORMALIZED_SIZE,
                    GLASS_INNER_ICON_SPAN,
                );
                compose_liquid_glass_plate(NORMALIZED_SIZE, &fg_scaled, tint)
            };
            unpremultiply_to_straight_rgba(&out_premul)
        }
    }
}

/// 兼容旧调用接口的快捷封装。
#[allow(dead_code)]
pub fn normalize_icon(width: u32, height: u32, rgba: Vec<u8>, apply_aesthetic: bool) -> Vec<u8> {
    let style = if apply_aesthetic {
        IconStyle::Squircle
    } else {
        IconStyle::Original
    };
    normalize_icon_with_style(width, height, rgba, style)
}

/// 自选 PNG 图标允许的最大单边像素与总像素数，异常大尺寸直接拒绝而不分配巨量内存。
pub const MAX_CUSTOM_ICON_PNG_SIDE: u32 = 4096;
pub const MAX_CUSTOM_ICON_PNG_PIXELS: u64 = 16_000_000;

/// 解码磁盘 PNG 为直通 RGBA（支持 RGB/RGBA/灰度/灰度+Alpha/调色板，16 位剥离为 8 位）。
pub fn decode_png_straight_rgba(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let file = File::open(path).map_err(|e| format!("打开 PNG 失败: {e}"))?;
    let mut decoder = png::Decoder::new(file);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("读取 PNG 信息失败: {e}"))?;
    let width = reader.info().width;
    let height = reader.info().height;
    if width == 0
        || height == 0
        || width > MAX_CUSTOM_ICON_PNG_SIDE
        || height > MAX_CUSTOM_ICON_PNG_SIDE
        || u64::from(width) * u64::from(height) > MAX_CUSTOM_ICON_PNG_PIXELS
    {
        return Err(format!(
            "PNG 尺寸超出安全上限: {width}x{height}"
        ));
    }

    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("解码 PNG 帧失败: {e}"))?;
    let bytes = &buf[..info.buffer_size()];

    let straight_rgba = match info.color_type {
        png::ColorType::Rgba => bytes.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for rgb in bytes.as_chunks::<3>().0 {
                out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for ga in bytes.as_chunks::<2>().0 {
                out.extend_from_slice(&[ga[0], ga[0], ga[0], ga[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for &g in bytes {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        other => return Err(format!("不支持的 PNG 颜色类型: {other:?}")),
    };

    Ok((info.width, info.height, straight_rgba))
}

/// 从磁盘 PNG 文件解码并转换为 Direct2D 所需的 Premultiplied BGRA（可在后台线程安全运行）。
pub fn decode_png_to_premul_bgra(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let (width, height, straight_rgba) = decode_png_straight_rgba(path)?;
    let bgra = rgba_to_premultiplied_bgra(&straight_rgba);
    Ok((width, height, bgra))
}

/// 将直通 RGBA 转为 Direct2D `DXGI_FORMAT_B8G8R8A8_UNORM` 所需的 Premultiplied BGRA。
pub fn rgba_to_premultiplied_bgra(rgba: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; rgba.len()];
    for (src, dst) in rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(out.as_chunks_mut::<4>().0.iter_mut())
    {
        let a = u16::from(src[3]);
        let r = ((u16::from(src[0]) * a + 127) / 255) as u8;
        let g = ((u16::from(src[1]) * a + 127) / 255) as u8;
        let b = ((u16::from(src[2]) * a + 127) / 255) as u8;
        dst[0] = b;
        dst[1] = g;
        dst[2] = r;
        dst[3] = src[3];
    }
    out
}

/// 提取原图标的柔和主色调，用于给液态玻璃底座染上一层和谐的环境反光色。
fn extract_dominant_tint(rgba: &[u8]) -> [f32; 3] {
    let mut sum_r = 0.0f64;
    let mut sum_g = 0.0f64;
    let mut sum_b = 0.0f64;
    let mut sum_w = 0.0f64;

    for p in rgba.as_chunks::<4>().0 {
        let a = f64::from(p[3]) / 255.0;
        if a < 0.25 {
            continue;
        }
        let r = f64::from(p[0]) / 255.0;
        let g = f64::from(p[1]) / 255.0;
        let b = f64::from(p[2]) / 255.0;
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        let sat = if max_c > 1e-4 {
            (max_c - min_c) / max_c
        } else {
            0.0
        };
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        // 偏向高饱和且非极黑/极白的色彩像素，避免白色背景稀释主色
        let mid_bonus = 1.0 - (luma - 0.52).abs() * 1.3;
        let weight = a * (0.12 + sat * sat * 2.4) * mid_bonus.max(0.15);
        sum_r += r * weight;
        sum_g += g * weight;
        sum_b += b * weight;
        sum_w += weight;
    }

    if sum_w <= 1e-3 {
        // 中性清透冰蓝白回退
        return [0.68, 0.78, 0.94];
    }
    let r = (sum_r / sum_w) as f32;
    let g = (sum_g / sum_w) as f32;
    let b = (sum_b / sum_w) as f32;
    // 稍微提亮并柔和混合，保证在深/浅壁纸下都呈通透玻璃色
    [
        (r * 0.72 + 0.28).clamp(0.15, 0.96),
        (g * 0.72 + 0.28).clamp(0.15, 0.96),
        (b * 0.72 + 0.28).clamp(0.15, 0.96),
    ]
}

/// 计算超椭圆近似有符号像素距离（内部为负，外部为正）。
#[inline]
fn squircle_sdf(px: f32, py: f32, cx: f32, cy: f32, half: f32) -> f32 {
    let nx = ((px - cx).abs() / half).max(0.0);
    let ny = ((py - cy).abs() / half).max(0.0);
    let f = nx.powf(SQUIRCLE_EXP) + ny.powf(SQUIRCLE_EXP);
    if f <= 1e-10 {
        return -half;
    }
    // 使用一阶梯度近似欧氏距离，确保边缘 1px 抗锯齿宽度均匀一致
    let gx = SQUIRCLE_EXP * nx.powf(SQUIRCLE_EXP - 1.0) / half;
    let gy = SQUIRCLE_EXP * ny.powf(SQUIRCLE_EXP - 1.0) / half;
    let grad = (gx * gx + gy * gy).sqrt().max(1e-5);
    (f - 1.0) / grad
}

/// Porter-Duff Source-Over（预乘空间）。
#[inline]
fn over_premul(fg: [f32; 4], bg: [f32; 4]) -> [f32; 4] {
    let inv = 1.0 - fg[3];
    [
        (fg[0] + bg[0] * inv).clamp(0.0, 1.0),
        (fg[1] + bg[1] * inv).clamp(0.0, 1.0),
        (fg[2] + bg[2] * inv).clamp(0.0, 1.0),
        (fg[3] + bg[3] * inv).clamp(0.0, 1.0),
    ]
}

/// 异形/透明图标：合成“柔和底投影 + 通透超椭圆液态玻璃底座 + 居中图标（含轻内投影）+ 顶部镜面弧光 + 菲涅尔亮边”。
fn compose_liquid_glass_plate(size: u32, fg: &[[f32; 4]], tint: [f32; 3]) -> Vec<[f32; 4]> {
    let fg_with_drop = composite_soft_shadow_premul(size, fg, 0.22, 2);
    let cx = size as f32 * 0.5;
    let cy = size as f32 * 0.5;
    let half = GLASS_PLATE_HALF;

    let mut out = vec![[0.0f32; 4]; (size * size) as usize];

    for y in 0..size {
        let py = y as f32 + 0.5;
        for x in 0..size {
            let px = x as f32 + 0.5;
            let idx = (y * size + x) as usize;

            // 1. 底座柔和顶光外投影（略微下偏 2.2px）
            let d_shadow = squircle_sdf(px, py - 2.2, cx, cy, half + 0.4);
            let shadow_cov = (1.0 - (d_shadow.max(0.0) / 5.5)).clamp(0.0, 1.0);
            let shadow_a = shadow_cov * shadow_cov * 0.28;
            let mut acc = [0.0, 0.0, 0.0, shadow_a];

            // 2. 超椭圆液态玻璃主体
            let d = squircle_sdf(px, py, cx, cy, half);
            let plate_cov = (0.5 - d).clamp(0.0, 1.0);
            if plate_cov > 0.001 {
                let u = ((px - cx) / half).clamp(-1.0, 1.0); // -1..1 (左到右)
                let v = ((py - cy) / half).clamp(-1.0, 1.0); // -1..1 (上到下)

                // 顶部略亮、底部微沉的玻璃基底 + 原图标主色微内染色
                let grad_t = (v + 1.0) * 0.5; // 0(top) -> 1(bottom)
                let base_r = tint[0] * (0.42 - 0.14 * grad_t) + 0.58 * (1.0 - grad_t * 0.42);
                let base_g = tint[1] * (0.42 - 0.14 * grad_t) + 0.58 * (1.0 - grad_t * 0.42);
                let base_b = tint[2] * (0.44 - 0.14 * grad_t) + 0.60 * (1.0 - grad_t * 0.40);
                let base_a = (0.34 - 0.08 * grad_t) * plate_cov;
                acc = over_premul([base_r * base_a, base_g * base_a, base_b * base_a, base_a], acc);

                // 底部中心柔和主色透射光晕（模拟光线穿过图标折射到玻璃底部）
                let glow_dist = (u * u * 0.7 + (v - 0.42) * (v - 0.42) * 1.2).sqrt();
                let tint_glow = (1.0 - glow_dist / 1.15).clamp(0.0, 1.0);
                let glow_a = tint_glow * tint_glow * 0.24 * plate_cov;
                acc = over_premul(
                    [tint[0] * glow_a, tint[1] * glow_a, tint[2] * glow_a, glow_a],
                    acc,
                );

                // 3. 前景图标（含轻投影）裁剪在超椭圆内部
                let f = fg_with_drop[idx];
                if f[3] > 0.001 {
                    let fg_clipped = [
                        f[0] * plate_cov,
                        f[1] * plate_cov,
                        f[2] * plate_cov,
                        f[3] * plate_cov,
                    ];
                    acc = over_premul(fg_clipped, acc);
                }

                // 4. 顶部曲面镜面弧光（液滴光泽，极克制不遮挡图标清晰度）
                let dome = (1.0 - ((u * 0.72).powi(2) + ((v + 0.78) * 1.18).powi(2)).sqrt())
                    .clamp(0.0, 1.0);
                let spec_a = dome * dome * 0.26 * plate_cov;
                acc = over_premul([spec_a, spec_a, spec_a, spec_a], acc);

                // 5. 菲涅尔方向性亮边（左上亮白、右下微带主色反光）
                let rim_band = (1.0 - (d + 0.9).abs() / 1.45).clamp(0.0, 1.0) * plate_cov;
                if rim_band > 0.001 {
                    let diag = ((-u * 0.55 - v * 0.85) * 0.5 + 0.5).clamp(0.0, 1.0);
                    let rim_r = 1.0 * diag + tint[0] * (1.0 - diag);
                    let rim_g = 1.0 * diag + tint[1] * (1.0 - diag);
                    let rim_b = 1.0 * diag + tint[2] * (1.0 - diag);
                    let rim_a = rim_band * (0.20 + 0.52 * diag * diag);
                    acc = over_premul([rim_r * rim_a, rim_g * rim_a, rim_b * rim_a, rim_a], acc);
                }
            }

            out[idx] = acc;
        }
    }

    out
}

/// 满幅实心方形图标：使用相同尺寸超椭圆裁切，叠加液态玻璃顶部微光与菲涅尔亮边，与底座图标轮廓 100% 统一。
fn compose_liquid_glass_fullbleed(size: u32, scaled: &[[f32; 4]], tint: [f32; 3]) -> Vec<[f32; 4]> {
    let cx = size as f32 * 0.5;
    let cy = size as f32 * 0.5;
    let half = GLASS_PLATE_HALF;

    let mut out = vec![[0.0f32; 4]; (size * size) as usize];

    for y in 0..size {
        let py = y as f32 + 0.5;
        for x in 0..size {
            let px = x as f32 + 0.5;
            let idx = (y * size + x) as usize;

            let d_shadow = squircle_sdf(px, py - 2.2, cx, cy, half + 0.4);
            let shadow_cov = (1.0 - (d_shadow.max(0.0) / 5.5)).clamp(0.0, 1.0);
            let shadow_a = shadow_cov * shadow_cov * 0.28;
            let mut acc = [0.0, 0.0, 0.0, shadow_a];

            let d = squircle_sdf(px, py, cx, cy, half);
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov > 0.001 {
                let u = ((px - cx) / half).clamp(-1.0, 1.0);
                let v = ((py - cy) / half).clamp(-1.0, 1.0);

                let f = scaled[idx];
                let clipped = [f[0] * cov, f[1] * cov, f[2] * cov, f[3] * cov];
                acc = over_premul(clipped, acc);

                // 柔和顶面玻璃反光
                let dome = (1.0 - ((u * 0.72).powi(2) + ((v + 0.80) * 1.25).powi(2)).sqrt())
                    .clamp(0.0, 1.0);
                let spec_a = dome * dome * 0.22 * cov;
                acc = over_premul([spec_a, spec_a, spec_a, spec_a], acc);

                // 菲涅尔内亮边
                let rim_band = (1.0 - (d + 0.9).abs() / 1.45).clamp(0.0, 1.0) * cov;
                if rim_band > 0.001 {
                    let diag = ((-u * 0.55 - v * 0.85) * 0.5 + 0.5).clamp(0.0, 1.0);
                    let rim_r = 1.0 * diag + tint[0] * (1.0 - diag);
                    let rim_g = 1.0 * diag + tint[1] * (1.0 - diag);
                    let rim_b = 1.0 * diag + tint[2] * (1.0 - diag);
                    let rim_a = rim_band * (0.16 + 0.48 * diag * diag);
                    acc = over_premul([rim_r * rim_a, rim_g * rim_a, rim_b * rim_a, rim_a], acc);
                }
            }

            out[idx] = acc;
        }
    }

    out
}

fn fix_ghost_alpha(rgba: &mut [u8]) {
    let any_alpha = rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
    if any_alpha {
        return;
    }
    let any_rgb = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .any(|p| p[0] != 0 || p[1] != 0 || p[2] != 0);
    if !any_rgb {
        return;
    }
    for p in rgba.as_chunks_mut::<4>().0 {
        if p[0] != 0 || p[1] != 0 || p[2] != 0 {
            p[3] = 255;
        }
    }
}

fn alpha_bounds(width: u32, height: u32, rgba: &[u8], thresh: u8) -> Option<(u32, u32, u32, u32)> {
    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;

    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            if rgba[idx + 3] > thresh {
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }

    found.then_some((min_x, min_y, max_x, max_y))
}

fn crop_rgba(src_w: u32, src: &[u8], x0: u32, y0: u32, w: u32, h: u32) -> Vec<u8> {
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        let src_start = (((y0 + y) * src_w + x0) * 4) as usize;
        let dst_start = (y * w * 4) as usize;
        let row_bytes = (w * 4) as usize;
        out[dst_start..dst_start + row_bytes].copy_from_slice(&src[src_start..src_start + row_bytes]);
    }
    out
}

fn is_solid_square(w: u32, h: u32, rgba: &[u8]) -> bool {
    if w < 12 || h < 12 {
        return false;
    }
    let ratio = w as f32 / h as f32;
    if !(0.85..=1.18).contains(&ratio) {
        return false;
    }
    let alpha_at = |x: u32, y: u32| rgba[((y * w + x) * 4 + 3) as usize];
    let corners = [
        alpha_at(0, 0),
        alpha_at(w - 1, 0),
        alpha_at(0, h - 1),
        alpha_at(w - 1, h - 1),
        alpha_at(1.min(w - 1), 1.min(h - 1)),
        alpha_at(w.saturating_sub(2), 1.min(h - 1)),
        alpha_at(1.min(w - 1), h.saturating_sub(2)),
        alpha_at(w.saturating_sub(2), h.saturating_sub(2)),
    ];
    corners.iter().all(|&a| a >= 200)
}

fn apply_squircle_mask(w: u32, h: u32, rgba: &mut [u8]) {
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let half = (w.min(h) as f32) * 0.5;

    for y in 0..h {
        let py = y as f32 + 0.5;
        for x in 0..w {
            let px = x as f32 + 0.5;
            let d = squircle_sdf(px, py, cx, cy, half);
            let cov = (0.5 - d).clamp(0.0, 1.0);
            let idx = ((y * w + x) * 4 + 3) as usize;
            rgba[idx] = (rgba[idx] as f32 * cov).round() as u8;
        }
    }
}

fn scale_into_canvas_premul(
    src_w: u32,
    src_h: u32,
    src_rgba: &[u8],
    canvas: u32,
    target_span: f32,
) -> Vec<[f32; 4]> {
    let mut dst = vec![[0.0f32; 4]; (canvas * canvas) as usize];
    let scale = (target_span / src_w.max(src_h) as f32).min(4.0);
    let draw_w = (src_w as f32 * scale).max(1.0);
    let draw_h = (src_h as f32 * scale).max(1.0);
    let offset_x = (canvas as f32 - draw_w) * 0.5;
    let offset_y = (canvas as f32 - draw_h) * 0.5;

    let sample_premul = |ix: i32, iy: i32| -> [f32; 4] {
        if ix < 0 || iy < 0 || ix >= src_w as i32 || iy >= src_h as i32 {
            return [0.0; 4];
        }
        let idx = ((iy as u32 * src_w + ix as u32) * 4) as usize;
        let a = src_rgba[idx + 3] as f32 / 255.0;
        [
            src_rgba[idx] as f32 / 255.0 * a,
            src_rgba[idx + 1] as f32 / 255.0 * a,
            src_rgba[idx + 2] as f32 / 255.0 * a,
            a,
        ]
    };

    for y in 0..canvas {
        let sy = (y as f32 + 0.5 - offset_y) / scale - 0.5;
        if sy < -1.0 || sy > src_h as f32 {
            continue;
        }
        let y0 = sy.floor() as i32;
        let fy = sy - y0 as f32;

        for x in 0..canvas {
            let sx = (x as f32 + 0.5 - offset_x) / scale - 0.5;
            if sx < -1.0 || sx > src_w as f32 {
                continue;
            }
            let x0 = sx.floor() as i32;
            let fx = sx - x0 as f32;

            let p00 = sample_premul(x0, y0);
            let p10 = sample_premul(x0 + 1, y0);
            let p01 = sample_premul(x0, y0 + 1);
            let p11 = sample_premul(x0 + 1, y0 + 1);

            let mut out = [0.0f32; 4];
            for c in 0..4 {
                let top = p00[c] * (1.0 - fx) + p10[c] * fx;
                let bot = p01[c] * (1.0 - fx) + p11[c] * fx;
                out[c] = (top * (1.0 - fy) + bot * fy).clamp(0.0, 1.0);
            }
            dst[(y * canvas + x) as usize] = out;
        }
    }

    dst
}

fn composite_soft_shadow_premul(
    size: u32,
    fg: &[[f32; 4]],
    strength: f32,
    y_offset: i32,
) -> Vec<[f32; 4]> {
    let s = size as i32;
    let kernel: [f32; 5] = [0.06, 0.24, 0.40, 0.24, 0.06];
    let mut temp = vec![0.0f32; (size * size) as usize];
    let mut blurred = vec![0.0f32; (size * size) as usize];

    for y in 0..s {
        for x in 0..s {
            let mut acc = 0.0;
            for (k, &w) in kernel.iter().enumerate() {
                let sx = x + (k as i32) - 2;
                if sx >= 0 && sx < s {
                    acc += fg[(y * s + sx) as usize][3] * w;
                }
            }
            temp[(y * s + x) as usize] = acc;
        }
    }

    for y in 0..s {
        for x in 0..s {
            let mut acc = 0.0;
            for (k, &w) in kernel.iter().enumerate() {
                let sy = y - y_offset + (k as i32) - 2;
                if sy >= 0 && sy < s {
                    acc += temp[(sy * s + x) as usize] * w;
                }
            }
            blurred[(y * s + x) as usize] = (acc * strength).clamp(0.0, 1.0);
        }
    }

    let mut out = vec![[0.0f32; 4]; (size * size) as usize];
    for i in 0..out.len() {
        let f = fg[i];
        let sa = blurred[i];
        let inv_fa = 1.0 - f[3];
        out[i] = [f[0], f[1], f[2], (f[3] + sa * inv_fa).clamp(0.0, 1.0)];
    }
    out
}

fn unpremultiply_to_straight_rgba(premul: &[[f32; 4]]) -> Vec<u8> {
    let mut out = vec![0u8; premul.len() * 4];
    for (p, dst) in premul.iter().zip(out.as_chunks_mut::<4>().0.iter_mut()) {
        let a = p[3].clamp(0.0, 1.0);
        if a <= 1e-4 {
            dst.copy_from_slice(&[0, 0, 0, 0]);
        } else {
            dst[0] = ((p[0] / a).clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[1] = ((p[1] / a).clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[2] = ((p[2] / a).clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[3] = (a * 255.0).round() as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_icon_returns_transparent_96x96_without_panic() {
        let out = normalize_icon_with_style(0, 0, vec![], IconStyle::LiquidGlass);
        assert_eq!(out.len(), (NORMALIZED_SIZE * NORMALIZED_SIZE * 4) as usize);
        assert!(out.iter().all(|&b| b == 0));

        let blank = normalize_icon_with_style(16, 16, vec![0; 16 * 16 * 4], IconStyle::LiquidGlass);
        assert!(blank.iter().all(|&b| b == 0));
    }

    #[test]
    fn ghost_alpha_icon_is_rescued() {
        let mut raw = vec![0u8; 4 * 4 * 4];
        for p in raw.as_chunks_mut::<4>().0 {
            p[0] = 200;
            p[1] = 100;
            p[2] = 50;
            p[3] = 0;
        }
        let out = normalize_icon_with_style(4, 4, raw, IconStyle::Original);
        assert!(out.as_chunks::<4>().0.iter().any(|p| p[3] > 200));
    }

    #[test]
    fn solid_square_gets_squircle_transparent_corners() {
        let mut raw = vec![0u8; 32 * 32 * 4];
        for p in raw.as_chunks_mut::<4>().0 {
            p.copy_from_slice(&[255, 255, 255, 255]);
        }
        let out = normalize_icon_with_style(32, 32, raw, IconStyle::Squircle);
        assert_eq!(out.len(), (96 * 96 * 4) as usize);
        let corner_alpha = out[((8 * 96 + 8) * 4 + 3) as usize];
        let center_alpha = out[((48 * 96 + 48) * 4 + 3) as usize];
        assert!(corner_alpha < 80, "expected squircle corner, got {corner_alpha}");
        assert_eq!(center_alpha, 255);
    }

    #[test]
    fn liquid_glass_plate_wraps_non_square_icon_with_squircle_glass_and_tint() {
        let mut raw = vec![0u8; 32 * 32 * 4];
        // 中央绘制一个 16x16 蓝色圆点（四周透明）
        for y in 8..24 {
            for x in 8..24 {
                let idx = ((y * 32 + x) * 4) as usize;
                raw[idx..idx + 4].copy_from_slice(&[40, 140, 250, 255]);
            }
        }
        let out = normalize_icon_with_style(32, 32, raw, IconStyle::LiquidGlass);
        assert_eq!(out.len(), (96 * 96 * 4) as usize);
        // 超椭圆外角应为透明
        let outer_corner_a = out[((4 * 96 + 4) * 4 + 3) as usize];
        assert!(outer_corner_a < 20, "outer corner should be transparent, got {outer_corner_a}");
        // 玻璃底座内部留白区（非前景正中央）应有通透半透明玻璃像素
        let plate_edge_a = out[((14 * 96 + 48) * 4 + 3) as usize];
        assert!(
            plate_edge_a > 40 && plate_edge_a < 245,
            "glass plate margin should be translucent, got {plate_edge_a}"
        );
        // 中心图标像素应接近不透明
        let center_a = out[((48 * 96 + 48) * 4 + 3) as usize];
        assert!(center_a > 240, "center icon should be opaque, got {center_a}");
    }

    #[test]
    fn rgba_to_premultiplied_bgra_swaps_and_premultiplies() {
        let bgra = rgba_to_premultiplied_bgra(&[200, 100, 50, 128]);
        assert_eq!(bgra[3], 128);
        assert_eq!(bgra[2], 100); // R
        assert_eq!(bgra[1], 50); // G
        assert_eq!(bgra[0], 25); // B
    }
}
