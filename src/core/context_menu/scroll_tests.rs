use super::*;

fn custom_26_item_app() -> ContextMenuTarget {
    ContextMenuTarget::App {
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
            .map(|i| AppGroupMenuEntry {
                id: format!("g{i}"),
                name: format!("Group{i}"),
                contains_app: i == 1,
            })
            .collect(),
    }
}

fn tall_menu(canvas_h: f32, work_top: f32, work_bottom: f32) -> ContextMenuState {
    ContextMenuState::open_in_work_area(
        custom_26_item_app(),
        300.0,
        canvas_h - 30.0,
        1280.0,
        canvas_h,
        work_top,
        work_bottom,
        UiLang::ZhCn,
    )
}

#[test]
fn open_keeps_legacy_signature_and_matches_work_area_open_with_zero_insets() {
    let legacy = ContextMenuState::open(custom_26_item_app(), 340.0, 780.0, 360.0, 800.0, UiLang::ZhCn);
    let explicit = ContextMenuState::open_in_work_area(
        custom_26_item_app(),
        340.0,
        780.0,
        360.0,
        800.0,
        0.0,
        0.0,
        UiLang::ZhCn,
    );
    assert_eq!(legacy.panel_rect, explicit.panel_rect);
    assert_eq!(legacy.viewport_rect, explicit.viewport_rect);
    assert_eq!(legacy.max_scroll, explicit.max_scroll);
    assert_eq!(legacy.scroll_offset, 0.0);
}

#[test]
fn overflow_26_item_menu_clamps_inside_work_area_and_scrolls_hit_test() {
    assert_eq!(
        tall_menu(720.0, 0.0, 48.0).items.len(),
        26,
        "fixture 应为精确 26 项自定义应用菜单"
    );
    // (canvas_h, work_top, work_bottom)：720p@100% 底任务栏、720p 顶任务栏、2560x1600@200% (800 DIP + 48 DIP)
    for (canvas_h, work_top, work_bottom) in [
        (720.0, 0.0, 48.0),
        (720.0, 48.0, 0.0),
        (800.0, 0.0, 48.0),
    ] {
        let mut m = tall_menu(canvas_h, work_top, work_bottom);
        let safe_top = work_top + CANVAS_MARGIN_DIP;
        let safe_bottom = canvas_h - work_bottom - CANVAS_MARGIN_DIP;
        assert!(
            m.panel_rect.y >= safe_top - 1e-4,
            "菜单顶部越界: y={} safe_top={safe_top}",
            m.panel_rect.y
        );
        assert!(
            m.panel_rect.y + m.panel_rect.h <= safe_bottom + 1e-4,
            "菜单底部越界被任务栏裁切: bottom={} safe_bottom={safe_bottom}",
            m.panel_rect.y + m.panel_rect.h
        );
        assert!(m.max_scroll > 0.0, "26 项菜单在 {canvas_h} DIP 下必须产生滚动");
        assert_eq!(m.scroll_offset, 0.0);
        assert!((m.viewport_rect.y - (m.panel_rect.y + MENU_PADDING_DIP)).abs() < 1e-4);
        assert!(
            (m.viewport_rect.y + m.viewport_rect.h - (m.panel_rect.y + m.panel_rect.h - MENU_PADDING_DIP))
                .abs()
                < 1e-4
        );

        let thumb = m.scrollbar_thumb_rect().expect("可滚动时必须有滑块");
        assert!((thumb.w - 3.0).abs() < 1e-4);
        assert!(thumb.h >= 24.0 - 1e-4);
        assert!(thumb.x >= m.panel_rect.x && thumb.x + thumb.w <= m.panel_rect.x + m.panel_rect.w);
        assert!(thumb.y >= m.panel_rect.y && thumb.y + thumb.h <= m.panel_rect.y + m.panel_rect.h);

        // 未滚动时末尾项完全不可命中（即便点在卡片底部内边距/末项 visual rect 中心也返回 None）
        let last = m.items.len() - 1;
        let last_visual = m.item_visual_rect(last).unwrap();
        assert!(last_visual.y > m.viewport_rect.y + m.viewport_rect.h);
        assert_eq!(
            m.hit_test_index(last_visual.x + last_visual.w * 0.5, last_visual.y + last_visual.h * 0.5),
            None
        );
        assert_ne!(
            m.hit_test_index(m.viewport_rect.x + 20.0, m.viewport_rect.y + m.viewport_rect.h - 1.0),
            Some(last)
        );

        // 滚到底：scroll_offset 夹紧到 max_scroll，末尾项在 viewport 内精准命中
        assert!(m.scroll_by(m.max_scroll + 500.0));
        assert!((m.scroll_offset - m.max_scroll).abs() < 1e-4);
        assert!(!m.scroll_by(64.0), "已在底部继续下滚不变化");
        let last_visual_bottom = m.item_visual_rect(last).unwrap();
        let lcx = last_visual_bottom.x + last_visual_bottom.w * 0.5;
        let lcy = last_visual_bottom.y + last_visual_bottom.h * 0.5;
        assert!(m.viewport_rect.contains(lcx, lcy));
        assert_eq!(m.hit_test_index(lcx, lcy), Some(last));

        // viewport 外不可命中（含 panel 内边距带、viewport 上方与下方）
        assert_eq!(m.hit_test_index(lcx, m.viewport_rect.y - 1.0), None);
        assert_eq!(
            m.hit_test_index(lcx, m.viewport_rect.y + m.viewport_rect.h + 1.0),
            None
        );
        assert_eq!(
            m.hit_test_index(lcx, m.panel_rect.y + MENU_PADDING_DIP * 0.5),
            None
        );
        // 滚到最底后第 0 项已滚出 viewport 上方，不可误点
        let r0 = m.item_visual_rect(0).unwrap();
        assert!(r0.y + r0.h <= m.viewport_rect.y);
        assert_ne!(
            m.hit_test_index(r0.x + 10.0, (r0.y + r0.h * 0.5).max(m.viewport_rect.y - 1.0)),
            Some(0)
        );

        // 分隔线 visual y 同步随 scroll_offset 平移
        let sep_base = m.separator_ys[0];
        assert!((m.separator_visual_y(sep_base) - (sep_base - m.max_scroll)).abs() < 1e-4);

        assert!(m.scroll_by(-1e6));
        assert_eq!(m.scroll_offset, 0.0);
        let thumb_top = m.scrollbar_thumb_rect().unwrap();
        assert!((thumb_top.y - m.viewport_rect.y).abs() < 1e-4);
    }

    // 不可滚动时无滑块
    let short = ContextMenuState::open(
        ContextMenuTarget::Blank { is_desktop_only: false, panel_pinned: false },
        40.0,
        100.0,
        360.0,
        900.0,
        UiLang::ZhCn,
    );
    assert_eq!(short.max_scroll, 0.0);
    assert!(short.scrollbar_thumb_rect().is_none());
}

