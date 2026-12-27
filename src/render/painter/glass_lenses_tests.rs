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

fn scrolled_menu_app() -> AppState {
    let mut app = AppState::new(AppConfig::default(), 360.0, 720.0, UiLang::ZhCn);
    app.on_show();
    let target = crate::core::context_menu::ContextMenuTarget::App {
        name: "Pro Tool".to_string(),
        target: r"C:\Tools\ProTool.exe".to_string(),
        is_favorite: true,
        can_move_fav_up: true,
        can_move_fav_down: true,
        can_move_fav_top: true,
        can_move_fav_bottom: true,
        is_custom: true,
        is_uwp: false,
        can_run_as_admin: true,
        show_open_new_instance: true,
        has_custom_icon: false,
        has_working_dir: true,
        app_groups: (0..6)
            .map(|i| crate::core::context_menu::AppGroupMenuEntry {
                id: format!("g{i}"),
                name: format!("Group{i}"),
                contains_app: false,
            })
            .collect(),
    };
    app.context_menu = Some(crate::core::context_menu::ContextMenuState::open_in_work_area(
        target,
        40.0,
        640.0,
        360.0,
        720.0,
        0.0,
        48.0,
        UiLang::ZhCn,
    ));
    app
}

#[test]
fn context_menu_hover_lens_uses_visual_rect_and_viewport_clip_after_scroll() {
    let mut app = scrolled_menu_app();
    let menu = app.context_menu.as_mut().unwrap();
    assert!(menu.max_scroll > 0.0);

    // 滚到中部并选中可视区中部一项
    assert!(menu.scroll_by(menu.max_scroll * 0.5));
    let vp = menu.viewport_rect;
    let mid_idx = (0..menu.items.len())
        .find(|&i| {
            menu.item_visual_rect(i).is_some_and(|r| {
                r.y >= vp.y && r.y + r.h <= vp.y + vp.h
            })
        })
        .expect("中部存在完整可见项");
    menu.hovered_index = Some(mid_idx);

    let menu_ref = app.context_menu.as_ref().unwrap();
    let expected = menu_ref.item_visual_rect(mid_idx).unwrap();
    assert!((expected.y - (menu_ref.item_rects[mid_idx].y - menu_ref.scroll_offset)).abs() < 1e-4);

    let lenses = collect_context_menu_lenses(&app, menu_ref);
    assert_eq!(lenses.len(), 2, "卡片透镜 + 可见悬停项透镜");
    assert_eq!(lenses[0].kind, GlassLensKind::Base);
    assert_eq!(lenses[0].rect, menu_ref.panel_rect);
    assert!(lenses[0].clip_rect.is_none(), "卡片透镜不裁剪以保留外阴影");
    assert_eq!(lenses[1].kind, GlassLensKind::Tab);
    assert_eq!(lenses[1].rect, expected, "透镜必须取 visual rect 而非未滚动基准 rect");
    assert_ne!(lenses[1].rect.y, menu_ref.item_rects[mid_idx].y);
    assert_eq!(lenses[1].clip_rect, Some(vp), "悬停透镜必须携带 viewport clip_rect");
    assert_close(lenses[1].focus_y, expected.y + expected.h * 0.5);

    // 部分滚出视口底部的悬停项：仍生成透镜，但 rect 为完整 visual rect 且由 clip_rect 裁齐 D2D 视口
    let vp_bottom = vp.y + vp.h;
    let mut m2 = menu_ref.clone();
    let last_idx = m2.items.len() - 1;
    m2.scroll_offset = (m2.max_scroll - 10.0).clamp(0.0, m2.max_scroll);
    m2.hovered_index = Some(last_idx);
    let r_mid = m2.item_visual_rect(last_idx).unwrap();
    assert!(r_mid.y < vp_bottom && r_mid.y + r_mid.h > vp_bottom);
    let ls2 = collect_context_menu_lenses(&app, &m2);
    assert_eq!(ls2.len(), 2);
    assert_eq!(ls2[1].rect, r_mid);
    assert_eq!(ls2[1].clip_rect, Some(vp));
}

#[test]
fn context_menu_hover_lens_skips_items_scrolled_out_of_viewport() {
    let mut app = scrolled_menu_app();
    let menu = app.context_menu.as_mut().unwrap();
    // 滚到底后第 0 项已完全位于 viewport 上方
    assert!(menu.scroll_by(menu.max_scroll + 1000.0));
    menu.hovered_index = Some(0);
    let menu_ref = app.context_menu.as_ref().unwrap();
    let r0 = menu_ref.item_visual_rect(0).unwrap();
    assert!(r0.y + r0.h <= menu_ref.viewport_rect.y);

    let lenses = collect_context_menu_lenses(&app, menu_ref);
    assert_eq!(lenses.len(), 1, "滚出视口的悬停项绝不生成越界透镜");
    assert_eq!(lenses[0].rect, menu_ref.panel_rect);

    // 部分可见于 viewport 顶部的悬停项仍允许生成并裁剪
    let vp_top = menu_ref.viewport_rect.y;
    let mut m_part = menu_ref.clone();
    m_part.scroll_offset = 12.0;
    m_part.hovered_index = Some(0);
    let r2 = m_part.item_visual_rect(0).unwrap();
    assert!(r2.y < vp_top && r2.y + r2.h > vp_top);
    let lp = collect_context_menu_lenses(&app, &m_part);
    assert_eq!(lp.len(), 2);
    assert_eq!(lp[1].rect, r2);
    assert_eq!(lp[1].clip_rect, Some(m_part.viewport_rect));
}
