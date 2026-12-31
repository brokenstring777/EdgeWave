use super::*;
use crate::core::config::AppConfig;
use crate::core::context_menu::ContextMenuTarget;
use crate::core::i18n::UiLang;
use crate::core::layout::{LayoutFrame, PopoverInput};

fn point_in_any(rects: &[(i32, i32, i32, i32)], x: i32, y: i32) -> bool {
    rects.iter().any(|&(l, t, r, b)| x >= l && x < r && y >= t && y < b)
}

#[test]
fn music_strip_region_is_added_only_when_visible() {
    let mut app = AppState::new(AppConfig::default(), 360.0, 800.0, UiLang::ZhCn);
    app.on_show();
    let raw = crate::core::music::MusicSessionRaw {
        app_id: "cloudmusic".to_string(),
        aumid: "cloudmusic".to_string(),
        title: "Track".to_string(),
        artist: "Artist".to_string(),
        album: "Album".to_string(),
        status: crate::core::music::PlaybackStatus::Playing,
        position_ms: 0,
        duration_ms: 60_000,
        is_current: true,
        can_play_pause: true,
        can_next: true,
        can_previous: true,
        has_cover: false,
    };
    app.apply_music_snapshot(Some(crate::core::music::MusicSnapshot::from_raw(&raw, 0)));
    let music = app.layout.music_strip_rect.expect("music strip");
    let x = (music.x + music.w * 0.5) as i32;
    let y = (music.y + music.h * 0.5) as i32;
    let interactive = compute_interactive_rects_px(&app, 96.0, 360, 800, (0, 0, 360, 800));
    let region = compute_window_region_rects_px(&app, &interactive, 96.0, 360, 800, (0, 0, 360, 800));
    assert!(point_in_any(&interactive, x, y));
    assert!(point_in_any(&region, x, y));

    app.apply_music_snapshot(None);
    assert!(app.layout.music_strip_rect.is_none());
    let interactive = compute_interactive_rects_px(&app, 96.0, 360, 800, (0, 0, 360, 800));
    let region = compute_window_region_rects_px(&app, &interactive, 96.0, 360, 800, (0, 0, 360, 800));
    assert!(!point_in_any(&interactive, x, y));
    assert!(!point_in_any(&region, x, y));
}

#[test]
fn scrim_gradient_matches_stops_and_mirrors_on_right() {
    let max_op = 0.56;
    assert!((scrim_alpha_at(0.0, PanelSide::Left, max_op) - 0.56).abs() < 1e-4);
    assert!((scrim_alpha_at(0.55, PanelSide::Left, max_op) - 0.46).abs() < 1e-4);
    assert!((scrim_alpha_at(0.82, PanelSide::Left, max_op) - 0.20).abs() < 1e-4);
    assert!(scrim_alpha_at(1.0, PanelSide::Left, max_op).abs() < 1e-4);

    let stops = crate::render::palette::Palette::dark().scrim_stops(max_op, 1.0);
    for stop in &stops {
        let curve = scrim_alpha_at(stop.position, PanelSide::Left, max_op);
        assert!((stop.color.a - curve).abs() < 1e-4, "pos={} stop={} curve={curve}", stop.position, stop.color.a);
    }
    assert!(scrim_alpha_at(0.82, PanelSide::Left, max_op) >= 0.20 - 1e-4);
    assert!(scrim_alpha_at(1.0 - 0.82, PanelSide::Right, max_op) >= 0.20 - 1e-4);

    for t in [0.0, 0.25, 0.55, 0.82, 1.0] {
        let l = scrim_alpha_at(t, PanelSide::Left, 0.62);
        let r = scrim_alpha_at(1.0 - t, PanelSide::Right, 0.62);
        assert!((l - r).abs() < 1e-5);
    }

    let mut row = [0u8; 4 * 5];
    fill_scrim_row_bgra(&mut row, 5, PanelSide::Right, (20, 40, 80), 0.56);
    assert_eq!(row[3], 0);
    assert!(row[19] > 0);
    assert!(row[16] <= row[19] && row[17] <= row[19] && row[18] <= row[19]);
}

