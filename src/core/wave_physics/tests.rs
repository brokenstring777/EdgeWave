use super::*;

fn sample_centers() -> [f32; RAIL_COUNT] {
    let mut c = [0.0; RAIL_COUNT];
    for (i, v) in c.iter_mut().enumerate() {
        *v = 100.0 + (i as f32) * 20.0;
    }
    c
}

#[test]
fn gaussian_wave_converges_and_settles() {
    let centers = sample_centers();
    let mut wave = WavePhysics::new(18.0, 46.0, 180, false);
    let mut non_empty = [false; RAIL_COUNT];
    non_empty[5] = true;
    wave.set_non_empty_slots(non_empty);

    let allow = wave.on_rail_pointer(16.0, centers[5], 100, &centers);
    assert!(allow);
    assert!(!wave.is_settled());

    for _ in 0..60 {
        wave.step(1.0 / 60.0);
    }
    assert!(wave.is_settled());
    assert!((wave.offsets[5] - 18.0).abs() < 0.06);
    assert!((wave.scales[5] - 1.55).abs() < 0.01);
    assert!((wave.opacities[5] - 1.0).abs() < 0.01);
    assert!((wave.opacities[6] - OPACITY_EMPTY).abs() < 0.01);

    // 移出字母轨后应回弹至 0 并收敛
    wave.on_leave_rail();
    for _ in 0..60 {
        wave.step(1.0 / 60.0);
    }
    assert!(wave.is_settled());
    assert_eq!(wave.offsets[5], 0.0);
    assert_eq!(wave.scales[5], 1.0);
}

#[test]
fn diagonal_exit_locks_active_letter_for_exit_lock_ms() {
    let centers = sample_centers();
    let mut wave = WavePhysics::new(18.0, 46.0, 180, false);

    assert!(wave.on_rail_pointer(10.0, 200.0, 1000, &centers));
    // 向下滑：dy 大于 dx，不触发锁定
    assert!(wave.on_rail_pointer(10.5, 212.0, 1016, &centers));
    assert!(!wave.is_exit_locked(1016));

    // 突然斜向朝右列表移出：dx=+12, dy=+4 -> 触发 180ms 安全锁
    let allowed = wave.on_rail_pointer(22.0, 216.0, 1032, &centers);
    assert!(!allowed);
    assert!(wave.is_exit_locked(1100));
    assert!(!wave.is_exit_locked(1220));
}

#[test]
fn diagonal_exit_ignores_slow_drift_after_pause_over_200ms() {
    let centers = sample_centers();
    let mut wave = WavePhysics::new(18.0, 46.0, 180, false);

    assert!(wave.on_rail_pointer(10.0, 200.0, 1000, &centers));
    // 停留 260ms 后缓慢右移：时间间隔 > DIAGONAL_EXIT_MAX_DT_MS (160ms)，不得误锁
    let allowed = wave.on_rail_pointer(18.0, 201.0, 1260, &centers);
    assert!(allowed);
    assert!(!wave.is_exit_locked(1260));
}

#[test]
fn right_side_mirrors_wave_offset_and_exit_direction() {
    let centers = sample_centers();
    let mut wave = WavePhysics::new(18.0, 46.0, 180, true);
    wave.on_rail_pointer(350.0, centers[10], 100, &centers);
    // 向左移出（朝右侧模式的列表方向）应触发锁定
    let allowed = wave.on_rail_pointer(336.0, centers[10] + 3.0, 116, &centers);
    assert!(!allowed);
    for _ in 0..60 {
        wave.step(1.0 / 60.0);
    }
    assert!(wave.offsets[10] < -17.0);
}

