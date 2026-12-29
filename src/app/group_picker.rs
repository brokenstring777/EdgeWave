//! 虚拟应用分组（`app_group`）快速勾选组建模式的纯状态逻辑：筛选、置顶排序、连续切换与退出汇总。

use super::{AppState, TopBarMode};
use crate::core::layout::HitTarget;
use crate::core::model::{AppEntry, FolderKind};
use crate::core::search;

impl AppState {
    pub fn is_editing_app_group(&self) -> bool {
        matches!(self.top_bar, TopBarMode::EditAppGroup { .. })
    }

    pub fn active_group_picker_id(&self) -> Option<&str> {
        match &self.top_bar {
            TopBarMode::EditAppGroup { group_id, .. } => Some(group_id.as_str()),
            _ => None,
        }
    }

    pub fn active_group_picker_info(&self) -> Option<(&str, &str, usize)> {
        let TopBarMode::EditAppGroup {
            group_id,
            group_name,
            ..
        } = &self.top_bar
        else {
            return None;
        };
        let count = self
            .snapshot
            .folders
            .iter()
            .find(|f| f.id == *group_id && f.kind == FolderKind::AppGroup)
            .map_or(0, |f| f.app_names.len());
        Some((group_id.as_str(), group_name.as_str(), count))
    }

    pub fn is_app_in_active_group(&self, app_name: &str) -> bool {
        let Some(gid) = self.active_group_picker_id() else {
            return false;
        };
        let needle = app_name.trim();
        self.snapshot
            .folders
            .iter()
            .find(|f| f.id == gid && f.kind == FolderKind::AppGroup)
            .is_some_and(|f| {
                f.app_names
                    .iter()
                    .any(|n| n.trim().eq_ignore_ascii_case(needle))
            })
    }

    pub fn enter_group_picker(&mut self, group_id: String, group_name: String) {
        let initial_count = self
            .snapshot
            .folders
            .iter()
            .find(|f| f.id == group_id && f.kind == FolderKind::AppGroup)
            .map_or(0, |f| f.app_names.len());
        self.top_bar = TopBarMode::EditAppGroup {
            group_id,
            group_name,
            initial_count,
        };
        self.search_entered_from_peek = false;
        self.search_editor.clear();
        self.search_folder_results.clear();
        self.search_selected = 0;
        self.snap_main_scroll(0.0);
        self.keyboard_focus = None;
        self.hover = HitTarget::None;
        self.context_menu = None;
        self.cancel_list_scroll_cue();
        self.close_folder();
        self.refresh_group_picker_results();
        self.entrance.restart_list();
        self.rebuild_layout();
    }

    /// 退出快速勾选模式；若成员数量相对进入时发生变化，返回最新成员数以供汇总 Toast。
    pub fn exit_group_picker(&mut self) -> Option<usize> {
        let TopBarMode::EditAppGroup {
            group_id,
            initial_count,
            ..
        } = self.top_bar.clone()
        else {
            return None;
        };
        let final_count = self
            .snapshot
            .folders
            .iter()
            .find(|f| f.id == group_id && f.kind == FolderKind::AppGroup)
            .map_or(0, |f| f.app_names.len());
        self.search_editor.clear();
        self.clear_search_buffers();
        self.search_selected = 0;
        self.snap_main_scroll(0.0);
        self.keyboard_focus = None;
        self.top_bar = TopBarMode::Hidden;
        self.cancel_list_scroll_cue();
        self.rebuild_layout();
        (final_count != initial_count).then_some(final_count)
    }

