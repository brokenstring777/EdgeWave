use super::*;
use crate::core::config::AppConfig;
use crate::core::i18n::UiLang;
use crate::core::micro_ui::{RAIL_BUBBLE_DIAMETER_DIP, RAIL_BUBBLE_SCALE_MIN};
use crate::core::model::{AppEntry, AppKind, LauncherSnapshot};
use crate::core::qyin_glass::GlassLensKind;
use crate::core::smooth_motion::transform_rect_around;

fn bubble_fixture(density: GlassDensity) -> AppState {
    let mut config = AppConfig::default();
    config.appearance.rail_scrub_bubble = true;
    let mut app = AppState::new(config, 360.0, 800.0, UiLang::ZhCn);
    let snapshot = LauncherSnapshot {
        favorites: (0..30)
            .map(|i| AppEntry {
                id: format!("app-{i:02}"),
                name: format!("Alpha {i:02}"),
                target: format!(r"C:\Apps\Alpha{i:02}.exe"),
                kind: AppKind::Exe,
                letter: "A".to_string(),
                pinyin_initials: "a".to_string(),
                pinyin_full: "alpha".to_string(),
                aliases: Vec::new(),
                icon_path: None,
                is_favorite: true,
                is_custom: false,
            })
            .collect(),
        ..Default::default()
    };
    app.on_snapshot(snapshot);
    app.on_show();
    for _ in 0..60 {
        app.tick(0.05);
    }
    app.glass_style.density = density;
    app.active_slot = 23;
    app.rebuild_layout();
    app.wave.is_scrubbing = true;
    app
}

fn assert_close(got: f32, want: f32) {
    assert!((got - want).abs() < 1e-4, "got {got}, want {want}");
}

#[test]
fn rail_bubble_lens_tracks_scale_and_skips_minimal_or_hidden() {
    for density in [GlassDensity::Crystal, GlassDensity::Balanced] {
        let mut app = bubble_fixture(density);
        app.cursor_dip = Some((90.0, 260.0));
        app.tick(0.05);

        let alpha = app.rail_bubble_alpha();
        assert!(alpha > RAIL_BUBBLE_MIN_ALPHA && alpha < 1.0);
        let rect = app.rail_bubble_rect().expect("气泡可见");
        let scale = app.rail_bubble.scale(app.glass_style.reduce_motion);
        assert!(scale > RAIL_BUBBLE_SCALE_MIN && scale < 1.0);
        let cx = rect.x + rect.w * 0.5;
        let cy = rect.y + rect.h * 0.5;
        let expected = transform_rect_around(rect, cx, cy, scale, 0.0);
        assert_close(expected.w, RAIL_BUBBLE_DIAMETER_DIP * scale);
        assert_close(expected.h, RAIL_BUBBLE_DIAMETER_DIP * scale);

        let lenses = collect_base_glass_lenses(&app);
        let lens = lenses.last().expect("气泡透镜追加在 Toast 之后");
        assert_eq!(lens.kind, GlassLensKind::Button);
        assert_close(lens.rect.x, expected.x);
        assert_close(lens.rect.y, expected.y);
        assert_close(lens.rect.w, expected.w);
        assert_close(lens.rect.h, expected.h);
        assert_close(lens.corner_override, lens.rect.h * 0.5);
        assert_close(lens.power, 0.22);
        assert_close(lens.opacity, alpha);

        let (mx, my) = app.cursor_dip.expect("光标位置");
        let light_x = ((mx - cx) / (expected.w * 0.5).max(1.0)).clamp(-1.0, 1.0);
        let light_y = ((my - cy) / (expected.h * 0.5).max(1.0)).clamp(-1.0, 1.0);
        assert_close(lens.light.0, light_x);
        assert_close(lens.light.1, light_y);

        // 气泡隐藏后不再产出该圆形透镜
        app.wave.is_scrubbing = false;
        app.glass_style.reduce_motion = true;
        app.tick(0.0);
        assert!(app.rail_bubble_rect().is_none());
        let hidden = collect_base_glass_lenses(&app);
        assert!(!hidden.iter().any(|l| {
            l.kind == GlassLensKind::Button
                && (l.power - 0.22).abs() < 1e-4
                && (l.corner_override - l.rect.h * 0.5).abs() < 1e-4
        }));
    }

    // minimal 档即使气泡可见也由入口守卫跳过，不进入透镜表
    let mut minimal = bubble_fixture(GlassDensity::Minimal);
    minimal.tick(0.05);
    assert!(minimal.rail_bubble_alpha() > RAIL_BUBBLE_MIN_ALPHA);
    assert!(minimal.rail_bubble_rect().is_some());
    assert!(collect_base_glass_lenses(&minimal).is_empty());
}
