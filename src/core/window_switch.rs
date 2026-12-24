//! 普通桌面应用「已运行则切回窗口」纯逻辑路径规范化与资格判定（零 `unsafe`，零 `windows::`）。

/// 目标路径切窗适用性分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchTargetResolution {
    /// 已启用且为无参 `.exe` 路径，可直接枚举比对运行中窗口。
    EligibleExe,
    /// 已启用且为 `.lnk` 快捷方式（尚未发现非空启动参数），需经平台层解析真实 `.exe` 与参数。
    EligibleShortcut,
    /// 快捷方式携带启动参数（如 PWA、特定 Profile、指定目录），必须新启动避免错切工作区。
    ShortcutWithArgs,
    /// 非可执行应用目标（如 UWP `shell:`、`.url`、普通文档）。
    UnsupportedNonExe,
    /// 开关关闭、提权运行、Shift 强制新开、UWP 或目录。
    DisabledOrBypassed,
}

fn strip_outer_quotes(raw: &str) -> &str {
    let mut s = raw.trim();
    while s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        s = s[1..s.len() - 1].trim();
    }
    s
}

/// 规范化 `.exe` 完整路径用于精确比对：去首尾空白与外层双引号、统一反斜杠、剥离 `\\?\` 前缀、转小写。
///
/// 仅当路径以 `.exe` 结尾且文件名主体非空时返回 `Some(...)`，防止把 `.lnk`/`.url`/文档当可执行文件。
pub fn normalize_exe_path_key(raw: &str) -> Option<String> {
    let unquoted = strip_outer_quotes(raw);
    if unquoted.is_empty() {
        return None;
    }
    let mut normalized = unquoted.replace('/', "\\");
    let lower_prefix = normalized.to_ascii_lowercase();
    if lower_prefix.starts_with(r"\\?\unc\") {
        normalized = format!(r"\\{}", &normalized[8..]);
    } else if normalized.starts_with(r"\\?\") {
        normalized = normalized[4..].to_string();
    }
    let key = normalized.to_lowercase();
    if !key.ends_with(".exe") {
        return None;
    }
    let file_name = key.rsplit('\\').next().unwrap_or(key.as_str());
    let stem = file_name.strip_suffix(".exe")?;
    (!stem.trim().is_empty()).then_some(key)
}

/// 按规则分类目标是否适合尝试「已运行则切回窗口」。
pub fn classify_switch_target(
    enabled: bool,
    as_admin: bool,
    force_new_instance: bool,
    is_uwp: bool,
    is_dir: bool,
    target_path: &str,
    lnk_args: Option<&str>,
) -> SwitchTargetResolution {
    if !enabled || as_admin || force_new_instance || is_uwp || is_dir {
        return SwitchTargetResolution::DisabledOrBypassed;
    }
    let cleaned = strip_outer_quotes(target_path);
    if cleaned.is_empty() {
        return SwitchTargetResolution::UnsupportedNonExe;
    }
    let lower = cleaned.replace('/', "\\").to_lowercase();
    if lower.starts_with("shell:") {
        return SwitchTargetResolution::UnsupportedNonExe;
    }
    if lnk_args.is_some_and(|args| !args.trim().is_empty()) {
        return SwitchTargetResolution::ShortcutWithArgs;
    }
    if normalize_exe_path_key(cleaned).is_some() {
        return SwitchTargetResolution::EligibleExe;
    }
    if lower.ends_with(".lnk") {
        let file_name = lower.rsplit('\\').next().unwrap_or(lower.as_str());
        if file_name.len() > 4 {
            return SwitchTargetResolution::EligibleShortcut;
        }
    }
    SwitchTargetResolution::UnsupportedNonExe
}

/// 判断本次启动请求是否允许先尝试切回已运行窗口。
pub fn should_try_switch_to_running(
    enabled: bool,
    as_admin: bool,
    force_new_instance: bool,
    is_uwp: bool,
    is_dir: bool,
    target_path: &str,
    lnk_args: Option<&str>,
) -> bool {
    matches!(
        classify_switch_target(
            enabled,
            as_admin,
            force_new_instance,
            is_uwp,
            is_dir,
            target_path,
            lnk_args,
        ),
        SwitchTargetResolution::EligibleExe | SwitchTargetResolution::EligibleShortcut
    )
}

