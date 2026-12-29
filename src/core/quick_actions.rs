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
mod tests;
