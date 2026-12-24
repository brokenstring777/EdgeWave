mod glass_plate;
mod pixel_ops;
mod png_io;

#[cfg(test)]
mod tests;

use self::glass_plate::{
    compose_liquid_glass_fullbleed, compose_liquid_glass_plate, extract_dominant_tint,
};
use self::pixel_ops::{
    alpha_bounds, apply_squircle_mask, composite_soft_shadow_premul, crop_rgba, fix_ghost_alpha,
    is_solid_square, scale_into_canvas_premul, unpremultiply_to_straight_rgba,
};
pub use self::png_io::{decode_png_straight_rgba, decode_png_to_premul_bgra};

/// 高清图标缓存边长（在 200% / 192 DPI 屏幕上对 28 DIP 图标实现近 2× 超采样，圆角与玻璃高光极其细腻）。
pub const NORMALIZED_SIZE: u32 = 96;
/// 自选 PNG 图标允许的最大单边像素与总像素数，异常大尺寸直接拒绝而不分配巨量内存。
pub const MAX_CUSTOM_ICON_PNG_SIDE: u32 = 4096;
pub const MAX_CUSTOM_ICON_PNG_PIXELS: u64 = 16_000_000;
const SQUIRCLE_SAFE_SPAN: f32 = 80.0;
pub(super) const GLASS_PLATE_HALF: f32 = 41.0;
const GLASS_INNER_ICON_SPAN: f32 = 56.0;
pub(super) const SQUIRCLE_EXP: f32 = 4.6;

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
