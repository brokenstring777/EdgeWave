//! 应用自定义搜索别名：纯逻辑解析、格式化与配置读写（零 Win32 依赖）。

use super::schema::AppConfig;
use std::collections::HashSet;

/// 单个应用最多保存的别名条数。
pub const MAX_APP_ALIASES: usize = 12;
/// 单条别名最多字符数（超出安全截断）。
pub const MAX_APP_ALIAS_CHARS: usize = 24;
/// 顶部原生别名输入框需要的最大字符容量（12 条 × (24 + 2 分隔符) 向上取整）。
pub const MAX_ALIAS_INPUT_CHARS: usize = MAX_APP_ALIASES * (MAX_APP_ALIAS_CHARS + 2);

fn is_alias_delimiter(c: char) -> bool {
    matches!(c, ',' | '，' | ';' | '；') || c.is_whitespace()
}

fn normalize_single_alias(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(MAX_APP_ALIAS_CHARS).collect())
}

fn normalize_alias_list(aliases: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for raw in aliases {
        let Some(alias) = normalize_single_alias(raw) else {
            continue;
        };
        if seen.insert(alias.to_lowercase()) {
            out.push(alias);
            if out.len() >= MAX_APP_ALIASES {
                break;
            }
        }
    }
    out
}

/// 解析用户输入：按中英文逗号、分号或空白拆分，trim、去空、大小写无关去重，
/// 单条超长截断到 24 字符，最多保留 12 条。
pub fn parse_alias_input(text: &str) -> Vec<String> {
    let tokens: Vec<String> = text
        .split(is_alias_delimiter)
        .filter_map(normalize_single_alias)
        .collect();
    normalize_alias_list(&tokens)
}

/// 格式化为回显字符串（以 `", "` 拼接，同样执行规范化与条数上限）。
pub fn format_alias_input(aliases: &[String]) -> String {
    normalize_alias_list(aliases).join(", ")
}

impl AppConfig {
    pub(super) fn override_key_for_app(&self, app_name: &str) -> Option<String> {
        let needle = app_name.trim();
        if needle.is_empty() {
            return None;
        }
        if self.overrides.contains_key(needle) {
            return Some(needle.to_string());
        }
        if let Some((key, _)) = self
            .overrides
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(needle))
        {
            return Some(key.clone());
        }
        self.overrides.iter().find_map(|(key, entry)| {
            entry
                .display_name
                .as_deref()
                .map(str::trim)
                .filter(|name| name.eq_ignore_ascii_case(needle))
                .map(|_| key.clone())
        })
    }

    /// 按应用名（显示名、原名或覆写后的 display_name）读取已保存的别名。
    pub fn app_aliases(&self, app_name: &str) -> Vec<String> {
        let Some(key) = self.override_key_for_app(app_name) else {
            return Vec::new();
        };
        self.overrides
            .get(&key)
            .map(|entry| normalize_alias_list(&entry.aliases))
            .unwrap_or_default()
    }

    /// 合并「原名」与「展示名」两个覆写键命中的别名（兼容两种配置写法），大小写无关去重。
    pub fn aliases_for_app_names(&self, raw_name: &str, display_name: &str) -> Vec<String> {
        let mut merged = Vec::new();
        for name in [raw_name, display_name] {
            let needle = name.trim();
            if needle.is_empty() {
                continue;
            }
            let entry = self.overrides.get(needle).or_else(|| {
                self.overrides
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(needle))
                    .map(|(_, entry)| entry)
            });
            if let Some(entry) = entry {
                merged.extend(entry.aliases.iter().cloned());
            }
        }
        normalize_alias_list(&merged)
    }

    /// 写入别名；空列表表示清除全部别名，若该覆写条目的 `display_name` / `letter` 也为空则移除整个键。
    pub fn set_app_aliases(&mut self, app_name: &str, aliases: &[String]) {
        let cleaned = normalize_alias_list(aliases);
        let key = match self.override_key_for_app(app_name) {
            Some(key) => Some(key),
            None if !cleaned.is_empty() && !app_name.trim().is_empty() => {
                Some(app_name.trim().to_string())
            }
            None => None,
        };
        let Some(key) = key else {
            return;
        };
        if cleaned.is_empty() {
            let remove = if let Some(entry) = self.overrides.get_mut(&key) {
                entry.aliases.clear();
                entry.is_empty()
            } else {
                false
            };
            if remove {
                self.overrides.remove(&key);
            }
        } else {
            self.overrides.entry(key).or_default().aliases = cleaned;
        }
    }

    /// 清空指定应用的全部别名（保留同一条目里的 display_name / letter）。
    pub fn clear_app_aliases(&mut self, app_name: &str) {
        self.set_app_aliases(app_name, &[]);
    }
}
