use super::*;

#[test]
fn jelly_spring_overshoots_gently_and_settles_in_finite_frames() {
    let mut spring = JellySpring::new(0.0);
    assert!(spring.is_settled());
    spring.set_target(1.0, false);
    assert!(!spring.is_settled());

    let mut peak = 0.0_f32;
    let mut frames = 0usize;
    while spring.tick(1.0 / 60.0, false) {
        frames += 1;
        peak = peak.max(spring.value());
        assert!(frames < 90, "spring must settle within finite frames");
    }
    assert!(peak > 1.0 && peak < 1.15, "expected gentle overshoot, got {peak}");
    assert_eq!(spring.value(), 1.0);
    assert_eq!(spring.velocity(), 0.0);
    assert!(spring.is_settled());
    assert!(!spring.tick(1.0 / 60.0, false));
}

#[test]
fn jelly_spring_large_dt_substeps_remain_numerically_stable() {
    let mut spring = JellySpring::new(0.0);
    spring.set_target(1.0, false);

    let mut peak = 0.0_f32;
    let mut steps = 0usize;
    while spring.tick(0.05, false) {
        steps += 1;
        assert!(spring.value().is_finite() && spring.velocity().is_finite());
        assert!(spring.value() > -0.2 && spring.value() < 1.25);
        peak = peak.max(spring.value());
        assert!(steps < 30, "large dt must still converge quickly");
    }
    assert!(peak > 1.0 && peak < 1.15, "peak={peak}");
    assert_eq!(spring.value(), 1.0);
    assert_eq!(spring.velocity(), 0.0);
    assert!(spring.is_settled());
}

#[test]
fn jelly_spring_midflight_retarget_is_continuous_and_kick_applies() {
    let mut spring = JellySpring::new(0.0);
    spring.set_target(1.0, false);
    for _ in 0..4 {
        let _ = spring.tick(0.016, false);
    }
    let val_before = spring.value();
    let vel_before = spring.velocity();
    assert!(val_before > 0.1 && val_before < 1.0);

    spring.set_target(0.0, false);
    assert_eq!(spring.value(), val_before);
    assert_eq!(spring.velocity(), vel_before);
    assert_eq!(spring.target(), 0.0);

    spring.kick_velocity(-2.0);
    assert!((spring.velocity() - (vel_before - 2.0)).abs() < 1e-5);

    let mut frames = 0usize;
    while spring.tick(0.016, false) {
        frames += 1;
        assert!(frames < 90);
    }
    assert_eq!(spring.value(), 0.0);
    assert_eq!(spring.velocity(), 0.0);
}

#[test]
fn jelly_spring_reduced_and_set_state_snap_cleanly() {
    let mut spring = JellySpring::new(0.0);
    spring.set_target(1.0, true);
    assert_eq!(spring.value(), 1.0);
    assert_eq!(spring.velocity(), 0.0);
    assert!(spring.is_settled());

    spring.set_state(0.25, 5.5, 1.0);
    assert!(!spring.is_settled());
    assert!(!spring.tick(0.016, true));
    assert_eq!(spring.value(), 1.0);
    assert_eq!(spring.velocity(), 0.0);

    spring.snap_to(0.4);
    assert_eq!(spring.value(), 0.4);
    assert_eq!(spring.target(), 0.4);
    assert_eq!(spring.velocity(), 0.0);
}

#[test]
fn underdamped_step_response_matches_numerical_spring_trend() {
    assert_eq!(underdamped_step_response(0.0, OMEGA_N, ZETA), 0.0);
    assert_eq!(underdamped_step_response(-0.1, OMEGA_N, ZETA), 0.0);
    assert_eq!(underdamped_step_response(1.0, OMEGA_N, ZETA), 1.0);

    let mut spring = JellySpring::new(0.0);
    spring.set_target(1.0, false);
    let dt = 0.004_f32;
    let mut max_err = 0.0_f32;
    let mut peak_analytic = 0.0_f32;
    let mut peak_numeric = 0.0_f32;
    for i in 1..=90 {
        let t = i as f32 * dt;
        let _ = spring.tick(dt, false);
        let analytic = underdamped_step_response(t, OMEGA_N, ZETA);
        peak_analytic = peak_analytic.max(analytic);
        peak_numeric = peak_numeric.max(spring.value());
        max_err = max_err.max((analytic - spring.value()).abs());
    }
    assert!(peak_analytic > 1.06 && peak_analytic < 1.09, "peak_analytic={peak_analytic}");
    assert!((peak_analytic - peak_numeric).abs() < 0.02);
    assert!(max_err < 0.04, "analytic vs semi-implicit Euler max_err={max_err}");
}