#[test]
fn interactive_rects_pass_through_blank_titlebar_and_taskbar() {
    let mut app = AppState::new(AppConfig::default(), 360.0, 1080.0, UiLang::ZhCn);
    app.side = PanelSide::Right;
    app.layout = LayoutFrame::compute(
        360.0,
        1080.0,
        PanelSide::Right,
        0,
        false,
        0.0,
        &[],
        &[],
        0.0,
        None,
        false,
        false,
    );
    let rects = compute_interactive_rects_px(&app, 96.0, 360, 1080, (0, 0, 360, 1032));
    // 右上角标题栏 — □ × (0..48 DIP) 必须穿透
    assert!(!point_in_any(&rects, 340, 16));
    assert!(!point_in_any(&rects, 280, 24));
    // 空列表空白区必须穿透
    assert!(!point_in_any(&rects, 160, 540));
    // 底部任务栏/托盘 (1032px 以下) 必须穿透
    assert!(!point_in_any(&rects, 340, 1050));
    // 字母轨仍可命中
    let rail = app.layout.rail_rect;
    assert!(point_in_any(&rects, (rail.x + 20.0) as i32, (rail.y + 40.0) as i32));
}

#[test]
fn interactive_rects_include_rows_popover_and_clipped_context_menu() {
    let mut app = AppState::new(AppConfig::default(), 620.0, 1080.0, UiLang::ZhCn);
    let apps = vec!["a1".to_string()];
    let folders = vec!["f1".to_string()];
    let pop = PopoverInput {
        folder_id: "f1",
        item_count: 2,
        has_back_btn: false,
        has_open_dir: true,
        has_sort_toggle: false,
        has_footer: false,
        has_manage_group: false,
        has_launch_group: false,
        has_filter_btn: false,
        has_filter_bar: false,
        row_indices: None,
        scroll_offset: 0.0,
    };
    app.layout = LayoutFrame::compute(
        620.0,
        1080.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &apps,
        &folders,
        0.0,
        Some(pop),
        false,
        false,
    );
    app.context_menu = Some(crate::core::context_menu::ContextMenuState::open(
        ContextMenuTarget::Blank {
            is_desktop_only: true,
            panel_pinned: false,
        },
        500.0,
        1000.0,
        620.0,
        1080.0,
        UiLang::ZhCn,
    ));
    let rects = compute_interactive_rects_px(&app, 96.0, 620, 1080, (0, 0, 620, 1032));
    let row = &app.layout.rows[0].rect;
    assert!(point_in_any(&rects, (row.x - 6.0) as i32, (row.y + 10.0) as i32));
    let pr = app.layout.popover.as_ref().unwrap().panel_rect;
    assert!(point_in_any(&rects, (pr.x - 8.0) as i32, (pr.y + 10.0) as i32));
    let mr = app.context_menu.as_ref().unwrap().panel_rect;
    assert!(point_in_any(&rects, (mr.x + 20.0) as i32, (mr.y + 20.0) as i32));
    assert!(rects.iter().all(|&(_, _, _, b)| b <= 1032));
}

#[test]
fn interactive_rects_include_empty_state_and_switch_apps_button() {
    let mut app = AppState::new(AppConfig::default(), 360.0, 1080.0, UiLang::ZhCn);
    app.layout = LayoutFrame::compute(
        360.0,
        1080.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &[],
        &[],
        0.0,
        None,
        false,
        false,
    );
    app.layout.apply_empty_state(true);
    let rects = compute_interactive_rects_px(&app, 96.0, 360, 1080, (0, 0, 360, 1032));
    let empty = app.layout.empty_state_rect.expect("empty state rect");
    let btn = app.layout.empty_switch_apps_btn.expect("switch apps button");
    assert!(point_in_any(&rects, (empty.x + 12.0) as i32, (empty.y + 12.0) as i32));
    assert!(point_in_any(&rects, (btn.x + 20.0) as i32, (btn.y + 15.0) as i32));
}

#[test]
fn release_dib_resets_state_and_allows_clean_recreation() {
    let mut scrim = ScrimOverlay::new().expect("ScrimOverlay 创建应成功");
    assert!(scrim.ensure_dib(32, 64).expect("首次创建 DIB 应成功"));
    scrim.uploaded = true;
    assert_eq!(scrim.dib_size, (32, 64));

    scrim.hide_and_release();
    assert!(!scrim.visible);
    assert!(scrim.dib.is_invalid());
    assert_eq!(scrim.dib_size, (0, 0));
    assert!(!scrim.uploaded);

    assert!(scrim.ensure_dib(32, 64).expect("释放后重建 DIB 应成功"));
    assert_eq!(scrim.dib_size, (32, 64));
    assert!(!scrim.uploaded);
    scrim.fill_gradient(32, 64, PanelSide::Left, (12, 24, 48), 0.56);
}

