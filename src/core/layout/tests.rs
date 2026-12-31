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
        has_back_btn: false,
        has_open_dir: true,
        has_sort_toggle: false,
        has_footer: false,
        has_manage_group: false,
        has_launch_group: false,
        has_filter_btn: false,
        has_filter_bar: false,
        row_indices: None,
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
                has_back_btn: false,
                has_open_dir: true,
                has_sort_toggle: false,
                has_footer: false,
                has_manage_group: false,
                has_launch_group: false,
                has_filter_btn: false,
                has_filter_bar: false,
                row_indices: None,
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
        has_back_btn: false,
        has_open_dir: true,
        has_sort_toggle: false,
        has_footer: false,
        has_manage_group: false,
        has_launch_group: false,
        has_filter_btn: false,
        has_filter_bar: false,
        row_indices: None,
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
    assert!((effective_rail_list_gap_dip(PanelSide::Right, true) - 38.0).abs() < 1e-4);
    assert!((effective_rail_list_gap_dip(PanelSide::Left, true) - 38.0).abs() < 1e-4);

    let pop = PopoverInput {
        folder_id: "grp1",
        item_count: 1,
        has_back_btn: false,
        has_open_dir: false,
        has_sort_toggle: false,
        has_footer: false,
        has_manage_group: true,
        has_launch_group: false,
        has_filter_btn: false,
        has_filter_bar: false,
        row_indices: None,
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
    assert_eq!(
        frame.hit_test(amb.clock_rect.x + 10.0, amb.clock_rect.y + 10.0),
        HitTarget::AmbientClockArea
    );
}

#[test]
fn popover_back_button_layout_clamps_vertically_and_avoids_title_overlap() {
    let folders = vec!["dir1".to_string()];
    let without_back = LayoutFrame::compute(
        POPOVER_PANEL_WIDTH_DIP,
        800.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &[],
        &folders,
        0.0,
        Some(PopoverInput {
            folder_id: "dir1",
            item_count: 4,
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
        }),
        false,
        false,
    );
    let p_no_back = without_back.popover.as_ref().expect("popover without back");
    assert!(p_no_back.back_btn.is_none());
    assert!((p_no_back.title_rect.x - (p_no_back.panel_rect.x + 14.0)).abs() < 0.01);

    let mut with_back = LayoutFrame::compute(
        POPOVER_PANEL_WIDTH_DIP,
        620.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &[],
        &folders,
        0.0,
        Some(PopoverInput {
            folder_id: "dir1",
            item_count: 24,
            has_back_btn: true,
            has_open_dir: true,
            has_sort_toggle: false,
            has_footer: false,
            has_manage_group: false,
            has_launch_group: false,
            has_filter_btn: false,
            has_filter_bar: false,
            row_indices: None,
            scroll_offset: 0.0,
        }),
        false,
        false,
    );
    let p = with_back.popover.as_ref().expect("popover with back");
    let back = p.back_btn.expect("back button rect");
    let open = p.open_dir_btn.expect("open dir button rect");
    assert!((back.x - (p.panel_rect.x + 10.0)).abs() < 0.01);
    assert!((back.y - (p.panel_rect.y + 8.0)).abs() < 0.01);
    assert!((back.w - 24.0).abs() < 0.01 && (back.h - 24.0).abs() < 0.01);
    assert!((p.title_rect.x - (p.panel_rect.x + 38.0)).abs() < 0.01);
    assert!(back.x + back.w < p.title_rect.x);
    assert!(p.title_rect.x + p.title_rect.w <= open.x - 8.0);
    assert!(p.title_rect.w >= 44.0);
    assert_eq!(
        with_back.hit_test(back.x + 12.0, back.y + 12.0),
        HitTarget::PopoverBackButton
    );

    // 顶部任务栏压缩视口后，back_btn 与 panel_rect 同步纵向夹紧并仍可命中
    with_back.clamp_vertical_safe_insets(96.0, 48.0);
    let p_clamped = with_back.popover.as_ref().expect("clamped popover");
    let back_clamped = p_clamped.back_btn.expect("clamped back button");
    assert!((back_clamped.y - (p_clamped.panel_rect.y + 8.0)).abs() < 0.01);
    assert!(back_clamped.y >= 104.0 - 0.01);
    assert_eq!(
        with_back.hit_test(back_clamped.x + 12.0, back_clamped.y + 12.0),
        HitTarget::PopoverBackButton
    );
}

#[test]
fn pin_icon_button_mirrors_without_overlap_hides_in_search_and_clamps_vertically() {
    let apps = vec!["a1".to_string()];
    let left = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, false, false);
    let left_search = left.search_icon_rect.expect("left search icon");
    let left_pin = left.pin_icon_rect.expect("left pin icon");
    assert!((left_pin.y - left_search.y).abs() < 1e-4);
    assert!((left_pin.w - SEARCH_ICON_SIZE_DIP).abs() < 1e-4);
    assert!((left_pin.h - SEARCH_ICON_SIZE_DIP).abs() < 1e-4);
    assert!((left_pin.x + left_pin.w + 6.0 - left_search.x).abs() < 1e-4);
    assert_eq!(
        left.hit_test(left_pin.x + left_pin.w * 0.5, left_pin.y + left_pin.h * 0.5),
        HitTarget::PinButton
    );

    let right = LayoutFrame::compute(360.0, 800.0, PanelSide::Right, 0, false, 0.0, &apps, &[], 0.0, None, false, false);
    let right_search = right.search_icon_rect.expect("right search icon");
    let right_pin = right.pin_icon_rect.expect("right pin icon");
    assert!((right_pin.y - right_search.y).abs() < 1e-4);
    assert!((right_search.x + right_search.w + 6.0 - right_pin.x).abs() < 1e-4);
    assert_eq!(
        right.hit_test(right_pin.x + right_pin.w * 0.5, right_pin.y + right_pin.h * 0.5),
        HitTarget::PinButton
    );

    let search_mode = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, true, true);
    assert!(search_mode.pin_icon_rect.is_none());

    let mut top_taskbar = LayoutFrame::compute(360.0, 500.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, false, false);
    let orig_pin_y = top_taskbar.pin_icon_rect.expect("orig pin").y;
    top_taskbar.clamp_vertical_safe_insets(48.0, 0.0);
    let clamped_search = top_taskbar.search_icon_rect.expect("clamped search");
    let clamped_pin = top_taskbar.pin_icon_rect.expect("clamped pin");
    assert!(clamped_pin.y > orig_pin_y);
    assert!(clamped_pin.y >= 56.0 - 1e-4);
    assert!((clamped_pin.y - clamped_search.y).abs() < 1e-4);
    assert_eq!(
        top_taskbar.hit_test(clamped_pin.x + 12.0, clamped_pin.y + 12.0),
        HitTarget::PinButton
    );
}

