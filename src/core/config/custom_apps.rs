//! 自定义快捷方式 2.0 精确索引定位与参数/工作目录配置修改（独立拆出以严守 `ops.rs <= 500` 行）。

use super::ops::custom_app_display_name;
use super::schema::{AppConfig, CustomAppConfig};
use super::expand_env_vars;
use crate::core::custom_target::{
    classify_custom_target, parse_allowed_uri, strip_outer_quotes, AllowedUriScheme,
    CustomTargetKind,
};
use crate::core::model::app_entry_id;

impl CustomAppConfig {
    /// 判断是否为 `shell:` UWP 路径（此类目标不支持命令行启动参数与工作目录）。
    pub fn is_uwp_path(&self) -> bool {
        self.path.trim().to_ascii_lowercase().starts_with("shell:")
    }

    /// 若为白名单 URI，返回对应协议；否则返回 `None`。
    pub fn allowed_uri_scheme(&self) -> Option<AllowedUriScheme> {
        match classify_custom_target(&self.path) {
            Ok(CustomTargetKind::AllowedUri(scheme)) => Some(scheme),
            _ => None,
        }
    }

    /// 非本地路径、非 `shell:` UWP 的 `scheme:` 目标（包括非法协议），需跳过本地路径存在性检查。
    pub fn is_external_uri(&self) -> bool {
        if self.is_uwp_path() {
            return false;
        }
        match classify_custom_target(&self.path) {
            Ok(CustomTargetKind::AllowedUri(_)) => true,
            Err(_) => !self.is_local_target_text(),
            Ok(CustomTargetKind::LocalPath) => false,
        }
    }

    fn is_local_target_text(&self) -> bool {
        let raw = strip_outer_quotes(&self.path).trim();
        raw.starts_with("\\\\")
            || (!raw.contains(':') && !raw.to_ascii_lowercase().starts_with("shell:"))
            || (raw.len() >= 3
                && raw.as_bytes()[0].is_ascii_alphabetic()
                && raw.as_bytes()[1] == b':'
                && (raw.as_bytes()[2] == b'\\' || raw.as_bytes()[2] == b'/'))
    }
}

/// 白名单 URI 的精准去重键：scheme 小写 + 完整 URI（path/query 大小写敏感）。
pub fn uri_dedup_key(raw: &str) -> Option<String> {
    parse_allowed_uri(raw).ok().map(|(_, normalized)| normalized)
}

impl AppConfig {
    /// 添加白名单链接自定义项：强制清空参数/工作目录/提权，按规范化 URI 精准去重。
    pub fn add_custom_link(
        &mut self,
        name: String,
        raw_uri: &str,
        pin_to_favorites: bool,
    ) -> Result<(), String> {
        let (_, normalized) = parse_allowed_uri(raw_uri)?;
        if self
            .custom_apps
            .iter()
            .any(|c| uri_dedup_key(&c.path).as_deref() == Some(normalized.as_str()))
        {
            return Err("该链接已存在".to_string());
        }
        self.custom_apps.push(CustomAppConfig {
            name,
            path: normalized,
            args: None,
            working_dir: None,
            run_as_admin: false,
        });
        if pin_to_favorites {
            let display = self
                .custom_apps
                .last()
                .map(custom_app_display_name)
                .unwrap_or_default();
            if !display.is_empty()
                && !self.favorites.apps.iter().any(|f| f.eq_ignore_ascii_case(&display))
            {
                self.favorites.apps.push(display);
            }
        }
        Ok(())
    }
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
                if let Some(norm) = uri_dedup_key(&c.path) {
                    app_entry_id(&norm, None) == trimmed_id
                } else {
                    let unquoted = strip_outer_quotes(&c.path);
                    let expanded = expand_env_vars(unquoted);
                    app_entry_id(&expanded, c.trimmed_args()) == trimmed_id
                        || app_entry_id(unquoted, c.trimmed_args()) == trimmed_id
                }
            }) {
                return Some(pos);
            }
        }

        let trimmed_target = target.trim();
        let trimmed_name = name.trim();
        if trimmed_target.is_empty() || trimmed_name.is_empty() {
            return None;
        }
        let target_uri = uri_dedup_key(trimmed_target);
        self.custom_apps.iter().position(|c| {
            let path_match = match (target_uri.as_deref(), uri_dedup_key(&c.path)) {
                (Some(expected), Some(actual)) => actual == expected,
                (Some(_), None) | (None, Some(_)) => false,
                (None, None) => {
                    let unquoted = strip_outer_quotes(&c.path);
                    let expanded = expand_env_vars(unquoted);
                    expanded.eq_ignore_ascii_case(trimmed_target)
                        || unquoted.eq_ignore_ascii_case(trimmed_target)
                }
            };
            path_match && custom_app_display_name(c).eq_ignore_ascii_case(trimmed_name)
        })
    }

    /// 按索引更新自定义快捷方式启动参数：裁剪后空串置 `None`，非空置 `Some(s)`；仅在实际变化时返回 `true`。
    pub fn set_custom_app_args_at(&mut self, idx: usize, raw_args: &str) -> bool {
        let Some(entry) = self.custom_apps.get_mut(idx) else {
            return false;
        };
        if entry.allowed_uri_scheme().is_some() {
            entry.args = None;
            return false;
        }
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
        if entry.allowed_uri_scheme().is_some() {
            entry.working_dir = None;
            return false;
        }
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
