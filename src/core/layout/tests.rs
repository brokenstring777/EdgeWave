use super::*;

#[test]
fn left_and_right_layouts_mirror_cleanly() {
    let apps = vec!["a1".to_string(), "a2".to_string()];
    let left = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, false, false);
    let right = LayoutFrame::compute(360.0, 800.0, PanelSide::Right, 0, false, 0.0, &apps, &[], 0.0, None, false, false);

    assert_eq!(left.rail_rect.x, 0.0);
    assert_eq!(right.rail_rect.x, 360.0 - RAIL_WIDTH_DIP);
    assert!(left.rows[0].rect.x > left.rail_rect.x);
    assert!(right.rows[0].rect.x + right.rows[0].rect.w < right.rail_rect.x);
}

#[test]
fn letter_group_anchors_near_active_rail_slot_and_clamps() {
    let apps = vec!["w1".to_string(), "w2".to_string()];
    let frame = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 23, true, 18.0, &apps, &[], 0.0, None, false, false);
    let slot_y = frame.rail_slot_centers[23];
    let list_mid = (frame.rows.first().unwrap().rect.y + frame.rows.last().unwrap().rect.y + ROW_HEIGHT_DIP) * 0.5;
    assert!((list_mid - slot_y).abs() < 60.0);
    assert!(frame.rows.last().unwrap().rect.y + ROW_HEIGHT_DIP <= 800.0 * 0.88 + 1.0);
}

#[test]
fn hit_test_distinguishes_rail_apps_folders_and_popover() {
    let apps = vec!["app1".to_string()];
    let folders = vec!["dir1".to_string()];
    let pop = PopoverInput {
        folder_id: "dir1",
        item_count: 3,
        has_open_dir: true,
        has_manage_group: false,
        scroll_offset: 0.0,
    };
    let left = LayoutFrame::compute(620.0, 800.0, PanelSide::Left, 0, false, 0.0, &apps, &folders, 0.0, Some(pop), false, false);
    let p = left.popover.as_ref().unwrap();
    assert!(p.panel_rect.x > left.rows[1].rect.x + left.rows[1].rect.w);
    let btn = p.open_dir_btn.unwrap();
    assert_eq!(left.hit_test(btn.x + 10.0, btn.y + 10.0), HitTarget::PopoverOpenDirButton);
    let r0 = p.rows[0].rect;
    assert_eq!(left.hit_test(r0.x + 10.0, r0.y + 10.0), HitTarget::PopoverFileRow(0));

    // 右侧模式弹出层应镜像到主列表左侧
    let right = LayoutFrame::compute(620.0, 800.0, PanelSide::Right, 0, false, 0.0, &apps, &folders, 0.0, Some(pop), false, false);
    let pr = right.popover.as_ref().unwrap();
    assert!(pr.panel_rect.x + pr.panel_rect.w < right.rows[1].rect.x);
}

#[test]
fn popover_open_folder_button_fits_english_label_without_title_overlap() {
    let pop = PopoverInput {
        folder_id: "dir1",
        item_count: 1,
        has_open_dir: true,
        has_manage_group: false,
        scroll_offset: 0.0,
    };
    let frame = LayoutFrame::compute(620.0, 800.0, PanelSide::Left, 0, false, 0.0, &[], &["dir1".to_string()], 0.0, Some(pop), false, false);
    let p = frame.popover.as_ref().unwrap();
    let btn = p.open_dir_btn.unwrap();
    assert!(btn.w >= 88.0);
    assert!(p.title_rect.x + p.title_rect.w <= btn.x - 8.0);
}