#[test]
fn popover_dual_group_buttons_avoid_title_overlap_hit_test_and_clamp_vertically() {
    let folders = vec!["grp1".to_string()];

    // 非空虚拟分组：生成「齐发」+「管理」双按钮，彼此间隔 6 DIP，与标题零重叠
    let mut dual = LayoutFrame::compute(
        POPOVER_PANEL_WIDTH_DIP,
        620.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &[],
        &folders,
        0.0,
        Some(PopoverInput {
            folder_id: "grp1",
            item_count: 20,
            has_back_btn: false,
            has_open_dir: false,
            has_sort_toggle: false,
            has_footer: false,
            has_manage_group: true,
            has_launch_group: true,
            has_filter_btn: false,
            has_filter_bar: false,
            row_indices: None,
            scroll_offset: 0.0,
        }),
        false,
        false,
    );
    let p = dual.popover.as_ref().expect("dual popover");
    assert!(p.open_dir_btn.is_none());
    let launch = p.launch_group_btn.expect("launch_group_btn");
    let manage = p.manage_group_btn.expect("manage_group_btn");
    assert!((launch.w - 56.0).abs() < 0.01 && (launch.h - 24.0).abs() < 0.01);
    assert!((manage.w - 52.0).abs() < 0.01 && (manage.h - 24.0).abs() < 0.01);
    assert!((manage.x - (launch.x + launch.w) - 6.0).abs() < 0.01);
    assert!(p.title_rect.x + p.title_rect.w <= launch.x - 8.0);
    assert!(p.title_rect.w >= 44.0);
    assert_eq!(
        dual.hit_test(launch.x + 12.0, launch.y + 12.0),
        HitTarget::PopoverLaunchGroupButton
    );
    assert_eq!(
        dual.hit_test(manage.x + 12.0, manage.y + 12.0),
        HitTarget::PopoverManageGroupButton
    );

    // 顶部任务栏夹紧时 launch_group_btn 与 panel_rect 同步偏移且仍可命中
    dual.clamp_vertical_safe_insets(96.0, 48.0);
    let p_clamped = dual.popover.as_ref().expect("clamped dual popover");
    let launch_clamped = p_clamped.launch_group_btn.expect("clamped launch btn");
    let manage_clamped = p_clamped.manage_group_btn.expect("clamped manage btn");
    assert!((launch_clamped.y - (p_clamped.panel_rect.y + 8.0)).abs() < 0.01);
    assert!((manage_clamped.y - (p_clamped.panel_rect.y + 8.0)).abs() < 0.01);
    assert!(launch_clamped.y >= 104.0 - 0.01);
    assert_eq!(
        dual.hit_test(launch_clamped.x + 12.0, launch_clamped.y + 12.0),
        HitTarget::PopoverLaunchGroupButton
    );

    // 空分组（has_launch_group = false）：不生成 launch_group_btn，保持单按钮 88.0 宽度
    let empty_group = LayoutFrame::compute(
        POPOVER_PANEL_WIDTH_DIP,
        800.0,
        PanelSide::Right,
        0,
        false,
        0.0,
        &[],
        &folders,
        0.0,
        Some(PopoverInput {
            folder_id: "grp1",
            item_count: 0,
            has_back_btn: false,
            has_open_dir: false,
            has_sort_toggle: false,
            has_footer: false,
            has_manage_group: true,
            has_launch_group: false,
            has_filter_btn: false,
            has_filter_bar: false,
            row_indices: None,
            scroll_offset: 0.0,
        }),
        false,
        false,
    );
    let p_empty = empty_group.popover.as_ref().expect("empty group popover");
    assert!(p_empty.launch_group_btn.is_none());
    let single_manage = p_empty.manage_group_btn.expect("single manage btn");
    assert!((single_manage.w - 88.0).abs() < 0.01);
}

