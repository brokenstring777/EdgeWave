//! 应用自选图标配置：纯逻辑扩展名校验、环境变量展开与 overrides.custom_icon 读写。

use super::schema::AppConfig;
use std::path::Path;

pub const CUSTOM_ICON_EXTENSIONS: [&str; 3] = ["png", "ico", "exe"];

/// 展开 `%ENV_NAME%` 形式的环境变量；未知变量与不成对的 `%` 原样保留。
pub fn expand_custom_icon_path(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let name = &after[..end];
            let expanded = if name.is_empty() {
                None
            } else {
                std::env::var_os(name).map(|v| v.to_string_lossy().into_owned())
            };
            if let Some(value) = expanded {
                out.push_str(&value);
            } else {
                out.push('%');
                out.push_str(name);
                out.push('%');
            }
            rest = &after[end + 1..];
        } else {
            out.push_str(&rest[start..]);
            rest = "";
        }
    }
    out.push_str(rest);
    out
}

/// 校验并展开自选图标路径：仅接受 `.png` / `.ico` / `.exe`（大小写无关），合法时返回展开后的路径。
pub fn validate_custom_icon_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let expanded = expand_custom_icon_path(trimmed);
    let ext_ok = Path::new(&expanded)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            CUSTOM_ICON_EXTENSIONS
                .iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        });
    (ext_ok && !expanded.trim().is_empty()).then_some(expanded)
}

impl AppConfig {
    /// 读取指定应用已配置的自选图标原始路径（非空）。
    pub fn app_custom_icon(&self, app_name: &str) -> Option<String> {
        let key = self.override_key_for_app(app_name)?;
        self.overrides
            .get(&key)
            .and_then(|entry| entry.custom_icon.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }

    /// 兼容扫描阶段的原名与显示名，取第一个已配置的自选图标。
    pub fn custom_icon_for_app_names(&self, raw_name: &str, display_name: &str) -> Option<String> {
        for name in [raw_name, display_name] {
            if let Some(icon) = self.app_custom_icon(name) {
                return Some(icon);
            }
        }
        None
    }

    /// 设置自选图标：仅接受 `.png` / `.ico` / `.exe`（扩展名大小写无关）。
    /// 非法路径返回 `false` 且不修改配置；合法时保存原始（含环境变量）路径。
    pub fn set_app_custom_icon(&mut self, app_name: &str, icon_path: &str) -> bool {
        if validate_custom_icon_path(icon_path).is_none() {
            return false;
        }
        let trimmed = icon_path.trim();
        let key = match self.override_key_for_app(app_name) {
            Some(key) => key,
            None if !app_name.trim().is_empty() => app_name.trim().to_string(),
            None => return false,
        };
        self.overrides.entry(key).or_default().custom_icon = Some(trimmed.to_string());
        true
    }

    /// 清除自选图标；若该覆写条目已全部为空则整条移除。
    pub fn clear_app_custom_icon(&mut self, app_name: &str) {
        let Some(key) = self.override_key_for_app(app_name) else {
            return;
        };
        let remove = if let Some(entry) = self.overrides.get_mut(&key) {
            entry.custom_icon = None;
            entry.is_empty()
        } else {
            false
        };
        if remove {
            self.overrides.remove(&key);
        }
    }
}
