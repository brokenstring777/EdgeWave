use super::*;

#[test]
fn menu_clamps_inside_narrow_canvas_bounds() {
    let target = ContextMenuTarget::App {
        name: "微信".to_string(),
        target: r"C:\Users\Public\Desktop\微信.lnk".to_string(),
        is_favorite: true,
        can_move_fav_up: false,
        can_move_fav_down: true,
        can_move_fav_top: false,
        can_move_fav_bottom: false,
        is_custom: false,
        is_uwp: false,
        can_run_as_admin: true,
        show_open_new_instance: false,
        has_custom_icon: false,
        has_working_dir: false,
        app_groups: Vec::new(),
    };
    let m = ContextMenuState::open(target, 340.0, 780.0, 360.0, 800.0, UiLang::ZhCn);
    assert!(m.panel_rect.x >= CANVAS_MARGIN_DIP);
    assert!(m.panel_rect.y >= CANVAS_MARGIN_DIP);
    assert!(m.panel_rect.x + m.panel_rect.w <= 360.0 - CANVAS_MARGIN_DIP + 0.5);
    assert!(m.panel_rect.y + m.panel_rect.h <= 800.0 - CANVAS_MARGIN_DIP + 0.5);
    assert_eq!(
        m.items.last().map(|i| i.action),
        Some(ContextMenuAction::MoreSystemOptions)
    );
    assert!(m
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::MoveFavoriteDown));
    assert!(!m
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::MoveFavoriteUp));
    assert!(m
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::HideApp
            && i.label == "从 EdgeWave 隐藏"
            && !i.destructive));
    assert!(!m
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::MoveToRecycleBin));
}

#[test]
fn custom_app_does_not_offer_recycle_bin_deletion() {
    let target = ContextMenuTarget::App {
        name: "便携工具".to_string(),
        target: r"D:\Tools\app.exe".to_string(),
        is_favorite: false,
        can_move_fav_up: false,
        can_move_fav_down: false,
        can_move_fav_top: false,
        can_move_fav_bottom: false,
        is_custom: true,
        is_uwp: false,
        can_run_as_admin: true,
        show_open_new_instance: false,
        has_custom_icon: false,
        has_working_dir: false,
        app_groups: Vec::new(),
    };
    let m = ContextMenuState::open(target, 100.0, 200.0, 360.0, 800.0, UiLang::ZhCn);
    assert!(m
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::RemoveCustom));
    assert!(!m
        .items
        .iter()
        .any(|i| matches!(
            i.action,
            ContextMenuAction::MoveToRecycleBin | ContextMenuAction::HideApp
        )));
}

#[test]
fn uwp_menu_omits_filesystem_only_actions() {
    let target = ContextMenuTarget::App {
        name: "计算器".to_string(),
        target: r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".to_string(),
        is_favorite: false,
        can_move_fav_up: false,
        can_move_fav_down: false,
        can_move_fav_top: false,
        can_move_fav_bottom: false,
        is_custom: false,
        is_uwp: true,
        can_run_as_admin: false,
        show_open_new_instance: false,
        has_custom_icon: false,
        has_working_dir: false,
        app_groups: Vec::new(),
    };
    let m = ContextMenuState::open(target, 100.0, 200.0, 360.0, 800.0, UiLang::ZhCn);
    assert!(!m
        .items
        .iter()
        .any(|i| matches!(
            i.action,
            ContextMenuAction::RevealInExplorer
                | ContextMenuAction::Properties
                | ContextMenuAction::MoveToRecycleBin
        )));
    assert!(m.items.iter().any(|i| i.action == ContextMenuAction::Open));
    assert!(m
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::ToggleFavorite));
    assert!(m
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::HideApp));
}