#[test]
fn keyboard_selection_navigation_and_ensure_visible_state_machine() {
    let mut m = tall_menu(720.0, 0.0, 48.0);
    assert_eq!(m.hovered_index, None);

    // None 时下移选 0，上移选末项
    assert!(m.move_selection(1));
    assert_eq!(m.hovered_index, Some(0));
    assert!((m.scroll_offset - 0.0).abs() < 1e-4);

    assert!(m.move_selection(-1));
    assert_eq!(m.hovered_index, Some(25), "第 0 项上移环绕到末项");
    let last_r = m.item_visual_rect(25).unwrap();
    assert!(last_r.y >= m.viewport_rect.y - 1e-4);
    assert!(last_r.y + last_r.h <= m.viewport_rect.y + m.viewport_rect.h + 1e-4);

    assert!(m.move_selection(1));
    assert_eq!(m.hovered_index, Some(0), "末项下移环绕回第 0 项并滚回顶部");
    assert!((m.scroll_offset - 0.0).abs() < 1e-4);

    let mut fresh_up = tall_menu(720.0, 0.0, 48.0);
    assert!(fresh_up.move_selection(-1));
    assert_eq!(fresh_up.hovered_index, Some(25));

    // Home / End 与自动滚入可视区
    assert!(m.select_edge(true));
    assert_eq!(m.hovered_index, Some(25));
    assert!((m.scroll_offset - m.max_scroll).abs() < 1e-4);
    assert!(m.select_edge(false));
    assert_eq!(m.hovered_index, Some(0));
    assert_eq!(m.scroll_offset, 0.0);

    // 选中中间靠下项触发向下滚动，再次 ensure 不重复滚动
    assert!(m.ensure_index_visible(20));
    let s20 = m.scroll_offset;
    assert!(s20 > 0.0);
    assert!(!m.ensure_index_visible(20), "已完全可见时 ensure 返回 false");
    assert_eq!(m.scroll_offset, s20);
    assert!(!m.ensure_index_visible(999), "越界下标安全返回 false");

    // 鼠标悬停在 padding/分隔线且滚出后不残留误命中由 update_hover 同步
    m.hovered_index = Some(25);
    let _ = m.update_hover(m.panel_rect.x + 2.0, m.panel_rect.y + 1.0);
    assert_eq!(m.hovered_index, None);

    // 空菜单不 panic
    let mut empty = m.clone();
    empty.items.clear();
    assert!(!empty.move_selection(1));
    assert!(!empty.select_edge(false));
}

