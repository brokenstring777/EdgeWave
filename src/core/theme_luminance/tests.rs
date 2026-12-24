use super::hysteresis::{
    DynamicPollHealth, ThemeStabilizeInput, WallpaperThemeStabilizer,
};
use super::oklch::{
    circular_hue_diff_deg, lerp_srgb_oklab, linear_srgb_to_oklab, linear_to_srgb, oklab_distance,
    oklab_to_linear_srgb, oklab_to_oklch, oklch_to_oklab, oklch_to_srgb_gamut_mapped,
    srgb_to_linear, srgb_u8_to_oklab, srgb_u8_to_oklch,
};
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

fn make_solid_bgra(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    for px in buf.as_chunks_mut::<4>().0 {
        px[0] = rgb[2];
        px[1] = rgb[1];
        px[2] = rgb[0];
        px[3] = 255;
    }
    buf
}

fn metrics_with_profile(
    luminance: f32,
    accent_rgb: [u8; 3],
    entries: &[(f32, f32)],
) -> EdgeThemeMetrics {
    let mut profile = HueProfile::default();
    for &(hue_deg, score) in entries {
        profile.bins[hue_to_bin(hue_deg)] = score;
    }
    EdgeThemeMetrics {
        luminance,
        accent_rgb: Some(accent_rgb),
        hue_profile: profile,
    }
}

#[test]
fn samples_only_trigger_side_quarter() {
    let buf = make_split_bgra(64, 36, 240, 20);
    let left_luma = sample_edge_luminance_bgra(64, 36, &buf, false).unwrap();
    let right_luma = sample_edge_luminance_bgra(64, 36, &buf, true).unwrap();
    assert!(left_luma > 0.90, "left_luma={left_luma}");
    assert!(right_luma < 0.12, "right_luma={right_luma}");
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
    assert!(
        light_tuned[0] < 170,
        "浅色主题下过淡冰蓝应被压深: {light_tuned:?}"
    );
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
    assert!(!decide_light_theme(0.65, None));
    assert!(decide_light_theme(0.66, None));
    assert!(decide_light_theme(0.61, Some(true)));
    assert!(!decide_light_theme(0.59, Some(true)));
    assert!(!decide_light_theme(0.69, Some(false)));
    assert!(decide_light_theme(0.70, Some(false)));
}

#[test]
fn uwp_aumid_filter_distinguishes_store_apps_from_win32_paths() {
    assert!(is_uwp_aumid("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"));
    assert!(is_uwp_aumid("Microsoft.WindowsStore_8wekyb3d8bbwe!App"));
    assert!(!is_uwp_aumid(
        r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\notepad.exe"
    ));
    assert!(!is_uwp_aumid(r"C:\Program Files\App\app.exe"));
    assert!(!is_uwp_aumid("plain_without_bang"));
}