#[test]
fn popover_scroll_keeps_all_items_and_clips_hit_test_to_viewport() {
    let pop_top = PopoverInput {
        folder_id: "dir1",
        item_count: 30,
        has_open_dir: true,
        has_manage_group: false,
        scroll_offset: 0.0,
    };
    let f_top = LayoutFrame::compute(
        620.0,
        800.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &[],
        &["dir1".to_string()],
        0.0,
        Some(pop_top),
        false,
        false,
    );
    let p_top = f_top.popover.as_ref().unwrap();
    assert_eq!(p_top.rows.len(), 30);
    assert!(p_top.max_scroll > 0.0);
    let last_offscreen = p_top.rows[29].rect;
    assert_ne!(
        f_top.hit_test(last_offscreen.x + 12.0, last_offscreen.y + 12.0),
        HitTarget::PopoverFileRow(29)
    );

    let pop_bot = PopoverInput {
        folder_id: "dir1",
        item_count: 30,
        has_open_dir: true,
        has_manage_group: false,
        scroll_offset: p_top.max_scroll + 200.0,
    };
    let f_bot = LayoutFrame::compute(
        620.0,
        800.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &[],
        &["dir1".to_string()],
        0.0,
        Some(pop_bot),
        false,
        false,
    );
    let p_bot = f_bot.popover.as_ref().unwrap();
    assert!((p_bot.scroll_offset - p_top.max_scroll).abs() < 0.01);
    let r_last = p_bot.rows[29].rect;
    assert_eq!(
        f_bot.hit_test(r_last.x + 12.0, r_last.y + 12.0),
        HitTarget::PopoverFileRow(29)
    );
    // 第 0 行已滚出顶部视口，标题区命中不能误命中第 0 行
    let r0 = p_bot.rows[0].rect;
    assert_ne!(
        f_bot.hit_test(r0.x + 12.0, r0.y + 12.0),
        HitTarget::PopoverFileRow(0)
    );
}

#[test]
fn search_top_bar_pins_results_below_capsule() {
    let apps = vec!["wx".to_string(), "qq".to_string()];
    let frame = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, true, true);
    let bar = frame.top_bar_rect.expect("search bar rect");
    let action = frame.top_bar_action_rect.expect("top bar action rect");
    assert!(frame.rows[0].rect.y >= bar.y + bar.h + TOP_BAR_GAP_DIP - 0.5);
    assert!((action.w - TOP_BAR_ACTION_WIDTH_DIP).abs() < 1e-4);
    assert_eq!(frame.hit_test(bar.x + 10.0, bar.y + 10.0), HitTarget::TopBarField);
    assert_eq!(
        frame.hit_test(bar.x + bar.w * 0.5, bar.y + bar.h * 0.5),
        HitTarget::TopBarField
    );
    assert_eq!(
        frame.hit_test(action.x + 10.0, action.y + 10.0),
        HitTarget::TopBarAction
    );
    assert_ne!(frame.hit_test(bar.x + 10.0, bar.y + 10.0), HitTarget::SearchButton);
    assert_ne!(frame.hit_test(action.x + 10.0, action.y + 10.0), HitTarget::SearchButton);
}

#[test]
fn apply_empty_state_positions_and_hit_tests() {
    let mut no_rows = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 0, false, 0.0, &[], &[], 0.0, None, false, false);
    no_rows.apply_empty_state(true);
    let block = no_rows.empty_state_rect.expect("empty state rect");
    let btn = no_rows.empty_switch_apps_btn.expect("switch apps button");
    assert!(block.x >= no_rows.list_clip_rect.x);
    assert!(block.x + block.w <= no_rows.list_clip_rect.x + no_rows.list_clip_rect.w);
    assert!(block.y >= no_rows.list_clip_rect.y);
    assert!(block.y + block.h <= no_rows.list_clip_rect.y + no_rows.list_clip_rect.h);
    assert!(btn.y >= block.y + 66.0);
    assert!(btn.y + btn.h <= block.y + block.h + 0.5);
    assert_eq!(no_rows.hit_test(btn.x + 12.0, btn.y + 12.0), HitTarget::EmptySwitchAppsMode);
    assert_eq!(no_rows.hit_test(block.x + 12.0, block.y + 12.0), HitTarget::None);

    let folders = vec!["f1".to_string()];
    let mut with_folder = LayoutFrame::compute(360.0, 800.0, PanelSide::Right, 0, false, 0.0, &[], &folders, 0.0, None, false, false);
    with_folder.apply_empty_state(false);
    let block2 = with_folder.empty_state_rect.expect("empty state rect with folder");
    assert!(with_folder.empty_switch_apps_btn.is_none());
    assert!(block2.y + block2.h <= with_folder.rows[0].rect.y);
    assert_eq!(with_folder.hit_test(block2.x + 12.0, block2.y + 12.0), HitTarget::None);
}

