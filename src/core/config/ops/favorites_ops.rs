use super::super::expand_env_vars;
use super::super::schema::{AppConfig, CustomAppConfig};
use super::custom_app_display_name;

impl AppConfig {
    pub fn is_excluded(&self, name: &str) -> bool {
        let lower = name.to_lowercase();
        self.filters
            .exclude_keywords
            .iter()
            .any(|kw| !kw.is_empty() && lower.contains(&kw.to_lowercase()))
    }

    pub fn is_hidden(&self, name: &str) -> bool {
        self.filters
            .hidden_apps
            .iter()
            .any(|h| h.eq_ignore_ascii_case(name))
    }

    pub fn hidden_apps(&self) -> &[String] {
        &self.filters.hidden_apps
    }

    pub fn hide_app(&mut self, name: &str) -> bool {
        let trimmed = name.trim();
        if trimmed.is_empty() || self.is_hidden(trimmed) {
            return false;
        }
        self.filters.hidden_apps.push(trimmed.to_string());
        true
    }

    pub fn unhide_app(&mut self, name: &str) -> bool {
        let before = self.filters.hidden_apps.len();
        self.filters
            .hidden_apps
            .retain(|h| !h.eq_ignore_ascii_case(name.trim()));
        self.filters.hidden_apps.len() != before
    }

    pub fn clear_hidden_apps(&mut self) -> usize {
        let count = self.filters.hidden_apps.len();
        self.filters.hidden_apps.clear();
        count
    }

    #[allow(dead_code)]
    pub fn toggle_favorite(&mut self, name: &str) -> bool {
        if let Some(pos) = self
            .favorites
            .apps
            .iter()
            .position(|a| a.eq_ignore_ascii_case(name))
        {
            self.favorites.apps.remove(pos);
            false
        } else {
            self.favorites.apps.push(name.to_string());
            true
        }
    }

    fn favorite_match_keys(&self, display_name: &str) -> Vec<String> {
        let needle = display_name.trim();
        let mut match_keys: Vec<String> = vec![needle.to_string()];
        for (key, entry) in &self.overrides {
            if entry
                .display_name
                .as_deref()
                .map(str::trim)
                .is_some_and(|d| !d.is_empty() && d.eq_ignore_ascii_case(needle))
            {
                match_keys.push(key.trim().to_string());
            }
        }
        match_keys
    }

    /// 判断 `display_name`（含 `overrides.display_name` 反查键）是否已收藏，与切换口径一致。
    pub fn is_favorite_matching(&self, display_name: &str) -> bool {
        let match_keys = self.favorite_match_keys(display_name);
        self.favorites.apps.iter().any(|fav| {
            let f = fav.trim();
            match_keys.iter().any(|k| !k.is_empty() && f.eq_ignore_ascii_case(k))
        })
    }

    /// 切换 ★ 常用并兼容 `overrides.display_name` 反查：
    /// 若 `favorites.apps` 中存在 `display_name` 或任何 `overrides` 里 `display_name` 等于该值的原键名（大小写无关），
    /// 全部移除并返回 `false`；否则追加 `display_name` 并返回 `true`。
    pub fn toggle_favorite_matching(&mut self, display_name: &str) -> bool {
        let match_keys = self.favorite_match_keys(display_name);
        let before = self.favorites.apps.len();
        self.favorites.apps.retain(|fav| {
            let f = fav.trim();
            !match_keys.iter().any(|k| !k.is_empty() && f.eq_ignore_ascii_case(k))
        });
        if self.favorites.apps.len() != before {
            false
        } else {
            self.favorites.apps.push(display_name.to_string());
            true
        }
    }

    pub fn move_favorite_up(&mut self, name: &str) -> bool {
        let Some(pos) = self
            .favorites
            .apps
            .iter()
            .position(|a| a.eq_ignore_ascii_case(name.trim()))
        else {
            return false;
        };
        if pos == 0 {
            return false;
        }
        self.favorites.apps.swap(pos, pos - 1);
        true
    }

    pub fn move_favorite_down(&mut self, name: &str) -> bool {
        let Some(pos) = self
            .favorites
            .apps
            .iter()
            .position(|a| a.eq_ignore_ascii_case(name.trim()))
        else {
            return false;
        };
        if pos + 1 >= self.favorites.apps.len() {
            return false;
        }
        self.favorites.apps.swap(pos, pos + 1);
        true
    }

    pub fn move_favorite_to_top(&mut self, name: &str) -> bool {
        let Some(pos) = self
            .favorites
            .apps
            .iter()
            .position(|a| a.eq_ignore_ascii_case(name.trim()))
        else {
            return false;
        };
        if pos == 0 {
            return false;
        }
        let item = self.favorites.apps.remove(pos);
        self.favorites.apps.insert(0, item);
        true
    }

    pub fn move_favorite_to_bottom(&mut self, name: &str) -> bool {
        let Some(pos) = self
            .favorites
            .apps
            .iter()
            .position(|a| a.eq_ignore_ascii_case(name.trim()))
        else {
            return false;
        };
        if pos + 1 >= self.favorites.apps.len() {
            return false;
        }
        let item = self.favorites.apps.remove(pos);
        self.favorites.apps.push(item);
        true
    }