#[test]
fn folder_menu_exposes_custom_management_and_safe_remove() {
    let target = ContextMenuTarget::Folder {
        id: "f1".to_string(),
        name: "下载".to_string(),
        path: Some(r"C:\Users\Test\Downloads".to_string()),
        sort_by: FolderSort::Modified,
        can_move_up: false,
        can_move_down: true,
        can_move_top: false,
        can_move_bottom: false,
    };
    let m = ContextMenuState::open(target, 120.0, 300.0, 360.0, 800.0, UiLang::ZhCn);
    assert!(m.items.iter().any(|i| i.action == ContextMenuAction::RenameFolder && i.label == "重命名文件夹..."));
    assert!(!m
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::LaunchAppGroup));
    assert!(!m
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::ManageGroupMembers));
    assert!(m
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::ToggleFolderSort && i.label == "按名称排序"));
    assert!(m.items.iter().any(|i| i.action == ContextMenuAction::AddFolder));
    assert!(m.items.iter().any(|i| i.action == ContextMenuAction::RemoveFolder && i.label == "从 ★ 移除此文件夹"));
    assert!(m.items.iter().any(|i| i.action == ContextMenuAction::MoveFolderDown));
    assert!(!m.items.iter().any(|i| i.action == ContextMenuAction::MoveFolderUp));
    assert!(!m
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::MoveToRecycleBin));

    let by_name = ContextMenuTarget::Folder {
        id: "f1".to_string(),
        name: "下载".to_string(),
        path: Some(r"C:\Users\Test\Downloads".to_string()),
        sort_by: FolderSort::Name,
        can_move_up: true,
        can_move_down: false,
        can_move_top: false,
        can_move_bottom: false,
    };
    let m2 = ContextMenuState::open(by_name, 120.0, 300.0, 360.0, 800.0, UiLang::ZhCn);
    assert!(m2
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::ToggleFolderSort
            && i.label == "按修改时间排序"));

    // 虚拟分组（无 path）：文案明确使用“分组”，且提供“管理成员...”、隐藏排序切换
    let virtual_grp = ContextMenuTarget::Folder {
        id: "g1".to_string(),
        name: "常用".to_string(),
        path: None,
        sort_by: FolderSort::Modified,
        can_move_up: false,
        can_move_down: false,
        can_move_top: false,
        can_move_bottom: false,
    };
    let m3 = ContextMenuState::open(virtual_grp.clone(), 120.0, 300.0, 360.0, 800.0, UiLang::ZhCn);
    assert_eq!(m3.items[0].action, ContextMenuAction::LaunchAppGroup);
    assert_eq!(m3.items[0].label, "一键启动全部应用");
    assert_eq!(m3.items[1].action, ContextMenuAction::ManageGroupMembers);
    assert_eq!(m3.items[1].label, "管理成员...");
    assert!(m3.items.iter().any(|i| i.action == ContextMenuAction::RenameFolder && i.label == "重命名分组..."));
    assert!(m3.items.iter().any(|i| i.action == ContextMenuAction::RemoveFolder && i.label == "从 ★ 移除此分组"));
    assert!(!m3
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::ToggleFolderSort));

    let m3_en = ContextMenuState::open(virtual_grp, 120.0, 300.0, 360.0, 800.0, UiLang::EnUs);
    assert_eq!(m3_en.items[0].action, ContextMenuAction::LaunchAppGroup);
    assert_eq!(m3_en.items[0].label, "Launch All Apps");
    assert_eq!(m3_en.items[1].action, ContextMenuAction::ManageGroupMembers);
    assert_eq!(m3_en.items[1].label, "Manage members...");
    assert!(m3_en.items.iter().any(|i| i.action == ContextMenuAction::RenameFolder && i.label == "Rename group..."));
    assert!(m3_en.items.iter().any(|i| i.action == ContextMenuAction::RemoveFolder && i.label == "Remove ★ group"));
}

#[test]
fn blank_menu_distinguishes_desktop_and_apps_refresh_labels() {
    let zh_desktop = ContextMenuState::open(
        ContextMenuTarget::Blank { is_desktop_only: true, panel_pinned: false },
        40.0, 100.0, 360.0, 800.0, UiLang::ZhCn,
    );
    let zh_apps = ContextMenuState::open(
        ContextMenuTarget::Blank { is_desktop_only: false, panel_pinned: false },
        40.0, 100.0, 360.0, 800.0, UiLang::ZhCn,
    );
    let en_desktop = ContextMenuState::open(
        ContextMenuTarget::Blank { is_desktop_only: true, panel_pinned: false },
        40.0, 100.0, 360.0, 800.0, UiLang::EnUs,
    );
    let en_apps = ContextMenuState::open(
        ContextMenuTarget::Blank { is_desktop_only: false, panel_pinned: false },
        40.0, 100.0, 360.0, 800.0, UiLang::EnUs,
    );
    assert!(zh_desktop.items.iter().any(|i| i.action == ContextMenuAction::Rescan && i.label == "刷新桌面图标"));
    assert!(zh_apps.items.iter().any(|i| i.action == ContextMenuAction::Rescan && i.label == "刷新应用列表"));
    assert!(en_desktop.items.iter().any(|i| i.action == ContextMenuAction::Rescan && i.label == "Refresh desktop icons"));
    assert!(en_apps.items.iter().any(|i| i.action == ContextMenuAction::Rescan && i.label == "Refresh app list"));
}

#[test]
fn hit_test_matches_exact_menu_row() {
    let m = ContextMenuState::open(
        ContextMenuTarget::Blank { is_desktop_only: true, panel_pinned: false },
        40.0,
        100.0,
        360.0,
        800.0,
        UiLang::ZhCn,
    );
    let r0 = m.item_rects[0];
    assert_eq!(m.hit_test_index(r0.x + 12.0, r0.y + 10.0), Some(0));
    assert_eq!(m.hit_test_index(0.0, 0.0), None);
}

