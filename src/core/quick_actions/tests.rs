use super::*;

#[test]
fn key_combinations_map_to_expected_quick_actions() {
    assert_eq!(
        parse_quick_action(true, false, false, false, 0x0D, false),
        Some(QuickAction::RevealInExplorer)
    );
    assert_eq!(
        parse_quick_action(true, true, false, false, 0x0D, false),
        Some(QuickAction::RunAsAdmin)
    );
    assert_eq!(
        parse_quick_action(true, true, false, false, 0x43, false),
        Some(QuickAction::CopyPath)
    );
    assert_eq!(
        parse_quick_action(true, false, false, false, 0x43, false),
        Some(QuickAction::CopyFile)
    );
    assert_eq!(
        parse_quick_action(true, false, false, false, 0x43, true),
        None
    );
    // 无 Ctrl、带 Alt/Win、IME 组合态均不触发。
    assert_eq!(parse_quick_action(false, true, false, false, 0x0D, false), None);
    assert_eq!(parse_quick_action(true, false, true, false, 0x0D, false), None);
    assert_eq!(parse_quick_action(true, false, false, true, 0x0D, false), None);
    assert_eq!(parse_quick_action(true, false, false, false, 0x0D, true), None);
    assert_eq!(parse_quick_action(true, true, false, false, 0x43, true), None);
    assert_eq!(parse_quick_action(true, false, false, false, 0x41, false), None);
}

#[test]
fn admin_gate_rejects_uwp_url_and_non_app_targets() {
    assert!(app_can_run_as_admin(&AppKind::Exe, r"C:\Apps\Tool.exe"));
    assert!(app_can_run_as_admin(&AppKind::Shortcut, r"C:\Apps\Tool.lnk"));
    assert!(!app_can_run_as_admin(&AppKind::Shortcut, r"C:\Apps\Link.URL"));
    assert!(!app_can_run_as_admin(&AppKind::Uwp, "shell:AppsFolder\\Calc!App"));
    assert!(!app_can_run_as_admin(&AppKind::File, r"C:\Docs\a.txt"));

    let exe_plan = plan_quick_action(
        QuickAction::RunAsAdmin,
        QuickTarget::App {
            kind: &AppKind::Exe,
            target: r"C:\Apps\Tool.exe",
        },
    );
    assert_eq!(exe_plan, Some(QuickEffect::LaunchAsAdmin(r"C:\Apps\Tool.exe")));
    let uwp_plan = plan_quick_action(
        QuickAction::RunAsAdmin,
        QuickTarget::App {
            kind: &AppKind::Uwp,
            target: "shell:AppsFolder\\Calc!App",
        },
    );
    assert_eq!(uwp_plan, None);

    let group_dir = FolderKind::Directory;
    let group_virtual = FolderKind::AppGroup;
    assert_eq!(
        plan_quick_action(
            QuickAction::RunAsAdmin,
            QuickTarget::Folder { kind: &group_dir, path: Some(r"C:\Docs") },
        ),
        None
    );
    assert_eq!(
        plan_quick_action(
            QuickAction::RunAsAdmin,
            QuickTarget::Folder { kind: &group_virtual, path: Some(r"C:\Docs") },
        ),
        None
    );
    assert_eq!(
        plan_quick_action(
            QuickAction::RunAsAdmin,
            QuickTarget::PopoverFile { path: r"C:\Tools\setup.exe", is_dir: false },
        ),
        None
    );
}

#[test]
fn reveal_and_copy_path_follow_target_kind_and_skip_pathless_group() {
    let dir = FolderKind::Directory;
    let group = FolderKind::AppGroup;

    // 应用：在资源管理器显示，复制其目标路径（UWP 壳路径也可复制）。
    assert_eq!(
        plan_quick_action(
            QuickAction::RevealInExplorer,
            QuickTarget::App { kind: &AppKind::Exe, target: r"C:\Apps\A.exe" },
        ),
        Some(QuickEffect::RevealInExplorer(r"C:\Apps\A.exe"))
    );
    assert_eq!(
        plan_quick_action(
            QuickAction::CopyPath,
            QuickTarget::App {
                kind: &AppKind::Uwp,
                target: "shell:AppsFolder\\Calc!App",
            },
        ),
        Some(QuickEffect::CopyPath("shell:AppsFolder\\Calc!App"))
    );
    // 真实目录：打开目录 / 复制目录路径。
    assert_eq!(
        plan_quick_action(
            QuickAction::RevealInExplorer,
            QuickTarget::Folder { kind: &dir, path: Some(r"C:\Docs") },
        ),
        Some(QuickEffect::OpenFolder(r"C:\Docs"))
    );
    assert_eq!(
        plan_quick_action(
            QuickAction::CopyPath,
            QuickTarget::Folder { kind: &dir, path: Some(r"C:\Docs") },
        ),
        Some(QuickEffect::CopyPath(r"C:\Docs"))
    );
    // 虚拟分组无路径：全部跳过；即使 AppGroup 误填路径也按分组类型拒绝。
    for action in [QuickAction::RevealInExplorer, QuickAction::CopyPath] {
        assert_eq!(
            plan_quick_action(action, QuickTarget::Folder { kind: &group, path: None }),
            None
        );
        assert_eq!(
            plan_quick_action(
                action,
                QuickTarget::Folder { kind: &group, path: Some(r"C:\Docs") },
            ),
            None
        );
    }
    // 弹出文件行：目录走打开目录，文件走资源管理器定位，均可复制路径。
    assert_eq!(
        plan_quick_action(
            QuickAction::RevealInExplorer,
            QuickTarget::PopoverFile { path: r"C:\Docs\Sub", is_dir: true },
        ),
        Some(QuickEffect::OpenFolder(r"C:\Docs\Sub"))
    );
    assert_eq!(
        plan_quick_action(
            QuickAction::RevealInExplorer,
            QuickTarget::PopoverFile { path: r"C:\Docs\a.txt", is_dir: false },
        ),
        Some(QuickEffect::RevealInExplorer(r"C:\Docs\a.txt"))
    );
    assert_eq!(
        plan_quick_action(
            QuickAction::CopyPath,
            QuickTarget::PopoverFile { path: r"C:\Docs\a.txt", is_dir: false },
        ),
        Some(QuickEffect::CopyPath(r"C:\Docs\a.txt"))
    );
}

