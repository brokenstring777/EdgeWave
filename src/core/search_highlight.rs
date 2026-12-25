//! 搜索命中高亮区间引擎：将查询串映射为 `display_name` 上的 UTF-16 码元安全区间（零 unsafe / 零 Win32）。

use crate::core::pinyin_index::{self, PinyinUnit};

/// DirectWrite 兼容的 UTF-16 码元高亮区间（半开区间 `[start, start + len)`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Utf16HighlightRange {
    pub start: u32,
    pub len: u32,
}

#[inline]
const fn u16_range(start: u32, len: u32) -> Utf16HighlightRange {
    Utf16HighlightRange { start, len }
}

#[derive(Debug, Clone, Copy)]
struct LowerChar {
    ch: char,
    u16_start: u32,
    u16_len: u32,
}

/// 计算 `query` 在 `display_name` 中命中的归一化 UTF-16 高亮区间。
/// 若仅靠别名匹配而 `display_name` 本身无命中，安全返回空 `Vec`。
pub fn compute_highlight_ranges(display_name: &str, query: &str) -> Vec<Utf16HighlightRange> {
    let q_trimmed = query.trim();
    if display_name.is_empty() || q_trimmed.is_empty() {
        return Vec::new();
    }

    let u16_total = display_name.encode_utf16().count() as u32;
    if u16_total == 0 {
        return Vec::new();
    }

    let lowered = build_lower_chars(display_name);
    let compact: Vec<LowerChar> = lowered.iter().copied().filter(|lc| !lc.ch.is_whitespace()).collect();
    let q_lower = q_trimmed.to_lowercase();
    let tokens: Vec<&str> = q_lower.split_whitespace().collect();
    if tokens.is_empty() {
        return Vec::new();
    }

    let mut units_cache: Option<Vec<PinyinUnit>> = None;
    let raw = if tokens.len() >= 2 {
        let q_chars: Vec<char> = q_lower.chars().collect();
        if let Some(hit) = find_contiguous_match(&lowered, &q_chars) {
            hit
        } else {
            let q_compact: Vec<char> = q_chars.iter().copied().filter(|c| !c.is_whitespace()).collect();
            if let Some(hit) = find_contiguous_match(&compact, &q_compact) {
                hit
            } else {
                let mut merged = Vec::new();
                for token in &tokens {
                    merged.extend(compute_single_token_ranges(
                        display_name, &lowered, &compact, &mut units_cache, token,
                    ));
                }
                merged
            }
        }
    } else {
        compute_single_token_ranges(display_name, &lowered, &compact, &mut units_cache, tokens[0])
    };

    normalize_ranges(raw, u16_total)
}

fn build_lower_chars(text: &str) -> Vec<LowerChar> {
    let mut out = Vec::with_capacity(text.chars().count());
    let mut u16_pos: u32 = 0;
    for ch in text.chars() {
        let u16_len = ch.len_utf16() as u32;
        for lc in ch.to_lowercase() {
            out.push(LowerChar { ch: lc, u16_start: u16_pos, u16_len });
        }
        u16_pos = u16_pos.saturating_add(u16_len);
    }
    out
}

fn find_contiguous_match(
    haystack: &[LowerChar],
    needle: &[char],
) -> Option<Vec<Utf16HighlightRange>> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    let matched = haystack
        .windows(needle.len())
        .find(|win| win.iter().zip(needle).all(|(hc, &nc)| hc.ch == nc))?;
    Some(matched.iter().map(|hc| u16_range(hc.u16_start, hc.u16_len)).collect())
}

