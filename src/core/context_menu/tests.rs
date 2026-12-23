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
    assert!(m.items.iter().any(|i| i.action == ContextMenuAction::RenameFolder));
    assert!(m
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::ToggleFolderSort && i.label == "按名称排序"));
    assert!(m.items.iter().any(|i| i.action == ContextMenuAction::AddFolder));
    assert!(m.items.iter().any(|i| i.action == ContextMenuAction::RemoveFolder));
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

    // 虚拟分组（无 path）仍可重命名，但不显示排序切换
    let virtual_grp = ContextMenuTarget::Folder {
        id: "g1".to_string(),
        name: "常用".to_string(),
        path: None,
        sort_by: FolderSort::Modified,
        can_move_up: false,
        can_move_down: false,
    };
    let m3 = ContextMenuState::open(virtual_grp, 120.0, 300.0, 360.0, 800.0, UiLang::ZhCn);
    assert!(m3.items.iter().any(|i| i.action == ContextMenuAction::RenameFolder));
    assert!(!m3
        .items
        .iter()
        .any(|i| i.action == ContextMenuAction::ToggleFolderSort));
}

#[test]
fn hit_test_matches_exact_menu_row() {
    let m = ContextMenuState::open(
        ContextMenuTarget::Blank,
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
        ContextMenuTarget::Blank,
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