#[test]
fn copy_file_only_targets_real_popover_entries() {
    let exe = AppKind::Exe;
    let dir = FolderKind::Directory;
    let group = FolderKind::AppGroup;
    assert_eq!(
        parse_quick_action(true, false, false, false, 0x43, false),
        Some(QuickAction::CopyFile)
    );
    assert_eq!(
        parse_quick_action(true, true, false, false, 0x43, false),
        Some(QuickAction::CopyPath)
    );
    assert_eq!(
        plan_quick_action(
            QuickAction::CopyFile,
            QuickTarget::PopoverFile { path: r"C:\Docs\a.txt", is_dir: false },
        ),
        Some(QuickEffect::CopyFile(r"C:\Docs\a.txt"))
    );
    assert_eq!(
        plan_quick_action(
            QuickAction::CopyFile,
            QuickTarget::PopoverFile { path: r"C:\Docs\Sub", is_dir: true },
        ),
        Some(QuickEffect::CopyFile(r"C:\Docs\Sub"))
    );
    for target in [
        QuickTarget::App { kind: &exe, target: r"C:\Apps\A.exe" },
        QuickTarget::Folder { kind: &dir, path: Some(r"C:\Docs") },
        QuickTarget::Folder { kind: &group, path: None },
        QuickTarget::Folder { kind: &group, path: Some(r"C:\Docs") },
        QuickTarget::PopoverFile { path: "", is_dir: false },
        QuickTarget::PopoverFile { path: "   ", is_dir: false },
        QuickTarget::PopoverFile { path: r"C:\Docs\..", is_dir: true },
    ] {
        assert_eq!(plan_quick_action(QuickAction::CopyFile, target), None);
    }
}

#[test]
fn search_quick_slot_maps_main_and_numpad_digits_and_guards_modifiers() {
    // 主键盘 '1'..='9' 与小键盘 NumPad1..=NumPad9 映射为 0..9（允许与 Shift 共存）
    for offset in 0..9usize {
        assert_eq!(
            parse_search_quick_slot(true, false, false, 0x31 + offset as u32, false),
            Some(offset)
        );
        assert_eq!(
            parse_search_quick_slot(true, false, false, 0x61 + offset as u32, false),
            Some(offset)
        );
    }
    // 主键盘 / 小键盘 0 键与越界键忽略
    assert_eq!(parse_search_quick_slot(true, false, false, 0x30, false), None);
    assert_eq!(parse_search_quick_slot(true, false, false, 0x3A, false), None);
    assert_eq!(parse_search_quick_slot(true, false, false, 0x60, false), None);
    assert_eq!(parse_search_quick_slot(true, false, false, 0x6A, false), None);
    // 无 Ctrl、带 Alt/Win 或 IME 组合态屏蔽
    assert_eq!(parse_search_quick_slot(false, false, false, 0x31, false), None);
    assert_eq!(parse_search_quick_slot(true, true, false, 0x31, false), None);
    assert_eq!(parse_search_quick_slot(true, false, true, 0x31, false), None);
    assert_eq!(parse_search_quick_slot(true, false, false, 0x31, true), None);
    assert_eq!(parse_search_quick_slot(true, false, false, 0x61, true), None);
}

#[test]
fn non_fs_uri_and_uwp_targets_only_allow_copy_path() {
    let uri = "https://example.com/a?x=1";
    let uwp = r"shell:AppsFolder\Calc!App";
    for path in [uri, uwp] {
        let target = QuickTarget::PopoverFile { path, is_dir: false };
        assert_eq!(plan_quick_action(QuickAction::RevealInExplorer, target), None);
        assert_eq!(
            plan_quick_action(QuickAction::CopyPath, target),
            Some(QuickEffect::CopyPath(path))
        );
    }
    let kind = AppKind::Uwp;
    let target = QuickTarget::App { kind: &kind, target: uwp };
    assert_eq!(plan_quick_action(QuickAction::RevealInExplorer, target), None);
    assert_eq!(
        plan_quick_action(QuickAction::CopyPath, target),
        Some(QuickEffect::CopyPath(uwp))
    );
}

#[test]
fn uri_targets_block_admin_and_reveal_but_copy_uri() {
    let uri_kind = AppKind::Uri;
    for uri in ["https://example.com/a?x=1", "http://localhost:3000", "ms-settings:sound"] {
        assert_eq!(
            plan_quick_action(
                QuickAction::RunAsAdmin,
                QuickTarget::App { kind: &uri_kind, target: uri },
            ),
            None
        );
        assert_eq!(
            plan_quick_action(
                QuickAction::RevealInExplorer,
                QuickTarget::App { kind: &uri_kind, target: uri },
            ),
            None
        );
        assert_eq!(
            plan_quick_action(
                QuickAction::CopyPath,
                QuickTarget::App { kind: &uri_kind, target: uri },
            ),
            Some(QuickEffect::CopyPath(uri))
        );
        assert_eq!(
            plan_quick_action(
                QuickAction::CopyFile,
                QuickTarget::App { kind: &uri_kind, target: uri },
            ),
            None
        );
    }
}