#[test]
fn popover_real_dir_sort_toggle_back_button_and_footer_avoid_overlap_and_clamp() {
    let folders = vec!["dir1".to_string()];
    let mut frame = LayoutFrame::compute(
        POPOVER_PANEL_WIDTH_DIP,
        620.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &[],
        &folders,
        0.0,
        Some(PopoverInput {
            folder_id: "dir1",
            item_count: 25,
            has_back_btn: true,
            has_open_dir: true,
            has_sort_toggle: true,
            has_footer: true,
            has_manage_group: false,
            has_launch_group: false,
            has_filter_btn: false,
            has_filter_bar: false,
            row_indices: None,
            scroll_offset: 9999.0,
        }),
        false,
        false,
    );
    let p = frame.popover.as_ref().expect("real dir popover");
    let back = p.back_btn.expect("back button");
    let sort = p.sort_toggle_btn.expect("sort toggle button");
    let open = p.open_dir_btn.expect("open dir button");
    let footer = p.footer_rect.expect("footer rect");

    // 顶栏三键 + 标题零重叠：back < title < sort < open
    assert!((sort.w - 56.0).abs() < 0.01 && (sort.h - 24.0).abs() < 0.01);
    assert!((open.w - 52.0).abs() < 0.01 && (open.h - 24.0).abs() < 0.01);
    assert!((open.x - (sort.x + sort.w) - 6.0).abs() < 0.01);
    assert!(back.x + back.w < p.title_rect.x);
    assert!(p.title_rect.x + p.title_rect.w <= sort.x - 8.0);
    assert!(p.title_rect.w >= 44.0);

    // 命中测试覆盖排序键、打开键、返回键
    assert_eq!(
        frame.hit_test(sort.x + 12.0, sort.y + 12.0),
        HitTarget::PopoverSortToggleButton
    );
    assert_eq!(
        frame.hit_test(open.x + 12.0, open.y + 12.0),
        HitTarget::PopoverOpenDirButton
    );
    assert_eq!(
        frame.hit_test(back.x + 12.0, back.y + 12.0),
        HitTarget::PopoverBackButton
    );

    // 底部微条与裁剪区及滚至底部的最后一行零重叠
    assert!(p.list_clip_rect.y + p.list_clip_rect.h < footer.y);
    let last_row = p.rows[24].rect;
    assert!(last_row.y + last_row.h <= p.list_clip_rect.y + p.list_clip_rect.h + 0.01);
    assert!(last_row.y + last_row.h < footer.y);
    assert!(footer.y + footer.h <= p.panel_rect.y + p.panel_rect.h);
    assert_eq!(
        frame.hit_test(last_row.x + 12.0, last_row.y + 12.0),
        HitTarget::PopoverFileRow(24)
    );

    // 纵向安全缩进夹紧后，sort_toggle_btn、footer_rect 与裁剪区同步下移/收紧且无重叠
    frame.clamp_vertical_safe_insets(96.0, 56.0);
    let pc = frame.popover.as_ref().expect("clamped popover");
    let sort_c = pc.sort_toggle_btn.expect("clamped sort button");
    let footer_c = pc.footer_rect.expect("clamped footer rect");
    assert!((sort_c.y - (pc.panel_rect.y + 8.0)).abs() < 0.01);
    assert!((footer_c.y - (pc.panel_rect.y + pc.panel_rect.h - 24.0)).abs() < 0.01);
    assert!(pc.list_clip_rect.y + pc.list_clip_rect.h < footer_c.y);
    let last_c = pc.rows[24].rect;
    assert!(last_c.y + last_c.h < footer_c.y);
    assert_eq!(
        frame.hit_test(sort_c.x + 12.0, sort_c.y + 12.0),
        HitTarget::PopoverSortToggleButton
    );
    assert_eq!(
        frame.hit_test(last_c.x + 12.0, last_c.y + 12.0),
        HitTarget::PopoverFileRow(24)
    );
}