    /// 在快速勾选模式下刷新候选清单：
    /// 空查询按「已加入（组内稳定顺序） -> 未加入（拼音/名称序）」排列；
    /// 非空查询复用拼音与多词空格分词过滤，同样保证已加入项置顶且组内稳定。
    pub fn refresh_group_picker_results(&mut self) {
        let Some(gid) = self.active_group_picker_id().map(str::to_string) else {
            return;
        };
        let member_names: Vec<String> = self
            .snapshot
            .folders
            .iter()
            .find(|f| f.id == gid && f.kind == FolderKind::AppGroup)
            .map(|f| f.app_names.clone())
            .unwrap_or_default();

        let query = self.search_editor.text();
        let mut items: Vec<AppEntry> = if query.trim().is_empty() {
            let mut all = self.all_apps_cache.clone();
            all.sort_by(|a, b| {
                a.pinyin_full
                    .to_lowercase()
                    .cmp(&b.pinyin_full.to_lowercase())
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
            all
        } else {
            search::filter_apps_with_recency_and_options(
                &self.all_apps_cache,
                query,
                &self.recent_launches,
                &self.snapshot.custom_launch_options,
            )
        };

        let missing_entries: Vec<AppEntry> = {
            let mut seen = std::collections::HashSet::new();
            member_names
                .iter()
                .filter_map(|member| {
                    let trimmed = member.trim();
                    if trimmed.is_empty() {
                        return None;
                    }
                    let key = trimmed.to_ascii_lowercase();
                    if !seen.insert(key.clone()) {
                        return None;
                    }
                    let exists = self
                        .all_apps_cache
                        .iter()
                        .any(|a| a.name.trim().eq_ignore_ascii_case(trimmed));
                    if exists {
                        return None;
                    }
                    let (letter, pinyin_full, pinyin_initials) =
                        crate::core::pinyin_index::build_index(member);
                    Some(AppEntry {
                        id: format!("missing_member:{}", crate::core::model::fnv1a64_hex(&key)),
                        name: member.clone(),
                        target: String::new(),
                        kind: crate::core::model::AppKind::File,
                        letter,
                        pinyin_initials,
                        pinyin_full,
                        aliases: Vec::new(),
                        icon_path: None,
                        is_favorite: false,
                        is_custom: false,
                    })
                })
                .collect()
        };
        if !missing_entries.is_empty() {
            if query.trim().is_empty() {
                items.extend(missing_entries);
            } else {
                items.extend(search::filter_apps_with_recency_and_options(
                    &missing_entries,
                    query,
                    &self.recent_launches,
                    &self.snapshot.custom_launch_options,
                ));
            }
        }

        let member_rank = |name: &str| -> Option<usize> {
            let needle = name.trim();
            member_names
                .iter()
                .position(|m| m.trim().eq_ignore_ascii_case(needle))
        };
        // 稳定排序：组内成员按原成员表顺序置顶，非成员保留既有的拼音/名称序或匹配序。
        items.sort_by_key(|entry| match member_rank(&entry.name) {
            Some(pos) => (0u8, pos),
            None => (1u8, 0),
        });

        self.search_results = items;
        if self.search_results.is_empty() || self.search_selected >= self.search_results.len() {
            self.search_selected = 0;
        }
        self.refresh_search_highlights();
    }

    /// 同步内存快照中的虚拟分组成员并刷新勾选列表（不退出模式、不重扫全盘）。
    pub fn apply_group_member_toggle(&mut self, group_id: &str, app_name: &str, added: bool) {
        if let Some(spec) = self
            .snapshot
            .folders
            .iter_mut()
            .find(|f| f.id == group_id && f.kind == FolderKind::AppGroup)
        {
            if added {
                if !spec
                    .app_names
                    .iter()
                    .any(|n| n.trim().eq_ignore_ascii_case(app_name.trim()))
                {
                    spec.app_names.push(app_name.to_string());
                }
            } else {
                spec.app_names
                    .retain(|n| !n.trim().eq_ignore_ascii_case(app_name.trim()));
            }
        }
        if self.active_group_picker_id() == Some(group_id) {
            self.refresh_group_picker_results();
            self.rebuild_layout();
        }
    }

    pub fn selected_group_picker_app_name(&self) -> Option<String> {
        if !self.is_editing_app_group() {
            return None;
        }
        self.search_results
            .get(self.search_selected)
            .or_else(|| self.search_results.first())
            .map(|a| a.name.clone())
    }

    /// `Esc` 行为：若筛选框非空则先清空筛选词并返回 `true`；若已为空则返回 `false` 交由外层退出模式。
    pub fn clear_group_picker_filter_if_non_empty(&mut self) -> bool {
        if !self.is_editing_app_group() || self.search_editor.is_empty_visual() {
            return false;
        }
        if self.search_editor.clear() {
            self.sync_search_after_edit();
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::ClickOutcome;
    use crate::core::config::AppConfig;
    use crate::core::i18n::UiLang;
    use crate::core::model::{AppKind, FolderSort, FolderSpec, LauncherSnapshot};

    fn entry(id: &str, name: &str, initials: &str, full: &str, letter: &str) -> AppEntry {
        AppEntry {
            id: id.to_string(),
            name: name.to_string(),
            target: format!(r"C:\Apps\{id}.exe"),
            kind: AppKind::Exe,
            letter: letter.to_string(),
            pinyin_initials: initials.to_string(),
            pinyin_full: full.to_string(),
            aliases: Vec::new(),
            icon_path: None,
            is_favorite: false,
            is_custom: false,
        }
    }

    fn make_picker_app() -> AppState {
        let mut cfg = AppConfig::default();
        let gid = cfg
            .add_app_group("工作".to_string(), Some("微信"))
            .expect("create group");
        let mut app = AppState::new(cfg, 360.0, 800.0, UiLang::ZhCn);
        let mut groups = std::collections::BTreeMap::new();
        groups.insert(
            "V".to_string(),
            vec![entry("vscode", "Visual Studio Code", "vsc", "visualstudiocode", "V")],
        );
        groups.insert("W".to_string(), vec![entry("wx", "微信", "wx", "weixin", "W")]);
        groups.insert("Z".to_string(), vec![entry("zoom", "Zoom", "z", "zoom", "Z")]);
        groups.insert(
            "B".to_string(),
            vec![entry("bili", "哔哩哔哩", "blbl", "bilibili", "B")],
        );
        let snap = LauncherSnapshot {
            groups,
            folders: vec![FolderSpec {
                id: gid.clone(),
                name: "工作".to_string(),
                kind: FolderKind::AppGroup,
                path: None,
                app_names: vec!["微信".to_string()],
                max_items: 15,
                sort_by: FolderSort::Modified,
            }],
            total_apps: 4,
            ..LauncherSnapshot::default()
        };
        app.on_snapshot(snap);
        app.on_show();
        app.enter_group_picker(gid, "工作".to_string());
        app
    }

    #[test]
    fn group_picker_orders_members_first_then_pinyin_and_filters_multi_word() {
        let mut app = make_picker_app();
        let names: Vec<&str> = app.visible_apps().iter().map(|a| a.name.as_str()).collect();
        // 成员“微信”置顶，其余按拼音升序（bilibili < visualstudiocode < zoom）
        assert_eq!(names, vec!["微信", "哔哩哔哩", "Visual Studio Code", "Zoom"]);
        assert!(app.is_app_in_active_group("微信"));
        assert!(!app.is_app_in_active_group("Zoom"));

        // 拼音首字母过滤
        assert!(app.on_search_char('w'));
        assert!(app.on_search_char('x'));
        assert_eq!(app.visible_apps().len(), 1);
        assert_eq!(app.visible_apps()[0].name, "微信");

        // 多词空格过滤
        assert!(app.clear_group_picker_filter_if_non_empty());
        assert!(app.is_editing_app_group());
        for ch in "vs code".chars() {
            assert!(app.on_search_char(ch));
        }
        let filtered: Vec<&str> = app.visible_apps().iter().map(|a| a.name.as_str()).collect();
        assert_eq!(filtered, vec!["Visual Studio Code"]);
    }

    #[test]
    fn group_picker_click_and_keyboard_toggle_without_launching_or_exiting() {
        let mut app = make_picker_app();
        let gid = app.active_group_picker_id().unwrap().to_string();

        let zoom_row = app
            .layout
            .rows
            .iter()
            .find(|r| r.id == "zoom")
            .expect("zoom row")
            .rect;
        let zx = zoom_row.x + 20.0;
        let zy = zoom_row.y + 16.0;
        assert!(app.on_pointer_down(zx, zy));
        match app.on_left_click(zx, zy) {
            ClickOutcome::ToggleGroupMember(name) => assert_eq!(name, "Zoom"),
            other => panic!("expected ToggleGroupMember, got {other:?}"),
        }

        // 模拟 Host 执行原位切换：不退出模式且实时重排
        let added = app.config.toggle_app_in_group_by_id(&gid, "Zoom").unwrap();
        assert!(added);
        app.apply_group_member_toggle(&gid, "Zoom", added);
        assert!(app.is_editing_app_group());
        assert!(app.is_app_in_active_group("Zoom"));
        let names: Vec<&str> = app.visible_apps().iter().map(|a| a.name.as_str()).collect();
        // 组内保持稳定顺序：微信 -> Zoom
        assert_eq!(&names[..2], &["微信", "Zoom"]);

        // 键盘激活首项（微信）也仅返回 ToggleGroupMember，绝不启动应用
        match app.on_keyboard_activate() {
            ClickOutcome::ToggleGroupMember(name) => assert_eq!(name, "微信"),
            other => panic!("expected ToggleGroupMember, got {other:?}"),
        }
        let removed = app.config.toggle_app_in_group_by_id(&gid, "微信").unwrap();
        assert!(!removed);
        app.apply_group_member_toggle(&gid, "微信", removed);
        assert!(!app.is_app_in_active_group("微信"));
        assert!(app.is_editing_app_group());
        assert_eq!(app.exit_group_picker(), None);
        assert!(!app.is_editing_app_group());
    }

    #[test]
    fn group_picker_esc_clears_filter_first_and_exit_reports_changed_count() {
        let mut app = make_picker_app();
        let gid = app.active_group_picker_id().unwrap().to_string();
        assert!(app.on_search_char('z'));
        assert!(app.clear_group_picker_filter_if_non_empty());
        assert!(app.is_editing_app_group());
        assert!(!app.clear_group_picker_filter_if_non_empty());

        let added = app.config.toggle_app_in_group_by_id(&gid, "Zoom").unwrap();
        app.apply_group_member_toggle(&gid, "Zoom", added);
        assert_eq!(app.exit_group_picker(), Some(2));
        assert!(!app.is_editing_app_group());
    }

    #[test]
    fn group_picker_backspace_edit_sync_restores_full_candidate_list() {
        let mut app = make_picker_app();
        assert!(app.on_search_char('w'));
        assert!(app.on_search_char('x'));
        assert_eq!(app.visible_apps().len(), 1);
        assert_eq!(app.visible_apps()[0].name, "微信");

        // 模拟 text_input.rs 在 EditAppGroup 下执行 Backspace 后调用 sync_search_after_edit()
        assert!(app.active_editor_mut().unwrap().backspace());
        app.sync_search_after_edit();
        assert_eq!(app.search_query(), "w");

        assert!(app.active_editor_mut().unwrap().backspace());
        app.sync_search_after_edit();
        assert!(app.search_query().is_empty());

        let names: Vec<&str> = app.visible_apps().iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, vec!["微信", "哔哩哔哩", "Visual Studio Code", "Zoom"]);
        assert_eq!(app.layout.rows.len(), 4);
    }

    #[test]
    fn group_picker_surfaces_missing_members_filters_and_removes_them() {
        let mut cfg = AppConfig::default();
        let gid = cfg.add_app_group("清理测试".to_string(), Some("OldGhostApp")).unwrap();
        let mut app = AppState::new(cfg, 360.0, 800.0, UiLang::ZhCn);
        let mut groups = std::collections::BTreeMap::new();
        groups.insert("W".to_string(), vec![entry("wx", "微信", "wx", "weixin", "W")]);
        app.on_snapshot(LauncherSnapshot {
            groups,
            folders: vec![FolderSpec {
                id: gid.clone(), name: "清理测试".to_string(), kind: FolderKind::AppGroup,
                path: None, app_names: vec!["OldGhostApp".to_string()], max_items: 15, sort_by: FolderSort::Modified,
            }],
            total_apps: 1,
            ..LauncherSnapshot::default()
        });
        app.on_show();
        app.enter_group_picker(gid.clone(), "清理测试".to_string());

        let first = &app.visible_apps()[0];
        assert_eq!(first.name, "OldGhostApp");
        assert!(first.target.is_empty());
        assert!(first.id.starts_with("missing_member:"));
        assert!(app.is_app_in_active_group(&first.name));
        assert_eq!(app.active_group_picker_info().unwrap().2, 1);

        for ch in "ghost".chars() { assert!(app.on_search_char(ch)); }
        assert_eq!(app.visible_apps().len(), 1);
        assert_eq!(app.visible_apps()[0].name, "OldGhostApp");
        assert!(app.clear_group_picker_filter_if_non_empty());

        let row = app.layout.rows.iter().find(|r| r.id.starts_with("missing_member:")).unwrap().rect;
        assert!(app.on_pointer_down(row.x + 12.0, row.y + 12.0));
        match app.on_left_click(row.x + 12.0, row.y + 12.0) {
            ClickOutcome::ToggleGroupMember(name) => assert_eq!(name, "OldGhostApp"),
            other => panic!("expected ToggleGroupMember, got {other:?}"),
        }
        let added = app.config.toggle_app_in_group_by_id(&gid, "OldGhostApp").unwrap();
        assert!(!added);
        app.apply_group_member_toggle(&gid, "OldGhostApp", added);
        assert_eq!(app.active_group_picker_info().unwrap().2, 0);
        assert!(app.visible_apps().iter().all(|a| !a.id.starts_with("missing_member:")));
        assert_eq!(app.exit_group_picker(), Some(0));
    }
}
