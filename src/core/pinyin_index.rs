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

/// 返回 `(letter, pinyin_full_lowercase, pinyin_initials_lowercase)`。
/// `letter` 严格落入 `"A".."Z"` 或 `"#"`。
pub fn build_index(name: &str) -> (String, String, String) {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return ("#".to_string(), String::new(), String::new());
    }

    let mut full = String::with_capacity(trimmed.len() * 2);
    let mut initials = String::with_capacity(trimmed.len());
    let mut first_letter: Option<char> = None;

    let mut rest = trimmed;
    while !rest.is_empty() {
        if let Some((phrase, reading)) = PHRASE_OVERRIDES
            .iter()
            .find(|(p, _)| rest.starts_with(p))
        {
            for syll in reading.split_whitespace() {
                if !syll.is_empty() {
                    if let Some(fc) = syll.chars().next() {
                        let up = fc.to_ascii_uppercase();
                        if first_letter.is_none() && up.is_ascii_uppercase() {
                            first_letter = Some(up);
                        }
                        initials.push(fc.to_ascii_lowercase());
                    }
                    full.push_str(syll);
                }
            }
            rest = &rest[phrase.len()..];
            continue;
        }

        let mut chars = rest.chars();
        let Some(ch) = chars.next() else {
            break;
        };
        rest = chars.as_str();

        if ch.is_ascii_alphabetic() {
            let low = ch.to_ascii_lowercase();
            if first_letter.is_none() {
                first_letter = Some(ch.to_ascii_uppercase());
            }
            full.push(low);
            initials.push(low);
        } else if ch.is_ascii_digit() {
            if first_letter.is_none() {
                first_letter = Some('#');
            }
            full.push(ch);
            initials.push(ch);
        } else if let Some(syll) = single_char_override(ch) {
            if let Some(fc) = syll.chars().next() {
                if first_letter.is_none() {
                    first_letter = Some(fc.to_ascii_uppercase());
                }
                initials.push(fc.to_ascii_lowercase());
            }
            full.push_str(syll);
        } else if let Some(py) = ch.to_pinyin() {
            let plain = py.plain();
            if let Some(fc) = plain.chars().next() {
                if first_letter.is_none() {
                    first_letter = Some(fc.to_ascii_uppercase());
                }
                initials.push(fc.to_ascii_lowercase());
            }
            full.push_str(plain);
        } else if !ch.is_whitespace() && first_letter.is_none() {
            first_letter = Some('#');
        }
    }

    let letter = match first_letter {
        Some(c) if c.is_ascii_uppercase() => c.to_string(),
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
}
