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
    if matches!(
        crate::core::custom_target::classify_custom_target(cleaned),
        Ok(crate::core::custom_target::CustomTargetKind::AllowedUri(_))
    ) {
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

/// Z 序候选窗口摘要（由平台层单次 `EnumWindows` 采集，纯逻辑层零 `windows::`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowCandidate {
    pub hwnd_raw: isize,
    pub is_iconic: bool,
}

/// 同一应用多窗轮切状态机：记录上次成功切到的应用键与本轮已访问句柄。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowCycleState {
    last_exe_key: Option<String>,
    visited_hwnds: Vec<isize>,
}

impl WindowCycleState {
    /// 清空多窗轮切记忆。
    pub fn clear(&mut self) {
        self.last_exe_key = None;
        self.visited_hwnds.clear();
    }

    /// 规划下一个应切往的窗口句柄；仅返回新状态而不原地修改 `self`，避免 UIPI 失败污染状态。
    pub fn plan_next_window(
        &self,
        exe_key: &str,
        candidates_z_order: &[WindowCandidate],
        active_fg_hwnd: Option<isize>,
    ) -> Option<(isize, WindowCycleState)> {
        if candidates_z_order.is_empty() {
            return None;
        }
        if candidates_z_order.len() == 1 {
            let hwnd_raw = candidates_z_order[0].hwnd_raw;
            return Some((
                hwnd_raw,
                WindowCycleState {
                    last_exe_key: Some(exe_key.to_string()),
                    visited_hwnds: vec![hwnd_raw],
                },
            ));
        }

        let active_fg =
            active_fg_hwnd.filter(|fg| candidates_z_order.iter().any(|c| c.hwnd_raw == *fg));
        let Some(fg) = active_fg else {
            let picked = candidates_z_order
                .iter()
                .find(|c| !c.is_iconic)
                .unwrap_or(&candidates_z_order[0])
                .hwnd_raw;
            return Some((
                picked,
                WindowCycleState {
                    last_exe_key: Some(exe_key.to_string()),
                    visited_hwnds: vec![picked],
                },
            ));
        };

        let mut visited = if self.last_exe_key.as_deref() == Some(exe_key) {
            let mut kept: Vec<isize> = self
                .visited_hwnds
                .iter()
                .copied()
                .filter(|h| candidates_z_order.iter().any(|c| c.hwnd_raw == *h))
                .collect();
            if !kept.contains(&fg) {
                kept.push(fg);
            }
            kept
        } else {
            vec![fg]
        };

        let next_unvisited = candidates_z_order
            .iter()
            .find(|c| c.hwnd_raw != fg && !visited.contains(&c.hwnd_raw) && !c.is_iconic)
            .or_else(|| {
                candidates_z_order
                    .iter()
                    .find(|c| c.hwnd_raw != fg && !visited.contains(&c.hwnd_raw))
            })
            .map(|c| c.hwnd_raw);

        let picked = match next_unvisited {
            Some(hwnd_raw) => hwnd_raw,
            None => {
                visited = vec![fg];
                candidates_z_order
                    .iter()
                    .rev()
                    .find(|c| c.hwnd_raw != fg)
                    .map(|c| c.hwnd_raw)?
            }
        };
        visited.push(picked);

        Some((
            picked,
            WindowCycleState {
                last_exe_key: Some(exe_key.to_string()),
                visited_hwnds: visited,
            },
        ))
    }
}