    pub fn add_custom_app(&mut self, name: String, path: String, pin_to_favorites: bool) {
        let uri_key = super::super::custom_apps::uri_dedup_key(&path);
        let norm_local = |raw: &str| {
            let expanded = expand_env_vars(raw);
            let unquoted = crate::core::custom_target::strip_outer_quotes(&expanded);
            crate::core::app_dedup::normalize_target_path(unquoted)
        };
        let target_local_key = uri_key.is_none().then(|| norm_local(&path));
        if !self.custom_apps.iter().any(|c| {
            if let Some(expected) = uri_key.as_deref() {
                super::super::custom_apps::uri_dedup_key(&c.path).as_deref() == Some(expected)
            } else {
                let candidate = norm_local(&c.path);
                c.trimmed_args().is_none()
                    && !candidate.is_empty()
                    && target_local_key.as_deref() == Some(candidate.as_str())
            }
        }) {
            self.custom_apps.push(CustomAppConfig {
                name: name.clone(),
                path,
                args: None,
                working_dir: None,
                run_as_admin: false,
            });
        }
        if pin_to_favorites
            && !self
                .favorites
                .apps
                .iter()
                .any(|f| f.eq_ignore_ascii_case(&name))
        {
            self.favorites.apps.push(name);
        }
    }

    pub fn toggle_custom_app_admin_at(&mut self, idx: usize) -> bool {
        let Some(entry) = self.custom_apps.get_mut(idx) else {
            return false;
        };
        if entry.allowed_uri_scheme().is_some() {
            entry.run_as_admin = false;
            return false;
        }
        if !entry.supports_run_as_admin() {
            return false;
        }
        entry.run_as_admin = !entry.run_as_admin;
        true
    }

    pub fn remove_custom_app(&mut self, target_path: &str, name: &str) -> bool {
        let before = self.custom_apps.len();
        self.custom_apps.retain(|c| {
            let expanded = expand_env_vars(&c.path);
            !expanded.eq_ignore_ascii_case(target_path) && !c.path.eq_ignore_ascii_case(target_path)
        });
        let removed = self.custom_apps.len() != before;
        if removed {
            self.favorites.apps.retain(|f| !f.eq_ignore_ascii_case(name));
        }
        removed
    }

    pub fn remove_custom_app_at(&mut self, idx: usize) -> Option<String> {
        if idx >= self.custom_apps.len() {
            return None;
        }
        let removed = self.custom_apps.remove(idx);
        let display_name = custom_app_display_name(&removed);
        let trimmed_display = display_name.trim();
        let still_referenced = self
            .custom_apps
            .iter()
            .any(|c| custom_app_display_name(c).trim().eq_ignore_ascii_case(trimmed_display));
        if !trimmed_display.is_empty() && !still_referenced {
            self.favorites
                .apps
                .retain(|f| !f.trim().eq_ignore_ascii_case(trimmed_display));
        }
        Some(display_name)
    }

    /// 重命名应用时同步迁移 `favorites.apps`、`folders[].app_names` 与 `overrides` 键名引用（均去重防撞）。
    pub fn rename_app_references(&mut self, old_name: &str, new_name: &str) {
        let old_trimmed = old_name.trim();
        let new_trimmed = new_name.trim();
        if old_trimmed.is_empty()
            || new_trimmed.is_empty()
            || old_trimmed.eq_ignore_ascii_case(new_trimmed)
        {
            return;
        }
        rename_name_list(&mut self.favorites.apps, old_trimmed, new_trimmed);
        for folder in &mut self.folders {
            rename_name_list(&mut folder.app_names, old_trimmed, new_trimmed);
        }
        let old_key = self
            .overrides
            .keys()
            .find(|k| k.trim().eq_ignore_ascii_case(old_trimmed))
            .cloned();
        let new_exists = self
            .overrides
            .keys()
            .any(|k| k.trim().eq_ignore_ascii_case(new_trimmed));
        if let Some(old_key) = old_key {
            if !new_exists {
                if let Some(entry) = self.overrides.remove(&old_key) {
                    self.overrides.insert(new_trimmed.to_string(), entry);
                }
            }
        }
    }
}

fn rename_name_list(list: &mut Vec<String>, old_name: &str, new_name: &str) {
    let has_new = list
        .iter()
        .any(|item| item.trim().eq_ignore_ascii_case(new_name));
    if has_new {
        list.retain(|item| !item.trim().eq_ignore_ascii_case(old_name));
        return;
    }
    let mut replaced = false;
    let mut out = Vec::with_capacity(list.len());
    for item in list.drain(..) {
        if item.trim().eq_ignore_ascii_case(old_name) {
            if !replaced {
                out.push(new_name.to_string());
                replaced = true;
            }
        } else {
            out.push(item);
        }
    }
    *list = out;
}