fn compute_single_token_ranges(
    display_name: &str,
    lowered: &[LowerChar],
    compact: &[LowerChar],
    units_cache: &mut Option<Vec<PinyinUnit>>,
    token_lower: &str,
) -> Vec<Utf16HighlightRange> {
    let token_chars: Vec<char> = token_lower.chars().collect();
    let compact_chars: Vec<char> = token_chars.iter().copied().filter(|c| !c.is_whitespace()).collect();
    if compact_chars.is_empty() {
        return Vec::new();
    }

    // a) 原文大小写无关直接子串命中
    if let Some(hit) = find_contiguous_match(lowered, &token_chars) {
        return hit;
    }
    // b) 原文忽略空白的紧凑子串命中
    if let Some(hit) = find_contiguous_match(compact, &compact_chars) {
        return hit;
    }

    let compact_str: String = compact_chars.iter().collect();
    let is_ascii = compact_str.is_ascii();

    // c) 纯 ASCII 查询走同源 PinyinUnit：对齐 search_match 相关性档位（首字母前缀 -> 全拼前缀 -> 首字母包含 -> 全拼包含）
    if is_ascii {
        let units = units_cache.get_or_insert_with(|| pinyin_index::scan_pinyin_units(display_name));
        if let Some(hit) = match_initials_slice(units, &compact_chars, true)
            .or_else(|| match_full_slice(units, &compact_str, true))
            .or_else(|| match_initials_slice(units, &compact_chars, false))
            .or_else(|| match_full_slice(units, &compact_str, false))
        {
            return hit;
        }
    }

    // d) 子序列模糊回退：原文紧凑子序列 -> 首字母子序列 -> 全拼子序列
    if let Some(hit) = match_compact_subsequence(compact, &compact_chars) {
        return hit;
    }
    if is_ascii {
        let units = units_cache.get_or_insert_with(|| pinyin_index::scan_pinyin_units(display_name));
        if let Some(hit) = match_initials_subsequence(units, &compact_str)
            .or_else(|| match_full_subsequence(units, &compact_str))
        {
            return hit;
        }
    }

    Vec::new()
}

fn match_initials_slice(
    units: &[PinyinUnit],
    needle: &[char],
    prefix_only: bool,
) -> Option<Vec<Utf16HighlightRange>> {
    if needle.is_empty() {
        return None;
    }
    let initials: Vec<(char, usize)> = units
        .iter()
        .enumerate()
        .filter_map(|(idx, u)| u.initial.map(|ch| (ch, idx)))
        .collect();
    if needle.len() > initials.len() {
        return None;
    }
    let matched = if prefix_only {
        let head = &initials[..needle.len()];
        head.iter().zip(needle).all(|((ch, _), &nc)| *ch == nc).then_some(head)
    } else {
        initials
            .windows(needle.len())
            .find(|win| win.iter().zip(needle).all(|((ch, _), &nc)| *ch == nc))
    }?;
    Some(matched.iter().map(|&(_, i)| u16_range(units[i].u16_start, units[i].u16_len)).collect())
}

fn match_full_slice(
    units: &[PinyinUnit],
    needle: &str,
    prefix_only: bool,
) -> Option<Vec<Utf16HighlightRange>> {
    if needle.is_empty() {
        return None;
    }
    let mut full_str = String::new();
    let mut spans: Vec<(usize, usize, usize)> = Vec::with_capacity(units.len());
    for (unit_idx, unit) in units.iter().enumerate() {
        if unit.full.is_empty() {
            continue;
        }
        let start = full_str.len();
        full_str.push_str(&unit.full);
        spans.push((start, full_str.len(), unit_idx));
    }
    let match_start = if prefix_only {
        full_str.starts_with(needle).then_some(0)
    } else {
        full_str.find(needle)
    }?;
    let match_end = match_start + needle.len();
    let ranges: Vec<Utf16HighlightRange> = spans
        .into_iter()
        .filter(|&(s, e, _)| s < match_end && e > match_start)
        .map(|(_, _, i)| u16_range(units[i].u16_start, units[i].u16_len))
        .collect();
    (!ranges.is_empty()).then_some(ranges)
}

fn match_compact_subsequence(
    compact: &[LowerChar],
    needle: &[char],
) -> Option<Vec<Utf16HighlightRange>> {
    if needle.is_empty() {
        return None;
    }
    let mut ni = 0usize;
    let mut ranges = Vec::with_capacity(needle.len());
    for lc in compact {
        if lc.ch == needle[ni] {
            ranges.push(u16_range(lc.u16_start, lc.u16_len));
            ni += 1;
            if ni == needle.len() {
                return Some(ranges);
            }
        }
    }
    None
}

fn match_initials_subsequence(
    units: &[PinyinUnit],
    needle: &str,
) -> Option<Vec<Utf16HighlightRange>> {
    let mut n_iter = needle.chars();
    let mut target = n_iter.next()?;
    let mut ranges = Vec::new();
    for unit in units {
        let Some(ch) = unit.initial else {
            continue;
        };
        if ch == target {
            ranges.push(u16_range(unit.u16_start, unit.u16_len));
            match n_iter.next() {
                Some(next) => target = next,
                None => return Some(ranges),
            }
        }
    }
    None
}