#[test]
fn english_app_menu_uses_localized_labels() {
    let target = ContextMenuTarget::App {
        name: "微信".to_string(),
        target: r"C:\Users\Public\Desktop\微信.lnk".to_string(),
        is_favorite: true,
        can_move_fav_up: true,
        can_move_fav_down: true,
        can_move_fav_top: true,
        can_move_fav_bottom: true,
        is_custom: false,
        is_uwp: false,
        can_run_as_admin: true,
        show_open_new_instance: false,
        has_custom_icon: false,
        has_working_dir: false,
        app_groups: vec![
            AppGroupMenuEntry {
                id: "g1".to_string(),
                name: "Work".to_string(),
                contains_app: false,
            },
            AppGroupMenuEntry {
                id: "g2".to_string(),
                name: "Chat".to_string(),
                contains_app: true,
            },
        ],
    };
    let en = ContextMenuState::open(target.clone(), 100.0, 200.0, 360.0, 800.0, UiLang::EnUs);
    assert_eq!(en.items[0].label, "Open");
    let expected = [
        (ContextMenuAction::RunAsAdmin, "Run as administrator"),
        (ContextMenuAction::ToggleFavorite, "Remove from ★ Favorites"),
        (ContextMenuAction::MoveFavoriteUp, "Move favorite up"),
        (ContextMenuAction::MoveFavoriteToTop, "Move favorite to top"),
        (ContextMenuAction::MoveFavoriteDown, "Move favorite down"),
        (ContextMenuAction::MoveFavoriteToBottom, "Move favorite to bottom"),
        (ContextMenuAction::ToggleAppGroup(0), "Add to: Work"),
        (ContextMenuAction::ToggleAppGroup(1), "✓ Remove: Chat"),
        (ContextMenuAction::CreateAppGroup, "New group with app..."),
        (ContextMenuAction::RevealInExplorer, "Open file location"),
        (ContextMenuAction::CopyPath, "Copy path"),
        (ContextMenuAction::Properties, "Properties"),
        (ContextMenuAction::HideApp, "Hide from EdgeWave"),
        (ContextMenuAction::MoreSystemOptions, "More system options"),
    ];
    for (action, label) in expected {
        assert!(
            en.items.iter().any(|i| i.action == action && i.label == label),
            "missing English label {label}"
        );
    }
    let zh = ContextMenuState::open(target, 100.0, 200.0, 360.0, 800.0, UiLang::ZhCn);
    assert!(zh
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::HideApp && i.label == "从 EdgeWave 隐藏"));
}

#[test]
fn english_all_menu_variants_fit_without_cjk_or_overflow() {
    let targets = vec![
        ContextMenuTarget::App {
            name: "微信".to_string(),
            target: r"C:\Users\Public\Desktop\微信.lnk".to_string(),
            is_favorite: false,
            can_move_fav_up: false,
            can_move_fav_down: false,
            can_move_fav_top: false,
            can_move_fav_bottom: false,
            is_custom: false,
            is_uwp: false,
            can_run_as_admin: true,
            show_open_new_instance: false,
            has_custom_icon: false,
            has_working_dir: false,
            app_groups: vec![AppGroupMenuEntry {
                id: "g1".to_string(),
                name: "VeryLongProductivityGroup".to_string(),
                contains_app: false,
            }],
        },
        ContextMenuTarget::App {
            name: "计算器".to_string(),
            target: r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".to_string(),
            is_favorite: true,
            can_move_fav_up: true,
            can_move_fav_down: true,
            can_move_fav_top: false,
            can_move_fav_bottom: false,
            is_custom: true,
            is_uwp: true,
            can_run_as_admin: false,
            show_open_new_instance: false,
            has_custom_icon: false,
            has_working_dir: false,
            app_groups: vec![AppGroupMenuEntry {
                id: "g2".to_string(),
                name: "Utilities".to_string(),
                contains_app: true,
            }],
        },
        ContextMenuTarget::App {
            name: "Docs".to_string(),
            target: "https://example.com/a?x=1".to_string(),
            is_favorite: false,
            can_move_fav_up: false,
            can_move_fav_down: false,
            can_move_fav_top: false,
            can_move_fav_bottom: false,
            is_custom: true,
            is_uwp: false,
            can_run_as_admin: false,
            show_open_new_instance: false,
            has_custom_icon: false,
            has_working_dir: false,
            app_groups: vec![AppGroupMenuEntry {
                id: "g3".to_string(),
                name: "Work".to_string(),
                contains_app: false,
            }],
        },
        ContextMenuTarget::PopoverFile {
            name: "子目录".to_string(),
            path: r"C:\Users\Test\Downloads\子目录".to_string(),
            is_dir: true,
            is_favorite: false,
            parent_app_group_id: None,
            can_run_as_admin: false,
            show_open_new_instance: false,
        },
        ContextMenuTarget::PopoverFile {
            name: "报告.docx".to_string(),
            path: r"C:\Users\Test\Downloads\报告.docx".to_string(),
            is_dir: false,
            is_favorite: true,
            parent_app_group_id: Some("g1".to_string()),
            can_run_as_admin: false,
            show_open_new_instance: false,
        },
        ContextMenuTarget::Folder {
            id: "f1".to_string(),
            name: "Downloads".to_string(),
            path: Some(r"C:\Users\Test\Downloads".to_string()),
            sort_by: FolderSort::Modified,
            can_move_up: true,
            can_move_down: true,
            can_move_top: false,
            can_move_bottom: false,
        },
        ContextMenuTarget::Folder {
            id: "g1".to_string(),
            name: "Group".to_string(),
            path: None,
            sort_by: FolderSort::Modified,
            can_move_up: true,
            can_move_down: true,
            can_move_top: false,
            can_move_bottom: false,
        },
        ContextMenuTarget::Blank { is_desktop_only: true, panel_pinned: false },
        ContextMenuTarget::Blank { is_desktop_only: false, panel_pinned: true },
    ];
    for target in targets {
        let m = ContextMenuState::open(target, 100.0, 200.0, 360.0, 800.0, UiLang::EnUs);
        assert!((m.panel_rect.w - MENU_WIDTH_DIP).abs() < 0.01);
        for item in &m.items {
            assert!(
                !item
                    .label
                    .chars()
                    .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
                "unexpected CJK in English label: {}",
                item.label
            );
            assert!(
                item.label.chars().count() <= 24,
                "English label too long for compact menu: {} ({} chars)",
                item.label,
                item.label.chars().count()
            );
        }
    }
}