/// 精确比对两个可执行文件路径（均经 `normalize_exe_path_key` 规范化后相等，杜绝同名不同目录误匹配）。
pub fn exe_paths_match(candidate_exe: &str, target_exe: &str) -> bool {
    match (
        normalize_exe_path_key(candidate_exe),
        normalize_exe_path_key(target_exe),
    ) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_exe_path_key_strips_quotes_prefix_and_normalizes_slashes_case() {
        assert_eq!(
            normalize_exe_path_key(r#"  "\\?\C:/Program Files/App/Demo.EXE"  "#).as_deref(),
            Some(r"c:\program files\app\demo.exe")
        );
        assert_eq!(
            normalize_exe_path_key(r"\\?\UNC\Server\Share\Tool.exe").as_deref(),
            Some(r"\\server\share\tool.exe")
        );
        assert_eq!(normalize_exe_path_key(r"C:\Apps\.exe"), None);
        assert_eq!(normalize_exe_path_key(r"C:\Apps\notes.txt"), None);
        assert_eq!(normalize_exe_path_key(r"C:\Apps\site.url"), None);
        assert_eq!(normalize_exe_path_key(r"C:\Apps\app.lnk"), None);
        assert_eq!(normalize_exe_path_key("   "), None);
    }

    #[test]
    fn exe_paths_match_rejects_same_filename_in_different_directories() {
        assert!(exe_paths_match(
            r"\\?\D:\Portable\App\tool.exe",
            r#""d:/portable/app/TOOL.EXE""#
        ));
        assert!(!exe_paths_match(
            r"C:\Program Files\Tool\tool.exe",
            r"D:\Portable\Tool\tool.exe"
        ));
        assert!(!exe_paths_match(r"C:\Apps\tool.lnk", r"C:\Apps\tool.lnk"));
    }

    #[test]
    fn should_try_switch_to_running_enforces_all_safety_gates() {
        assert!(should_try_switch_to_running(
            true,
            false,
            false,
            false,
            false,
            r"C:\Apps\code.exe",
            None
        ));
        assert!(should_try_switch_to_running(
            true,
            false,
            false,
            false,
            false,
            r"C:\Users\Public\Desktop\WeChat.lnk",
            Some("   ")
        ));

        // 开关关闭、管理员运行、Shift 强制新开、UWP、目录全部拒绝。
        assert!(!should_try_switch_to_running(false, false, false, false, false, r"C:\Apps\a.exe", None));
        assert!(!should_try_switch_to_running(true, true, false, false, false, r"C:\Apps\a.exe", None));
        assert!(!should_try_switch_to_running(true, false, true, false, false, r"C:\Apps\a.exe", None));
        assert!(!should_try_switch_to_running(true, false, false, true, false, r"C:\Apps\a.exe", None));
        assert!(!should_try_switch_to_running(true, false, false, false, true, r"C:\Apps\a.exe", None));

        // 带参数 .lnk 明确返回 ShortcutWithArgs 并拒绝切窗。
        assert_eq!(
            classify_switch_target(
                true,
                false,
                false,
                false,
                false,
                r"C:\Desktop\Chrome PWA.lnk",
                Some("--app-id=abcdef")
            ),
            SwitchTargetResolution::ShortcutWithArgs
        );
        assert!(!should_try_switch_to_running(
            true,
            false,
            false,
            false,
            false,
            r"C:\Desktop\Chrome PWA.lnk",
            Some("--profile-directory=Work")
        ));

        // .url、普通文档与 shell:AppsFolder 全部拒绝。
        for target in [
            r"C:\Desktop\Link.url",
            r"C:\Docs\report.pdf",
            r"C:\Docs\readme.txt",
            r"C:\Docs\spec.docx",
            r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
            r"C:\Desktop\.lnk",
        ] {
            assert_eq!(
                classify_switch_target(true, false, false, false, false, target, None),
                SwitchTargetResolution::UnsupportedNonExe,
                "expected UnsupportedNonExe for {target}"
            );
        }
    }
}
