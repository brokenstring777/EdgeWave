//! 键盘快操纯逻辑：按键映射、目标能力门禁与效果规划（零 Win32 依赖）。

use crate::core::clipboard_hdrop::validate_file_path;
use crate::core::custom_target::{classify_custom_target, CustomTargetKind};
use crate::core::model::{AppKind, FolderKind};

const VK_RETURN: u32 = 0x0D;
const VK_C: u32 = 0x43;
const VK_DIGIT_1: u32 = 0x31;
const VK_DIGIT_9: u32 = 0x39;
const VK_NUMPAD1: u32 = 0x61;
const VK_NUMPAD9: u32 = 0x69;

/// 对齐右键能力的键盘快操意图。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickAction {
    RunAsAdmin,
    RevealInExplorer,
    CopyPath,
    CopyFile,
}

/// 解析组合键：`Ctrl+Enter` / `Ctrl+Shift+Enter` / `Ctrl+C` / `Ctrl+Shift+C`；
/// 存在 IME 组合文本或带 Alt/Win 时不生效。
pub fn parse_quick_action(
    ctrl: bool,
    shift: bool,
    alt: bool,
    win: bool,
    vk: u32,
    ime_composing: bool,
) -> Option<QuickAction> {
    if ime_composing || !ctrl || alt || win {
        return None;
    }
    match (vk, shift) {
        (VK_RETURN, true) => Some(QuickAction::RunAsAdmin),
        (VK_RETURN, false) => Some(QuickAction::RevealInExplorer),
        (VK_C, true) => Some(QuickAction::CopyPath),
        (VK_C, false) => Some(QuickAction::CopyFile),
        _ => None,
    }
}

/// 解析搜索态 `Ctrl+1..9`（含 `Ctrl+Shift+1..9` 与小键盘 `NumPad1..9`）直达顺位索引（0..9）；
/// 仅在 `ctrl && !alt && !win && !ime_composing` 时生效，忽略主键盘/小键盘 0 键。
pub fn parse_search_quick_slot(
    ctrl: bool,
    alt: bool,
    win: bool,
    vk: u32,
    ime_composing: bool,
) -> Option<usize> {
    if ime_composing || !ctrl || alt || win {
        return None;
    }
    if (VK_DIGIT_1..=VK_DIGIT_9).contains(&vk) {
        Some((vk - VK_DIGIT_1) as usize)
    } else if (VK_NUMPAD1..=VK_NUMPAD9).contains(&vk) {
        Some((vk - VK_NUMPAD1) as usize)
    } else {
        None
    }
}

/// 与右键菜单一致的管理员运行门禁：仅 Exe / 非 .url 快捷方式允许，UWP、文件与其他目标拒绝。
pub fn app_can_run_as_admin(kind: &AppKind, target: &str) -> bool {
    matches!(kind, AppKind::Exe | AppKind::Shortcut)
        && !target.trim().to_ascii_lowercase().ends_with(".url")
}

fn directory_path<'a>(kind: &FolderKind, path: Option<&'a str>) -> Option<&'a str> {
    if *kind != FolderKind::Directory {
        return None;
    }
    path.map(str::trim).filter(|p| !p.is_empty())
}

fn non_empty(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}

fn is_non_fs_target(raw: &str) -> bool {
    let trimmed = raw.trim();
    matches!(classify_custom_target(trimmed), Ok(CustomTargetKind::AllowedUri(_)))
        || trimmed.to_ascii_lowercase().starts_with("shell:appsfolder\\")
}

/// 快操作用的目标类型（无路径的虚拟分组 `path = None`，AppGroup 即使误填路径也被门禁拒绝）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickTarget<'a> {
    App {
        kind: &'a AppKind,
        target: &'a str,
    },
    Folder {
        kind: &'a FolderKind,
        path: Option<&'a str>,
    },
    PopoverFile {
        path: &'a str,
        is_dir: bool,
    },
}

/// 通过门禁后的具体动作效果，由渲染层映射为系统调用。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickEffect<'a> {
    LaunchAsAdmin(&'a str),
    RevealInExplorer(&'a str),
    OpenFolder(&'a str),
    CopyPath(&'a str),
    CopyFile(&'a str),
}

/// 统一能力门禁：
/// - 管理员运行仅限 `can_run_as_admin` 的应用，UWP / 文件夹 / 虚拟分组 / 弹出文件行一律跳过；
/// - 在资源管理器显示：应用走 `RevealInExplorer`，真实目录走 `OpenFolder`，虚拟分组跳过；
/// - 复制路径：有非空路径的应用、真实目录与弹出文件行可复制，虚拟分组跳过；
/// - 复制文件本体：仅真实目录弹出层的真实文件/子目录行生效，应用、分组、返回上级行一律跳过。
pub fn plan_quick_action<'a>(
    action: QuickAction,
    target: QuickTarget<'a>,
) -> Option<QuickEffect<'a>> {
    match &target {
        QuickTarget::App { kind, target: raw } => {
            if is_non_fs_target(raw) || **kind == AppKind::Uwp {
                return match action {
                    QuickAction::CopyPath => non_empty(raw).map(QuickEffect::CopyPath),
                    QuickAction::RunAsAdmin
                    | QuickAction::RevealInExplorer
                    | QuickAction::CopyFile => None,
                };
            }
        }
        QuickTarget::PopoverFile { path, .. } => {
            if is_non_fs_target(path) {
                return match action {
                    QuickAction::CopyPath => non_empty(path).map(QuickEffect::CopyPath),
                    QuickAction::RunAsAdmin
                    | QuickAction::RevealInExplorer
                    | QuickAction::CopyFile => None,
                };
            }
        }
        QuickTarget::Folder { .. } => {}
    }
    match (action, target) {
        (QuickAction::RunAsAdmin, QuickTarget::App { kind, target }) => {
            app_can_run_as_admin(kind, target).then_some(QuickEffect::LaunchAsAdmin(target))
        }
        (QuickAction::RunAsAdmin, _) => None,
        (QuickAction::RevealInExplorer, QuickTarget::App { target, .. }) => {
            non_empty(target).map(QuickEffect::RevealInExplorer)
        }
        (QuickAction::RevealInExplorer, QuickTarget::Folder { kind, path }) => {
            directory_path(kind, path).map(QuickEffect::OpenFolder)
        }
        (QuickAction::RevealInExplorer, QuickTarget::PopoverFile { path, is_dir }) => {
            non_empty(path).map(|path| {
                if is_dir {
                    QuickEffect::OpenFolder(path)
                } else {
                    QuickEffect::RevealInExplorer(path)
                }
            })
        }
        (QuickAction::CopyPath, QuickTarget::App { target, .. }) => {
            non_empty(target).map(QuickEffect::CopyPath)
        }
        (QuickAction::CopyPath, QuickTarget::Folder { kind, path }) => {
            directory_path(kind, path).map(QuickEffect::CopyPath)
        }
        (QuickAction::CopyPath, QuickTarget::PopoverFile { path, .. }) => {
            non_empty(path).map(QuickEffect::CopyPath)
        }
        (QuickAction::CopyFile, QuickTarget::PopoverFile { path, .. }) => {
            validate_file_path(path).ok().map(QuickEffect::CopyFile)
        }
        (QuickAction::CopyFile, _) => None,
    }
}

#[cfg(test)]
mod tests {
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
}
