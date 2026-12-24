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
