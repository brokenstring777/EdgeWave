use std::collections::HashSet;

/// 应用来源优先级：数值越小优先级越高。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AppSource {
    Custom = 0,
    Desktop = 1,
    StartMenu = 2,
    Uwp = 3,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DedupEntry<T> {
    pub source: AppSource,
    pub display_name: String,
    pub target: String,
    pub resolved_target: Option<String>,
    pub resolved_args: Option<String>,
    pub is_uwp: bool,
    pub payload: T,
}

/// 归一化文件系统路径用于跨来源目标去重（统一分隔符、合并冗余斜杠、去末尾斜杠、转小写）。
pub fn normalize_target_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let replaced = trimmed.replace('/', "\\");
    let is_unc = replaced.starts_with("\\\\");
    let mut collapsed = String::with_capacity(replaced.len());
    let mut prev_slash = false;
    for ch in replaced.chars() {
        if ch == '\\' {
            if !prev_slash {
                collapsed.push(ch);
            }
            prev_slash = true;
        } else {
            collapsed.push(ch);
            prev_slash = false;
        }
    }
    if is_unc && !collapsed.starts_with("\\\\") {
        collapsed.insert(0, '\\');
    }
    while collapsed.len() > 3 && collapsed.ends_with('\\') {
        collapsed.pop();
    }
    collapsed.to_lowercase()
}

/// 计算跨来源去重键：
/// - UWP 应用按归一化 AUMID 去重；
/// - 普通程序/快捷方式按归一化后的真实目标路径（优先 `.lnk` 解析目标）与参数去重；
/// - 名称相同但实际目标不同的应用拥有不同去重键，不会被误吞。
pub fn compute_dedup_key(
    display_name: &str,
    target: &str,
    resolved_target: Option<&str>,
    resolved_args: Option<&str>,
    is_uwp: bool,
) -> String {
    let target_trim = target.trim();
    let lower_target = target_trim.to_ascii_lowercase();
    if is_uwp || lower_target.starts_with("shell:appsfolder\\") {
        let aumid = lower_target
            .strip_prefix("shell:appsfolder\\")
            .unwrap_or(&lower_target)
            .trim();
        if !aumid.is_empty() {
            return format!("uwp:{aumid}");
        }
    }

    let resolved = resolved_target
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Ok((_, normalized)) = crate::core::custom_target::parse_allowed_uri(target_trim)
        .or_else(|e| match resolved {
            Some(r) => crate::core::custom_target::parse_allowed_uri(r),
            None => Err(e),
        })
    {
        return format!("uri:{normalized}");
    }
    let chosen = resolved.unwrap_or(target_trim);
    let norm_path = normalize_target_path(chosen);
    if !norm_path.is_empty() {
        let norm_args = resolved_args
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase());
        return match norm_args {
            Some(args) => format!("path:{norm_path}|args:{args}"),
            None => format!("path:{norm_path}"),
        };
    }

    format!("name:{}", display_name.trim().to_lowercase())
}