#[test]
fn scrim_overlay_drop_destroys_hwnd_and_supports_repeated_recreation() {
    let mut first = ScrimOverlay::new().expect("首次创建 ScrimOverlay 应成功");
    let first_hwnd = first.hwnd();
    assert!(!first_hwnd.0.is_null());
    // SAFETY: IsWindow 只读检查自建窗口句柄是否仍存活。
    assert!(unsafe { IsWindow(first_hwnd).as_bool() });
    assert!(first.ensure_dib(16, 32).expect("首次创建 DIB 应成功"));
    first.hide_and_release();
    drop(first);

    // SAFETY: Drop 后必须已销毁羽化幕窗口，杜绝深休眠反复重建泄漏 HWND。
    assert!(!unsafe { IsWindow(first_hwnd).as_bool() });

    let mut second = ScrimOverlay::new().expect("深休眠卸载后重建 ScrimOverlay 应成功");
    let second_hwnd = second.hwnd();
    assert!(unsafe { IsWindow(second_hwnd).as_bool() });
    assert!(second.ensure_dib(16, 32).expect("重建后创建 DIB 应成功"));
    second.hide_and_release();
    drop(second);
    assert!(!unsafe { IsWindow(second_hwnd).as_bool() });
}

#[test]
fn toast_stays_out_of_interactive_rects_but_in_window_region_until_dismissed() {
    let mut app = AppState::new(AppConfig::default(), 360.0, 1080.0, UiLang::ZhCn);
    app.glass_style.reduce_motion = true;
    app.on_show();
    assert!(app.show_toast("已复制路径", 72.0));

    let tr = app.toast_rect().expect("toast rect");
    let cx = (tr.x + tr.w * 0.5) as i32;
    let cy = (tr.y + tr.h * 0.5) as i32;

    let interactive = compute_interactive_rects_px(&app, 96.0, 360, 1080, (0, 0, 360, 1032));
    let region =
        compute_window_region_rects_px(&app, &interactive, 96.0, 360, 1080, (0, 0, 360, 1032));

    // Toast 不得污染 edge_watcher 的交互命中区，同时在显示期间纳入窗口可见区域不被裁切
    assert!(!point_in_any(&interactive, cx, cy));
    assert!(point_in_any(&region, cx, cy));

    // 淡出销毁后窗口区域立即回收
    assert!(!app.begin_toast_fade_out());
    let region_after =
        compute_window_region_rects_px(&app, &interactive, 96.0, 360, 1080, (0, 0, 360, 1032));
    assert!(!point_in_any(&region_after, cx, cy));
    assert_eq!(region_after, interactive);
}

#[test]
fn mixed_dpi_taskbars_align_popover_and_toast_inside_work_clip() {
    use crate::core::model::{FolderItem, FolderKind, FolderSort, FolderSpec};

    let cases = [
        (96.0_f32, 1080_i32, 0_i32, 48_i32),
        (120.0, 1080, 60, 0),
        (144.0, 1080, 72, 0),
        (168.0, 1080, 105, 105),
        (192.0, 1600, 120, 0),
    ];
    for (dpi, win_h_px, top_px, bot_px) in cases {
        let scale = dpi / 96.0;
        let win_w_px = (620.0 * scale).round() as i32;
        let h_dip = win_h_px as f32 / scale;
        let top_dip = top_px as f32 / scale;
        let bot_dip = bot_px as f32 / scale;
        let work_clip = (0, top_px, win_w_px, win_h_px - bot_px);

        for side in [PanelSide::Left, PanelSide::Right] {
            let mut app = AppState::new(AppConfig::default(), 620.0, h_dip, UiLang::EnUs);
            app.side = side;
            app.glass_style.reduce_motion = true;
            app.set_work_insets_dip(top_dip, bot_dip);
            app.on_show();
            app.snapshot.folders = vec![FolderSpec {
                id: "f1".to_string(),
                name: "Downloads".to_string(),
                kind: FolderKind::Directory,
                path: Some(r"C:\Test".to_string()),
                app_names: Vec::new(),
                max_items: 30,
                sort_by: FolderSort::Modified,
            }];
            app.open_folder_id = Some("f1".to_string());
            app.popover_items = (0..30)
                .map(|i| FolderItem {
                    name: format!("File {i}"),
                    path: format!(r"C:\Test\file_{i}.txt"),
                    is_dir: false,
                    file_size: 0,
                    modified_ts: 0,
                    icon_path: None,
                })
                .collect();
            app.popover_scroll_offset = 9999.0;
            app.rebuild_layout();
            assert!(app.show_toast("Path copied", 90.0));

            let pop = app.layout.popover.as_ref().expect("popover layout");
            assert!((app.popover_scroll_offset - pop.max_scroll).abs() < 0.01);
            let pop_top_px = (pop.panel_rect.y * scale).floor() as i32;
            let pop_bot_px = ((pop.panel_rect.y + pop.panel_rect.h) * scale).ceil() as i32;
            assert!(
                pop_top_px >= work_clip.1,
                "dpi={dpi} side={side:?} pop_top_px={pop_top_px} < {}",
                work_clip.1
            );
            assert!(
                pop_bot_px <= work_clip.3,
                "dpi={dpi} side={side:?} pop_bot_px={pop_bot_px} > {}",
                work_clip.3
            );

            let tr = app.toast_rect().expect("toast rect");
            let tr_top_px = (tr.y * scale).floor() as i32;
            let tr_bot_px = ((tr.y + tr.h) * scale).ceil() as i32;
            assert!(tr_top_px >= work_clip.1);
            assert!(tr_bot_px <= work_clip.3);

            let interactive =
                compute_interactive_rects_px(&app, dpi, win_w_px, win_h_px, work_clip);
            let region = compute_window_region_rects_px(
                &app,
                &interactive,
                dpi,
                win_w_px,
                win_h_px,
                work_clip,
            );
            let cx = ((tr.x + tr.w * 0.5) * scale) as i32;
            let cy = ((tr.y + tr.h * 0.5) * scale) as i32;
            assert!(!point_in_any(&interactive, cx, cy));
            assert!(point_in_any(&region, cx, cy));
            assert!(region
                .iter()
                .all(|&(l, t, r, b)| l >= work_clip.0 && t >= work_clip.1 && r <= work_clip.2 && b <= work_clip.3));
        }
    }
}