fn make_eight_groups(joined_indices: &[usize]) -> Vec<AppGroupMenuEntry> {
    (0..8)
        .map(|i| AppGroupMenuEntry {
            id: format!("g{}", i + 1),
            name: format!("Group{}", i + 1),
            contains_app: joined_indices.contains(&i),
        })
        .collect()
}

fn toggle_group_actions(menu: &ContextMenuState) -> Vec<(usize, String)> {
    menu.items
        .iter()
        .filter_map(|item| match item.action {
            ContextMenuAction::ToggleAppGroup(idx) => Some((idx, item.label.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn app_menu_with_eight_groups_prioritizes_joined_and_preserves_original_indices() {
    let groups_tail = make_eight_groups(&[6, 7]);
    for is_uwp in [false, true] {
        let target = ContextMenuTarget::App {
            name: if is_uwp { "Calculator" } else { "Editor" }.to_string(),
            target: if is_uwp {
                r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
            } else {
                r"C:\Tools\editor.exe"
            }
            .to_string(),
            is_favorite: false,
            can_move_fav_up: false,
            can_move_fav_down: false,
            can_move_fav_top: false,
            can_move_fav_bottom: false,
            is_custom: false,
            is_uwp,
            can_run_as_admin: !is_uwp,
            show_open_new_instance: false,
            has_custom_icon: false,
            has_working_dir: false,
            app_groups: groups_tail.clone(),
        };
        let menu = ContextMenuState::open(target, 100.0, 200.0, 360.0, 800.0, UiLang::EnUs);
        let actions = toggle_group_actions(&menu);
        assert_eq!(actions.len(), MAX_CONTEXT_APP_GROUPS);
        assert_eq!(
            actions,
            vec![
                (6, "✓ Remove: Group7".to_string()),
                (7, "✓ Remove: Group8".to_string()),
                (0, "Add to: Group1".to_string()),
                (1, "Add to: Group2".to_string()),
                (2, "Add to: Group3".to_string()),
                (3, "Add to: Group4".to_string()),
            ]
        );
        for (orig_idx, _) in actions {
            assert_eq!(groups_tail.get(orig_idx).map(|g| g.id.as_str()), Some(format!("g{}", orig_idx + 1).as_str()));
        }
        assert!(menu
            .items
            .iter()
            .any(|i| i.action == ContextMenuAction::CreateAppGroup));
    }

    // 同时命中 7 个分组（含第 7/8 组）：严格上限 6 项，保留前 6 个已加入项的原始下标
    let groups_multi = make_eight_groups(&[1, 2, 3, 4, 5, 6, 7]);
    let target_multi = ContextMenuTarget::App {
        name: "Browser".to_string(),
        target: r"C:\Tools\browser.exe".to_string(),
        is_favorite: false,
        can_move_fav_up: false,
        can_move_fav_down: false,
        can_move_fav_top: false,
        can_move_fav_bottom: false,
        is_custom: false,
        is_uwp: false,
        can_run_as_admin: true,
        show_open_new_instance: false,
        has_custom_icon: false,
        has_working_dir: false,
        app_groups: groups_multi,
    };
    let menu_multi = ContextMenuState::open(target_multi, 100.0, 200.0, 360.0, 800.0, UiLang::ZhCn);
    let multi_actions = toggle_group_actions(&menu_multi);
    assert_eq!(multi_actions.len(), MAX_CONTEXT_APP_GROUPS);
    assert_eq!(
        multi_actions.iter().map(|(idx, _)| *idx).collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5, 6]
    );
    assert!(multi_actions.iter().all(|(_, label)| label.starts_with("✓ 移出分组: ")));
    assert!(menu_multi
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::CreateAppGroup));
}

#[test]
fn app_menu_offers_search_alias_edit_for_normal_and_uwp_apps() {
    for (is_uwp, name) in [(false, "微信"), (true, "计算器")] {
        let target = ContextMenuTarget::App {
            name: name.to_string(),
            target: "C:/Apps/Tool.exe".to_string(),
            is_favorite: false,
            can_move_fav_up: false,
            can_move_fav_down: false,
            can_move_fav_top: false,
            can_move_fav_bottom: false,
            is_custom: false,
            is_uwp,
            can_run_as_admin: !is_uwp,
            show_open_new_instance: false,
            has_custom_icon: false,
            has_working_dir: false,
            app_groups: Vec::new(),
        };
        let zh = ContextMenuState::open(target.clone(), 100.0, 200.0, 360.0, 800.0, UiLang::ZhCn);
        assert!(zh.items.iter().any(|i| {
            i.action == ContextMenuAction::EditAppAliases && i.label == "设置搜索别名..."
        }));
        let en = ContextMenuState::open(target, 100.0, 200.0, 360.0, 800.0, UiLang::EnUs);
        assert!(en.items.iter().any(|i| {
            i.action == ContextMenuAction::EditAppAliases && i.label == "Edit Search Aliases..."
        }));
        assert!(en
            .items
            .iter()
            .all(|i| i.label.chars().count() <= 24 && !i.label.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))));
    }
}
#[test]
fn app_menu_icon_items_switch_between_restore_and_reextract_for_normal_and_uwp() {
    for (is_uwp, name) in [(false, "微信"), (true, "计算器")] {
        for has_custom_icon in [false, true] {
            let target = ContextMenuTarget::App {
                name: name.to_string(),
                target: r"C:\Apps\Tool.exe".to_string(),
                is_favorite: false,
                can_move_fav_up: false,
                can_move_fav_down: false,
                can_move_fav_top: false,
                can_move_fav_bottom: false,
                is_custom: false,
                is_uwp,
                can_run_as_admin: !is_uwp,
                show_open_new_instance: false,
                has_custom_icon,
                has_working_dir: false,
                app_groups: Vec::new(),
            };
            let zh = ContextMenuState::open(target.clone(), 100.0, 200.0, 360.0, 800.0, UiLang::ZhCn);
            let en = ContextMenuState::open(target, 100.0, 200.0, 360.0, 800.0, UiLang::EnUs);
            for (menu, is_en) in [(&zh, false), (&en, true)] {
                let find = |action| menu.items.iter().find(|i| i.action == action);
                let choose = find(ContextMenuAction::ChooseCustomIcon).expect("choose custom icon");
                assert_eq!(choose.label, if is_en { "Choose Custom Icon..." } else { "自选图标..." });
                if has_custom_icon {
                    let restore = find(ContextMenuAction::RestoreDefaultIcon).expect("restore default");
                    assert_eq!(restore.label, if is_en { "Restore Default Icon" } else { "恢复默认图标" });
                    assert!(find(ContextMenuAction::ReextractIcon).is_none());
                } else {
                    let reextract = find(ContextMenuAction::ReextractIcon).expect("re-extract icon");
                    assert_eq!(reextract.label, if is_en { "Re-extract Icon" } else { "重新提取图标" });
                    assert!(find(ContextMenuAction::RestoreDefaultIcon).is_none());
                }
            }
            // 所有新增菜单标签英文态均不含中文/全角字符。
            for item in &en.items {
                if matches!(
                    item.action,
                    ContextMenuAction::ChooseCustomIcon
                        | ContextMenuAction::RestoreDefaultIcon
                        | ContextMenuAction::ReextractIcon
                ) {
                    assert!(!item.label.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)));
                }
            }
        }
    }
}