#[test]
fn ambient_layout_places_clock_and_clickable_favorite_rows() {
    let apps = vec!["a1".to_string(), "a2".to_string()];
    let frame = LayoutFrame::compute_ambient(360.0, 800.0, PanelSide::Left, &apps);
    let amb = frame.ambient.as_ref().expect("ambient layout");
    assert_eq!(amb.rows.len(), 2);
    assert!(amb.rows[0].rect.y > amb.date_rect.y + amb.date_rect.h);
    let r0 = amb.rows[0].rect;
    assert_eq!(frame.hit_test(r0.x + 10.0, r0.y + 10.0), HitTarget::AppRow("a1".to_string()));
}

#[test]
fn rail_tab_and_clamped_wave_never_overlap_app_list_or_icons() {
    let apps = vec!["a1".to_string(), "a2".to_string()];
    let left = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 5, true, 18.0, &apps, &[], 0.0, None, false, false);
    let tab_left = rail_tab_rect(left.rail_rect, left.rail_slot_centers[5], left.rail_slot_height, 18.0);
    assert!(tab_left.x + tab_left.w < left.rows[0].rect.x);
    assert!(tab_left.x + tab_left.w < left.rows[0].icon_rect.x);
    assert!((tab_left.x + tab_left.w * 0.5 - (left.rail_rect.x + left.rail_rect.w * 0.5 + RAIL_MAX_WAVE_OFFSET_DIP)).abs() < 0.01);

    let right = LayoutFrame::compute(360.0, 800.0, PanelSide::Right, 5, true, -18.0, &apps, &[], 0.0, None, false, false);
    let tab_right = rail_tab_rect(right.rail_rect, right.rail_slot_centers[5], right.rail_slot_height, -18.0);
    assert!(tab_right.x > right.rows[0].rect.x + right.rows[0].rect.w);
    assert!(tab_right.x > right.rows[0].icon_rect.x + right.rows[0].icon_rect.w);
    assert!((tab_right.x + tab_right.w * 0.5 - (right.rail_rect.x + right.rail_rect.w * 0.5 - RAIL_MAX_WAVE_OFFSET_DIP)).abs() < 0.01);
}

#[test]
fn search_icon_button_appears_only_in_normal_mode() {
    let apps = vec!["a1".to_string()];
    let normal = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, false, false);
    let icon = normal.search_icon_rect.expect("normal mode search icon");
    assert_eq!(normal.hit_test(icon.x + 8.0, icon.y + 8.0), HitTarget::SearchButton);

    let search_mode = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, true, true);
    assert!(search_mode.search_icon_rect.is_none());
}

#[test]
fn onboarding_card_stays_inside_canvas_and_avoids_rail() {
    let left = OnboardingLayout::compute(360.0, 800.0, PanelSide::Left);
    assert!(left.card_rect.x >= RAIL_WIDTH_DIP);
    assert!(left.card_rect.x + left.card_rect.w <= 360.0);

    let right = OnboardingLayout::compute(360.0, 800.0, PanelSide::Right);
    assert!(right.card_rect.x >= 0.0);
    assert!(right.card_rect.x + right.card_rect.w <= 360.0 - RAIL_WIDTH_DIP);
    assert!(left.card_rect.w >= 276.0);
    assert!(left.tip_rects[0].w >= 240.0);
    assert!(left.title_rect.w >= 240.0);
    assert!(left.button_rect.w >= 112.0);
}