#[test]
fn entrance_anim_jelly_overshoots_and_settles() {
    let mut anim = EntranceAnim::new();
    assert!(!anim.is_settled());
    let mut peak_left_slide = f32::NEG_INFINITY;
    let mut peak_right_slide = f32::INFINITY;
    let mut prev_alpha = 0.0_f32;
    let mut frames = 0usize;
    while !anim.is_settled() {
        anim.step(1.0 / 60.0);
        frames += 1;
        let (a_l, s_l) = anim.row_motion(0, 1.0);
        let (a_r, s_r) = anim.row_motion(0, -1.0);
        assert!(a_l >= prev_alpha && (0.0..=1.0).contains(&a_l));
        assert!((a_l - a_r).abs() < 1e-5);
        assert!((s_l + s_r).abs() < 1e-5, "left/right row slide must mirror");
        prev_alpha = a_l;
        peak_left_slide = peak_left_slide.max(s_l);
        peak_right_slide = peak_right_slide.min(s_r);
        assert!(frames <= 30, "entrance must settle within ~0.38s");
    }
    assert!(peak_left_slide > 0.5 && peak_left_slide < 2.0, "peak_left_slide={peak_left_slide}");
    assert!((peak_left_slide + peak_right_slide).abs() < 1e-5);
    assert!(anim.is_settled());
    assert!((anim.panel_alpha() - 1.0).abs() < 1e-4);
    assert_eq!(anim.row_motion(0, 1.0), (1.0, 0.0));
    assert_eq!(anim.row_motion(8, 1.0), (1.0, 0.0));

    let mut reduced = EntranceAnim::new();
    reduced.step_with_reduced(0.0, true);
    assert!(reduced.is_settled());
    assert_eq!(reduced.row_motion(8, 1.0), (1.0, 0.0));
}

#[test]
fn exit_anim_converges_and_respects_reduce_motion() {
    let mut anim = EntranceAnim::new();
    anim.step_with_reduced(0.0, true);
    anim.start_exit(false);
    assert!(anim.is_exiting() && !anim.is_exit_finished() && !anim.is_settled());
    assert!((anim.panel_alpha() - 1.0).abs() < 1e-5);
    for _ in 0..4 { anim.step(1.0 / 60.0); } let mid = anim.panel_alpha(); anim.start_exit(false); assert!(mid < 1.0 && anim.panel_alpha() == mid); for _ in 0..4 { anim.step(1.0 / 60.0); }
    assert!(anim.is_exit_finished() && anim.is_settled() && anim.panel_alpha() == 0.0);
    assert_eq!(anim.row_motion(0, 1.0), (1.0, -8.0));
    assert_eq!(anim.row_motion(3, -1.0), (1.0, 8.0));

    anim.restart_panel();
    anim.step_with_reduced(0.0, true);
    anim.start_exit(true);
    assert!(anim.is_exit_finished() && anim.is_settled() && anim.panel_alpha() == 0.0);
    anim.restart_panel();
    anim.step_with_reduced(0.0, true);
    anim.start_exit(false);
    anim.step_with_reduced(0.001, true);
    assert!(anim.is_exit_finished() && anim.panel_alpha() == 0.0);
}

#[test]
fn cancel_exit_is_continuous_and_mid_enter_exit_keeps_alpha() {
    let mut anim = EntranceAnim::new();
    anim.step_with_reduced(0.0, true);
    anim.start_exit(false);
    for _ in 0..4 { anim.step(0.016); }
    let before = anim.panel_alpha();
    assert!(before > 0.1 && before < 0.99);
    anim.cancel_exit();
    assert!(!anim.is_exiting() && (anim.panel_alpha() - before).abs() < 0.02);
    assert_eq!(anim.row_motion(8, 1.0).0, 1.0);
    for _ in 0..15 { anim.step(0.016); }
    assert!(anim.is_settled() && (anim.panel_alpha() - 1.0).abs() < 1e-4);

    let mut mid = EntranceAnim::new();
    mid.step(0.04);
    let enter_a = mid.panel_alpha();
    assert!(enter_a > 0.1 && enter_a < 0.9);
    mid.start_exit(false);
    assert!((mid.panel_alpha() - enter_a).abs() < 1e-5);
    mid.step(0.05);
    assert!(mid.panel_alpha() < enter_a);
    for _ in 0..10 { mid.step(0.016); }
    assert_eq!(mid.panel_alpha(), 0.0);
}
