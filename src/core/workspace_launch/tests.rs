use super::*;
use crate::core::model::{AppEntry, AppKind, FolderSort};
use std::collections::BTreeMap;

fn make_app(id: &str, name: &str, target: &str) -> AppEntry {
    AppEntry {
        id: id.to_string(),
        name: name.to_string(),
        kind: AppKind::Exe,
        target: target.to_string(),
        letter: "A".to_string(),
        pinyin_full: name.to_ascii_lowercase(),
        pinyin_initials: "a".to_string(),
        aliases: Vec::new(),
        icon_path: None,
        is_favorite: false,
        is_custom: false,
    }
}

fn make_group(kind: FolderKind, name: &str, app_names: Vec<&str>) -> FolderSpec {
    let path = (kind == FolderKind::Directory).then(|| r"C:\Docs".to_string());
    FolderSpec {
        id: "grp-1".to_string(),
        name: name.to_string(),
        kind,
        path,
        app_names: app_names.into_iter().map(String::from).collect(),
        max_items: 15,
        sort_by: FolderSort::Modified,
    }
}

fn contains_cjk_or_fullwidth(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            '\u{3000}'..='\u{303F}'
                | '\u{3400}'..='\u{4DBF}'
                | '\u{4E00}'..='\u{9FFF}'
                | '\u{F900}'..='\u{FAFF}'
                | '\u{FF00}'..='\u{FFEF}'
        )
    })
}

#[test]
fn directory_folder_returns_empty_plan() {
    let mut groups = BTreeMap::new();
    groups.insert(
        "A".to_string(),
        vec![make_app("id-1", "Alpha", r"C:\Apps\Alpha.exe")],
    );
    let snap = LauncherSnapshot {
        groups,
        total_apps: 1,
        ..Default::default()
    };
    let dir = make_group(FolderKind::Directory, "Docs", vec!["Alpha"]);
    let plan = build_workspace_launch_plan(&dir, &snap);
    assert_eq!(plan.group_name, "Docs");
    assert!(plan.items.is_empty());
    assert_eq!(plan.truncated_count, 0);
}

#[test]
fn resolves_in_group_order_ignores_empty_target_and_dedups_by_app_id() {
    let mut groups = BTreeMap::new();
    groups.insert(
        "A".to_string(),
        vec![
            make_app("id-a", "Alpha", r"C:\Apps\Alpha.exe"),
            make_app("id-empty", "Broken", "   "),
            make_app("id-b", "Beta", r"C:\Apps\Beta.exe"),
        ],
    );
    let snap = LauncherSnapshot {
        favorites: vec![make_app("id-a", "Alpha", r"C:\Apps\Alpha.exe")],
        groups,
        total_apps: 3,
        ..Default::default()
    };
    let grp = make_group(
        FolderKind::AppGroup,
        "Dev",
        vec!["  beta ", "Broken", "ALPHA", "alpha", "Missing", "  "],
    );
    let plan = build_workspace_launch_plan(&grp, &snap);
    assert_eq!(plan.truncated_count, 0);
    assert_eq!(
        plan.items,
        vec![
            WorkspaceLaunchItem {
                app_id: "id-b".to_string(),
                name: "Beta".to_string(),
                target: r"C:\Apps\Beta.exe".to_string(),
            },
            WorkspaceLaunchItem {
                app_id: "id-a".to_string(),
                name: "Alpha".to_string(),
                target: r"C:\Apps\Alpha.exe".to_string(),
            },
        ]
    );
}

#[test]
fn truncates_over_max_items_and_records_truncated_count() {
    let apps: Vec<AppEntry> = (0..15)
        .map(|i| {
            make_app(
                &format!("id-{i:02}"),
                &format!("App{i:02}"),
                &format!(r"C:\Apps\App{i:02}.exe"),
            )
        })
        .collect();
    let names: Vec<String> = (0..15).map(|i| format!("App{i:02}")).collect();
    let mut groups = BTreeMap::new();
    groups.insert("A".to_string(), apps);
    let snap = LauncherSnapshot {
        groups,
        total_apps: 15,
        ..Default::default()
    };
    let grp = FolderSpec {
        id: "grp-big".to_string(),
        name: "Big".to_string(),
        kind: FolderKind::AppGroup,
        path: None,
        app_names: names,
        max_items: 50,
        sort_by: FolderSort::Modified,
    };

    let plan = build_workspace_launch_plan(&grp, &snap);
    assert_eq!(plan.items.len(), MAX_WORKSPACE_LAUNCH_ITEMS);
    assert_eq!(plan.truncated_count, 3);
    assert_eq!(plan.items[0].app_id, "id-00");
    assert_eq!(plan.items[MAX_WORKSPACE_LAUNCH_ITEMS - 1].app_id, "id-11");
}