#[test]
fn open_new_instance_item_visibility_for_desktop_and_uwp_apps() {
    for (is_uwp, show_flag, expect_visible) in [
        (false, true, true),
        (false, false, false),
        (true, true, false),
        (true, false, false),
    ] {
        let target = ContextMenuTarget::App {
            name: if is_uwp { "Calculator" } else { "Notepad" }.to_string(),
            target: if is_uwp {
                r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
            } else {
                r"C:\Windows\System32\notepad.exe"
            }
            .to_string(),
            is_favorite: false,
            can_move_fav_up: false,
            can_move_fav_down: false,
            can_move_fav_top: false,
            can_move_fav_bottom: false,
            is_custom: false,
            is_uwp,
            can_run_as_admin: !is_uwp,
            show_open_new_instance: show_flag,
            has_custom_icon: false,
            has_working_dir: false,
            app_groups: Vec::new(),
        };
        let zh = ContextMenuState::open(target.clone(), 100.0, 200.0, 360.0, 800.0, UiLang::ZhCn);
        let en = ContextMenuState::open(target, 100.0, 200.0, 360.0, 800.0, UiLang::EnUs);
        if expect_visible {
            assert_eq!(zh.items[0].action, ContextMenuAction::Open);
            assert_eq!(zh.items[1].action, ContextMenuAction::OpenNewInstance);
            assert_eq!(zh.items[1].label, "打开新实例");
            assert_eq!(en.items[0].action, ContextMenuAction::Open);
            assert_eq!(en.items[1].action, ContextMenuAction::OpenNewInstance);
            assert_eq!(en.items[1].label, "Open New Instance");
            assert!(!en.items[1].label.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)));
        } else {
            assert!(!zh.items.iter().any(|i| i.action == ContextMenuAction::OpenNewInstance));
            assert!(!en.items.iter().any(|i| i.action == ContextMenuAction::OpenNewInstance));
        }
    }
}

