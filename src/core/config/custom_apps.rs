//! 自定义快捷方式 2.0 精确索引定位与参数/工作目录配置修改（独立拆出以严守 `ops.rs <= 500` 行）。

use super::ops::custom_app_display_name;
use super::schema::{AppConfig, CustomAppConfig};
use super::expand_env_vars;
use crate::core::model::app_entry_id;

impl CustomAppConfig {
    /// 判断是否为 `shell:` UWP 路径（此类目标不支持命令行启动参数与工作目录）。
    pub fn is_uwp_path(&self) -> bool {
        self.path.trim().to_ascii_lowercase().starts_with("shell:")
    }
}

impl AppConfig {
    /// 按 `AppEntry.id` 优先精确反查 `custom_apps` 索引（保障同 EXE 多 Profile 100% 定位准确），
    /// 未命中时回退按路径 + 显示名匹配。
    pub fn find_custom_app_index_for_entry(
        &self,
        app_id: &str,
        name: &str,
        target: &str,
    ) -> Option<usize> {
        let trimmed_id = app_id.trim();
        if !trimmed_id.is_empty() {
            if let Some(pos) = self.custom_apps.iter().position(|c| {
                let expanded = expand_env_vars(&c.path);
                app_entry_id(&expanded, c.trimmed_args()) == trimmed_id
                    || app_entry_id(&c.path, c.trimmed_args()) == trimmed_id
            }) {
                return Some(pos);
            }
        }

        let trimmed_target = target.trim();
        let trimmed_name = name.trim();
        if trimmed_target.is_empty() || trimmed_name.is_empty() {
            return None;
        }
        self.custom_apps.iter().position(|c| {
            let expanded = expand_env_vars(&c.path);
            let path_match = expanded.eq_ignore_ascii_case(trimmed_target)
                || c.path.eq_ignore_ascii_case(trimmed_target);
            path_match && custom_app_display_name(c).eq_ignore_ascii_case(trimmed_name)
        })
    }

    /// 按索引更新自定义快捷方式启动参数：裁剪后空串置 `None`，非空置 `Some(s)`；仅在实际变化时返回 `true`。
    pub fn set_custom_app_args_at(&mut self, idx: usize, raw_args: &str) -> bool {
        let Some(entry) = self.custom_apps.get_mut(idx) else {
            return false;
        };
        let next = Some(raw_args.trim())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if entry.args == next {
            return false;
        }
        entry.args = next;
        true
    }

    /// 按索引更新自定义快捷方式工作目录：`None` 或裁剪后空串置 `None`，非空置 `Some(s)`；仅在实际变化时返回 `true`。
    pub fn set_custom_app_working_dir_at(&mut self, idx: usize, raw_dir: Option<&str>) -> bool {
        let Some(entry) = self.custom_apps.get_mut(idx) else {
            return false;
        };
        let next = raw_dir
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if entry.working_dir == next {
            return false;
        }
        entry.working_dir = next;
        true
    }
}
