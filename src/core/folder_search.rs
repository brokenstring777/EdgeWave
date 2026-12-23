//! 自定义文件夹（真实目录）与虚拟分组的名称搜索：中文、全拼、首字母、多词与子序列匹配。

use crate::core::model::FolderSpec;
use crate::core::pinyin_index;
use crate::core::search_match::SearchCandidate;

fn match_multi_token_folder(
    candidate: &SearchCandidate,
    q_lower: &str,
    q_compact: &str,
    tokens: &[&str],
) -> Option<u8> {
    if let Some(tier) = candidate.whole_query_tier(q_lower, q_compact) {
        return Some(tier);
    }
    let mut worst = 2u8;
    for token in tokens {
        let tier = candidate.token_tier(token)?;
        worst = worst.max(tier);
    }
    Some(worst)
}

/// 按名称过滤文件夹与虚拟分组：空查询返回空列表；非空按相关性（tier → 名称长度 → 名称字典序）排序。
pub fn filter_folders(folders: &[FolderSpec], query: &str) -> Vec<FolderSpec> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let q_lower = trimmed.to_lowercase();
    let q_compact: String = q_lower.chars().filter(|c| !c.is_whitespace()).collect();
    if q_compact.is_empty() {
        return Vec::new();
    }
    let q_is_ascii = q_compact.is_ascii();
    let tokens: Vec<&str> = q_lower.split_whitespace().collect();

    let mut scored: Vec<(u8, usize, String, &FolderSpec)> = Vec::new();
    for folder in folders {
        let name_lower = folder.name.to_lowercase();
        let (_, pinyin_full, pinyin_initials) = pinyin_index::build_index(&folder.name);
        let candidate =
            SearchCandidate::from_name(name_lower.clone(), pinyin_initials, pinyin_full);
        let tier = if tokens.len() >= 2 {
            match_multi_token_folder(&candidate, &q_lower, &q_compact, &tokens)
        } else {
            candidate.single_tier(&q_lower, &q_compact, q_is_ascii)
        };
        if let Some(tier) = tier {
            scored.push((tier, folder.name.chars().count(), name_lower, folder));
        }
    }
    scored.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    scored.into_iter().map(|(_, _, _, folder)| folder.clone()).collect()
}

#[cfg(test)]
mod tests;