#[test]
fn blank_menu_switches_pin_panel_labels_by_state_and_language() {
    let zh_unpinned = ContextMenuState::open(
        ContextMenuTarget::Blank {
            is_desktop_only: true,
            panel_pinned: false,
        },
        40.0,
        100.0,
        360.0,
        800.0,
        UiLang::ZhCn,
    );
    let zh_pinned = ContextMenuState::open(
        ContextMenuTarget::Blank {
            is_desktop_only: true,
            panel_pinned: true,
        },
        40.0,
        100.0,
        360.0,
        800.0,
        UiLang::ZhCn,
    );
    let en_unpinned = ContextMenuState::open(
        ContextMenuTarget::Blank {
            is_desktop_only: false,
            panel_pinned: false,
        },
        40.0,
        100.0,
        360.0,
        800.0,
        UiLang::EnUs,
    );
    let en_pinned = ContextMenuState::open(
        ContextMenuTarget::Blank {
            is_desktop_only: false,
            panel_pinned: true,
        },
        40.0,
        100.0,
        360.0,
        800.0,
        UiLang::EnUs,
    );

    assert_eq!(zh_unpinned.items[0].action, ContextMenuAction::TogglePinPanel);
    assert_eq!(zh_unpinned.items[0].label, "钉住面板（防自动收起）");
    assert_eq!(zh_pinned.items[0].action, ContextMenuAction::TogglePinPanel);
    assert_eq!(zh_pinned.items[0].label, "取消钉住面板");
    assert_eq!(en_unpinned.items[0].action, ContextMenuAction::TogglePinPanel);
    assert_eq!(en_unpinned.items[0].label, "Pin Panel (Stay Open)");
    assert_eq!(en_pinned.items[0].action, ContextMenuAction::TogglePinPanel);
    assert_eq!(en_pinned.items[0].label, "Unpin Panel");
}

#[test]
fn custom_args_and_working_dir_menu_items_show_only_for_non_uwp_custom_apps() {
    let make = |is_custom, is_uwp, has_working_dir| ContextMenuTarget::App {
        name: "Chrome Work".to_string(),
        target: if is_uwp {
            r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
        } else {
            r"C:\Apps\chrome.exe"
        }
        .to_string(),
        is_favorite: false,
        can_move_fav_up: false,
        can_move_fav_down: false,
        can_move_fav_top: false,
        can_move_fav_bottom: false,
        is_custom,
        is_uwp,
        can_run_as_admin: !is_uwp,
        show_open_new_instance: false,
        has_custom_icon: false,
        has_working_dir,
        app_groups: Vec::new(),
    };

    // 普通非自定义应用 & UWP 自定义应用绝不显示参数/工作目录项
    for target in [make(false, false, true), make(true, true, true)] {
        for lang in [UiLang::ZhCn, UiLang::EnUs] {
            let m = ContextMenuState::open(target.clone(), 100.0, 200.0, 360.0, 800.0, lang);
            assert!(!m.items.iter().any(|i| matches!(
                i.action,
                ContextMenuAction::EditCustomArgs
                    | ContextMenuAction::SetCustomWorkingDir
                    | ContextMenuAction::ClearCustomWorkingDir
            )));
        }
    }

    // 普通自定义应用无工作目录：仅显示编辑参数 + 设置工作目录
    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let m = ContextMenuState::open(make(true, false, false), 100.0, 200.0, 360.0, 800.0, lang);
        assert!(m.items.iter().any(|i| i.action == ContextMenuAction::EditCustomArgs));
        assert!(m.items.iter().any(|i| i.action == ContextMenuAction::SetCustomWorkingDir));
        assert!(!m.items.iter().any(|i| i.action == ContextMenuAction::ClearCustomWorkingDir));
    }

    // 普通自定义应用有工作目录：额外显示清除工作目录，且英文无 CJK 且 <= 24 字符
    let m_en = ContextMenuState::open(make(true, false, true), 100.0, 200.0, 360.0, 800.0, UiLang::EnUs);
    assert!(m_en.items.iter().any(|i| i.action == ContextMenuAction::EditCustomArgs && i.label == "Edit Launch Args..."));
    assert!(m_en.items.iter().any(|i| i.action == ContextMenuAction::SetCustomWorkingDir && i.label == "Set Working Dir..."));
    assert!(m_en.items.iter().any(|i| i.action == ContextMenuAction::ClearCustomWorkingDir && i.label == "Clear Working Dir"));
    for item in &m_en.items {
        assert!(item.label.chars().count() <= 24);
        assert!(!item.label.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)));
    }
}