#[test]
fn oklch_round_trip_and_gamut_mapping_preserve_hue() {
    let samples: [[u8; 3]; 9] = [
        [0, 0, 0],
        [255, 255, 255],
        [128, 128, 128],
        [255, 0, 0],
        [0, 255, 0],
        [0, 0, 255],
        [255, 255, 0],
        [0, 255, 255],
        [160, 48, 220],
    ];
    for rgb in samples {
        let lin = [
            srgb_to_linear(f32::from(rgb[0]) / 255.0),
            srgb_to_linear(f32::from(rgb[1]) / 255.0),
            srgb_to_linear(f32::from(rgb[2]) / 255.0),
        ];
        for ch in lin {
            let back = linear_to_srgb(ch);
            assert!((0.0..=1.0).contains(&back));
        }

        let lab = linear_srgb_to_oklab(lin[0], lin[1], lin[2]);
        let lch = oklab_to_oklch(lab);
        assert!((0.0..360.0).contains(&lch.h_deg), "hue={}", lch.h_deg);
        let back_lab = oklch_to_oklab(lch);
        assert!((back_lab.l - lab.l).abs() < 1e-4);
        assert!((back_lab.a - lab.a).abs() < 1e-4);
        assert!((back_lab.b - lab.b).abs() < 1e-4);

        let back_lin = oklab_to_linear_srgb(back_lab);
        for (i, v) in back_lin.into_iter().enumerate() {
            let u = (linear_to_srgb(v) * 255.0).round() as i32;
            assert!((u - i32::from(rgb[i])).abs() <= 1, "rgb={rgb:?} back_lin={back_lin:?}");
        }

        let mapped = oklch_to_srgb_gamut_mapped(lch.l, lch.c, lch.h_deg);
        for i in 0..3 {
            assert!(
                (i32::from(mapped[i]) - i32::from(rgb[i])).abs() <= 1,
                "rgb={rgb:?} mapped={mapped:?}"
            );
        }
    }

    // 超出 sRGB 色域的高彩度色应保明度与色相收回到合法范围
    let target_l = 0.72;
    let target_h = 145.0;
    let mapped = oklch_to_srgb_gamut_mapped(target_l, 0.40, target_h);
    let mapped_lch = srgb_u8_to_oklch(mapped);
    assert!((mapped_lch.l - target_l).abs() < 0.02, "l={}", mapped_lch.l);
    assert!(
        circular_hue_diff_deg(mapped_lch.h_deg, target_h) < 3.0,
        "h={}",
        mapped_lch.h_deg
    );
    assert!(mapped_lch.c > 0.08 && mapped_lch.c < 0.35, "c={}", mapped_lch.c);

    // 圆周色相差边界
    assert!((circular_hue_diff_deg(355.0, 5.0) - 10.0).abs() < 1e-4);
    assert!((circular_hue_diff_deg(-10.0, 10.0) - 20.0).abs() < 1e-4);
    assert!((circular_hue_diff_deg(0.0, 180.0) - 180.0).abs() < 1e-4);
}

#[test]
fn oklab_lerp_midpoint_is_brighter_than_srgb_linear_midpoint() {
    let blue = [0.0_f32, 0.35, 1.0];
    let orange = [1.0_f32, 0.50, 0.0];

    assert_eq!(lerp_srgb_oklab(blue, orange, -0.2), blue);
    assert_eq!(lerp_srgb_oklab(blue, orange, 0.0), blue);
    assert_eq!(lerp_srgb_oklab(blue, orange, 1.0), orange);
    assert_eq!(lerp_srgb_oklab(blue, orange, 1.5), orange);

    let ok_mid = lerp_srgb_oklab(blue, orange, 0.5);
    let rgb_mid = [
        0.5 * (blue[0] + orange[0]),
        0.5 * (blue[1] + orange[1]),
        0.5 * (blue[2] + orange[2]),
    ];
    let ok_l = linear_srgb_to_oklab(
        srgb_to_linear(ok_mid[0]),
        srgb_to_linear(ok_mid[1]),
        srgb_to_linear(ok_mid[2]),
    )
    .l;
    let rgb_l = linear_srgb_to_oklab(
        srgb_to_linear(rgb_mid[0]),
        srgb_to_linear(rgb_mid[1]),
        srgb_to_linear(rgb_mid[2]),
    )
    .l;
    assert!(
        ok_l > rgb_l + 0.04,
        "OKLab midpoint L={ok_l} should exceed sRGB midpoint L={rgb_l}"
    );
    assert!(ok_mid.iter().all(|&v| (0.0..=1.0).contains(&v)));
}