#[test]
fn queue_advances_records_outcomes_and_overwrites_stale_batch() {
    let mut q = WorkspaceLaunchQueue::default();
    assert!(!q.is_active());

    let empty_plan = WorkspaceLaunchPlan {
        group_name: "Empty".to_string(),
        items: Vec::new(),
        truncated_count: 0,
    };
    assert!(!q.start(empty_plan, false));
    assert!(!q.is_active());

    let plan1 = WorkspaceLaunchPlan {
        group_name: "Old".to_string(),
        items: vec![
            WorkspaceLaunchItem {
                app_id: "1".to_string(),
                name: "One".to_string(),
                target: r"C:\1.exe".to_string(),
            },
            WorkspaceLaunchItem {
                app_id: "2".to_string(),
                name: "Two".to_string(),
                target: r"C:\2.exe".to_string(),
            },
        ],
        truncated_count: 1,
    };
    assert!(q.start(plan1, false));
    assert!(q.is_active());
    assert!(!q.force_new_instance());
    assert_eq!(q.pop_next().map(|i| i.app_id), Some("1".to_string()));
    q.record_step(WorkspaceStepOutcome::Launched);
    assert!(q.is_active());

    // 新批次覆盖未完成旧队列并重置计数
    let plan2 = WorkspaceLaunchPlan {
        group_name: "New".to_string(),
        items: vec![
            WorkspaceLaunchItem {
                app_id: "3".to_string(),
                name: "Three".to_string(),
                target: r"C:\3.exe".to_string(),
            },
            WorkspaceLaunchItem {
                app_id: "4".to_string(),
                name: "Four".to_string(),
                target: r"C:\4.exe".to_string(),
            },
            WorkspaceLaunchItem {
                app_id: "5".to_string(),
                name: "Five".to_string(),
                target: r"C:\5.exe".to_string(),
            },
        ],
        truncated_count: 2,
    };
    assert!(q.start(plan2, true));
    assert!(q.force_new_instance());
    assert_eq!(q.pop_next().map(|i| i.app_id), Some("3".to_string()));
    q.record_step(WorkspaceStepOutcome::Launched);
    assert_eq!(q.pop_next().map(|i| i.app_id), Some("4".to_string()));
    q.record_step(WorkspaceStepOutcome::Switched);
    assert_eq!(q.pop_next().map(|i| i.app_id), Some("5".to_string()));
    q.record_step(WorkspaceStepOutcome::Failed);
    assert!(!q.is_active());
    assert!(q.pop_next().is_none());

    let summary = q.finish_summary();
    assert_eq!(
        summary,
        WorkspaceLaunchSummary {
            group_name: "New".to_string(),
            total_planned: 3,
            launched_count: 1,
            switched_count: 1,
            failed_count: 1,
            truncated_count: 2,
        }
    );

    q.clear();
    assert!(!q.is_active());
    assert_eq!(q.finish_summary().total_planned, 0);
}

