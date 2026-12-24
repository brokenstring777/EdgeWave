use super::pixel_ops::composite_soft_shadow_premul;
use super::{GLASS_PLATE_HALF, SQUIRCLE_EXP};

/// 提取原图标的柔和主色调，用于给液态玻璃底座染上一层和谐的环境反光色。
pub(super) fn extract_dominant_tint(rgba: &[u8]) -> [f32; 3] {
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
pub(super) fn squircle_sdf(px: f32, py: f32, cx: f32, cy: f32, half: f32) -> f32 {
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
pub(super) fn compose_liquid_glass_plate(
    size: u32,
    fg: &[[f32; 4]],
    tint: [f32; 3],
) -> Vec<[f32; 4]> {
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
pub(super) fn compose_liquid_glass_fullbleed(
    size: u32,
    scaled: &[[f32; 4]],
    tint: [f32; 3],
) -> Vec<[f32; 4]> {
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