#[test]
fn perceived_luminance_rejects_mid_dark_and_bright_corner_glare() {
    for gray in [105u8, 120, 135] {
        let buf = make_solid_bgra(64, 36, [gray, gray, gray]);
        let m = sample_edge_theme_bgra(64, 36, &buf, false).unwrap();
        assert!(
            !decide_light_theme(m.luminance, None),
            "sRGB {gray} should stay dark, L={}",
            m.luminance
        );
    }

    // 触发区内 75% 暗底 (120) + 25% 极亮角落 (255)，不得误判为浅色
    let mut glare = make_solid_bgra(80, 40, [120, 120, 120]);
    for y in 0..40 {
        for x in 0..20 {
            if y >= 28 {
                let idx = ((y * 80 + x) * 4) as usize;
                glare[idx..idx + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
    }
    let glare_m = sample_edge_theme_bgra(80, 40, &glare, false).unwrap();
    assert!(
        !decide_light_theme(glare_m.luminance, None),
        "75% dark + 25% white corner should stay dark, L={}",
        glare_m.luminance
    );

    // 明显浅色壁纸稳定判为浅色
    let light_buf = make_solid_bgra(64, 36, [185, 185, 185]);
    let light_m = sample_edge_theme_bgra(64, 36, &light_buf, false).unwrap();
    assert!(
        decide_light_theme(light_m.luminance, Some(false)),
        "sRGB 185 should enter light mode, L={}",
        light_m.luminance
    );
}

#[test]
fn area_dominance_picks_soft_blue_over_small_neon_red() {
    let w = 100u32;
    let h = 50u32;
    let total = (w * h) as usize;
    let mut buf = vec![0u8; total * 4];
    let red_cutoff = total * 12 / 100;
    for i in 0..total {
        let px = &mut buf[i * 4..i * 4 + 4];
        if i < red_cutoff {
            // 12% 极高饱和霓虹红 RGB(255, 0, 0)
            px.copy_from_slice(&[0, 0, 255, 255]);
        } else {
            // 88% 柔和浅蓝 RGB(155, 195, 230)
            px.copy_from_slice(&[230, 195, 155, 255]);
        }
    }
    let m = sample_edge_theme_bgra(w, h, &buf, true).unwrap();
    let accent = m.accent_rgb.expect("应提取出主色蓝色");
    assert!(
        accent[2] > accent[0] + 35,
        "主色必须选中大面积柔和浅蓝而非小面积霓虹红: {accent:?}"
    );
    let accent_hue = srgb_u8_to_oklch(accent).h_deg;
    let red_hue = srgb_u8_to_oklch([255, 0, 0]).h_deg;
    assert!(
        m.hue_profile.score_at_hue(accent_hue) > m.hue_profile.score_at_hue(red_hue),
        "蓝桶平滑得分应高于红桶"
    );
}

#[test]
fn grayscale_wallpaper_with_tiny_watermark_returns_no_accent() {
    let w = 100u32;
    let h = 50u32;
    let total = (w * h) as usize;
    let mut buf = vec![0u8; total * 4];
    let watermark = total * 2 / 100;
    for i in 0..total {
        let px = &mut buf[i * 4..i * 4 + 4];
        if i < watermark {
            px.copy_from_slice(&[30, 120, 255, 255]);
        } else {
            let g = ((i % 200) + 30) as u8;
            px.copy_from_slice(&[g, g, g, 255]);
        }
    }
    let m = sample_edge_theme_bgra(w, h, &buf, false).unwrap();
    assert_eq!(m.accent_rgb, None, "黑白壁纸+2%噪点不应硬抠彩色");
}

#[test]
fn strip_sampling_uses_full_width_without_quarter_recrop() {
    let w = 64u32;
    let h = 36u32;
    let mut buf = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            if x < w / 4 {
                // 最左 25% 纯黑
                buf[idx..idx + 4].copy_from_slice(&[0, 0, 0, 255]);
            } else {
                // 右 75% 亮暖橙 RGB(248, 165, 58)
                buf[idx..idx + 4].copy_from_slice(&[58, 165, 248, 255]);
            }
        }
    }
    let edge_m = sample_edge_theme_bgra(w, h, &buf, false).unwrap();
    let strip_m = sample_strip_theme_bgra(w, h, &buf).unwrap();

    assert!(edge_m.luminance < 0.05, "整屏左25%应为纯黑: {}", edge_m.luminance);
    assert!(
        strip_m.luminance > 0.60,
        "窄条采样必须看见右75%亮暖橙: {}",
        strip_m.luminance
    );
    let accent = strip_m.accent_rgb.expect("窄条应提取出暖橙主色");
    assert!(accent[0] > 200 && accent[2] < 100, "got {accent:?}");
}

#[test]
fn oklch_accent_tuning_clamps_lightness_and_keeps_gray_neutral() {
    // 深色模式：暗蓝紫提亮，明黄不刺眼
    let dark_violet = tune_accent_for_theme([40, 20, 120], false);
    let dark_violet_l = srgb_u8_to_oklab(dark_violet).l;
    assert!(
        (0.73..=0.83).contains(&dark_violet_l),
        "dark violet L={dark_violet_l}, rgb={dark_violet:?}"
    );
    let dark_yellow = tune_accent_for_theme([255, 255, 40], false);
    let dark_yellow_l = srgb_u8_to_oklab(dark_yellow).l;
    assert!(
        (0.73..=0.83).contains(&dark_yellow_l),
        "dark yellow L={dark_yellow_l}, rgb={dark_yellow:?}"
    );

    // 浅色模式：亮黄/亮青压深
    for bright in [[255, 250, 90], [110, 250, 245]] {
        let tuned = tune_accent_for_theme(bright, true);
        let l = srgb_u8_to_oklab(tuned).l;
        assert!(
            (0.45..=0.56).contains(&l),
            "light tuned {bright:?} -> {tuned:?} L={l}"
        );
    }

    // 纯灰/近灰输入保持中性，不伪造彩色
    for is_light in [false, true] {
        let tuned = tune_accent_for_theme([120, 122, 121], is_light);
        let lch = srgb_u8_to_oklch(tuned);
        assert!(
            lch.c < 0.005,
            "is_light={is_light} gray leaked chroma: {tuned:?} c={}",
            lch.c
        );
        let expected_l = if is_light { 0.46 } else { 0.78 };
        assert!((lch.l - expected_l).abs() < 0.015, "l={}", lch.l);
    }
}

#[test]
fn stabilizer_blocks_balanced_ping_pong_and_switches_on_dominant_hue() {
    let blue = [60, 135, 235];
    let orange = [240, 135, 45];
    let blue_h = srgb_u8_to_oklch(blue).h_deg;
    let orange_h = srgb_u8_to_oklch(orange).h_deg;

    let mut stab = WallpaperThemeStabilizer::new();
    let init = stab.observe(ThemeStabilizeInput {
        metrics: Some(metrics_with_profile(0.3, blue, &[(blue_h, 0.20)])),
        is_dynamic: true,
        fallback_is_light: false,
        fallback_accent: None,
    });
    assert_eq!(init.accent_rgb, Some(blue));

    // 均势双色交替：新色得分未达到旧色 1.25×，不应乒乓跳变
    for _ in 0..4 {
        let out = stab.observe(ThemeStabilizeInput {
            metrics: Some(metrics_with_profile(
                0.3,
                orange,
                &[(blue_h, 0.18), (orange_h, 0.21)],
            )),
            is_dynamic: true,
            fallback_is_light: false,
            fallback_accent: None,
        });
        assert_eq!(out.accent_rgb, Some(blue));
    }

    // 显著占优新色相（>= 1.25×）：第 1 帧维持旧色，连续第 2 帧平稳切换
    let dom = metrics_with_profile(0.3, orange, &[(blue_h, 0.12), (orange_h, 0.22)]);
    let tick1 = stab.observe(ThemeStabilizeInput {
        metrics: Some(dom),
        is_dynamic: true,
        fallback_is_light: false,
        fallback_accent: None,
    });
    assert_eq!(tick1.accent_rgb, Some(blue));

    let tick2 = stab.observe(ThemeStabilizeInput {
        metrics: Some(dom),
        is_dynamic: true,
        fallback_is_light: false,
        fallback_accent: None,
    });
    assert_eq!(tick2.accent_rgb, Some(orange));
    assert_eq!(tick2.poll_health, DynamicPollHealth::Normal);
}

#[test]
fn stabilizer_suppresses_micro_jitter_and_gates_neutral_transitions() {
    let base = [80, 140, 220];
    let tiny_shift = [82, 141, 221];
    assert!(oklab_distance(base, tiny_shift) < 0.035);
    let real_shift = [110, 175, 248];
    assert!(oklab_distance(base, real_shift) >= 0.035);

    let mut stab = WallpaperThemeStabilizer::new();
    let _ = stab.observe(ThemeStabilizeInput {
        metrics: Some(metrics_with_profile(0.3, base, &[(255.0, 0.25)])),
        is_dynamic: true,
        fallback_is_light: false,
        fallback_accent: None,
    });

    // 同色系微抖保留原值
    let out_micro = stab.observe(ThemeStabilizeInput {
        metrics: Some(metrics_with_profile(0.3, tiny_shift, &[(255.0, 0.25)])),
        is_dynamic: true,
        fallback_is_light: false,
        fallback_accent: None,
    });
    assert_eq!(out_micro.accent_rgb, Some(base));

    // 同色系明显明暗/彩度变化允许更新
    let out_real = stab.observe(ThemeStabilizeInput {
        metrics: Some(metrics_with_profile(0.3, real_shift, &[(255.0, 0.25)])),
        is_dynamic: true,
        fallback_is_light: false,
        fallback_accent: None,
    });
    assert_eq!(out_real.accent_rgb, Some(real_shift));

    // 彩色 -> 中性需连续 2 帧
    let neutral_m = EdgeThemeMetrics {
        luminance: 0.3,
        accent_rgb: None,
        hue_profile: HueProfile::default(),
    };
    let n1 = stab.observe(ThemeStabilizeInput {
        metrics: Some(neutral_m),
        is_dynamic: true,
        fallback_is_light: false,
        fallback_accent: None,
    });
    assert_eq!(n1.accent_rgb, Some(real_shift));
    let n2 = stab.observe(ThemeStabilizeInput {
        metrics: Some(neutral_m),
        is_dynamic: true,
        fallback_is_light: false,
        fallback_accent: None,
    });
    assert_eq!(n2.accent_rgb, None);

    // 中性 -> 彩色也需连续 2 帧在 22° 内
    let c_m = metrics_with_profile(0.3, base, &[(255.0, 0.25)]);
    let c1 = stab.observe(ThemeStabilizeInput {
        metrics: Some(c_m),
        is_dynamic: true,
        fallback_is_light: false,
        fallback_accent: None,
    });
    assert_eq!(c1.accent_rgb, None);
    let c2 = stab.observe(ThemeStabilizeInput {
        metrics: Some(c_m),
        is_dynamic: true,
        fallback_is_light: false,
        fallback_accent: None,
    });
    assert_eq!(c2.accent_rgb, Some(base));
}

#[test]
fn stabilizer_handles_transient_black_frames_backoff_and_static_switch() {
    let fallback_accent = Some([12, 160, 180]);
    let blue = [60, 135, 235];
    let green = [50, 190, 95];

    // 无历史首次黑帧：立即回退系统/DWM，但随着连续黑帧触发退避
    let mut cold = WallpaperThemeStabilizer::new();
    let f1 = cold.observe(ThemeStabilizeInput {
        metrics: None,
        is_dynamic: true,
        fallback_is_light: true,
        fallback_accent,
    });
    assert!(f1.used_fallback && !f1.retained_previous);
    assert!(f1.is_light && f1.accent_rgb == fallback_accent);
    assert_eq!(f1.poll_health, DynamicPollHealth::Normal);

    // 有历史动态壁纸：1..5 次黑帧保留上次有效色，3..5 次进入 BackoffMedium，第 6 次回退并 BackoffSlow
    let mut stab = WallpaperThemeStabilizer::new();
    let _ = stab.observe(ThemeStabilizeInput {
        metrics: Some(metrics_with_profile(0.2, blue, &[(255.0, 0.25)])),
        is_dynamic: true,
        fallback_is_light: true,
        fallback_accent,
    });
    for streak in 1..=5 {
        let out = stab.observe(ThemeStabilizeInput {
            metrics: None,
            is_dynamic: true,
            fallback_is_light: true,
            fallback_accent,
        });
        assert!(!out.used_fallback && out.retained_previous);
        assert!(!out.is_light && out.accent_rgb == Some(blue));
        let expected_health = if streak >= 3 {
            DynamicPollHealth::BackoffMedium
        } else {
            DynamicPollHealth::Normal
        };
        assert_eq!(out.poll_health, expected_health, "streak={streak}");
    }
    let sixth = stab.observe(ThemeStabilizeInput {
        metrics: None,
        is_dynamic: true,
        fallback_is_light: true,
        fallback_accent,
    });
    assert!(sixth.used_fallback && !sixth.retained_previous);
    assert!(sixth.is_light && sixth.accent_rgb == fallback_accent);
    assert_eq!(sixth.poll_health, DynamicPollHealth::BackoffSlow);

    // 静态换图即时提交，且 reset_transient 不破坏已提交历史
    stab.reset_transient();
    let static_out = stab.observe(ThemeStabilizeInput {
        metrics: Some(metrics_with_profile(0.85, green, &[(145.0, 0.30)])),
        is_dynamic: false,
        fallback_is_light: false,
        fallback_accent: None,
    });
    assert!(static_out.is_light && static_out.accent_rgb == Some(green));
    assert_eq!(static_out.poll_health, DynamicPollHealth::Normal);

    let static_missing = stab.observe(ThemeStabilizeInput {
        metrics: None,
        is_dynamic: false,
        fallback_is_light: false,
        fallback_accent,
    });
    assert!(static_missing.used_fallback && !static_missing.retained_previous);
    assert!(!static_missing.is_light && static_missing.accent_rgb == fallback_accent);
    assert_eq!(static_missing.poll_health, DynamicPollHealth::Normal);
}

#[test]
fn handles_invalid_and_tiny_buffers_without_panicking() {
    assert_eq!(sample_edge_theme_bgra(0, 10, &[], false), None);
    assert_eq!(sample_strip_theme_bgra(10, 0, &[]), None);
    assert_eq!(sample_edge_theme_bgra(4, 4, &[0u8; 8], true), None);

    let one_px = make_solid_bgra(1, 1, [200, 200, 200]);
    let m = sample_strip_theme_bgra(1, 1, &one_px).unwrap();
    assert!(m.luminance > 0.75);
    assert_eq!(m.accent_rgb, None);
    assert_eq!(HueProfile::default().peak(), None);
}

#[test]
fn adjusted_dynamic_poll_interval_applies_backoff_floors() {
    assert_eq!(
        adjusted_dynamic_poll_interval_ms(700, DynamicPollHealth::Normal),
        700
    );
    assert_eq!(
        adjusted_dynamic_poll_interval_ms(700, DynamicPollHealth::BackoffMedium),
        3000
    );
    assert_eq!(
        adjusted_dynamic_poll_interval_ms(700, DynamicPollHealth::BackoffSlow),
        8000
    );

    assert_eq!(
        adjusted_dynamic_poll_interval_ms(1500, DynamicPollHealth::Normal),
        1500
    );
    assert_eq!(
        adjusted_dynamic_poll_interval_ms(1500, DynamicPollHealth::BackoffMedium),
        3000
    );
    assert_eq!(
        adjusted_dynamic_poll_interval_ms(1500, DynamicPollHealth::BackoffSlow),
        8000
    );
    assert_eq!(
        adjusted_dynamic_poll_interval_ms(9000, DynamicPollHealth::BackoffSlow),
        9000
    );
}

#[test]
fn live_thumb_freshness_respects_floor_multiplier_and_zero_interval() {
    assert!(!is_live_thumb_fresh(0, 0));
    assert!(!is_live_thumb_fresh(500, 0));

    // live_interval_ms = 500 => max(2 * 500, 1500) = 1500
    assert!(is_live_thumb_fresh(0, 500));
    assert!(is_live_thumb_fresh(1500, 500));
    assert!(!is_live_thumb_fresh(1501, 500));

    // live_interval_ms = 850 => max(2 * 850, 1500) = 1700
    assert!(is_live_thumb_fresh(0, 850));
    assert!(is_live_thumb_fresh(1500, 850));
    assert!(is_live_thumb_fresh(1700, 850));
    assert!(!is_live_thumb_fresh(1701, 850));
}