#[test]
fn list_density_cozy_vs_compact_scales_main_popover_insets_and_ambient() {
    use crate::core::config::ListDensity;

    let apps: Vec<String> = (0..18).map(|i| format!("app-{i}")).collect();
    let folders = vec!["dir1".to_string()];
    let pop_in = PopoverInput {
        folder_id: "dir1",
        item_count: 24,
        has_back_btn: false,
        has_open_dir: true,
        has_sort_toggle: true,
        has_footer: true,
        has_manage_group: false,
        has_launch_group: false,
        has_filter_btn: false,
        has_filter_bar: false,
        row_indices: None,
        scroll_offset: 0.0,
    };

    // 1. 主列表与弹出层：Cozy（42/26, 36/22）与 Compact（36/22, 30/18）同视口对比
    let cozy = LayoutFrame::compute_with_density(
        POPOVER_PANEL_WIDTH_DIP,
        640.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &apps,
        &folders,
        0.0,
        Some(pop_in),
        false,
        false,
        RAIL_LIST_GAP_DIP,
        ListDensity::Cozy,
    );
    let compact = LayoutFrame::compute_with_density(
        POPOVER_PANEL_WIDTH_DIP,
        640.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &apps,
        &folders,
        0.0,
        Some(pop_in),
        false,
        false,
        RAIL_LIST_GAP_DIP,
        ListDensity::Compact,
    );

    assert_eq!(cozy.row_height_dip, 42.0);
    assert_eq!(cozy.icon_size_dip, 26.0);
    assert_eq!(compact.row_height_dip, 36.0);
    assert_eq!(compact.icon_size_dip, 22.0);
    assert_eq!(cozy.rows[0].rect.h, 42.0);
    assert_eq!(cozy.rows[0].icon_rect.w, 26.0);
    assert_eq!(cozy.rows[0].icon_rect.h, 26.0);
    assert_eq!(compact.rows[0].rect.h, 36.0);
    assert_eq!(compact.rows[0].icon_rect.w, 22.0);
    assert_eq!(compact.rows[0].icon_rect.h, 22.0);
    assert!((compact.rows[0].icon_rect.y - (compact.rows[0].rect.y + 7.0)).abs() < 1e-4);
    assert!((compact.rows[1].rect.y - (compact.rows[0].rect.y + 36.0)).abs() < 1e-4);

    // 同屏可见主列表行数提升，且 max_scroll 显著降低
    let count_visible_main = |f: &LayoutFrame| {
        let clip_top = f.list_clip_rect.y + 4.0;
        let clip_bot = f.list_clip_rect.y + f.list_clip_rect.h - 4.0;
        f.rows
            .iter()
            .filter(|r| r.rect.y >= clip_top - 0.5 && r.rect.y + r.rect.h <= clip_bot + 0.5)
            .count()
    };
    assert!(count_visible_main(&compact) > count_visible_main(&cozy));
    assert!(compact.max_scroll < cozy.max_scroll);

    // 弹出层行高（36 vs 30）、图标（22 vs 18）与同屏可见行数提升
    let p_cozy = cozy.popover.as_ref().expect("cozy popover");
    let p_compact = compact.popover.as_ref().expect("compact popover");
    assert_eq!(p_cozy.row_height_dip, 36.0);
    assert_eq!(p_cozy.icon_size_dip, 22.0);
    assert_eq!(p_compact.row_height_dip, 30.0);
    assert_eq!(p_compact.icon_size_dip, 18.0);
    assert_eq!(p_cozy.rows[0].rect.h, 36.0);
    assert_eq!(p_compact.rows[0].rect.h, 30.0);
    assert_eq!(p_compact.rows[0].icon_rect.w, 18.0);
    assert!((p_compact.rows[0].icon_rect.y - (p_compact.rows[0].rect.y + 6.0)).abs() < 1e-4);
    let count_visible_pop = |p: &PopoverLayout| {
        let top = p.list_clip_rect.y;
        let bot = p.list_clip_rect.y + p.list_clip_rect.h;
        p.rows
            .iter()
            .filter(|r| r.rect.y >= top - 0.5 && r.rect.y + r.rect.h <= bot + 0.5)
            .count()
    };
    assert!(count_visible_pop(p_compact) > count_visible_pop(p_cozy));
    assert!(p_compact.max_scroll < p_cozy.max_scroll);

    // 2. clamp_vertical_safe_insets 在极矮安全区与弹出层下按 Compact 动态行高（36 / 30 DIP）夹紧
    let mut clamped_tight = LayoutFrame::compute_with_density(
        POPOVER_PANEL_WIDTH_DIP,
        360.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &apps,
        &folders,
        0.0,
        Some(PopoverInput {
            scroll_offset: 9999.0,
            ..pop_in
        }),
        false,
        false,
        RAIL_LIST_GAP_DIP,
        ListDensity::Compact,
    );
    clamped_tight.clamp_vertical_safe_insets(140.0, 140.0);
    // 极紧空间下最小裁剪高遵循 2 * 36.0 = 72.0，而非 Cozy 的 84.0
    assert!((clamped_tight.list_clip_rect.h - 72.0).abs() < 0.01);
    let pc = clamped_tight.popover.as_ref().expect("clamped compact popover");
    assert_eq!(pc.row_height_dip, 30.0);
    assert!((pc.rows[1].rect.y - (pc.rows[0].rect.y + 30.0)).abs() < 1e-4);
    assert!((pc.rows[0].icon_rect.y - (pc.rows[0].rect.y + 6.0)).abs() < 1e-4);
    assert!((pc.scroll_offset - pc.max_scroll).abs() < 0.01);

    // 3. compute_ambient_with_density 动态行高与默认 Cozy 零回归
    let amb_apps: Vec<String> = (0..4).map(|i| format!("fav-{i}")).collect();
    let amb_cozy = LayoutFrame::compute_ambient(360.0, 800.0, PanelSide::Left, &amb_apps);
    let amb_compact = LayoutFrame::compute_ambient_with_density(
        360.0,
        800.0,
        PanelSide::Left,
        &amb_apps,
        ListDensity::Compact,
    );
    assert_eq!(amb_cozy.row_height_dip, 42.0);
    assert_eq!(amb_compact.row_height_dip, 36.0);
    let ac = amb_cozy.ambient.as_ref().expect("amb cozy");
    let am = amb_compact.ambient.as_ref().expect("amb compact");
    assert_eq!(ac.rows[0].rect.h, 42.0);
    assert_eq!(ac.rows[0].icon_rect.w, 26.0);
    assert_eq!(am.rows[0].rect.h, 36.0);
    assert_eq!(am.rows[0].icon_rect.w, 22.0);
    assert!((am.rows[1].rect.y - (am.rows[0].rect.y + 36.0)).abs() < 1e-4);
}

#[test]
fn ambient_position_options_align_edge_center_and_opposite_cleanly() {
    use crate::core::ambient_clock::AmbientPosition;

    assert_eq!(PanelSide::Left.opposite(), PanelSide::Right);
    assert_eq!(PanelSide::Right.opposite(), PanelSide::Left);

    let apps = vec!["a1".to_string(), "a2".to_string()];
    let edge_l = LayoutFrame::compute_ambient_with_options(
        360.0, 800.0, PanelSide::Left, &apps, ListDensity::Cozy, AmbientPosition::Edge,
    );
    let center_l = LayoutFrame::compute_ambient_with_options(
        360.0, 800.0, PanelSide::Left, &apps, ListDensity::Cozy, AmbientPosition::Center,
    );
    let opp_l = LayoutFrame::compute_ambient_with_options(
        360.0, 800.0, PanelSide::Left, &apps, ListDensity::Cozy, AmbientPosition::Opposite,
    );
    let edge_r = LayoutFrame::compute_ambient_with_options(
        360.0, 800.0, PanelSide::Right, &apps, ListDensity::Cozy, AmbientPosition::Edge,
    );
    let opp_r = LayoutFrame::compute_ambient_with_options(
        360.0, 800.0, PanelSide::Right, &apps, ListDensity::Cozy, AmbientPosition::Opposite,
    );

    let a_edge_l = edge_l.ambient.as_ref().expect("edge left");
    let a_center_l = center_l.ambient.as_ref().expect("center left");
    let a_opp_l = opp_l.ambient.as_ref().expect("opposite left");
    let a_edge_r = edge_r.ambient.as_ref().expect("edge right");
    let a_opp_r = opp_r.ambient.as_ref().expect("opposite right");

    assert!(!a_edge_l.centered);
    assert!(a_center_l.centered);
    assert!(!a_opp_l.centered);
    assert!(!a_edge_r.centered);
    assert!(!a_opp_r.centered);

    // content_x：Edge(Left)=32, Edge(Right)=360-256-32=72, Center=(360-256)*0.5=52
    assert!((a_edge_l.rows[0].rect.x - 32.0).abs() < 1e-4);
    assert!((a_edge_r.rows[0].rect.x - 72.0).abs() < 1e-4);
    assert!((a_opp_l.rows[0].rect.x - 72.0).abs() < 1e-4);
    assert!((a_opp_r.rows[0].rect.x - 32.0).abs() < 1e-4);
    assert!((a_center_l.rows[0].rect.x - 52.0).abs() < 1e-4);

    // 居中模式时钟与日期水平中心与窗口中心严格对齐
    let clock_cx = a_center_l.clock_rect.x + a_center_l.clock_rect.w * 0.5;
    let date_cx = a_center_l.date_rect.x + a_center_l.date_rect.w * 0.5;
    assert!((clock_cx - 180.0).abs() < 1e-4);
    assert!((date_cx - 180.0).abs() < 1e-4);
    assert_eq!(
        center_l.hit_test(a_center_l.rows[0].rect.x + 12.0, a_center_l.rows[0].rect.y + 12.0),
        HitTarget::AppRow("a1".to_string())
    );
}

