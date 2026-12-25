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
        if !self
            .custom_apps
            .iter()
            .any(|c| {
                if let Some(expected) = uri_key.as_deref() {
                    super::super::custom_apps::uri_dedup_key(&c.path).as_deref()
                        == Some(expected)
                } else {
                    c.path.eq_ignore_ascii_case(&path) && c.trimmed_args().is_none()
                }
            })
        {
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
        let raw_name = removed.name.trim();
        let display_name = if raw_name.is_empty() {
            custom_app_display_name(&removed)
        } else {
            raw_name.to_string()
        };
        if !raw_name.is_empty()
            && !self
                .custom_apps
                .iter()
                .any(|c| c.name.trim().eq_ignore_ascii_case(raw_name))
        {
            self.favorites
                .apps
                .retain(|f| !f.trim().eq_ignore_ascii_case(raw_name));
        }
        Some(display_name)
    }
}