fn actions_of(target: &ContextMenuTarget, lang: UiLang) -> Vec<ContextMenuAction> {
    ContextMenuState::open(target.clone(), 40.0, 40.0, 360.0, 900.0, lang)
        .items
        .into_iter()
        .map(|i| i.action)
        .collect()
}

fn pos_of(actions: &[ContextMenuAction], want: ContextMenuAction) -> usize {
    actions.iter().position(|a| *a == want).unwrap_or_else(|| panic!("缺少 {want:?} in {actions:?}"))
}

#[test]
fn ia_custom_properties_order_fav_folder_dedup_group_check_and_blank_entries() {
    // 1. 自定义应用 Properties 在 RemoveCustom 之前，红字下无普通项压顶
    let custom = custom_26_item_app();
    let actions = actions_of(&custom, UiLang::ZhCn);
    let prop = pos_of(&actions, ContextMenuAction::Properties);
    assert_eq!(actions[prop - 2], ContextMenuAction::RevealInExplorer);
    assert_eq!(actions[prop - 1], ContextMenuAction::CopyPath);
    assert_eq!(actions[prop + 1], ContextMenuAction::RemoveCustom);
    assert_eq!(actions[prop + 2], ContextMenuAction::MoreSystemOptions);
    let m_custom = ContextMenuState::open(custom.clone(), 40.0, 40.0, 360.0, 900.0, UiLang::ZhCn);
    assert!(m_custom.items[prop].separator_before && !m_custom.items[prop].destructive);
    assert!(!m_custom.items[prop + 1].separator_before && m_custom.items[prop + 1].destructive);
    assert!(m_custom.items[prop + 2].separator_before);

    // 2. 收藏第 2 项 / 倒数第 2 项边界去重
    let fav_with_flags = |top: bool, bottom: bool| ContextMenuTarget::App {
        name: "Pro Tool".to_string(),
        target: r"C:\Tools\ProTool.exe".to_string(),
        is_favorite: true,
        can_move_fav_up: true,
        can_move_fav_down: true,
        can_move_fav_top: top,
        can_move_fav_bottom: bottom,
        is_custom: true,
        is_uwp: false,
        can_run_as_admin: true,
        show_open_new_instance: true,
        has_custom_icon: false,
        has_working_dir: true,
        app_groups: Vec::new(),
    };
    let fav_second = fav_with_flags(false, true);
    let a_second = actions_of(&fav_second, UiLang::ZhCn);
    assert!(a_second.contains(&ContextMenuAction::MoveFavoriteUp));
    assert!(!a_second.contains(&ContextMenuAction::MoveFavoriteToTop));
    assert!(a_second.contains(&ContextMenuAction::MoveFavoriteDown));
    assert!(a_second.contains(&ContextMenuAction::MoveFavoriteToBottom));

    let fav_penultimate = fav_with_flags(true, false);
    let a_pen = actions_of(&fav_penultimate, UiLang::ZhCn);
    assert!(a_pen.contains(&ContextMenuAction::MoveFavoriteUp));
    assert!(a_pen.contains(&ContextMenuAction::MoveFavoriteToTop));
    assert!(a_pen.contains(&ContextMenuAction::MoveFavoriteDown));
    assert!(!a_pen.contains(&ContextMenuAction::MoveFavoriteToBottom));

    // 3. 文件夹第 2 项 / 倒数第 2 项边界去重
    let folder_with_flags = |top: bool, bottom: bool| ContextMenuTarget::Folder {
        id: "f2".to_string(),
        name: "Second".to_string(),
        path: Some(r"D:\Second".to_string()),
        sort_by: FolderSort::Name,
        can_move_up: true,
        can_move_down: true,
        can_move_top: top,
        can_move_bottom: bottom,
    };
    let folder_second = folder_with_flags(false, true);
    let fa_second = actions_of(&folder_second, UiLang::ZhCn);
    assert!(fa_second.contains(&ContextMenuAction::MoveFolderUp));
    assert!(!fa_second.contains(&ContextMenuAction::MoveFolderToTop));
    assert!(fa_second.contains(&ContextMenuAction::MoveFolderDown));
    assert!(fa_second.contains(&ContextMenuAction::MoveFolderToBottom));

    let folder_pen = folder_with_flags(true, false);
    let fa_pen = actions_of(&folder_pen, UiLang::ZhCn);
    assert!(fa_pen.contains(&ContextMenuAction::MoveFolderToTop));
    assert!(fa_pen.contains(&ContextMenuAction::MoveFolderDown));
    assert!(!fa_pen.contains(&ContextMenuAction::MoveFolderToBottom));

    // 4. 分组项 ✓ 标记与 >6 组 OpenSettingsContent 入口
    let grp_menu_zh = ContextMenuState::open(custom.clone(), 40.0, 40.0, 360.0, 900.0, UiLang::ZhCn);
    assert!(grp_menu_zh.items.iter().any(|i| {
        i.action == ContextMenuAction::ToggleAppGroup(1)
            && i.label.starts_with("✓ 移出分组: ")
    }));
    assert!(grp_menu_zh.items.iter().any(|i| {
        i.action == ContextMenuAction::ToggleAppGroup(0)
            && i.label.starts_with("加入分组: ")
            && !i.label.starts_with('✓')
    }));
    assert!(!grp_menu_zh.items.iter().any(|i| i.action == ContextMenuAction::OpenSettingsContent));

    let mut many_groups = custom.clone();
    if let ContextMenuTarget::App { app_groups, .. } = &mut many_groups {
        for i in 6..9 {
            app_groups.push(AppGroupMenuEntry {
                id: format!("g{i}"),
                name: format!("VeryLongGroupName{i}"),
                contains_app: i == 7,
            });
        }
    }
    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let mg = ContextMenuState::open(many_groups.clone(), 40.0, 40.0, 360.0, 900.0, lang);
        let m_act: Vec<ContextMenuAction> = mg.items.iter().map(|i| i.action).collect();
        assert_eq!(mg.items.len(), m_act.len());
        let create = pos_of(&m_act, ContextMenuAction::CreateAppGroup);
        let manage_all = pos_of(&m_act, ContextMenuAction::OpenSettingsContent);
        assert_eq!(manage_all, create + 1, "管理更多分组必须紧跟新建分组并加入之后");
        let expected_label = if lang == UiLang::ZhCn { "管理更多分组..." } else { "Manage all groups..." };
        assert_eq!(mg.items[manage_all].label, expected_label);
        for item in &mg.items {
            if item.action == ContextMenuAction::OpenSettingsContent {
                assert!(!item.separator_before && !item.destructive);
            }
            if lang == UiLang::EnUs {
                assert!(item.label.chars().count() <= 24, "too long: {}", item.label);
                assert!(!item.label.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)));
            }
            if let ContextMenuAction::ToggleAppGroup(_) = item.action {
                if item.label.contains("移出") || item.label.contains("Remove") {
                    assert!(item.label.starts_with('✓'));
                }
            }
        }
    }

    // 5. Blank 新入口位置
    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let blank = ContextMenuTarget::Blank { is_desktop_only: false, panel_pinned: false };
        let bm = ContextMenuState::open(blank, 40.0, 40.0, 360.0, 900.0, lang);
        let ba: Vec<ContextMenuAction> = bm.items.iter().map(|i| i.action).collect();
        let link = pos_of(&ba, ContextMenuAction::AddCustomLink);
        assert_eq!(ba[link - 1], ContextMenuAction::AddShortcutToPanel);
        assert_eq!(ba[link + 1], ContextMenuAction::AddFolder);
        assert_eq!(bm.items[link].label, if lang == UiLang::ZhCn { "添加链接..." } else { "Add link..." });

        let settings = pos_of(&ba, ContextMenuAction::OpenSettings);
        assert_eq!(ba[settings - 1], ContextMenuAction::ShowShortcutHelp);
        assert_eq!(ba[settings + 1], ContextMenuAction::HidePanel);
        assert_eq!(bm.items[settings].label, if lang == UiLang::ZhCn { "设置..." } else { "Settings..." });
        assert!(bm.items[settings + 1].separator_before, "收起面板前仍保留分隔线");
    }
}

