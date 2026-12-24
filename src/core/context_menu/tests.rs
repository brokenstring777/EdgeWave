use super::*;

#[test]
fn menu_clamps_inside_narrow_canvas_bounds() {
    let target = ContextMenuTarget::App {
        name: "微信".to_string(),
        target: r"C:\Users\Public\Desktop\微信.lnk".to_string(),
        is_favorite: true,
        can_move_fav_up: false,
        can_move_fav_down: true,
        is_custom: false,
        is_uwp: false,
        can_run_as_admin: true,
        show_open_new_instance: false,
        has_custom_icon: false,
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
        is_custom: true,
        is_uwp: false,
        can_run_as_admin: true,
        show_open_new_instance: false,
        has_custom_icon: false,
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
        is_custom: false,
        is_uwp: true,
        can_run_as_admin: false,
        show_open_new_instance: false,
        has_custom_icon: false,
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
    };
    let m = ContextMenuState::open(target, 120.0, 300.0, 360.0, 800.0, UiLang::ZhCn);
    assert!(m.items.iter().any(|i| i.action == ContextMenuAction::RenameFolder && i.label == "重命名文件夹..."));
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
    };
    let m3 = ContextMenuState::open(virtual_grp.clone(), 120.0, 300.0, 360.0, 800.0, UiLang::ZhCn);
    assert!(m3.items.iter().any(|i| i.action == ContextMenuAction::RenameFolder && i.label == "重命名分组..."));
    assert!(m3.items.iter().any(|i| i.action == ContextMenuAction::RemoveFolder && i.label == "从 ★ 移除此分组"));
    assert!(m3
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::ManageGroupMembers && i.label == "管理成员..."));
    assert!(!m3
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::ToggleFolderSort));

    let m3_en = ContextMenuState::open(virtual_grp, 120.0, 300.0, 360.0, 800.0, UiLang::EnUs);
    assert!(m3_en.items.iter().any(|i| i.action == ContextMenuAction::RenameFolder && i.label == "Rename group..."));
    assert!(m3_en.items.iter().any(|i| i.action == ContextMenuAction::RemoveFolder && i.label == "Remove ★ group"));
    assert!(m3_en.items.iter().any(|i| i.action == ContextMenuAction::ManageGroupMembers && i.label == "Manage members..."));
}

#[test]
fn blank_menu_distinguishes_desktop_and_apps_refresh_labels() {
    let zh_desktop = ContextMenuState::open(
        ContextMenuTarget::Blank { is_desktop_only: true },
        40.0, 100.0, 360.0, 800.0, UiLang::ZhCn,
    );
    let zh_apps = ContextMenuState::open(
        ContextMenuTarget::Blank { is_desktop_only: false },
        40.0, 100.0, 360.0, 800.0, UiLang::ZhCn,
    );
    let en_desktop = ContextMenuState::open(
        ContextMenuTarget::Blank { is_desktop_only: true },
        40.0, 100.0, 360.0, 800.0, UiLang::EnUs,
    );
    let en_apps = ContextMenuState::open(
        ContextMenuTarget::Blank { is_desktop_only: false },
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
        ContextMenuTarget::Blank { is_desktop_only: true },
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
        is_custom: false,
        is_uwp: false,
        can_run_as_admin: true,
        show_open_new_instance: false,
        has_custom_icon: false,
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
        (ContextMenuAction::ToggleAppGroup(1), "Remove: Chat"),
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
            is_custom: false,
            is_uwp: false,
            can_run_as_admin: true,
            show_open_new_instance: false,
            has_custom_icon: false,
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
            is_custom: true,
            is_uwp: true,
            can_run_as_admin: false,
            show_open_new_instance: false,
            has_custom_icon: false,
            app_groups: vec![AppGroupMenuEntry {
                id: "g2".to_string(),
                name: "Utilities".to_string(),
                contains_app: true,
            }],
        },
        ContextMenuTarget::PopoverFile {
            name: "子目录".to_string(),
            path: r"C:\Users\Test\Downloads\子目录".to_string(),
            is_dir: true,
            is_favorite: false,
            parent_app_group_id: None,
        },
        ContextMenuTarget::PopoverFile {
            name: "报告.docx".to_string(),
            path: r"C:\Users\Test\Downloads\报告.docx".to_string(),
            is_dir: false,
            is_favorite: true,
            parent_app_group_id: Some("g1".to_string()),
        },
        ContextMenuTarget::Folder {
            id: "f1".to_string(),
            name: "Downloads".to_string(),
            path: Some(r"C:\Users\Test\Downloads".to_string()),
            sort_by: FolderSort::Modified,
            can_move_up: true,
            can_move_down: true,
        },
        ContextMenuTarget::Folder {
            id: "g1".to_string(),
            name: "Group".to_string(),
            path: None,
            sort_by: FolderSort::Modified,
            can_move_up: true,
            can_move_down: true,
        },
        ContextMenuTarget::Blank { is_desktop_only: true },
        ContextMenuTarget::Blank { is_desktop_only: false },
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
            is_custom: false,
            is_uwp,
            can_run_as_admin: !is_uwp,
            show_open_new_instance: false,
            has_custom_icon: false,
            app_groups: groups_tail.clone(),
        };
        let menu = ContextMenuState::open(target, 100.0, 200.0, 360.0, 800.0, UiLang::EnUs);
        let actions = toggle_group_actions(&menu);
        assert_eq!(actions.len(), MAX_CONTEXT_APP_GROUPS);
        assert_eq!(
            actions,
            vec![
                (6, "Remove: Group7".to_string()),
                (7, "Remove: Group8".to_string()),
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
        is_custom: false,
        is_uwp: false,
        can_run_as_admin: true,
        show_open_new_instance: false,
        has_custom_icon: false,
        app_groups: groups_multi,
    };
    let menu_multi = ContextMenuState::open(target_multi, 100.0, 200.0, 360.0, 800.0, UiLang::ZhCn);
    let multi_actions = toggle_group_actions(&menu_multi);
    assert_eq!(multi_actions.len(), MAX_CONTEXT_APP_GROUPS);
    assert_eq!(
        multi_actions.iter().map(|(idx, _)| *idx).collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5, 6]
    );
    assert!(multi_actions.iter().all(|(_, label)| label.starts_with("移出分组: ")));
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
            is_custom: false,
            is_uwp,
            can_run_as_admin: !is_uwp,
            show_open_new_instance: false,
            has_custom_icon: false,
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
                is_custom: false,
                is_uwp,
                can_run_as_admin: !is_uwp,
                show_open_new_instance: false,
                has_custom_icon,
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
            is_custom: false,
            is_uwp,
            can_run_as_admin: !is_uwp,
            show_open_new_instance: show_flag,
            has_custom_icon: false,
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