#[test]
fn interactive_rects_include_pin_button_in_normal_mode_both_sides() {
    for side in [PanelSide::Left, PanelSide::Right] {
        let mut app = AppState::new(AppConfig::default(), 360.0, 1080.0, UiLang::ZhCn);
        app.side = side;
        app.layout = LayoutFrame::compute(
            360.0,
            1080.0,
            side,
            0,
            false,
            0.0,
            &[],
            &[],
            0.0,
            None,
            false,
            false,
        );
        let rects = compute_interactive_rects_px(&app, 96.0, 360, 1080, (0, 0, 360, 1032));
        let pin = app.layout.pin_icon_rect.expect("pin button rect");
        let search = app.layout.search_icon_rect.expect("search button rect");
        assert!(point_in_any(
            &rects,
            (pin.x + pin.w * 0.5) as i32,
            (pin.y + pin.h * 0.5) as i32
        ));
        assert!(point_in_any(
            &rects,
            (search.x + search.w * 0.5) as i32,
            (search.y + search.h * 0.5) as i32
        ));
    }
}

#[test]
fn interactive_rects_include_shortcut_help_card_when_open() {
    for side in [PanelSide::Left, PanelSide::Right] {
        let mut app = AppState::new(AppConfig::default(), 360.0, 1080.0, UiLang::ZhCn);
        app.side = side;
        app.on_show();
        assert!(app.open_shortcut_help());
        let card = app.shortcut_help_layout.as_ref().expect("shortcut help card").card_rect;
        let rects = compute_interactive_rects_px(&app, 96.0, 360, 1080, (0, 0, 360, 1032));
        let cx = (card.x + card.w * 0.5) as i32;
        let cy = (card.y + card.h * 0.5) as i32;
        assert!(
            point_in_any(&rects, cx, cy),
            "side={side:?} shortcut help center ({cx},{cy}) must be in interactive rects"
        );
        assert!(point_in_any(&rects, (card.x + 8.0) as i32, (card.y + 8.0) as i32));
        assert!(point_in_any(
            &rects,
            (card.x + card.w - 8.0) as i32,
            (card.y + card.h - 8.0) as i32
        ));

        assert!(app.dismiss_shortcut_help());
        let rects_after = compute_interactive_rects_px(&app, 96.0, 360, 1080, (0, 0, 360, 1032));
        assert!(!point_in_any(&rects_after, cx, cy));
    }
}

#[test]
fn affinity_restore_invalidation_resets_uploaded_flag() {
    let mut uploaded = true;
    mark_scrim_unuploaded(&mut uploaded);
    assert!(!uploaded, "亲和性恢复后 uploaded 必须复位为 false 以强制整帧重传");
    // 幂等：重复复位保持 false，不得误置回 true
    mark_scrim_unuploaded(&mut uploaded);
    assert!(!uploaded);
}
