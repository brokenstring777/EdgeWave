use super::*;

#[test]
fn smooth_scroll_accumulates_clamps_and_settles_within_finite_frames() {
    let mut sc = SmoothScroll::new();
    assert!(!sc.is_moving());
    assert!(sc.add_delta(42.0, 100.0, false));
    assert!(sc.add_delta(42.0, 100.0, false));
    assert!((sc.target() - 84.0).abs() < 1e-4);
    assert!(sc.add_delta(80.0, 100.0, false));
    assert!((sc.target() - 100.0).abs() < 1e-4);
    assert!(sc.is_moving());

    let mut prev = sc.value();
    let mut frames = 0usize;
    while sc.tick(0.008, 100.0, false) {
        frames += 1;
        assert!(sc.value() > prev, "scroll must advance monotonically");
        assert!(sc.value() <= 100.0);
        prev = sc.value();
        assert!(frames < 120, "must converge within finite 8ms frames");
    }
    assert!(frames > 5 && frames < 120);
    assert!((sc.value() - 100.0).abs() <= f32::EPSILON);
    assert!(!sc.is_moving());
    assert!(!sc.tick(0.008, 100.0, false));

    // 边界外滚轮不触发多余动画，且负方向不会越界到负数
    assert!(!sc.add_delta(42.0, 100.0, false));
    assert!(sc.add_delta(-300.0, 100.0, false));
    assert_eq!(sc.target(), 0.0);
    sc.clamp_max(50.0);
    assert!(sc.value() <= 50.0 && sc.target() == 0.0);
}

#[test]
fn smooth_scroll_reduce_motion_snaps_immediately_with_zero_animation() {
    let mut sc = SmoothScroll::new();
    assert!(sc.add_delta(42.0, 200.0, true));
    assert!((sc.value() - 42.0).abs() < 1e-4);
    assert!(!sc.is_moving());
    assert!(!sc.tick(0.016, 200.0, true));

    assert!(sc.set_target(120.0, 200.0, true));
    assert!((sc.value() - 120.0).abs() < 1e-4);
    assert!(!sc.is_moving());
    assert!(!sc.set_target(120.0, 200.0, true));
}

#[test]
fn popover_anim_open_jelly_overshoots_alpha_monotonic_and_mirror_symmetric() {
    let mut anim = PopoverAnim::new();
    assert!(!anim.is_visible());
    assert_eq!(anim.alpha(), 0.0);
    assert_eq!(anim.slide_x_dip(PanelSide::Left), 0.0);
    assert_eq!(anim.slide_x_dip(PanelSide::Right), 0.0);

    anim.start_open(false);
    assert!(anim.is_visible() && anim.is_animating() && !anim.is_closing());
    assert!((anim.scale() - 0.90).abs() < 1e-5);
    assert!((anim.slide_x_dip(PanelSide::Left) + POPOVER_ENTER_SLIDE_DIP).abs() < 1e-5);
    assert!((anim.slide_x_dip(PanelSide::Right) - POPOVER_ENTER_SLIDE_DIP).abs() < 1e-5);

    let mut prev_a = anim.alpha();
    let mut peak_scale = anim.scale();
    let mut frames = 0usize;
    while frames < 90 {
        let out = anim.tick(0.01, false);
        frames += 1;
        let a = anim.alpha();
        let s = anim.scale();
        let xl = anim.slide_x_dip(PanelSide::Left);
        let xr = anim.slide_x_dip(PanelSide::Right);
        assert!(a >= prev_a && (0.0..=1.0).contains(&a), "alpha must be monotonic in [0, 1]");
        assert!((xl + xr).abs() < 1e-5, "left/right slide must mirror");
        prev_a = a;
        peak_scale = peak_scale.max(s);
        if !out.animating {
            break;
        }
    }
    assert!(peak_scale > 1.0 && peak_scale < 1.045, "peak_scale={peak_scale}");
    assert!(!anim.is_animating() && anim.is_visible());
    assert_eq!(anim.alpha(), 1.0);
    assert_eq!(anim.scale(), 1.0);
    assert_eq!(anim.slide_x_dip(PanelSide::Left), 0.0);

    assert!(anim.start_close(false));
    assert!(anim.is_closing() && anim.is_animating());
    let (mut prev_a, mut prev_s, mut prev_xl) = (
        anim.alpha(),
        anim.scale(),
        anim.slide_x_dip(PanelSide::Left),
    );
    let mut finished = false;
    let mut last_scale = prev_s;
    let mut last_xl = prev_xl;
    for _ in 0..20 {
        let out = anim.tick(0.01, false);
        if out.finished_closing {
            finished = true;
            break;
        }
        let a = anim.alpha();
        let s = anim.scale();
        let xl = anim.slide_x_dip(PanelSide::Left);
        let xr = anim.slide_x_dip(PanelSide::Right);
        assert!(a <= prev_a && s <= prev_s && xl <= prev_xl);
        assert!(s >= 0.95 && xl >= -POPOVER_EXIT_SLIDE_DIP - 1e-5);
        assert!((xl + xr).abs() < 1e-5, "closing slide must mirror");
        prev_a = a;
        prev_s = s;
        prev_xl = xl;
        last_scale = s;
        last_xl = xl;
    }
    assert!(finished);
    assert!(last_scale < 0.97 && last_xl < -3.0);
    assert!(!anim.is_visible() && !anim.is_animating() && !anim.is_closing());
}