#[test]
fn bilingual_toasts_cover_all_branches_and_keep_english_cjk_free() {
    let empty_zh = format_workspace_empty_toast("办公", UiLang::ZhCn);
    let empty_en = format_workspace_empty_toast("Work", UiLang::EnUs);
    assert_eq!(empty_zh, "分组「办公」暂无可启动应用");
    assert_eq!(empty_en, "No launchable apps in \"Work\"");

    let start_zh = format_workspace_start_toast("办公", 4, 0, UiLang::ZhCn);
    let start_trunc_zh = format_workspace_start_toast("办公", 12, 3, UiLang::ZhCn);
    let start_en = format_workspace_start_toast("Work", 4, 0, UiLang::EnUs);
    let start_one_en = format_workspace_start_toast("Work", 1, 0, UiLang::EnUs);
    let start_trunc_en = format_workspace_start_toast("Work", 12, 3, UiLang::EnUs);
    assert_eq!(start_zh, "正在齐发「办公」（4 项）…");
    assert!(start_trunc_zh.contains("12") && start_trunc_zh.contains("3"));
    assert_eq!(start_en, "Launching \"Work\" (4 apps)...");
    assert_eq!(start_one_en, "Launching \"Work\" (1 app)...");
    assert!(start_trunc_en.contains("12") && start_trunc_en.contains("3"));

    let mixed = WorkspaceLaunchSummary {
        group_name: "Dev".to_string(),
        total_planned: 4,
        launched_count: 3,
        switched_count: 1,
        failed_count: 0,
        truncated_count: 0,
    };
    assert_eq!(
        format_workspace_done_toast(&mixed, UiLang::ZhCn),
        "工作区「Dev」已就绪：启动 3 项，切回 1 项"
    );
    let mixed_en = format_workspace_done_toast(&mixed, UiLang::EnUs);
    assert_eq!(mixed_en, "Workspace \"Dev\" ready: 3 launched, 1 switched");

    let partial_fail = WorkspaceLaunchSummary {
        group_name: "Dev".to_string(),
        total_planned: 3,
        launched_count: 1,
        switched_count: 1,
        failed_count: 1,
        truncated_count: 0,
    };
    assert_eq!(
        format_workspace_done_toast(&partial_fail, UiLang::ZhCn),
        "工作区「Dev」已就绪：启动 1 项，切回 1 项，失败 1 项"
    );
    let partial_fail_en = format_workspace_done_toast(&partial_fail, UiLang::EnUs);
    assert_eq!(
        partial_fail_en,
        "Workspace \"Dev\" ready: 1 launched, 1 switched, 1 failed"
    );

    let all_fail = WorkspaceLaunchSummary {
        group_name: "Dev".to_string(),
        total_planned: 2,
        launched_count: 0,
        switched_count: 0,
        failed_count: 2,
        truncated_count: 0,
    };
    let all_fail_zh = format_workspace_done_toast(&all_fail, UiLang::ZhCn);
    let all_fail_en = format_workspace_done_toast(&all_fail, UiLang::EnUs);
    assert_eq!(all_fail_zh, "工作区「Dev」启动失败（2 项失败）");
    assert_eq!(all_fail_en, "Workspace \"Dev\" failed (2 failed)");

    for en in [
        empty_en,
        start_en,
        start_one_en,
        start_trunc_en,
        mixed_en,
        partial_fail_en,
        all_fail_en,
    ] {
        assert!(!en.trim().is_empty());
        assert!(
            !contains_cjk_or_fullwidth(&en),
            "unexpected CJK/fullwidth in EnUs workspace toast: {en:?}"
        );
    }
}

#[test]
fn mixed_local_and_uri_items_respect_cap_and_record_launched_and_failed() {
    let mut groups = BTreeMap::new();
    let mut items = Vec::new();
    let mut names = Vec::new();
    for i in 0..9 {
        let name = format!("Local{i}");
        items.push(make_app(&format!("local-{i}"), &name, &format!(r"C:\Apps\App{i}.exe")));
        names.push(name);
    }
    for (idx, (name, uri)) in [
        ("Docs", "https://example.com/a"),
        ("LocalServer", "http://localhost:3000"),
        ("Sound", "ms-settings:sound"),
    ]
    .iter()
    .enumerate()
    {
        let mut app = make_app(&format!("uri-{idx}"), name, uri);
        app.kind = AppKind::Uri;
        items.push(app);
        names.push((*name).to_string());
    }
    groups.insert("A".to_string(), items);
    let snap = LauncherSnapshot {
        groups,
        total_apps: 12,
        ..Default::default()
    };
    let group = make_group(FolderKind::AppGroup, "Mixed", names.iter().map(String::as_str).collect());
    let plan = build_workspace_launch_plan(&group, &snap);
    assert_eq!(plan.items.len(), MAX_WORKSPACE_LAUNCH_ITEMS);
    assert_eq!(plan.truncated_count, 0);
    assert_eq!(plan.items.iter().filter(|i| i.target.starts_with("https://")).count(), 1);
    assert_eq!(plan.items.iter().filter(|i| i.target.starts_with("http://localhost")).count(), 1);
    assert_eq!(plan.items.iter().filter(|i| i.target.starts_with("ms-settings:")).count(), 1);

    let mut queue = WorkspaceLaunchQueue::default();
    assert!(queue.start(plan, false));
    let mut launched = 0usize;
    let mut failed = 0usize;
    while let Some(item) = queue.pop_next() {
        let outcome = if item.target.starts_with("http://localhost") {
            // 模拟该项启动失败，其余本地应用与 URI 项成功。
            WorkspaceStepOutcome::Failed
        } else {
            WorkspaceStepOutcome::Launched
        };
        queue.record_step(outcome);
        match outcome {
            WorkspaceStepOutcome::Launched => launched += 1,
            WorkspaceStepOutcome::Failed => failed += 1,
            WorkspaceStepOutcome::Switched => {}
        }
    }
    let summary = queue.finish_summary();
    assert_eq!(summary.launched_count, launched);
    assert_eq!(summary.failed_count, failed);
    assert_eq!(summary.switched_count, 0);
    assert_eq!(summary.launched_count + summary.failed_count, MAX_WORKSPACE_LAUNCH_ITEMS);
}