/// 按来源优先级（自定义 > 桌面 > 开始菜单 > UWP）稳定去重，同目标保留高优先级项。
pub fn deduplicate_entries<T>(mut entries: Vec<DedupEntry<T>>) -> Vec<DedupEntry<T>> {
    entries.sort_by_key(|e| e.source);
    let mut seen = HashSet::with_capacity(entries.len());
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let key = compute_dedup_key(
            &entry.display_name,
            &entry.target,
            entry.resolved_target.as_deref(),
            entry.resolved_args.as_deref(),
            entry.is_uwp,
        );
        if seen.insert(key) {
            out.push(entry);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_slashes_case_and_trailing_separator() {
        assert_eq!(
            normalize_target_path(r"C:/Program Files//App\"),
            r"c:\program files\app"
        );
        assert_eq!(
            normalize_target_path(r"\\Server\Share\Tool\\"),
            r"\\server\share\tool"
        );
        assert_eq!(normalize_target_path(r"C:\"), r"c:\");
    }

    #[test]
    fn deduplicates_same_target_preferring_custom_then_desktop() {
        let entries = vec![
            DedupEntry {
                source: AppSource::StartMenu,
                display_name: "Chrome".to_string(),
                target: r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Google Chrome.lnk".to_string(),
                resolved_target: Some(r"C:\Program Files\Google\Chrome\Application\chrome.exe".to_string()),
                resolved_args: None,
                is_uwp: false,
                payload: "start",
            },
            DedupEntry {
                source: AppSource::Desktop,
                display_name: "Google Chrome".to_string(),
                target: r"C:\Users\Public\Desktop\Google Chrome.lnk".to_string(),
                resolved_target: Some(r"c:/program files/google/chrome/application/chrome.exe".to_string()),
                resolved_args: None,
                is_uwp: false,
                payload: "desktop",
            },
            DedupEntry {
                source: AppSource::Custom,
                display_name: "浏览器".to_string(),
                target: r"C:\Program Files\Google\Chrome\Application\chrome.exe".to_string(),
                resolved_target: None,
                resolved_args: None,
                is_uwp: false,
                payload: "custom",
            },
        ];

        let deduped = deduplicate_entries(entries);
        assert_eq!(deduped.len(), 1);
        assert_eq!(deduped[0].payload, "custom");
    }

    #[test]
    fn keeps_same_display_name_when_targets_differ() {
        let entries = vec![
            DedupEntry {
                source: AppSource::Desktop,
                display_name: "工具".to_string(),
                target: r"C:\Users\Test\Desktop\工具.lnk".to_string(),
                resolved_target: Some(r"D:\ToolsA\tool.exe".to_string()),
                resolved_args: None,
                is_uwp: false,
                payload: "a",
            },
            DedupEntry {
                source: AppSource::StartMenu,
                display_name: "工具".to_string(),
                target: r"C:\ProgramData\Start Menu\工具.lnk".to_string(),
                resolved_target: Some(r"D:\ToolsB\tool.exe".to_string()),
                resolved_args: None,
                is_uwp: false,
                payload: "b",
            },
        ];

        let deduped = deduplicate_entries(entries);
        assert_eq!(deduped.len(), 2);
        assert_eq!(deduped[0].payload, "a");
        assert_eq!(deduped[1].payload, "b");
    }

    #[test]
    fn distinguishes_shared_host_exe_with_different_arguments() {
        let k1 = compute_dedup_key(
            "配置 A",
            r"C:\A.lnk",
            Some(r"C:\Windows\System32\cmd.exe"),
            Some("/k a.bat"),
            false,
        );
        let k2 = compute_dedup_key(
            "配置 B",
            r"C:\B.lnk",
            Some(r"C:\Windows\System32\cmd.exe"),
            Some("/k b.bat"),
            false,
        );
        assert_ne!(k1, k2);
    }

    #[test]
    fn deduplicates_uwp_by_aumid_case_insensitively() {
        let entries = vec![
            DedupEntry {
                source: AppSource::Uwp,
                display_name: "Calculator".to_string(),
                target: r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".to_string(),
                resolved_target: None,
                resolved_args: None,
                is_uwp: true,
                payload: "uwp",
            },
            DedupEntry {
                source: AppSource::Custom,
                display_name: "计算器".to_string(),
                target: r"shell:appsfolder\microsoft.windowscalculator_8wekyb3d8bbwe!app".to_string(),
                resolved_target: None,
                resolved_args: None,
                is_uwp: true,
                payload: "custom_uwp",
            },
        ];

        let deduped = deduplicate_entries(entries);
        assert_eq!(deduped.len(), 1);
        assert_eq!(deduped[0].payload, "custom_uwp");
    }

    #[test]
    fn keeps_multiple_custom_profiles_for_same_exe_and_blocks_window_switch() {
        use crate::core::model::app_entry_id;
        use crate::core::window_switch::{
            classify_switch_target, should_try_switch_to_running, SwitchTargetResolution,
        };

        let chrome = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
        let entries = vec![
            DedupEntry {
                source: AppSource::Custom,
                display_name: "Chrome Work".to_string(),
                target: chrome.to_string(),
                resolved_target: None,
                resolved_args: Some("--profile-directory=Work".to_string()),
                is_uwp: false,
                payload: "work",
            },
            DedupEntry {
                source: AppSource::Custom,
                display_name: "Chrome Personal".to_string(),
                target: chrome.to_string(),
                resolved_target: None,
                resolved_args: Some("--profile-directory=Personal".to_string()),
                is_uwp: false,
                payload: "personal",
            },
            DedupEntry {
                source: AppSource::Desktop,
                display_name: "Google Chrome".to_string(),
                target: r"C:\Users\Public\Desktop\Google Chrome.lnk".to_string(),
                resolved_target: Some(chrome.to_string()),
                resolved_args: None,
                is_uwp: false,
                payload: "default",
            },
        ];

        let deduped = deduplicate_entries(entries);
        assert_eq!(deduped.len(), 3);
        let ids: Vec<String> = deduped
            .iter()
            .map(|e| app_entry_id(&e.target, e.resolved_args.as_deref()))
            .collect();
        assert_ne!(ids[0], ids[1]);

        assert_eq!(
            classify_switch_target(
                true,
                false,
                false,
                false,
                false,
                chrome,
                Some("--profile-directory=Work")
            ),
            SwitchTargetResolution::ShortcutWithArgs
        );
        assert!(!should_try_switch_to_running(
            true,
            false,
            false,
            false,
            false,
            chrome,
            Some("--profile-directory=Work")
        ));
    }

    #[test]
    fn allowed_uri_dedup_preserves_path_and_query_case_and_trailing_slash() {
        let k_upper = compute_dedup_key("Doc A", "HTTPS://Example.COM/Wiki/Foo/", None, None, false);
        let k_lower = compute_dedup_key("Doc B", "https://example.com/wiki/foo/", None, None, false);
        let k_no_slash = compute_dedup_key("Doc C", "https://example.com/Wiki/Foo", None, None, false);
        let k_same_host_case = compute_dedup_key("Doc D", "httpS://EXAMPLE.com/Wiki/Foo/", None, None, false);
        let k_query_a = compute_dedup_key("Doc E", "https://example.com/p?K=AbC", None, None, false);
        let k_query_b = compute_dedup_key("Doc F", "https://example.com/p?K=abc", None, None, false);

        assert_eq!(k_upper, "uri:https://example.com/Wiki/Foo/");
        assert_eq!(k_upper, k_same_host_case);
        assert_ne!(k_upper, k_lower);
        assert_ne!(k_upper, k_no_slash);
        assert_ne!(k_query_a, k_query_b);

        // resolved_target 为白名单 URI 时同样保留大小写
        let k_resolved = compute_dedup_key(
            "Doc R",
            r"C:\Dummy\link.txt",
            Some("HTTPS://Example.COM/Path/Case/"),
            None,
            false,
        );
        assert_eq!(k_resolved, "uri:https://example.com/Path/Case/");
    }
}