#[test]
fn open_in_terminal_only_shows_for_real_folders_and_popover_subdirs_and_blank_has_shortcut_help() {
    let real_folder = ContextMenuTarget::Folder {
        id: "f1".to_string(),
        name: "Work".to_string(),
        path: Some(r"D:\Work".to_string()),
        sort_by: FolderSort::Modified,
        can_move_up: false,
        can_move_down: false,
        can_move_top: false,
        can_move_bottom: false,
    };
    let virtual_group = ContextMenuTarget::Folder {
        id: "g1".to_string(),
        name: "Dev".to_string(),
        path: None,
        sort_by: FolderSort::Modified,
        can_move_up: false,
        can_move_down: false,
        can_move_top: false,
        can_move_bottom: false,
    };
    let popover_dir = ContextMenuTarget::PopoverFile {
        name: "Sub".to_string(),
        path: r"D:\Work\Sub".to_string(),
        is_dir: true,
        is_favorite: false,
        parent_app_group_id: None,
        can_run_as_admin: false,
        show_open_new_instance: false,
    };
    let popover_file = ContextMenuTarget::PopoverFile {
        name: "readme.md".to_string(),
        path: r"D:\Work\readme.md".to_string(),
        is_dir: false,
        is_favorite: false,
        parent_app_group_id: None,
        can_run_as_admin: false,
        show_open_new_instance: false,
    };
    let blank = ContextMenuTarget::Blank {
        is_desktop_only: false,
        panel_pinned: false,
    };

    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let expected_term = if lang == UiLang::ZhCn { "在终端打开" } else { "Open in Terminal" };
        let expected_help = if lang == UiLang::ZhCn { "快捷键速查 (F1)" } else { "Keyboard Shortcuts (F1)" };

        let fm = ContextMenuState::open(real_folder.clone(), 80.0, 120.0, 360.0, 800.0, lang);
        let open_idx = fm.items.iter().position(|i| i.action == ContextMenuAction::OpenFolder).expect("OpenFolder");
        assert_eq!(fm.items[open_idx + 1].action, ContextMenuAction::OpenInTerminal);
        assert_eq!(fm.items[open_idx + 1].label, expected_term);

        let pm = ContextMenuState::open(popover_dir.clone(), 80.0, 120.0, 360.0, 800.0, lang);
        let pin_idx = pm.items.iter().position(|i| i.action == ContextMenuAction::PinSubfolder).expect("PinSubfolder");
        assert_eq!(pm.items[pin_idx + 1].action, ContextMenuAction::OpenInTerminal);
        assert_eq!(pm.items[pin_idx + 1].label, expected_term);

        let vm = ContextMenuState::open(virtual_group.clone(), 80.0, 120.0, 360.0, 800.0, lang);
        assert!(!vm.items.iter().any(|i| i.action == ContextMenuAction::OpenInTerminal));

        let flm = ContextMenuState::open(popover_file.clone(), 80.0, 120.0, 360.0, 800.0, lang);
        assert!(!flm.items.iter().any(|i| i.action == ContextMenuAction::OpenInTerminal));

        let bm = ContextMenuState::open(blank.clone(), 80.0, 120.0, 360.0, 800.0, lang);
        assert!(bm
            .items
            .iter()
            .any(|i| i.action == ContextMenuAction::ShowShortcutHelp && i.label == expected_help));
    }
}

#[test]
fn popover_virtual_group_uri_and_uwp_hide_filesystem_only_actions() {
    let cases = [
        ("https://example.com/Docs?a=1", true),
        (
            r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
            false,
        ),
    ];
    for (path, is_uri) in cases {
        let target = ContextMenuTarget::PopoverFile {
            name: "Member".to_string(),
            path: path.to_string(),
            is_dir: false,
            is_favorite: false,
            parent_app_group_id: Some("g1".to_string()),
            can_run_as_admin: false,
            show_open_new_instance: false,
        };
        for lang in [UiLang::ZhCn, UiLang::EnUs] {
            let menu = ContextMenuState::open(target.clone(), 40.0, 40.0, 360.0, 800.0, lang);
            let t = crate::core::i18n::texts(lang);
            for hidden in [
                ContextMenuAction::RevealInExplorer,
                ContextMenuAction::Properties,
                ContextMenuAction::MoreSystemOptions,
                ContextMenuAction::MoveToRecycleBin,
                ContextMenuAction::CopyFile,
            ] {
                assert!(
                    !menu.items.iter().any(|i| i.action == hidden),
                    "non-fs popover item must hide {hidden:?}"
                );
            }
            let copy = menu
                .items
                .iter()
                .find(|i| i.action == ContextMenuAction::CopyPath)
                .expect("CopyPath menu item");
            assert_eq!(
                copy.label,
                if is_uri { t.menu_copy_link } else { t.menu_copy_app_path }
            );
        }
    }
}

