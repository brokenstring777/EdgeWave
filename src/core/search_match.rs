//! 搜索候选匹配：把应用名称与自定义别名（含各自拼音）统一成可打分的候选串。

use crate::core::model::AppEntry;
use crate::core::pinyin_index;

#[derive(Debug, Clone)]
pub(crate) struct SearchCandidate {
    name_lower: String,
    name_compact: String,
    pinyin_initials: String,
    pinyin_full: String,
}

impl SearchCandidate {
    pub(crate) fn from_name(
        name_lower: String,
        pinyin_initials: String,
        pinyin_full: String,
    ) -> Self {
        let name_compact: String = name_lower.chars().filter(|c| !c.is_whitespace()).collect();
        Self {
            name_lower,
            name_compact,
            pinyin_initials,
            pinyin_full,
        }
    }

    /// 整串完全匹配（0）或前缀匹配（1）。
    pub(crate) fn whole_query_tier(&self, q_lower: &str, q_compact: &str) -> Option<u8> {
        if self.name_lower == q_lower || self.name_compact == q_compact {
            return Some(0);
        }
        if self.name_lower.starts_with(q_lower) || self.name_compact.starts_with(q_compact) {
            return Some(1);
        }
        None
    }

    /// 单查询串匹配档位（数值越小越相关）：名称/别名文本与各自拼音均参与。
    pub(crate) fn single_tier(
        &self,
        q_lower: &str,
        q_compact: &str,
        q_is_ascii: bool,
    ) -> Option<u8> {
        if let Some(tier) = self.whole_query_tier(q_lower, q_compact) {
            return Some(tier);
        }
        if q_is_ascii && self.pinyin_initials.starts_with(q_compact) {
            return Some(2);
        }
        if q_is_ascii && self.pinyin_full.starts_with(q_compact) {
            return Some(3);
        }
        if self.name_lower.contains(q_lower) || self.name_compact.contains(q_compact) {
            return Some(4);
        }
        if q_is_ascii && self.pinyin_initials.contains(q_compact) {
            return Some(5);
        }
        if q_is_ascii && self.pinyin_full.contains(q_compact) {
            return Some(6);
        }
        if is_subsequence(q_compact, &self.name_compact)
            || (q_is_ascii && is_subsequence(q_compact, &self.pinyin_initials))
            || (q_is_ascii && is_subsequence(q_compact, &self.pinyin_full))
        {
            return Some(7);
        }
        None
    }

    /// 多词查询中的单个 token 匹配档位。
    pub(crate) fn token_tier(&self, token: &str) -> Option<u8> {
        let t_ascii = token.is_ascii();
        if self.name_lower.split_whitespace().any(|w| w.starts_with(token))
            || (t_ascii && self.pinyin_initials.starts_with(token))
        {
            return Some(2);
        }
        if t_ascii && self.pinyin_full.starts_with(token) {
            return Some(3);
        }
        if self.name_lower.contains(token) || self.name_compact.contains(token) {
            return Some(4);
        }
        if t_ascii && self.pinyin_initials.contains(token) {
            return Some(5);
        }
        if t_ascii && self.pinyin_full.contains(token) {
            return Some(6);
        }
        if t_ascii
            && token.len() >= 2
            && (is_subsequence(token, &self.name_compact)
                || is_subsequence(token, &self.pinyin_initials)
                || is_subsequence(token, &self.pinyin_full))
        {
            return Some(6);
        }
        None
    }
}

/// 名称候选沿用扫描阶段已生成的拼音字段；每个别名独立构建自己的拼音索引。
pub(crate) fn collect_candidates(app: &AppEntry) -> Vec<SearchCandidate> {
    let name_lower = app.name.to_lowercase();
    let mut out = vec![SearchCandidate::from_name(
        name_lower,
        app.pinyin_initials.clone(),
        app.pinyin_full.clone(),
    )];
    for alias in &app.aliases {
        let trimmed = alias.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (_, full, initials) = pinyin_index::build_index(trimmed);
        out.push(SearchCandidate::from_name(
            trimmed.to_lowercase(),
            initials,
            full,
        ));
    }
    out
}

pub(crate) fn is_subsequence(needle: &str, haystack: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let mut n_iter = needle.chars();
    let mut current = match n_iter.next() {
        Some(c) => c,
        None => return true,
    };
    for h in haystack.chars() {
        if h == current {
            match n_iter.next() {
                Some(next) => current = next,
                None => return true,
            }
        }
    }
    false
}
