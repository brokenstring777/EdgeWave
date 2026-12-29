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

    let start_p = Palette::lerp(dark, light_acc, 0.0);
    let end_p = Palette::lerp(dark, light_acc, 1.0);
    assert!((start_p.scroll_thumb.r - dark.scroll_thumb.r).abs() < 1e-5);
    assert!((start_p.scroll_thumb.g - dark.scroll_thumb.g).abs() < 1e-5);
    assert!((start_p.scroll_thumb.b - dark.scroll_thumb.b).abs() < 1e-5);
    assert!((end_p.scroll_thumb.r - light_acc.scroll_thumb.r).abs() < 1e-5);
    assert!((end_p.scroll_thumb.g - light_acc.scroll_thumb.g).abs() < 1e-5);
    assert!((end_p.scroll_thumb.b - light_acc.scroll_thumb.b).abs() < 1e-5);

    let mid = Palette::lerp(dark, light_acc, 0.5);
    let expected_rgb = lerp_srgb_oklab(
        [dark.scroll_thumb.r, dark.scroll_thumb.g, dark.scroll_thumb.b],
        [
            light_acc.scroll_thumb.r,
            light_acc.scroll_thumb.g,
            light_acc.scroll_thumb.b,
        ],
        0.5,
    );
    assert!((mid.scroll_thumb.r - expected_rgb[0]).abs() < 1e-5);
    assert!((mid.scroll_thumb.g - expected_rgb[1]).abs() < 1e-5);
    assert!((mid.scroll_thumb.b - expected_rgb[2]).abs() < 1e-5);
    assert!(
        (mid.scroll_thumb.a - (dark.scroll_thumb.a + light_acc.scroll_thumb.a) * 0.5).abs()
            < 1e-5
    );
}

#[test]
fn neutral_wallpaper_accent_outputs_low_chroma_without_blue_cast() {
    use crate::core::theme_luminance::oklch::{
        linear_srgb_to_oklab, oklab_to_oklch, srgb_to_linear,
    };

    for is_light in [false, true] {
        let base = if is_light {
            Palette::light()
        } else {
            Palette::dark()
        };
        let neutral = base.with_neutral_wallpaper_accent(is_light);
        let lab = linear_srgb_to_oklab(
            srgb_to_linear(neutral.accent.r),
            srgb_to_linear(neutral.accent.g),
            srgb_to_linear(neutral.accent.b),
        );
        let lch = oklab_to_oklch(lab);
        assert!(lch.c < 0.015, "is_light={is_light} chroma={}", lch.c);
        assert!((neutral.accent.r - neutral.accent.g).abs() < 0.02);
        assert!((neutral.accent.g - neutral.accent.b).abs() < 0.02);
    }
}

fn oklab_l(c: D2D1_COLOR_F) -> f32 {
    use crate::core::theme_luminance::oklch::{linear_srgb_to_oklab, srgb_to_linear};
    linear_srgb_to_oklab(
        srgb_to_linear(c.r),
        srgb_to_linear(c.g),
        srgb_to_linear(c.b),
    )
    .l
}

#[test]
fn blue_to_orange_oklab_midpoint_is_brighter_than_srgb_midpoint() {
    let blue = Palette::dark().with_wallpaper_accent([30, 120, 255], false);
    let orange = Palette::dark().with_wallpaper_accent([255, 130, 20], false);
    let l_oklab = oklab_l(Palette::lerp(blue, orange, 0.5).accent);
    let l_srgb = oklab_l(lerp_color(blue.accent, orange.accent, 0.5));
    assert!(
        l_oklab > l_srgb,
        "expected OKLab midpoint L ({l_oklab:.4}) > sRGB midpoint L ({l_srgb:.4})"
    );
}

#[test]
fn lerp_staged_separates_surface_and_text_and_syncs_accent() {
    let dark = Palette::dark();
    let light = Palette::light();
    assert_eq!(dark.light_factor(), 0.0);
    assert_eq!(light.light_factor(), 1.0);

    let start = Palette::lerp_staged(&dark, &light, 0.0, 0.0, None);
    assert_eq!(start.scrim_rgb, dark.scrim_rgb);
    assert!((start.text_primary.r - dark.text_primary.r).abs() < 1e-5);

    let end = Palette::lerp_staged(&dark, &light, 1.0, 1.0, None);
    assert_eq!(end.scrim_rgb, light.scrim_rgb);
    assert!((end.text_primary.r - light.text_primary.r).abs() < 1e-5);

    // surface_t = 0.875 时背景与 Scrim 已贴近浅色，text_t = 0.0 时文字仍保深色模式高对比白字
    let staged = Palette::lerp_staged(&dark, &light, 0.875, 0.0, Some([240, 120, 40]));
    assert!(staged.scrim_rgb.0 > 200);
    assert!((staged.text_primary.r - dark.text_primary.r).abs() < 1e-5);
    assert!((staged.text_secondary.r - dark.text_secondary.r).abs() < 1e-5);
    assert!((staged.text_shadow.r - dark.text_shadow.r).abs() < 1e-5);
    assert!((staged.text_danger.r - dark.text_danger.r).abs() < 1e-5);
    assert!((staged.folder_glyph.a - dark.folder_glyph.a).abs() < 1e-5);
    assert!((staged.accent.r - 240.0 / 255.0).abs() < 1e-4);
    assert!((staged.accent.g - 120.0 / 255.0).abs() < 1e-4);
    assert!((staged.accent.b - 40.0 / 255.0).abs() < 1e-4);
    assert!((staged.scroll_thumb.r - staged.accent.r).abs() < 1e-5);
    assert!((staged.scroll_thumb.a - staged.accent.a * 0.82).abs() < 1e-4);
    assert!((staged.glass_rim_soft.r - staged.accent.r).abs() < 1e-5);

    // None → Some 强调色切换走 lerp_staged(..., None)：0.05 处 scroll_thumb 无跳变，中点 accent 保持 OKLab 高明度
    let to_acc = dark.with_wallpaper_accent([240, 120, 40], false);
    let early = Palette::lerp_staged(&dark, &to_acc, 0.05, 0.05, None);
    assert!((early.scroll_thumb.r - dark.scroll_thumb.r).abs() < 0.04);
    assert!((early.scroll_thumb.g - dark.scroll_thumb.g).abs() < 0.04);
    assert!((early.scroll_thumb.b - dark.scroll_thumb.b).abs() < 0.04);
    assert!((early.scroll_thumb.a - dark.scroll_thumb.a).abs() < 0.02);
    let l_oklab = oklab_l(Palette::lerp_staged(&dark, &to_acc, 0.5, 0.5, None).accent);
    let l_srgb = oklab_l(lerp_color(dark.accent, to_acc.accent, 0.5));
    assert!(l_oklab > l_srgb, "expected OKLab mid L ({l_oklab:.4}) > sRGB ({l_srgb:.4})");
}