#[test]
fn popover_file_menus_place_copy_file_directly_above_copy_path() {
    let file = ContextMenuTarget::PopoverFile {
        name: "readme.md".to_string(),
        path: r"D:\Work\readme.md".to_string(),
        is_dir: false,
        is_favorite: false,
        parent_app_group_id: None,
        can_run_as_admin: false,
        show_open_new_instance: false,
    };
    let dir = ContextMenuTarget::PopoverFile {
        name: "Sub".to_string(),
        path: r"D:\Work\Sub".to_string(),
        is_dir: true,
        is_favorite: false,
        parent_app_group_id: None,
        can_run_as_admin: false,
        show_open_new_instance: false,
    };
    for (target, expected_zh, expected_en) in [
        (file.clone(), "复制文件", "Copy file"),
        (dir.clone(), "复制文件夹", "Copy folder"),
    ] {
        for (lang, expected) in [(UiLang::ZhCn, expected_zh), (UiLang::EnUs, expected_en)] {
            let m = ContextMenuState::open(target.clone(), 80.0, 120.0, 360.0, 800.0, lang);
            let copy_file = m
                .items
                .iter()
                .position(|i| i.action == ContextMenuAction::CopyFile)
                .expect("CopyFile menu item");
            let copy_path = m
                .items
                .iter()
                .position(|i| i.action == ContextMenuAction::CopyPath)
                .expect("CopyPath menu item");
            assert_eq!(copy_file + 1, copy_path);
            assert_eq!(m.items[copy_file].label, expected);
        }
    }

    let app = ContextMenuTarget::App {
        name: "Notepad".to_string(),
        target: r"C:\Windows\System32\notepad.exe".to_string(),
        is_favorite: false,
        can_move_fav_up: false,
        can_move_fav_down: false,
        can_move_fav_top: false,
        can_move_fav_bottom: false,
        is_custom: false,
        is_uwp: false,
        can_run_as_admin: true,
        show_open_new_instance: false,
        has_custom_icon: false,
        has_working_dir: false,
        app_groups: Vec::new(),
    };
    let group = ContextMenuTarget::Folder {
        id: "g1".to_string(),
        name: "Dev".to_string(),
        path: None,
        sort_by: FolderSort::Modified,
        can_move_up: false,
        can_move_down: false,
        can_move_top: false,
        can_move_bottom: false,
    };
    let group_popover_file = ContextMenuTarget::PopoverFile {
        name: "Notepad".to_string(),
        path: r"C:\Windows\System32\notepad.exe".to_string(),
        is_dir: false,
        is_favorite: false,
        parent_app_group_id: Some("g1".to_string()),
        can_run_as_admin: false,
        show_open_new_instance: false,
    };
    for target in [app, group, group_popover_file] {
        let m = ContextMenuState::open(target, 80.0, 120.0, 360.0, 800.0, UiLang::EnUs);
        assert!(!m
            .items
            .iter()
            .any(|i| i.action == ContextMenuAction::CopyFile));
    }
}

#[test]
fn uri_menu_hides_filesystem_only_actions_and_keeps_link_actions() {
    let target = ContextMenuTarget::App {
        name: "Docs".to_string(),
        target: "https://example.com/a?x=1".to_string(),
        is_favorite: true,
        can_move_fav_up: true,
        can_move_fav_down: true,
        can_move_fav_top: false,
        can_move_fav_bottom: false,
        is_custom: true,
        is_uwp: false,
        can_run_as_admin: true,
        show_open_new_instance: true,
        has_custom_icon: true,
        has_working_dir: true,
        app_groups: vec![AppGroupMenuEntry {
            id: "g1".to_string(),
            name: "Work".to_string(),
            contains_app: false,
        }],
    };
    for lang in [UiLang::ZhCn, UiLang::EnUs] {
        let menu = ContextMenuState::open(target.clone(), 40.0, 40.0, 360.0, 800.0, lang);
        let actions: Vec<ContextMenuAction> =
            menu.items.iter().map(|it| it.action).collect();
        for expected in [
            ContextMenuAction::Open,
            ContextMenuAction::ToggleFavorite,
            ContextMenuAction::MoveFavoriteUp,
            ContextMenuAction::ToggleAppGroup(0),
            ContextMenuAction::CreateAppGroup,
            ContextMenuAction::EditAppAliases,
            ContextMenuAction::EditCustomLink,
            ContextMenuAction::RestoreDefaultIcon,
            ContextMenuAction::CopyPath,
            ContextMenuAction::RemoveCustom,
        ] {
            assert!(actions.contains(&expected), "缺少 {expected:?} ({lang:?})");
        }
        for forbidden in [
            ContextMenuAction::RunAsAdmin,
            ContextMenuAction::OpenNewInstance,
            ContextMenuAction::RevealInExplorer,
            ContextMenuAction::EditCustomArgs,
            ContextMenuAction::SetCustomWorkingDir,
            ContextMenuAction::ClearCustomWorkingDir,
            ContextMenuAction::Properties,
            ContextMenuAction::MoreSystemOptions,
            ContextMenuAction::HideApp,
        ] {
            assert!(!actions.contains(&forbidden), "不应出现 {forbidden:?} ({lang:?})");
        }
        let copy_link = menu
            .items
            .iter()
            .find(|it| it.action == ContextMenuAction::CopyPath)
            .expect("copy link");
        assert_eq!(copy_link.label, crate::core::i18n::texts(lang).menu_copy_link);
    }
}
