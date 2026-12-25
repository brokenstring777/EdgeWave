use crate::core::model::{AppEntry, ALL_LETTERS};
use pinyin::ToPinyin;
use std::collections::BTreeMap;

/// 常见多音字词组修正表（优先最长匹配），防止软件名首字母或拼音误判。
const PHRASE_OVERRIDES: &[(&str, &str)] = &[
    ("网易云音乐", "wang yi yun yin yue"),
    ("音乐", "yin yue"),
    ("乐队", "yue dui"),
    ("乐器", "yue qi"),
    ("重庆", "chong qing"),
    ("长沙", "chang sha"),
    ("长春", "chang chun"),
    ("银行", "yin hang"),
    ("排行", "pai hang"),
    ("发行", "fa xing"),
    ("调整", "tiao zheng"),
    ("查询", "cha xun"),
    ("成长", "cheng zhang"),
];

/// 单字常见默认读音修正（仅在软件命名场景明显优于词典默认时使用）。
fn single_char_override(ch: char) -> Option<&'static str> {
    match ch {
        '长' => Some("chang"),
        '重' => Some("zhong"),
        _ => None,
    }
}

/// 单个索引单元：将原始显示名中的 UTF-16 码元区间与规范化小写拼音/首字母同源绑定。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PinyinUnit {
    pub(crate) u16_start: u32,
    pub(crate) u16_len: u32,
    pub(crate) full: String,
    pub(crate) initial: Option<char>,
}

/// 扫描原始输入字符串，生成带真实 UTF-16 码元偏移的拼音/字母数字单元序列。
/// 保留前导空白与符号的 UTF-16 推进量，避免高亮反查发生偏移错位。
pub(crate) fn scan_pinyin_units(name: &str) -> Vec<PinyinUnit> {
    let mut units = Vec::with_capacity(name.chars().count());
    let mut rest = name;
    let mut u16_pos: u32 = 0;

    while !rest.is_empty() {
        if let Some((phrase, reading)) = PHRASE_OVERRIDES
            .iter()
            .find(|(p, _)| rest.starts_with(p))
        {
            let sylls: Vec<&str> = reading
                .split_whitespace()
                .filter(|s| !s.is_empty())
                .collect();
            let phrase_chars: Vec<char> = phrase.chars().collect();
            if phrase_chars.len() == sylls.len() {
                for (ch, syll) in phrase_chars.into_iter().zip(sylls) {
                    let len16 = ch.len_utf16() as u32;
                    let full = syll.to_ascii_lowercase();
                    let initial = full.chars().next();
                    units.push(PinyinUnit {
                        u16_start: u16_pos,
                        u16_len: len16,
                        full,
                        initial,
                    });
                    u16_pos = u16_pos.saturating_add(len16);
                }
            } else {
                let phrase_u16: u32 = phrase_chars.iter().map(|c| c.len_utf16() as u32).sum();
                let full: String = sylls.iter().map(|s| s.to_ascii_lowercase()).collect();
                let initial = sylls
                    .first()
                    .and_then(|s| s.chars().next())
                    .map(|c| c.to_ascii_lowercase());
                if !full.is_empty() {
                    units.push(PinyinUnit {
                        u16_start: u16_pos,
                        u16_len: phrase_u16,
                        full,
                        initial,
                    });
                }
                u16_pos = u16_pos.saturating_add(phrase_u16);
            }
            rest = &rest[phrase.len()..];
            continue;
        }

        let mut chars = rest.chars();
        let Some(ch) = chars.next() else {
            break;
        };
        rest = chars.as_str();
        let len16 = ch.len_utf16() as u32;

        if ch.is_ascii_alphabetic() {
            let low = ch.to_ascii_lowercase();
            units.push(PinyinUnit {
                u16_start: u16_pos,
                u16_len: len16,
                full: low.to_string(),
                initial: Some(low),
            });
        } else if ch.is_ascii_digit() {
            units.push(PinyinUnit {
                u16_start: u16_pos,
                u16_len: len16,
                full: ch.to_string(),
                initial: Some(ch),
            });
        } else if let Some(syll) = single_char_override(ch) {
            let full = syll.to_ascii_lowercase();
            let initial = full.chars().next();
            units.push(PinyinUnit {
                u16_start: u16_pos,
                u16_len: len16,
                full,
                initial,
            });
        } else if let Some(py) = ch.to_pinyin() {
            let full = py.plain().to_ascii_lowercase();
            let initial = full.chars().next();
            units.push(PinyinUnit {
                u16_start: u16_pos,
                u16_len: len16,
                full,
                initial,
            });
        }

        u16_pos = u16_pos.saturating_add(len16);
    }

    units
}