#[test]
fn popover_anim_interrupt_rebound_and_early_close_avoid_alpha_jumps() {
    // 打开中途关闭不跳变
    let mut anim = PopoverAnim::new();
    anim.start_open(false);
    let _ = anim.tick(0.065, false);
    let alpha_before_close = anim.alpha();
    assert!(alpha_before_close > 0.2 && alpha_before_close < 0.9);
    assert!(anim.start_close(false));
    assert!(anim.is_closing());
    assert!((anim.alpha() - alpha_before_close).abs() < 1e-5);

    // 关闭中途同文件夹中断回弹不跳变（保持透明度与连续接续弹簧位置）
    let _ = anim.tick(0.02, false);
    let alpha_before_rebound = anim.alpha();
    anim.interrupt_or_open(true, false);
    assert!(anim.is_animating() && !anim.is_closing());
    assert!((anim.alpha() - alpha_before_rebound).abs() < 1e-5);
    assert!(anim.scale() > 0.90 && anim.scale() < 1.0);

    // 已处于 Opening/Open 时同文件夹再次调用保持状态不重置回 0
    let alpha_keep = anim.alpha();
    let scale_keep = anim.scale();
    anim.interrupt_or_open(true, false);
    assert!((anim.alpha() - alpha_keep).abs() < 1e-5);
    assert!((anim.scale() - scale_keep).abs() < 1e-5);

    // 回弹后仍可精准收敛至 Open
    for _ in 0..90 {
        if !anim.tick(0.01, false).animating {
            break;
        }
    }
    assert!(!anim.is_animating() && anim.is_visible());
    assert_eq!(anim.alpha(), 1.0);
    assert_eq!(anim.scale(), 1.0);
}

#[test]
fn popover_anim_reduce_motion_completes_instantly_and_rect_transform_identity() {
    let mut anim = PopoverAnim::new();
    anim.start_open(true);
    assert!(anim.is_visible() && !anim.is_animating());
    assert_eq!(anim.alpha(), 1.0);
    assert_eq!(anim.scale(), 1.0);
    assert!(!anim.start_close(true));
    assert!(!anim.is_visible());

    let rect = RectF {
        x: 340.0,
        y: 120.0,
        w: 252.0,
        h: 360.0,
    };
    let cx = rect.x + rect.w * 0.5;
    let cy = rect.y + rect.h * 0.5;
    let same = transform_rect_around(rect, cx, cy, 1.0, 0.0);
    assert!((same.x - rect.x).abs() < 1e-5);
    assert!((same.y - rect.y).abs() < 1e-5);
    assert!((same.w - rect.w).abs() < 1e-5);
    assert!((same.h - rect.h).abs() < 1e-5);

    let moved = transform_rect_around(rect, cx, cy, 0.95, -8.0);
    assert!((moved.w - rect.w * 0.95).abs() < 1e-4);
    assert!((moved.h - rect.h * 0.95).abs() < 1e-4);
    assert!(((moved.x + moved.w * 0.5) - (cx - 8.0)).abs() < 1e-4);
    assert!(((moved.y + moved.h * 0.5) - cy).abs() < 1e-4);
}
