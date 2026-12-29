use super::*;
use crate::core::theme_luminance::oklch::{
    linear_srgb_to_oklab, oklab_to_oklch, srgb_to_linear,
};

#[test]
fn progress_420ms_is_monotonic_with_exact_endpoints() {
    let blue = [48, 132, 248];
    let orange = [245, 136, 42];
    let mut st = ThemeTransitionState::new(false, Some(blue));
    assert!(!st.is_active());
    assert_eq!(st.progress(), 1.0);

    st.start_to(true, Some(orange));
    assert!(st.is_active());
    assert!((st.duration_sec - 0.42).abs() < 1e-6);
    assert_eq!(st.progress(), 0.0);
    assert_eq!(st.surface_t(), 0.0);
    assert_eq!(st.text_t(), 0.0);
    assert_eq!(st.current_light_factor(), 0.0);
    assert_eq!(st.current_accent_rgb(), Some(blue));

    let mut prev_p = 0.0f32;
    let mut prev_s = 0.0f32;
    let mut prev_t = 0.0f32;
    for _ in 0..42 {
        st.tick(0.01);
        let p = st.progress();
        let s = st.surface_t();
        let t = st.text_t();
        assert!(p >= prev_p && s >= prev_s && t >= prev_t);
        prev_p = p;
        prev_s = s;
        prev_t = t;
    }
    assert!(!st.is_active(), "420 ms 结束时必须自动停帧");
    assert_eq!(st.progress(), 1.0);
    assert_eq!(st.surface_t(), 1.0);
    assert_eq!(st.text_t(), 1.0);
    assert_eq!(st.current_light_factor(), 1.0);
    assert_eq!(st.current_accent_rgb(), Some(orange));
}

#[test]
fn cross_polarity_staggers_text_curve_to_avoid_mid_gray_washout() {
    let mut st = ThemeTransitionState::new(false, None);
    st.start_to(true, None);
    assert!(st.is_cross_polarity());

    // p = 0.25：表面已推进超半程，文字保持初始高对比极性
    st.tick(0.42 * 0.25);
    assert!(st.surface_t() > 0.55);
    assert_eq!(st.text_t(), 0.0);

    // p = 0.50：表面已达 0.875（贴近目标底色），文字处于中点 0.50，与表面拉开 0.375 相位差
    st.tick(0.42 * 0.25);
    assert!((st.surface_t() - 0.875).abs() < 1e-3);
    assert!((st.text_t() - 0.5).abs() < 1e-3);
    assert!((st.surface_t() - st.text_t()).abs() > 0.35);

    // p = 0.72：文字已锁定到目标极性 1.0
    st.tick(0.42 * 0.22);
    assert_eq!(st.text_t(), 1.0);

    // 同侧明暗仅换强调色：text_t 跟随 surface_t
    let mut same = ThemeTransitionState::new(false, Some([40, 120, 250]));
    same.start_to(false, Some([240, 120, 40]));
    assert!(!same.is_cross_polarity());
    same.tick(0.42 * 0.25);
    assert!((same.text_t() - same.surface_t()).abs() < 1e-6);
}

#[test]
fn oklab_accent_interpolation_blue_to_orange_stays_luminous() {
    let blue = [30, 120, 255];
    let orange = [255, 130, 20];
    let mid_oklab = lerp_rgb_u8_oklab(blue, orange, 0.5);
    let mid_srgb = [
        ((u16::from(blue[0]) + u16::from(orange[0])) / 2) as u8,
        ((u16::from(blue[1]) + u16::from(orange[1])) / 2) as u8,
        ((u16::from(blue[2]) + u16::from(orange[2])) / 2) as u8,
    ];

    let to_l = |rgb: [u8; 3]| {
        linear_srgb_to_oklab(
            srgb_to_linear(f32::from(rgb[0]) / 255.0),
            srgb_to_linear(f32::from(rgb[1]) / 255.0),
            srgb_to_linear(f32::from(rgb[2]) / 255.0),
        )
        .l
    };
    assert!(
        to_l(mid_oklab) > to_l(mid_srgb),
        "OKLab 中点明度 ({:.4}) 应高于 sRGB 线性平均 ({:.4})，避免蓝→橙发灰",
        to_l(mid_oklab),
        to_l(mid_srgb)
    );
    let lab = linear_srgb_to_oklab(
        srgb_to_linear(f32::from(mid_oklab[0]) / 255.0),
        srgb_to_linear(f32::from(mid_oklab[1]) / 255.0),
        srgb_to_linear(f32::from(mid_oklab[2]) / 255.0),
    );
    assert!(oklab_to_oklch(lab).l > 0.65);
}