/// 返回 `(letter, pinyin_full_lowercase, pinyin_initials_lowercase)`。
/// `letter` 严格落入 `"A".."Z"` 或 `"#"`。
pub fn build_index(name: &str) -> (String, String, String) {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return ("#".to_string(), String::new(), String::new());
    }

    let leading_len = name.len() - name.trim_start().len();
    let leading_u16 = name[..leading_len].encode_utf16().count() as u32;
    let units = scan_pinyin_units(name);

    let mut full = String::with_capacity(trimmed.len() * 2);
    let mut initials = String::with_capacity(units.len());
    for unit in &units {
        full.push_str(&unit.full);
        if let Some(ch) = unit.initial {
            initials.push(ch);
        }
    }

    let letter = match units.first() {
        Some(first) if first.u16_start == leading_u16 => match first.initial {
            Some(c) if c.is_ascii_alphabetic() => c.to_ascii_uppercase().to_string(),
            _ => "#".to_string(),
        },
        _ => "#".to_string(),
    };

    if full.is_empty() {
        full = trimmed.to_lowercase();
    }

    (letter, full, initials)
}

/// 标准化用户覆写的字母值（非 A-Z 一律落入 `#`）。
pub fn normalize_letter(raw: &str) -> String {
    match raw.trim().chars().next() {
        Some(c) if c.is_ascii_alphabetic() => c.to_ascii_uppercase().to_string(),
        _ => "#".to_string(),
    }
}

/// 按 `letter` 分组并对组内条目稳定排序；保留 `"A".."Z"` 与 `"#"` 键。
pub fn group_apps(apps: Vec<AppEntry>) -> BTreeMap<String, Vec<AppEntry>> {
    let mut groups: BTreeMap<String, Vec<AppEntry>> = BTreeMap::new();
    for letter in ALL_LETTERS {
        groups.insert((*letter).to_string(), Vec::new());
    }

    for app in apps {
        let key = if ALL_LETTERS.contains(&app.letter.as_str()) {
            app.letter.clone()
        } else {
            "#".to_string()
        };
        groups.entry(key).or_default().push(app);
    }

    for list in groups.values_mut() {
        list.sort_by(|a, b| {
            a.pinyin_full
                .cmp(&b.pinyin_full)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
    }

    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::AppKind;

    #[test]
    fn english_names_index_by_first_letter() {
        let (l, full, ini) = build_index("Visual Studio Code");
        assert_eq!(l, "V");
        assert_eq!(full, "visualstudiocode");
        assert_eq!(ini, "visualstudiocode");
    }

    #[test]
    fn chinese_names_index_by_pinyin() {
        let (l, full, ini) = build_index("微信");
        assert_eq!(l, "W");
        assert_eq!(full, "weixin");
        assert_eq!(ini, "wx");
    }

    #[test]
    fn polyphone_overrides_work() {
        let (l1, full1, ini1) = build_index("音乐播放器");
        assert_eq!(l1, "Y");
        assert!(full1.starts_with("yinyue"));
        assert!(ini1.starts_with("yy"));

        let (l2, full2, _) = build_index("重庆地图");
        assert_eq!(l2, "C");
        assert!(full2.starts_with("chongqing"));

        let (l3, full3, ini3) = build_index("网易云音乐");
        assert_eq!(l3, "W");
        assert_eq!(full3, "wangyiyunyinyue");
        assert_eq!(ini3, "wyyyy");

        let (l4, full4, _) = build_index("长安工具");
        assert_eq!(l4, "C");
        assert!(full4.starts_with("chang"));
    }

    #[test]
    fn digits_and_symbols_go_to_hash() {
        assert_eq!(build_index("7-Zip").0, "#");
        assert_eq!(build_index("123云盘").0, "#");
        assert_eq!(build_index(".NET 工具").0, "#");
        assert_eq!(build_index("   ").0, "#");
    }

    #[test]
    fn group_apps_sorts_within_group() {
        let mk = |name: &str| {
            let (letter, pinyin_full, pinyin_initials) = build_index(name);
            AppEntry {
                id: name.to_string(),
                name: name.to_string(),
                kind: AppKind::Shortcut,
                target: name.to_string(),
                letter,
                pinyin_full,
                pinyin_initials,
                aliases: Vec::new(),
                icon_path: None,
                is_favorite: false,
                is_custom: false,
            }
        };
        let grouped = group_apps(vec![mk("WPS"), mk("微信"), mk("网易云音乐")]);
        let w = grouped.get("W").unwrap();
        let names: Vec<&str> = w.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["网易云音乐", "微信", "WPS"]);
    }

    #[test]
    fn scan_pinyin_units_preserves_leading_whitespace_surrogates_and_phrase_splits() {
        let units = scan_pinyin_units("  网易云音乐");
        assert_eq!(units.len(), 5);
        assert_eq!(units[0].u16_start, 2);
        assert_eq!(units[0].full, "wang");
        assert_eq!(units[3].u16_start, 5);
        assert_eq!(units[3].full, "yin");
        assert_eq!(units[4].u16_start, 6);
        assert_eq!(units[4].full, "yue");
        assert_eq!(units[4].initial, Some('y'));

        let emoji_units = scan_pinyin_units("🚀微信");
        assert_eq!(emoji_units.len(), 2);
        assert_eq!(emoji_units[0].u16_start, 2);
        assert_eq!(emoji_units[0].u16_len, 1);
        assert_eq!(emoji_units[1].u16_start, 3);
        assert_eq!(emoji_units[1].u16_len, 1);

        assert_eq!(build_index("  .NET 工具").0, "#");
        assert_eq!(build_index("  微信").0, "W");
    }
}