#[test]
fn clamp_vertical_safe_insets_avoids_top_and_thick_bottom_taskbar() {
    let apps = vec!["a1".to_string(), "a2".to_string()];

    // 常规底部任务栏：top_inset=0, bot_inset=48 @ 800 DIP 零变化
    let base = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, false, false);
    let mut with_bottom = base.clone();
    with_bottom.clamp_vertical_safe_insets(0.0, 48.0);
    assert_eq!(with_bottom.search_icon_rect, base.search_icon_rect);
    assert_eq!(with_bottom.list_clip_rect, base.list_clip_rect);
    assert_eq!(with_bottom.rows[0].rect, base.rows[0].rect);

    // 顶部任务栏 48 DIP @ 较矮屏：放大镜严格下移至 >= 48.0
    let mut normal_top = LayoutFrame::compute(360.0, 500.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, false, false);
    normal_top.clamp_vertical_safe_insets(48.0, 0.0);
    let icon = normal_top.search_icon_rect.expect("search icon");
    assert!(icon.y >= 48.0);
    assert!(normal_top.list_clip_rect.y + 4.0 >= icon.y + icon.h + 8.0 - 0.1);

    // 顶部任务栏 48 DIP @ 常规 800 DIP：search_icon_rect 与 top_bar_rect 均 >= 48.0
    let mut normal_800 = base;
    normal_800.clamp_vertical_safe_insets(48.0, 0.0);
    assert!(normal_800.search_icon_rect.unwrap().y >= 48.0);

    // 搜索顶栏 + 顶部任务栏超过原 top_safe：顶栏、操作按钮、列表裁剪区与首行同步下移
    let mut search_top = LayoutFrame::compute(360.0, 600.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, true, true);
    let orig_bar_y = search_top.top_bar_rect.unwrap().y;
    search_top.clamp_vertical_safe_insets(96.0, 0.0);
    let bar = search_top.top_bar_rect.unwrap();
    let action = search_top.top_bar_action_rect.unwrap();
    assert!(bar.y > orig_bar_y && bar.y >= 96.0 + 8.0);
    assert!((action.y - bar.y).abs() < 0.01);
    assert!(search_top.list_clip_rect.y + 4.0 >= bar.y + bar.h + TOP_BAR_GAP_DIP - 0.1);
    assert!(search_top.rows[0].rect.y >= bar.y + bar.h + TOP_BAR_GAP_DIP - 0.1);

    // 较矮屏幕 + 厚底部任务栏：list_clip_rect 底部收敛避让任务栏
    let mut thick_bot = LayoutFrame::compute(360.0, 500.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, false, false);
    thick_bot.clamp_vertical_safe_insets(0.0, 96.0);
    assert!(thick_bot.list_clip_rect.y + thick_bot.list_clip_rect.h - 4.0 <= 500.0 - 96.0 - 8.0 + 0.1);
}

#[test]
fn clamp_vertical_safe_insets_preserves_scroll_offset_and_updates_max_scroll() {
    let long_apps: Vec<String> = (0..25).map(|i| format!("app-{i}")).collect();

    // 顶部 48 DIP @ 600 DIP 高度，已向下滚动 84.0 DIP
    let base = LayoutFrame::compute(360.0, 600.0, PanelSide::Left, 0, false, 0.0, &long_apps, &[], 84.0, None, false, false);
    let base_top_offset = (base.list_clip_rect.y + 4.0) - base.header_rect.unwrap().y;
    assert!((base_top_offset - 84.0).abs() < 0.01);

    let mut top_48 = base.clone();
    top_48.clamp_vertical_safe_insets(48.0, 0.0);
    let top_48_offset = (top_48.list_clip_rect.y + 4.0) - top_48.header_rect.unwrap().y;
    assert!((top_48_offset - 84.0).abs() < 0.01);
    assert!(top_48.max_scroll >= base.max_scroll);

    // 顶部 96 DIP：裁剪区与行同步下移，完整保留 84.0 DIP 滚动偏移且 max_scroll 随可视高度缩小而增大
    let mut top_96 = base.clone();
    top_96.clamp_vertical_safe_insets(96.0, 0.0);
    let top_96_offset = (top_96.list_clip_rect.y + 4.0) - top_96.header_rect.unwrap().y;
    assert!((top_96_offset - 84.0).abs() < 0.01);
    assert!(top_96.list_clip_rect.h < base.list_clip_rect.h);
    assert!(top_96.max_scroll > base.max_scroll);

    let expected_content_h = (top_96.rows.last().unwrap().rect.y + top_96.rows.last().unwrap().rect.h)
        - top_96.header_rect.unwrap().y;
    let expected_safe_h = (top_96.list_clip_rect.h - 8.0).max(ROW_HEIGHT_DIP * 2.0);
    assert!((top_96.max_scroll - (expected_content_h - expected_safe_h).max(0.0)).abs() < 0.01);
}