#[test]
fn popover_filter_header_buttons_do_not_overlap_with_back_and_dual_single_or_no_buttons() {
    let folders = vec!["dir1".to_string()];

    // 1. 返回 + 标题 + 筛选 + 排序 + 打开（双按钮满配）
    let dual = LayoutFrame::compute(
        POPOVER_PANEL_WIDTH_DIP,
        800.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &[],
        &folders,
        0.0,
        Some(PopoverInput {
            folder_id: "dir1",
            item_count: 6,
            has_back_btn: true,
            has_open_dir: true,
            has_sort_toggle: true,
            has_footer: false,
            has_manage_group: false,
            has_launch_group: false,
            has_filter_btn: true,
            has_filter_bar: false,
            row_indices: None,
            scroll_offset: 0.0,
        }),
        false,
        false,
    );
    let p = dual.popover.as_ref().expect("dual popover");
    let back = p.back_btn.expect("back");
    let filter = p.filter_btn.expect("filter");
    let sort = p.sort_toggle_btn.expect("sort");
    let open = p.open_dir_btn.expect("open");
    assert!((filter.w - 24.0).abs() < 0.01 && (filter.h - 24.0).abs() < 0.01);
    assert!((sort.w - 50.0).abs() < 0.01 && (open.w - 48.0).abs() < 0.01);
    assert!(back.x + back.w < p.title_rect.x);
    assert!(p.title_rect.w >= 44.0);
    assert!(p.title_rect.x + p.title_rect.w <= filter.x - 5.9);
    assert!(filter.x + filter.w < sort.x);
    assert!(sort.x + sort.w < open.x);
    assert!(open.x + open.w <= p.panel_rect.x + p.panel_rect.w);
    assert_eq!(
        dual.hit_test(filter.x + 12.0, filter.y + 12.0),
        HitTarget::PopoverFilterButton
    );

    // 2. 单按钮（仅 open 或仅 manage）：单按钮保持 88 DIP，filter_btn 位于其左侧
    let single = LayoutFrame::compute(
        POPOVER_PANEL_WIDTH_DIP,
        800.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &[],
        &folders,
        0.0,
        Some(PopoverInput {
            folder_id: "dir1",
            item_count: 4,
            has_back_btn: false,
            has_open_dir: false,
            has_sort_toggle: false,
            has_footer: false,
            has_manage_group: true,
            has_launch_group: false,
            has_filter_btn: true,
            has_filter_bar: false,
            row_indices: None,
            scroll_offset: 0.0,
        }),
        false,
        false,
    );
    let ps = single.popover.as_ref().expect("single popover");
    let fs = ps.filter_btn.expect("single filter");
    let ms = ps.manage_group_btn.expect("single manage");
    assert!((ms.w - 88.0).abs() < 0.01);
    assert!((fs.x - (ms.x - 28.0)).abs() < 0.01);
    assert!(ps.title_rect.x + ps.title_rect.w <= fs.x - 5.9);

    // 3. 无右侧按钮：filter_btn 靠右
    let none = LayoutFrame::compute(
        POPOVER_PANEL_WIDTH_DIP,
        800.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &[],
        &folders,
        0.0,
        Some(PopoverInput {
            folder_id: "dir1",
            item_count: 4,
            has_back_btn: false,
            has_open_dir: false,
            has_sort_toggle: false,
            has_footer: false,
            has_manage_group: false,
            has_launch_group: false,
            has_filter_btn: true,
            has_filter_bar: false,
            row_indices: None,
            scroll_offset: 0.0,
        }),
        false,
        false,
    );
    let pn = none.popover.as_ref().expect("no-right-btn popover");
    let fn_btn = pn.filter_btn.expect("rightmost filter");
    assert!((fn_btn.x - (pn.panel_rect.x + POPOVER_WIDTH_DIP - 34.0)).abs() < 0.01);
}

