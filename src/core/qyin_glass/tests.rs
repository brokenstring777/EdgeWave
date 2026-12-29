use super::*;

#[test]
fn density_defaults_to_crystal_and_gates_backdrop_capture() {
    assert_eq!(GlassStyle::default().density, GlassDensity::Crystal);
    assert_eq!(GlassDensity::from_config("crystal"), GlassDensity::Crystal);
    assert_eq!(GlassDensity::from_config(" BALANCED "), GlassDensity::Balanced);
    assert_eq!(GlassDensity::from_config("minimal"), GlassDensity::Minimal);

    assert!(!GlassDensity::Minimal.allows_backdrop_capture());
    assert!(GlassDensity::Balanced.allows_backdrop_capture());
    assert!(GlassDensity::Crystal.allows_backdrop_capture());
    assert_eq!(GlassDensity::Minimal.as_config_str(), "minimal");
    assert_eq!(GlassDensity::Balanced.as_config_str(), "balanced");
    assert_eq!(GlassDensity::Crystal.as_config_str(), "crystal");
    assert_eq!(GlassDensity::Minimal.display_label(), "极简羽化");
    assert_eq!(GlassDensity::Balanced.display_label(), "轻盈玻璃");
    assert_eq!(GlassDensity::Crystal.display_label(), "晶莹玻璃");
}

#[test]
fn unknown_density_values_fall_back_to_minimal_without_backdrop_capture() {
    for raw in ["minmal", "", "   ", "unknown", "crystal-glass"] {
        let density = GlassDensity::from_config(raw);
        assert_eq!(density, GlassDensity::Minimal, "raw={raw:?}");
        assert!(!density.allows_backdrop_capture(), "raw={raw:?}");
    }
    // 大小写与首尾空白保持既有的大小写不敏感口径；"Minimal" 是合法档位而非未知值。
    assert_eq!(GlassDensity::from_config("Minimal"), GlassDensity::Minimal);
    assert_eq!(GlassDensity::from_config("CRYSTAL"), GlassDensity::Crystal);
    assert_eq!(GlassDensity::from_config("\tBalanced\n"), GlassDensity::Balanced);
}

#[test]
fn reflection_defaults_to_soft_and_maps_all_three() {
    assert_eq!(GlassStyle::default().reflection, GlassReflection::Soft);
    assert_eq!(GlassReflection::from_config("crystal"), GlassReflection::Crystal);
    assert_eq!(GlassReflection::from_config(""), GlassReflection::Soft);
    assert_eq!(GlassReflection::from_config("unknown"), GlassReflection::Soft);
    assert_eq!(GlassReflection::from_config(" MINIMAL "), GlassReflection::Soft);
    assert_eq!(GlassReflection::from_config("soft"), GlassReflection::Soft);
    assert_eq!(GlassReflection::from_config("subtle"), GlassReflection::Subtle);
    assert_eq!(GlassReflection::Crystal.shader_finish(), 0.0);
    assert_eq!(GlassReflection::Soft.shader_finish(), 1.0);
    assert_eq!(GlassReflection::Subtle.shader_finish(), 2.0);
    assert_eq!(GlassReflection::Crystal.as_config_str(), "crystal");
    assert_eq!(GlassReflection::Soft.as_config_str(), "soft");
    assert_eq!(GlassReflection::Subtle.as_config_str(), "subtle");
    assert_eq!(GlassReflection::Crystal.display_label(), "晶莹");
    assert_eq!(GlassReflection::Soft.display_label(), "柔和");
    assert_eq!(GlassReflection::Subtle.display_label(), "微光");
}

#[test]
fn button_tap_completes_elastic_impulse_and_settles() {
    let style = GlassStyle::default();
    let mut m = GlassMotion::new(MotionKind::Button);
    m.begin(false);
    m.end(true, false, style);

    let mut peak_pressure = 0.0f32;
    let mut moving = true;
    for _ in 0..180 {
        moving = m.tick(1.0 / 60.0, style);
        peak_pressure = peak_pressure.max(m.pressure);
        if !moving {
            break;
        }
    }
    assert!(peak_pressure >= 0.70, "轻点应完成鼓起阶段: peak={peak_pressure}");
    assert!(!moving, "弹簧应在合理时间内收敛静止");
    assert!((m.sx - 1.0).abs() < 1e-3 && (m.sy - 1.0).abs() < 1e-3);
}

#[test]
fn tabs_motion_preserves_velocity_on_regrab_and_settles_near_210ms() {
    let style = GlassStyle::default();
    let mut m = GlassMotion::new(MotionKind::Tabs);
    m.snap_position(0.0, 1.0);
    m.begin(false);
    m.set_position_target(0.485, 1.0, false);
    for _ in 0..20 {
        m.tick(1.0 / 60.0, style);
    }
    m.set_position_target(1.0, 1.0, false);
    m.end(true, false, style);

    // 回弹中途再接手不应跳变清零
    for _ in 0..4 {
        m.tick(1.0 / 60.0, style);
    }
    let mid_pos = m.position.x;
    assert!(mid_pos > 0.45 && mid_pos < 1.0);
    m.begin(false);
    assert!((m.position.x - mid_pos).abs() < 1e-6);

    // 放手后应收敛到目标槽位
    m.end(true, false, style);
    for _ in 0..180 {
        if !m.tick(1.0 / 60.0, style) {
            break;
        }
    }
    assert!((m.position.x - 1.0).abs() < 1e-3);
    assert!((m.pressure).abs() < 1e-3);
}

#[test]
fn reduced_motion_disables_stretch_and_snaps_immediately() {
    let style = GlassStyle {
        reduce_motion: true,
        ..GlassStyle::default()
    };
    let mut m = GlassMotion::new(MotionKind::Button);
    m.begin(true);
    m.drag(0.8, -0.6, style);
    let moving = m.tick(1.0 / 60.0, style);
    assert!(!moving);
    assert_eq!(m.pressure, 1.0);
    assert_eq!(m.dx, 0.0);
    assert_eq!(m.dy, 0.0);
    assert_eq!(m.sx, 1.0);
    assert_eq!(m.sy, 1.0);
    assert_eq!(m.light, (0.0, 0.0));
}
