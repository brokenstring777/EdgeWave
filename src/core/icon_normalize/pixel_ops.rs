use super::glass_plate::squircle_sdf;

pub(super) fn fix_ghost_alpha(rgba: &mut [u8]) {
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

pub(super) fn alpha_bounds(
    width: u32,
    height: u32,
    rgba: &[u8],
    thresh: u8,
) -> Option<(u32, u32, u32, u32)> {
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

pub(super) fn crop_rgba(src_w: u32, src: &[u8], x0: u32, y0: u32, w: u32, h: u32) -> Vec<u8> {
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        let src_start = (((y0 + y) * src_w + x0) * 4) as usize;
        let dst_start = (y * w * 4) as usize;
        let row_bytes = (w * 4) as usize;
        out[dst_start..dst_start + row_bytes].copy_from_slice(&src[src_start..src_start + row_bytes]);
    }
    out
}

pub(super) fn is_solid_square(w: u32, h: u32, rgba: &[u8]) -> bool {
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

pub(super) fn apply_squircle_mask(w: u32, h: u32, rgba: &mut [u8]) {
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

pub(super) fn scale_into_canvas_premul(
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

pub(super) fn composite_soft_shadow_premul(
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

pub(super) fn unpremultiply_to_straight_rgba(premul: &[[f32; 4]]) -> Vec<u8> {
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