#[test]
fn popover_filter_bar_row_indices_hit_test_and_vertical_clamp_stay_aligned() {
    let folders = vec!["dir1".to_string()];
    // 从 25 项中筛选出后段乱序原始下标 [18, 5, 22]
    let matched = [18usize, 5, 22];
    let mut frame = LayoutFrame::compute(
        POPOVER_PANEL_WIDTH_DIP,
        520.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &[],
        &folders,
        0.0,
        Some(PopoverInput {
            folder_id: "dir1",
            item_count: 25,
            has_back_btn: true,
            has_open_dir: true,
            has_sort_toggle: true,
            has_footer: true,
            has_manage_group: false,
            has_launch_group: false,
            has_filter_btn: true,
            has_filter_bar: true,
            row_indices: Some(&matched),
            scroll_offset: 0.0,
        }),
        false,
        false,
    );

    let p = frame.popover.as_ref().expect("filtered popover");
    let fbtn = p.filter_btn.expect("filter_btn");
    let bar = p.filter_bar_rect.expect("filter_bar_rect");
    let clear = p.filter_clear_rect.expect("filter_clear_rect");
    let footer = p.footer_rect.expect("footer_rect");

    // 快筛条位于分割线下方、裁剪区位于快筛条下方、footer 位于裁剪区下方，三者零重叠
    assert!(bar.y > p.divider_y);
    assert!(p.list_clip_rect.y > bar.y + bar.h);
    assert!(p.list_clip_rect.y + p.list_clip_rect.h < footer.y);

    // 视觉行下标与原始 item 下标解耦
    assert_eq!(p.rows.len(), 3);
    assert_eq!(
        p.rows.iter().map(|r| r.index).collect::<Vec<_>>(),
        vec![18, 5, 22]
    );
    assert!((p.rows[1].rect.y - (p.rows[0].rect.y + p.row_height_dip)).abs() < 0.01);
    assert!((p.rows[2].rect.y - (p.rows[1].rect.y + p.row_height_dip)).abs() < 0.01);

    // 命中测试覆盖 3 个新目标与映射后的原始行索引
    assert_eq!(
        frame.hit_test(fbtn.x + 12.0, fbtn.y + 12.0),
        HitTarget::PopoverFilterButton
    );
    assert_eq!(
        frame.hit_test(bar.x + 16.0, bar.y + 12.0),
        HitTarget::PopoverFilterField
    );
    assert_eq!(
        frame.hit_test(clear.x + 12.0, clear.y + 12.0),
        HitTarget::PopoverFilterClear
    );
    assert_eq!(
        frame.hit_test(p.rows[0].rect.x + 12.0, p.rows[0].rect.y + 12.0),
        HitTarget::PopoverFileRow(18)
    );
    assert_eq!(
        frame.hit_test(p.rows[1].rect.x + 12.0, p.rows[1].rect.y + 12.0),
        HitTarget::PopoverFileRow(5)
    );

    // 强制触发 clamp_popover_vertical：必须按视觉下标 0,1,2 重排（绝非按 row.index=18 错位）
    frame.clamp_vertical_safe_insets(180.0, 120.0);
    let pc = frame.popover.as_ref().expect("clamped filtered popover");
    let fbtn_c = pc.filter_btn.expect("clamped filter_btn");
    let bar_c = pc.filter_bar_rect.expect("clamped filter_bar_rect");
    let clear_c = pc.filter_clear_rect.expect("clamped filter_clear_rect");
    let footer_c = pc.footer_rect.expect("clamped footer_rect");
    assert!((fbtn_c.y - (pc.panel_rect.y + 8.0)).abs() < 0.01);
    assert!((bar_c.y - (pc.divider_y + 5.0)).abs() < 0.01);
    assert!((clear_c.y - bar_c.y).abs() < 0.01);
    assert!(pc.list_clip_rect.y > bar_c.y + bar_c.h);
    assert!(pc.list_clip_rect.y + pc.list_clip_rect.h < footer_c.y);
    assert!(pc.rows[0].rect.y >= pc.list_clip_rect.y - 0.01);
    assert!((pc.rows[1].rect.y - (pc.rows[0].rect.y + pc.row_height_dip)).abs() < 0.01);
    assert!((pc.rows[2].rect.y - (pc.rows[1].rect.y + pc.row_height_dip)).abs() < 0.01);
    assert_eq!(
        frame.hit_test(pc.rows[0].rect.x + 12.0, pc.rows[0].rect.y + 12.0),
        HitTarget::PopoverFileRow(18)
    );
    assert_eq!(
        frame.hit_test(clear_c.x + 12.0, clear_c.y + 12.0),
        HitTarget::PopoverFilterClear
    );
}

#[test]
fn ambient_clock_area_hits_when_empty_and_prefers_app_rows_when_present() {
    let clock_only = LayoutFrame::compute_ambient(360.0, 900.0, PanelSide::Left, &[]);
    let amb = clock_only.ambient.as_ref().expect("ambient layout");
    assert!(amb.rows.is_empty());
    assert_eq!(
        clock_only.hit_test(amb.clock_rect.x + 10.0, amb.clock_rect.y + 10.0),
        HitTarget::AmbientClockArea
    );
    assert_eq!(
        clock_only.hit_test(amb.date_rect.x + 10.0, amb.date_rect.y + 8.0),
        HitTarget::AmbientClockArea
    );
    assert_eq!(clock_only.hit_test(5.0, 5.0), HitTarget::None);

    let with_rows =
        LayoutFrame::compute_ambient(360.0, 900.0, PanelSide::Left, &["app-1".to_string()]);
    let amb_r = with_rows.ambient.as_ref().expect("ambient layout with rows");
    assert_eq!(
        with_rows.hit_test(amb_r.rows[0].rect.x + 12.0, amb_r.rows[0].rect.y + 12.0),
        HitTarget::AppRow("app-1".to_string())
    );
    assert_eq!(
        with_rows.hit_test(amb_r.clock_rect.x + 10.0, amb_r.clock_rect.y + 10.0),
        HitTarget::AmbientClockArea
    );
}

#[test]
fn very_short_layout_keeps_list_below_search_icon() {
    let apps = vec!["a1".to_string()];
    let frame = LayoutFrame::compute(
        360.0,
        300.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &apps,
        &[],
        0.0,
        None,
        false,
        false,
    );
    let icon = frame.search_icon_rect.expect("search icon");
    assert!(frame.list_clip_rect.y >= icon.y + icon.h);
}