#[test]
fn clamp_vertical_safe_insets_clamps_popover_and_scroll_for_mixed_dpi_taskbars() {
    let cases = [
        (96.0_f32, 1080.0_f32, 48.0_f32, 0.0_f32),
        (120.0, 1080.0, 0.0, 60.0),
        (144.0, 1080.0, 60.0, 0.0),
        (168.0, 1080.0, 60.0, 0.0),
        (168.0, 1080.0, 0.0, 60.0),
        (192.0, 1600.0, 96.0, 0.0),
        (192.0, 1600.0, 0.0, 96.0),
    ];
    let folders = vec!["dir1".to_string()];
    for (dpi, phys_h, top_in, bot_in) in cases {
        let scale = dpi / 96.0;
        let h_dip = phys_h / scale;
        let top_limit = if top_in > 0.0 { top_in + 8.0 } else { 0.0 };
        let bot_limit = if bot_in > 0.0 { h_dip - bot_in - 8.0 } else { h_dip };
        for side in [PanelSide::Left, PanelSide::Right] {
            let pop_top = PopoverInput {
                folder_id: "dir1",
                item_count: 30,
                has_open_dir: true,
                has_manage_group: false,
                scroll_offset: 0.0,
            };
            let mut f_top = LayoutFrame::compute(
                POPOVER_PANEL_WIDTH_DIP,
                h_dip,
                side,
                0,
                false,
                0.0,
                &[],
                &folders,
                0.0,
                Some(pop_top),
                false,
                false,
            );
            f_top.clamp_vertical_safe_insets(top_in, bot_in);
            let p_top = f_top.popover.as_ref().unwrap();
            assert!(p_top.panel_rect.y >= top_limit - 0.01, "dpi={dpi} side={side:?}");
            assert!(
                p_top.panel_rect.y + p_top.panel_rect.h <= bot_limit + 0.01,
                "dpi={dpi} side={side:?}"
            );
            assert!((p_top.title_rect.y - (p_top.panel_rect.y + 6.0)).abs() < 0.01);
            assert!((p_top.open_dir_btn.unwrap().y - (p_top.panel_rect.y + 8.0)).abs() < 0.01);
            assert!((p_top.divider_y - (p_top.panel_rect.y + POPOVER_HEADER_H_DIP)).abs() < 0.01);
            let r0 = p_top.rows[0].rect;
            assert!(r0.y >= p_top.list_clip_rect.y - 0.01);
            assert_eq!(f_top.hit_test(r0.x + 12.0, r0.y + 12.0), HitTarget::PopoverFileRow(0));

            let pop_bot = PopoverInput {
                folder_id: "dir1",
                item_count: 30,
                has_open_dir: true,
                has_manage_group: false,
                scroll_offset: 9999.0,
            };
            let mut f_bot = LayoutFrame::compute(
                POPOVER_PANEL_WIDTH_DIP,
                h_dip,
                side,
                0,
                false,
                0.0,
                &[],
                &folders,
                0.0,
                Some(pop_bot),
                false,
                false,
            );
            f_bot.clamp_vertical_safe_insets(top_in, bot_in);
            let p_bot = f_bot.popover.as_ref().unwrap();
            assert!((p_bot.scroll_offset - p_bot.max_scroll).abs() < 0.01);
            let r_last = p_bot.rows[29].rect;
            assert!(r_last.y >= p_bot.list_clip_rect.y - 0.01);
            assert!(r_last.y + r_last.h <= p_bot.list_clip_rect.y + p_bot.list_clip_rect.h + 0.01);
            assert!(r_last.y + r_last.h <= bot_limit + 0.01);
            assert_eq!(
                f_bot.hit_test(r_last.x + 12.0, r_last.y + 12.0),
                HitTarget::PopoverFileRow(29)
            );
        }
    }
}