#[test]
fn popover_file_builder_respects_new_instance_and_admin_flags() {
    let make = |admin: bool, new_inst: bool, group: Option<&str>| ContextMenuTarget::PopoverFile {
        name: "Tool".to_string(),
        path: r"C:\Tools\Tool.exe".to_string(),
        is_dir: false,
        is_favorite: false,
        parent_app_group_id: group.map(str::to_string),
        can_run_as_admin: admin,
        show_open_new_instance: new_inst,
    };
    let with_both = make(true, true, Some("grp1"));
    let m = ContextMenuState::open(with_both, 40.0, 40.0, 360.0, 900.0, UiLang::ZhCn);
    assert_eq!(m.items[0].action, ContextMenuAction::Open);
    assert_eq!(m.items[1].action, ContextMenuAction::OpenNewInstance);
    assert_eq!(m.items[2].action, ContextMenuAction::RunAsAdmin);

    let admin_only = actions_of(&make(true, false, Some("grp1")), UiLang::ZhCn);
    assert!(admin_only.contains(&ContextMenuAction::RunAsAdmin));
    assert!(!admin_only.contains(&ContextMenuAction::OpenNewInstance));

    for (a, n, g) in [(false, false, Some("grp1")), (false, false, None)] {
        let acts = actions_of(&make(a, n, g), UiLang::ZhCn);
        if !a {
            assert!(!acts.contains(&ContextMenuAction::RunAsAdmin));
        }
        if !n {
            assert!(!acts.contains(&ContextMenuAction::OpenNewInstance));
        }
    }
}