fn match_full_subsequence(units: &[PinyinUnit], needle: &str) -> Option<Vec<Utf16HighlightRange>> {
    let mut n_iter = needle.chars();
    let mut target = n_iter.next()?;
    let mut ranges = Vec::new();
    for unit in units {
        let mut hit = false;
        for ch in unit.full.chars() {
            if ch == target {
                hit = true;
                match n_iter.next() {
                    Some(next) => target = next,
                    None => {
                        ranges.push(u16_range(unit.u16_start, unit.u16_len));
                        return Some(ranges);
                    }
                }
            }
        }
        if hit {
            ranges.push(u16_range(unit.u16_start, unit.u16_len));
        }
    }
    None
}

/// 归一化区间：裁剪至 `[0, u16_total]`、丢弃空区间、按 `start` 升序排序并合并重叠/紧邻区间。
fn normalize_ranges(ranges: Vec<Utf16HighlightRange>, u16_total: u32) -> Vec<Utf16HighlightRange> {
    if u16_total == 0 || ranges.is_empty() {
        return Vec::new();
    }
    let mut clipped: Vec<Utf16HighlightRange> = ranges
        .into_iter()
        .filter_map(|r| {
            if r.start >= u16_total || r.len == 0 {
                return None;
            }
            let len = r.len.min(u16_total - r.start);
            (len > 0).then_some(u16_range(r.start, len))
        })
        .collect();
    if clipped.is_empty() {
        return Vec::new();
    }
    clipped.sort_by_key(|r| (r.start, r.len));
    let mut merged: Vec<Utf16HighlightRange> = Vec::with_capacity(clipped.len());
    for next in clipped {
        if let Some(cur) = merged.last_mut() {
            let cur_end = cur.start.saturating_add(cur.len);
            if next.start <= cur_end {
                let next_end = next.start.saturating_add(next.len);
                if next_end > cur_end {
                    cur.len = next_end - cur.start;
                }
                continue;
            }
        }
        merged.push(next);
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slice_u16(text: &str, ranges: &[Utf16HighlightRange]) -> Vec<String> {
        let u16s: Vec<u16> = text.encode_utf16().collect();
        ranges
            .iter()
            .map(|r| {
                String::from_utf16(&u16s[r.start as usize..(r.start + r.len) as usize])
                    .expect("valid utf-16 slice")
            })
            .collect()
    }

    #[test]
    fn empty_and_whitespace_queries_return_empty() {
        assert!(compute_highlight_ranges("微信", "").is_empty());
        assert!(compute_highlight_ranges("微信", "   \t ").is_empty());
        assert!(compute_highlight_ranges("", "wx").is_empty());
    }

    #[test]
    fn direct_chinese_and_english_case_insensitive_matches() {
        let zh = compute_highlight_ranges("微信开发者工具", "开发者");
        assert_eq!(zh, vec![u16_range(2, 3)]);
        assert_eq!(slice_u16("微信开发者工具", &zh), vec!["开发者"]);

        let en = compute_highlight_ranges("Visual Studio Code", "sTuDiO");
        assert_eq!(en, vec![u16_range(7, 6)]);
        assert_eq!(slice_u16("Visual Studio Code", &en), vec!["Studio"]);

        // 大小写展开字符（İ -> i + combining dot）不导致后续 UTF-16 偏移错位
        let dotted = compute_highlight_ranges("İnternet", "nt");
        assert_eq!(dotted, vec![u16_range(1, 2)]);
        assert_eq!(slice_u16("İnternet", &dotted), vec!["nt"]);
    }

    #[test]
    fn multi_word_and_compact_cross_space_matches() {
        let whole = compute_highlight_ranges("Visual Studio Code", "studio code");
        assert_eq!(whole, vec![u16_range(7, 11)]);
        assert_eq!(slice_u16("Visual Studio Code", &whole), vec!["Studio Code"]);

        let split = compute_highlight_ranges("Visual Studio Code", "visual code");
        assert_eq!(split, vec![u16_range(0, 6), u16_range(14, 4)]);
        assert_eq!(slice_u16("Visual Studio Code", &split), vec!["Visual", "Code"]);

        let compact = compute_highlight_ranges("Visual Studio Code", "visualstudio");
        assert_eq!(compact, vec![u16_range(0, 6), u16_range(7, 6)]);
        assert_eq!(slice_u16("Visual Studio Code", &compact), vec!["Visual", "Studio"]);
    }

    #[test]
    fn polyphone_phrase_overrides_highlight_exact_characters() {
        // 网易云音乐：5 字对 5 音节拆分，搜 yinyue 精准高亮“音乐”，搜 wyyyy 覆盖全名
        let ncm_full = compute_highlight_ranges("网易云音乐", "yinyue");
        assert_eq!(ncm_full, vec![u16_range(3, 2)]);
        assert_eq!(slice_u16("网易云音乐", &ncm_full), vec!["音乐"]);
        assert_eq!(compute_highlight_ranges("网易云音乐", "wyyyy"), vec![u16_range(0, 5)]);

        // 多音字词组首字母与全拼：QQ音乐 / 音乐播放器 搜 yy 与 yinyue 均精准高亮“音乐”
        let qq_yy = compute_highlight_ranges("QQ音乐", "yy");
        assert_eq!(qq_yy, vec![u16_range(2, 2)]);
        assert_eq!(slice_u16("QQ音乐", &qq_yy), vec!["音乐"]);

        let player_yy = compute_highlight_ranges("音乐播放器", "yy");
        assert_eq!(player_yy, vec![u16_range(0, 2)]);
        assert_eq!(slice_u16("音乐播放器", &player_yy), vec!["音乐"]);

        let player_full = compute_highlight_ranges("音乐播放器", "yinyue");
        assert_eq!(player_full, vec![u16_range(0, 2)]);
        assert_eq!(slice_u16("音乐播放器", &player_full), vec!["音乐"]);
    }

    #[test]
    fn pinyin_prefix_initials_and_subsequence_fallback() {
        assert_eq!(compute_highlight_ranges("微信", "weix"), vec![u16_range(0, 2)]);
        assert_eq!(compute_highlight_ranges("微信", "wei"), vec![u16_range(0, 1)]);
        assert_eq!(compute_highlight_ranges("微信", "wx"), vec![u16_range(0, 2)]);

        // 原文紧凑子序列、首字母子序列与全拼子序列回退
        assert_eq!(
            compute_highlight_ranges("Visual Studio Code", "vsc"),
            vec![u16_range(0, 1), u16_range(2, 1), u16_range(14, 1)]
        );
        let sub_ini = compute_highlight_ranges("微信开发者工具", "wxgj");
        assert_eq!(sub_ini, vec![u16_range(0, 2), u16_range(5, 2)]);
        assert_eq!(slice_u16("微信开发者工具", &sub_ini), vec!["微信", "工具"]);
        assert_eq!(compute_highlight_ranges("微信", "wxn"), vec![u16_range(0, 2)]);
    }

    #[test]
    fn leading_whitespace_and_emoji_surrogate_pairs_stay_aligned() {
        let padded = compute_highlight_ranges("  微信", "wx");
        assert_eq!(padded, vec![u16_range(2, 2)]);
        assert_eq!(slice_u16("  微信", &padded), vec!["微信"]);

        // 🚀 占 2 个 UTF-16 code units
        let emoji_py = compute_highlight_ranges("🚀 微信", "wx");
        assert_eq!(emoji_py, vec![u16_range(3, 2)]);
        assert_eq!(slice_u16("🚀 微信", &emoji_py), vec!["微信"]);

        let emoji_direct = compute_highlight_ranges("🚀 微信", "🚀");
        assert_eq!(emoji_direct, vec![u16_range(0, 2)]);
        assert_eq!(slice_u16("🚀 微信", &emoji_direct), vec!["🚀"]);
    }

    #[test]
    fn alias_only_query_without_display_name_hit_returns_empty() {
        assert!(compute_highlight_ranges("微信", "wechat").is_empty());
        assert!(compute_highlight_ranges("记事本", "notepad").is_empty());
    }

    #[test]
    fn normalize_ranges_merges_overlaps_adjacents_and_clips_bounds() {
        let normalized = normalize_ranges(
            vec![
                u16_range(5, 10),
                u16_range(0, 2),
                u16_range(2, 2),
                u16_range(1, 1),
                u16_range(99, 3),
                u16_range(4, 0),
            ],
            8,
        );
        assert_eq!(normalized, vec![u16_range(0, 4), u16_range(5, 3)]);
    }
}