#[test]
fn clamp_vertical_safe_insets_shrinks_popover_and_clamps_scroll_when_both_edges_tight() {
    let h_dip = 1080.0_f32 / 1.75; // 168 DPI
    let folders = vec!["dir1".to_string()];
    let pop = PopoverInput {
        folder_id: "dir1",
        item_count: 30,
        has_open_dir: true,
        has_manage_group: false,
        scroll_offset: 9999.0,
    };
    let base = LayoutFrame::compute(
        POPOVER_PANEL_WIDTH_DIP,
        h_dip,
        PanelSide::Left,
        0,
        false,
        0.0,
        &[],
        &folders,
        0.0,
        Some(pop),
        false,
        false,
    );
    let base_max_scroll = base.popover.as_ref().unwrap().max_scroll;
    let base_h = base.popover.as_ref().unwrap().panel_rect.h;

    let mut clamped = base;
    clamped.clamp_vertical_safe_insets(60.0, 60.0);
    let p = clamped.popover.as_ref().unwrap();
    assert!(p.panel_rect.h < base_h);
    assert!(p.max_scroll > base_max_scroll);
    assert!((p.scroll_offset - p.max_scroll).abs() < 0.01);
    assert!(p.panel_rect.y >= 68.0 - 0.01);
    assert!(p.panel_rect.y + p.panel_rect.h <= h_dip - 68.0 + 0.01);
    let r_last = p.rows[29].rect;
    assert_eq!(
        clamped.hit_test(r_last.x + 12.0, r_last.y + 12.0),
        HitTarget::PopoverFileRow(29)
    );
}

#[test]
fn effective_rail_list_gap_and_app_group_manage_button_work_cleanly() {
    assert!((effective_rail_list_gap_dip(PanelSide::Left, false) - 14.0).abs() < 1e-4);
    assert!((effective_rail_list_gap_dip(PanelSide::Right, false) - 14.0).abs() < 1e-4);
    assert!((effective_rail_list_gap_dip(PanelSide::Right, true) - 16.0).abs() < 1e-4);
    assert!((effective_rail_list_gap_dip(PanelSide::Left, true) - 34.0).abs() < 1e-4);

    let pop = PopoverInput {
        folder_id: "grp1",
        item_count: 1,
        has_open_dir: false,
        has_manage_group: true,
        scroll_offset: 0.0,
    };
    for side in [PanelSide::Left, PanelSide::Right] {
        let gap = effective_rail_list_gap_dip(side, true);
        let frame = LayoutFrame::compute_with_gap(
            POPOVER_PANEL_WIDTH_DIP,
            800.0,
            side,
            0,
            false,
            0.0,
            &[],
            &["grp1".to_string()],
            0.0,
            Some(pop),
            false,
            false,
            gap,
        );
        let p = frame.popover.as_ref().expect("popover");
        assert!(p.open_dir_btn.is_none());
        let btn = p.manage_group_btn.expect("manage group button");
        assert_eq!(
            frame.hit_test(btn.x + 10.0, btn.y + 10.0),
            HitTarget::PopoverManageGroupButton
        );
        assert!(p.panel_rect.x >= 12.0 - 0.01);
        assert!(p.panel_rect.x + p.panel_rect.w <= POPOVER_PANEL_WIDTH_DIP - 12.0 + 0.01);
    }
}

#[test]
fn ambient_clock_only_layout_hides_favorite_rows_and_centers_clock_date_in_safe_area() {
    let width = 360.0;
    let height = 800.0;
    // 纯时钟档下 AppState 传入空 app_ids：无常用行，无分割间距，时钟+日期整体居中。
    let frame = LayoutFrame::compute_ambient(width, height, PanelSide::Left, &[]);
    let amb = frame.ambient.as_ref().expect("ambient layout");
    assert!(amb.rows.is_empty());
    let block_h = amb.clock_rect.h + amb.date_rect.h;
    assert_eq!(block_h, 82.0);
    let top_safe = height * 0.14;
    let bot_safe = height * 0.86;
    let expected_y = (height * 0.46 - block_h * 0.5).clamp(top_safe, bot_safe - block_h);
    assert!((amb.clock_rect.y - expected_y).abs() < 0.01);
    assert!((amb.date_rect.y - (expected_y + amb.clock_rect.h)).abs() < 0.01);
    assert!((amb.clock_rect.y + block_h * 0.5 - height * 0.46).abs() < 0.01);
    assert!(amb.clock_rect.y >= top_safe);
    assert!(amb.date_rect.y + amb.date_rect.h <= bot_safe);
    assert!(amb.clock_rect.x >= 32.0);
    assert!(amb.date_rect.x + amb.date_rect.w <= width - 32.0);
    assert!(frame.hit_test(amb.clock_rect.x + 10.0, amb.clock_rect.y + 10.0) == HitTarget::None);
}