#[test]
fn clamp_vertical_safe_insets_clamps_rail_and_recomputes_slot_centers() {
    let apps = vec!["a1".to_string()];
    let mut top = LayoutFrame::compute(
        360.0,
        500.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &apps,
        &[],
        0.0,
        None,
        false,
        false,
    );
    top.clamp_vertical_safe_insets(96.0, 0.0);
    assert!(top.rail_rect.y >= 96.0 + 8.0 - 1e-3);
    assert!(top.rail_rect.y + top.rail_rect.h <= 500.0 + 1e-3);
    for i in 1..RAIL_COUNT {
        assert!(top.rail_slot_centers[i] > top.rail_slot_centers[i - 1]);
        assert!(top.rail_slot_centers[i] >= top.rail_rect.y);
        assert!(top.rail_slot_centers[i] <= top.rail_rect.y + top.rail_rect.h);
    }

    let mut bottom = LayoutFrame::compute(
        360.0,
        500.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &apps,
        &[],
        0.0,
        None,
        false,
        false,
    );
    bottom.clamp_vertical_safe_insets(0.0, 180.0);
    let rail_bot_limit = 500.0 - 180.0 - 8.0;
    assert!(bottom.rail_rect.h >= 28.0);
    assert!(bottom.rail_rect.y + bottom.rail_rect.h <= rail_bot_limit + 1e-3);
    for i in 1..RAIL_COUNT {
        assert!(bottom.rail_slot_centers[i] > bottom.rail_slot_centers[i - 1]);
        assert!(bottom.rail_slot_centers[i] <= bottom.rail_rect.y + bottom.rail_rect.h + 1e-3);
    }

    // 常规高度未越界时保持原值不变
    let base = LayoutFrame::compute(
        360.0,
        800.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &apps,
        &[],
        0.0,
        None,
        false,
        false,
    );
    let mut normal = base.clone();
    normal.clamp_vertical_safe_insets(0.0, 48.0);
    assert_eq!(normal.rail_rect, base.rail_rect);
    assert_eq!(normal.rail_slot_centers, base.rail_slot_centers);
}

#[test]
fn clamp_vertical_safe_insets_drops_footer_and_clips_extreme_short_popover() {
    let folders = vec!["dir1".to_string()];
    let mut frame = LayoutFrame::compute(
        POPOVER_PANEL_WIDTH_DIP,
        320.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &[],
        &folders,
        0.0,
        Some(PopoverInput {
            folder_id: "dir1",
            item_count: 12,
            has_back_btn: true,
            has_open_dir: true,
            has_sort_toggle: false,
            has_footer: true,
            has_manage_group: false,
            has_launch_group: false,
            has_filter_btn: true,
            has_filter_bar: true,
            row_indices: None,
            scroll_offset: 0.0,
        }),
        false,
        false,
    );
    frame.clamp_vertical_safe_insets(100.0, 100.0);
    let pop = frame.popover.as_ref().expect("clamped popover");
    assert!(pop.footer_rect.is_none());
    assert!(pop.list_clip_rect.h >= 0.0);
    assert!(
        pop.list_clip_rect.y + pop.list_clip_rect.h
            <= pop.panel_rect.y + pop.panel_rect.h + 1e-3
    );
}

#[test]
fn empty_popover_reserves_three_line_height_and_stays_within_work_area() {
    let folders = vec!["dir1".to_string()];
    let mut frame = LayoutFrame::compute(
        POPOVER_PANEL_WIDTH_DIP,
        800.0,
        PanelSide::Left,
        0,
        false,
        0.0,
        &[],
        &folders,
        0.0,
        Some(PopoverInput {
            folder_id: "dir1",
            item_count: 0,
            has_back_btn: false,
            has_open_dir: false,
            has_sort_toggle: false,
            has_footer: false,
            has_manage_group: false,
            has_launch_group: false,
            has_filter_btn: false,
            has_filter_bar: false,
            row_indices: None,
            scroll_offset: 0.0,
        }),
        false,
        false,
    );
    let pop = frame.popover.as_ref().expect("empty popover");
    assert!(pop.rows.is_empty());
    assert!(pop.filter_bar_rect.is_none());
    assert!(pop.footer_rect.is_none());
    assert!(pop.panel_rect.h >= POPOVER_HEADER_H_DIP + 64.0 + 16.0);

    // 常规任务栏安全缩进下弹出层保持在可用工作区内
    frame.clamp_vertical_safe_insets(120.0, 96.0);
    let clamped = frame.popover.as_ref().expect("clamped empty popover");
    assert!(clamped.panel_rect.y >= 120.0 + 8.0 - 1e-3);
    assert!(clamped.panel_rect.y + clamped.panel_rect.h <= 800.0 - 96.0 - 8.0 + 1e-3);
    assert!(clamped.panel_rect.y >= 0.0);
    assert!(clamped.panel_rect.y + clamped.panel_rect.h <= 800.0);

    // 极紧上下安全缩进触发高度压缩时，仍严格受限于工作区高度且不越界
    frame.clamp_vertical_safe_insets(340.0, 340.0);
    let tight = frame.popover.as_ref().expect("tight empty popover");
    assert!(tight.panel_rect.y >= 340.0 + 8.0 - 1e-3);
    assert!(tight.panel_rect.y + tight.panel_rect.h <= 800.0 - 340.0 - 8.0 + 1e-3);
    assert!(tight.panel_rect.h <= 800.0 - 340.0 * 2.0 + 1e-3);
}