#[test]
fn none_and_some_accent_transitions_smoothly_without_jump() {
    let target = [250, 110, 40];
    let mut st = ThemeTransitionState::new(false, None);
    st.start_to(false, Some(target));
    assert_eq!(st.current_accent_rgb(), None);
    assert_eq!(st.current_accent_weight(), 0.0);

    st.tick(0.21);
    let mid_w = st.current_accent_weight();
    let mid_rgb = st.current_accent_rgb().expect("中段应平滑生成中间色值");
    assert!(mid_w > 0.5 && mid_w < 1.0);
    assert_ne!(mid_rgb, target);

    st.tick(0.25);
    assert_eq!(st.current_accent_weight(), 1.0);
    assert_eq!(st.current_accent_rgb(), Some(target));

    // 反向 Some -> None 同样平滑回落至 None
    st.start_to(false, None);
    assert_eq!(st.current_accent_rgb(), Some(target));
    assert_eq!(st.current_accent_weight(), 1.0);
    st.tick(0.21);
    assert!(st.current_accent_weight() < 0.5 && st.current_accent_weight() > 0.0);
    assert!(st.current_accent_rgb().is_some());
    st.tick(0.25);
    assert_eq!(st.current_accent_weight(), 0.0);
    assert_eq!(st.current_accent_rgb(), None);
}

#[test]
fn interrupt_mid_transition_chains_from_instantaneous_state_without_snapback() {
    let mut st = ThemeTransitionState::new(false, Some([30, 120, 255]));
    st.start_to(true, Some([255, 130, 20]));
    st.tick(0.21); // p = 0.5 -> surface_t = 0.875
    let captured_light = st.current_light_factor();
    let captured_accent = st.current_accent_rgb();
    assert!((captured_light - 0.875).abs() < 1e-3);
    assert!(captured_accent.is_some());

    // 过渡中途收到新目标（深色 + 绿色）
    let green = [40, 200, 120];
    st.start_to(false, Some(green));
    assert!(st.is_active());
    assert_eq!(st.elapsed_sec, 0.0);
    assert!(
        (st.current_light_factor() - captured_light).abs() < 1e-5,
        "中断衔接起点必须等于上一瞬时明暗值，禁止回跳"
    );
    assert_eq!(
        st.current_accent_rgb(),
        captured_accent,
        "中断衔接起点必须等于上一瞬时强调色，禁止回跳"
    );

    st.tick(0.42);
    assert!(!st.is_active());
    assert_eq!(st.current_light_factor(), 0.0);
    assert_eq!(st.current_accent_rgb(), Some(green));
}

#[test]
fn snap_to_converges_immediately_and_deactivates() {
    let mut st = ThemeTransitionState::new(false, Some([10, 20, 30]));
    st.start_to(true, Some([240, 200, 100]));
    st.tick(0.10);
    assert!(st.is_active());

    st.snap_to(true, Some([90, 180, 250]));
    assert!(!st.is_active());
    assert_eq!(st.progress(), 1.0);
    assert_eq!(st.current_light_factor(), 1.0);
    assert_eq!(st.current_accent_rgb(), Some([90, 180, 250]));
    assert!(!st.tick(0.016));
}