/// 精确比对两个可执行文件路径（均经 `normalize_exe_path_key` 规范化后相等，杜绝同名不同目录误匹配）。
#[cfg(test)]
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
    fn allowed_uri_targets_never_enter_running_window_switch() {
        for uri in [
            "https://example.com/a",
            "http://localhost:3000",
            "ms-settings:sound",
        ] {
            assert_eq!(
                classify_switch_target(true, false, false, false, false, uri, None),
                SwitchTargetResolution::UnsupportedNonExe
            );
            assert!(!should_try_switch_to_running(true, false, false, false, false, uri, None));
        }
    }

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

    fn cand(hwnd_raw: isize, is_iconic: bool) -> WindowCandidate {
        WindowCandidate { hwnd_raw, is_iconic }
    }

    fn bring_to_front(z_order: &mut Vec<WindowCandidate>, hwnd_raw: isize) {
        if let Some(pos) = z_order.iter().position(|c| c.hwnd_raw == hwnd_raw) {
            let mut item = z_order.remove(pos);
            item.is_iconic = false;
            z_order.insert(0, item);
        }
    }

    #[test]
    fn plan_next_window_handles_empty_and_single_candidate() {
        let state = WindowCycleState::default();
        assert_eq!(state.plan_next_window("a.exe", &[], Some(1)), None);

        let (picked, next) = state
            .plan_next_window("a.exe", &[cand(42, true)], None)
            .expect("single window should return candidate");
        assert_eq!(picked, 42);
        assert_eq!(next.last_exe_key.as_deref(), Some("a.exe"));
        assert_eq!(next.visited_hwnds, vec![42]);
    }

    #[test]
    fn plan_next_window_prefers_non_iconic_when_app_not_foreground() {
        let state = WindowCycleState::default();
        let mixed = [cand(1, true), cand(2, false), cand(3, false)];
        let (picked, next) = state.plan_next_window("a.exe", &mixed, Some(999)).unwrap();
        assert_eq!(picked, 2);
        assert_eq!(next.visited_hwnds, vec![2]);

        let all_min = [cand(10, true), cand(20, true)];
        let (picked_min, next_min) = state.plan_next_window("a.exe", &all_min, None).unwrap();
        assert_eq!(picked_min, 10);
        assert_eq!(next_min.visited_hwnds, vec![10]);
    }

    #[test]
    fn plan_next_window_cycles_two_windows_without_stalling() {
        let mut z = vec![cand(1, false), cand(2, false)];
        let mut state = WindowCycleState::default();
        let mut fg = None;
        let mut seq = Vec::new();
        for _ in 0..4 {
            let (picked, next) = state.plan_next_window("a.exe", &z, fg).unwrap();
            seq.push(picked);
            state = next;
            bring_to_front(&mut z, picked);
            fg = Some(picked);
        }
        assert_eq!(seq, vec![1, 2, 1, 2]);
    }

    #[test]
    fn plan_next_window_cycles_three_windows_without_ping_pong() {
        let mut z = vec![cand(1, false), cand(2, false), cand(3, false)];
        let mut state = WindowCycleState::default();
        let mut fg = None;
        let mut seq = Vec::new();
        for _ in 0..6 {
            let (picked, next) = state.plan_next_window("a.exe", &z, fg).unwrap();
            seq.push(picked);
            state = next;
            bring_to_front(&mut z, picked);
            fg = Some(picked);
        }
        assert_eq!(seq, vec![1, 2, 3, 1, 2, 3]);
    }

    #[test]
    fn plan_next_window_handles_closed_window_and_app_switch_cleanly() {
        let z3 = vec![cand(1, false), cand(2, false), cand(3, false)];
        let (p1, s1) = WindowCycleState::default().plan_next_window("a.exe", &z3, None).unwrap();
        assert_eq!(p1, 1);
        let (p2, s2) = s1.plan_next_window("a.exe", &z3, Some(1)).unwrap();
        assert_eq!(p2, 2);

        // 窗口 2 关闭后继续轮切，不崩溃且转向剩余窗口 3。
        let z_after_close = vec![cand(1, false), cand(3, false)];
        let (p3, s3) = s2.plan_next_window("a.exe", &z_after_close, Some(1)).unwrap();
        assert_eq!(p3, 3);
        assert_eq!(s3.visited_hwnds, vec![1, 3]);

        // 切到其他应用（前台为 999）再切回时干净重置。
        let (p4, s4) = s3.plan_next_window("a.exe", &z_after_close, Some(999)).unwrap();
        assert_eq!(p4, 1);
        assert_eq!(s4.visited_hwnds, vec![1]);

        // 换目标 exe 时不继承旧应用的 visited 记录。
        let z_other = vec![cand(10, false), cand(20, false)];
        let (p5, s5) = s3.plan_next_window("b.exe", &z_other, Some(10)).unwrap();
        assert_eq!(p5, 20);
        assert_eq!(s5.last_exe_key.as_deref(), Some("b.exe"));
        assert_eq!(s5.visited_hwnds, vec![10, 20]);
    }

    #[test]
    fn plan_next_window_does_not_mutate_self_on_call() {
        let mut original = WindowCycleState::default();
        let z = vec![cand(1, false), cand(2, false), cand(3, false)];
        let (_, s1) = original.plan_next_window("a.exe", &z, None).unwrap();
        assert_eq!(original, WindowCycleState::default());

        let snapshot_before = s1.clone();
        let (p2, s2) = s1.plan_next_window("a.exe", &z, Some(1)).unwrap();
        assert_eq!(p2, 2);
        assert_eq!(s1, snapshot_before);
        assert_ne!(s2, snapshot_before);
        original.clear();
        assert_eq!(original, WindowCycleState::default());
    }
}