#[test]
fn music_strip_hidden_has_zero_footprint_and_preserves_base_layout() {
    let apps = vec!["a1".to_string(), "a2".to_string()];
    let base = LayoutFrame::compute(360.0, 800.0, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, false, false);
    let mut frame = base.clone();
    frame.apply_music_strip(false, false, true);
    assert!(frame.music_strip_rect.is_none());
    assert!(frame.music_strip.is_none());
    assert_eq!(frame.search_icon_rect, base.search_icon_rect);
    assert_eq!(frame.pin_icon_rect, base.pin_icon_rect);
    assert_eq!(frame.list_clip_rect, base.list_clip_rect);
    assert_eq!(frame.rows.len(), base.rows.len());
}

#[test]
fn music_strip_rest_and_expanded_geometry_mirrors_and_hides_buttons() {
    let apps = vec!["a1".to_string()];
    for side in [PanelSide::Left, PanelSide::Right] {
        let mut frame = LayoutFrame::compute(360.0, 800.0, side, 0, false, 0.0, &apps, &[], 0.0, None, false, false);
        let search = frame.search_icon_rect.expect("search");
        let pin = frame.pin_icon_rect.expect("pin");
        frame.apply_music_strip(true, false, true);
        let rest = frame.music_strip.as_ref().expect("rest strip").clone();
        assert_eq!(rest.rect.w, 178.0);
        assert_eq!(rest.rect.h, 34.0);
        assert_eq!(rest.rect.y, (search.y - 2.0).max(14.0));
        match side {
            PanelSide::Left => {
                assert_eq!(rest.rect.x, 58.0);
                assert!((pin.x - (rest.rect.x + rest.rect.w) - 8.0).abs() < 0.01);
            }
            PanelSide::Right => {
                assert_eq!(rest.rect.x, 46.0 + LIST_WIDTH_DIP - 178.0);
                assert!((rest.rect.x - (pin.x + pin.w) - 8.0).abs() < 0.01);
            }
        }
        assert_eq!(frame.search_icon_rect, Some(search));
        assert_eq!(frame.pin_icon_rect, Some(pin));
        assert_eq!(frame.hit_test(rest.rect.x + 2.0, rest.rect.y + 2.0), HitTarget::MusicStrip);

        frame.apply_music_strip(true, true, true);
        let expanded = frame.music_strip.as_ref().expect("expanded strip").clone();
        assert_eq!(expanded.rect.w, 256.0);
        assert_eq!(expanded.rect.h, 52.0);
        assert_eq!(expanded.rect.x, frame.list_x);
        assert_eq!(expanded.rect.y, (rest.rect.y + 34.0 - 52.0).max(12.0));
        assert!(frame.search_icon_rect.is_none());
        assert!(frame.pin_icon_rect.is_none());
        assert_eq!(frame.hit_test(expanded.prev_btn.x + 8.0, expanded.prev_btn.y + 8.0), HitTarget::MusicPrev);
        assert_eq!(frame.hit_test(expanded.play_pause_btn.x + 8.0, expanded.play_pause_btn.y + 8.0), HitTarget::MusicPlayPause);
        assert_eq!(frame.hit_test(expanded.next_btn.x + 8.0, expanded.next_btn.y + 8.0), HitTarget::MusicNext);
        assert_eq!(frame.hit_test(expanded.cover_rect.x + 8.0, expanded.cover_rect.y + 8.0), HitTarget::MusicStrip);
    }
}

#[test]
fn music_strip_top_taskbar_clamp_stays_clear_of_first_row_across_heights() {
    let apps = vec!["a1".to_string(), "a2".to_string(), "a3".to_string()];
    for height in [768.0_f32, 900.0, 1200.0, 1440.0] {
        for expanded in [false, true] {
            let mut frame = LayoutFrame::compute(360.0, height, PanelSide::Left, 0, false, 0.0, &apps, &[], 0.0, None, false, false);
            frame.apply_music_strip(true, expanded, true);
            frame.clamp_vertical_safe_insets(32.0, 0.0);
            let music = frame.music_strip.as_ref().expect("music strip");
            assert!(music.rect.y >= 12.0 - 1e-3);
            let first_row_y = frame.rows.first().expect("row").rect.y;
            assert!(
                music.rect.y + music.rect.h + 8.0 <= first_row_y + 1e-2,
                "overlap at h={height} expanded={expanded}: music_bottom={} row_y={first_row_y}",
                music.rect.y + music.rect.h
            );
        }
    }
}

#[test]
fn music_strip_expanded_top_taskbar_48_does_not_collide_with_taskbar_or_clip() {
    let apps = vec!["a1".to_string(), "a2".to_string(), "a3".to_string()];
    for height in [768.0_f32, 900.0, 1200.0, 1440.0] {
        let mut frame = LayoutFrame::compute(
            360.0,
            height,
            PanelSide::Left,
            0,
            false,
            0.0,
            &apps,
            &[],
            0.0,
            None,
            false,
            false,
        );
        frame.apply_music_strip(true, true, true);
        frame.clamp_vertical_safe_insets(48.0, 0.0);
        let music = frame.music_strip.as_ref().expect("expanded music strip");
        assert!(
            music.rect.y >= 56.0 - 1e-3,
            "expanded music strip intrudes top taskbar at h={height}: y={}",
            music.rect.y
        );
        assert!(
            frame.list_clip_rect.y + 4.0 >= music.rect.y + music.rect.h + 8.0 - 1e-3,
            "list clip overlaps music strip at h={height}: clip_top={} music_bottom_gap={}",
            frame.list_clip_rect.y + 4.0,
            music.rect.y + music.rect.h + 8.0
        );
        let overshot = music.animated_rect(1.08);
        assert!(
            overshot.y >= 56.0 - 1e-3,
            "overshot music strip intrudes top taskbar at h={height}: y={}",
            overshot.y
        );
        assert!(overshot.w > music.expanded_rect.w && overshot.h > music.expanded_rect.h);
    }
}
