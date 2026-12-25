//! 弹出层原地即时快筛纯逻辑引擎：复用拼音索引、相关性打分与 UTF-16 分段高亮（零 unsafe / 零 Win32）。

use crate::core::model::FolderItem;
use crate::core::pinyin_index;
use crate::core::search_highlight::{compute_highlight_ranges, Utf16HighlightRange};
use crate::core::search_match::SearchCandidate;
use std::collections::HashMap;

/// 弹出层快筛输出：按相关性排序后的原始 `popover_items` 下标，以及各命中项的 UTF-16 高亮区间。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PopoverFilterResult {
    pub indices: Vec<usize>,
    pub highlights: HashMap<usize, Vec<Utf16HighlightRange>>,
}

fn match_multi_token(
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

/// 对弹出层条目执行即时快筛：
/// - `query` 经 trim 为空时原样保留全部下标并清空高亮；
/// - 非空时复用 `pinyin_index::build_index` 与 `SearchCandidate`（中文、英文大小写、全拼、首字母、多词、子序列）；
/// - 按 `(tier 升序, 原下标升序)` 排序以保留文件夹/分组既有意图顺序，并计算同源 UTF-16 高亮区间。
pub fn filter_popover_items(items: &[FolderItem], query: &str) -> PopoverFilterResult {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return PopoverFilterResult {
            indices: (0..items.len()).collect(),
            highlights: HashMap::new(),
        };
    }

    let q_lower = trimmed.to_lowercase();
    let q_compact: String = q_lower.chars().filter(|c| !c.is_whitespace()).collect();
    if q_compact.is_empty() {
        return PopoverFilterResult {
            indices: (0..items.len()).collect(),
            highlights: HashMap::new(),
        };
    }

    let q_is_ascii = q_compact.is_ascii();
    let tokens: Vec<&str> = q_lower.split_whitespace().collect();

    let mut scored: Vec<(u8, usize)> = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        let name_lower = item.name.to_lowercase();
        let (_, pinyin_full, pinyin_initials) = pinyin_index::build_index(&item.name);
        let candidate = SearchCandidate::from_name(name_lower, pinyin_initials, pinyin_full);
        let tier = if tokens.len() >= 2 {
            match_multi_token(&candidate, &q_lower, &q_compact, &tokens)
        } else {
            candidate.single_tier(&q_lower, &q_compact, q_is_ascii)
        };
        if let Some(tier) = tier {
            scored.push((tier, idx));
        }
    }

    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    let mut indices = Vec::with_capacity(scored.len());
    let mut highlights = HashMap::with_capacity(scored.len());
    for (_, idx) in scored {
        indices.push(idx);
        let ranges = compute_highlight_ranges(&items[idx].name, trimmed);
        if !ranges.is_empty() {
            highlights.insert(idx, ranges);
        }
    }

    PopoverFilterResult {
        indices,
        highlights,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str) -> FolderItem {
        FolderItem {
            name: name.to_string(),
            path: format!(r"C:\Items\{name}"),
            is_dir: false,
            file_size: 1024,
            modified_ts: 1_700_000_000,
            icon_path: None,
        }
    }

    #[test]
    fn empty_and_whitespace_query_preserve_all_indices_without_highlights() {
        let items = vec![item("项目汇报.pptx"), item("Notes.md"), item("微信")];

        let empty = filter_popover_items(&items, "");
        assert_eq!(empty.indices, vec![0, 1, 2]);
        assert!(empty.highlights.is_empty());

        let spaces = filter_popover_items(&items, "   \t  ");
        assert_eq!(spaces.indices, vec![0, 1, 2]);
        assert!(spaces.highlights.is_empty());
    }

    #[test]
    fn filters_by_chinese_english_full_pinyin_initials_multiword_and_subsequence() {
        let items = vec![
            item("微信开发者工具"),
            item("Visual Studio Code"),
            item("网易云音乐"),
            item("项目进度报告.docx"),
        ];

        // 中文直接匹配
        let zh = filter_popover_items(&items, "开发者");
        assert_eq!(zh.indices, vec![0]);

        // 英文大小写无关
        let en = filter_popover_items(&items, "sTuDiO");
        assert_eq!(en.indices, vec![1]);

        // 全拼（含多音字词组）
        let full_py = filter_popover_items(&items, "yinyue");
        assert_eq!(full_py.indices, vec![2]);

        // 拼音首字母
        let initials = filter_popover_items(&items, "xmjd");
        assert_eq!(initials.indices, vec![3]);

        // 多词查询
        let multi = filter_popover_items(&items, "visual code");
        assert_eq!(multi.indices, vec![1]);

        // 子序列模糊
        let subseq = filter_popover_items(&items, "wxgj");
        assert_eq!(subseq.indices, vec![0]);
    }

    #[test]
    fn same_tier_preserves_original_order_while_better_tier_ranks_first() {
        let items = vec![
            item("设计方案_草稿"),   // idx 0: contains "方案" (tier 4)
            item("周报方案_终版"),   // idx 1: contains "方案" (tier 4)
            item("方案汇总"),        // idx 2: starts_with "方案" (tier 1)
            item("预算方案_2026"),   // idx 3: contains "方案" (tier 4)
            item("方案"),            // idx 4: exact "方案" (tier 0)
        ];

        let res = filter_popover_items(&items, "方案");
        // tier 0 (4) -> tier 1 (2) -> tier 4 严格保持原序 (0, 1, 3)
        assert_eq!(res.indices, vec![4, 2, 0, 1, 3]);
    }

    #[test]
    fn highlights_align_with_m11_compute_highlight_ranges() {
        let items = vec![
            item("🚀 微信"),
            item("网易云音乐"),
            item("Visual Studio Code"),
        ];

        let wx = filter_popover_items(&items, "wx");
        assert_eq!(wx.indices, vec![0]);
        assert_eq!(
            wx.highlights.get(&0),
            Some(&compute_highlight_ranges(&items[0].name, "wx"))
        );
        assert_eq!(
            wx.highlights.get(&0),
            Some(&vec![Utf16HighlightRange { start: 3, len: 2 }])
        );

        let ncm = filter_popover_items(&items, "yinyue");
        assert_eq!(ncm.indices, vec![1]);
        assert_eq!(
            ncm.highlights.get(&1),
            Some(&compute_highlight_ranges(&items[1].name, "yinyue"))
        );
        assert_eq!(
            ncm.highlights.get(&1),
            Some(&vec![Utf16HighlightRange { start: 3, len: 2 }])
        );

        let vsc = filter_popover_items(&items, "visual code");
        assert_eq!(vsc.indices, vec![2]);
        assert_eq!(
            vsc.highlights.get(&2),
            Some(&compute_highlight_ranges(&items[2].name, "visual code"))
        );
    }

    #[test]
    fn no_match_returns_empty_indices_and_empty_highlights() {
        let items = vec![item("记事本"), item("Calculator")];
        let res = filter_popover_items(&items, "zzzz_nonexistent");
        assert!(res.indices.is_empty());
        assert!(res.highlights.is_empty());
    }
}