#[test]
fn anchor_in_last_margin_band_opens_downward_without_early_flip() {
    let (canvas_w, canvas_h, work_top, work_bottom) = (360.0, 900.0, 0.0, 48.0);
    let safe_bottom = canvas_h - work_bottom - CANVAS_MARGIN_DIP;
    let target = ContextMenuTarget::Blank {
        is_desktop_only: false,
        panel_pinned: false,
    };
    let reference = ContextMenuState::open_in_work_area(
        target.clone(),
        40.0,
        40.0,
        canvas_w,
        canvas_h,
        work_top,
        work_bottom,
        UiLang::ZhCn,
    );
    let menu_h = reference.panel_rect.h;
    // 确保参考菜单自然高度未夹紧，使锚点落在 [min_y, max_y] 内不受二次夹紧影响
    assert!(menu_h < safe_bottom - (work_top + CANVAS_MARGIN_DIP));

    for gap_to_safe_bottom in [CANVAS_MARGIN_DIP - 0.01, 4.0, 0.5, 0.0] {
        let anchor_y = safe_bottom - menu_h - gap_to_safe_bottom;
        assert!(
            anchor_y + menu_h > safe_bottom - CANVAS_MARGIN_DIP
                && anchor_y + menu_h <= safe_bottom + 1e-4
        );
        let m = ContextMenuState::open_in_work_area(
            target.clone(),
            40.0,
            anchor_y,
            canvas_w,
            canvas_h,
            work_top,
            work_bottom,
            UiLang::ZhCn,
        );
        assert!(
            (m.panel_rect.y - anchor_y).abs() < 1e-4,
            "gap={gap_to_safe_bottom} 应向下展开 y={anchor_y}，实际 y={}（提前上翻）",
            m.panel_rect.y
        );
        assert!(m.panel_rect.y + m.panel_rect.h <= safe_bottom + 1e-4);
    }
}
