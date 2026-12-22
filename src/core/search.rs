use crate::core::model::AppEntry;
use crate::core::recent_launches::RecentLaunches;
use std::cmp::Reverse;

/// 跨平台纯数据结构表示的全局快捷键组合（零 Win32 依赖）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeySpec {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Windows Virtual-Key code（如 `0x5A` = 'Z'，`0x20` = Space，`0x70` = F1）。
    pub vk: u32,
    pub key_name: String,
}

impl HotkeySpec {
    /// 解析类似 `"Alt+Z"`、`"Ctrl+Shift+Space"`、`"Win+F2"` 的热键字符串。
    /// 至少需要 1 个修饰键，防止劫持日常打字按键。
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }

        let mut ctrl = false;
        let mut alt = false;
        let mut shift = false;
        let mut win = false;
        let mut main_key: Option<(u32, String)> = None;

        for token in trimmed.split('+') {
            let part = token.trim();
            if part.is_empty() {
                return None;
            }
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "alt" | "menu" => alt = true,
                "shift" => shift = true,
                "win" | "windows" | "super" | "meta" => win = true,
                _ => {
                    if main_key.is_some() {
                        return None;
                    }
                    main_key = parse_key_token(part);
                    main_key.as_ref()?;
                }
            }
        }

        if !(ctrl || alt || shift || win) {
            return None;
        }
        let (vk, key_name) = main_key?;
        Some(Self {
            ctrl,
            alt,
            shift,
            win,
            vk,
            key_name,
        })
    }

    /// 由实时按键录制构造热键组合；自动忽略纯修饰键与 Esc，要求至少含一个修饰键。
    pub fn from_key_press(ctrl: bool, alt: bool, shift: bool, win: bool, vk: u32) -> Option<Self> {
        if !(ctrl || alt || shift || win) {
            return None;
        }
        if is_modifier_or_reserved_vk(vk) {
            return None;
        }
        let key_name = vk_to_key_name(vk)?;
        Some(Self {
            ctrl,
            alt,
            shift,
            win,
            vk,
            key_name,
        })
    }

    /// 输出标准化显示标签，例如 `"Ctrl+Alt+Z"`。
    pub fn display_label(&self) -> String {
        let mut parts: Vec<&str> = Vec::with_capacity(5);
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.win {
            parts.push("Win");
        }
        parts.push(&self.key_name);
        parts.join("+")
    }
}

fn is_modifier_or_reserved_vk(vk: u32) -> bool {
    matches!(
        vk,
        0x10 | 0x11 | 0x12 | 0x1B | 0x5B | 0x5C | 0xA0..=0xA5
    )
}

fn parse_key_token(token: &str) -> Option<(u32, String)> {
    let upper = token.trim().to_ascii_uppercase();
    if upper.len() == 1 {
        let b = upper.as_bytes()[0];
        if b.is_ascii_uppercase() || b.is_ascii_digit() {
            return Some((u32::from(b), upper));
        }
    }
    match upper.as_str() {
        "SPACE" => Some((0x20, "Space".to_string())),
        "TAB" => Some((0x09, "Tab".to_string())),
        "`" | "GRAVE" | "TILDE" | "OEM3" => Some((0xC0, "`".to_string())),
        "-" | "MINUS" => Some((0xBD, "-".to_string())),
        "=" | "EQUAL" => Some((0xBB, "=".to_string())),
        "[" => Some((0xDB, "[".to_string())),
        "]" => Some((0xDD, "]".to_string())),
        ";" => Some((0xBA, ";".to_string())),
        "'" => Some((0xDE, "'".to_string())),
        "," => Some((0xBC, ",".to_string())),
        "." => Some((0xBE, ".".to_string())),
        "/" => Some((0xBF, "/".to_string())),
        _ => {
            if let Some(num_str) = upper.strip_prefix('F') {
                if let Ok(n) = num_str.parse::<u32>() {
                    if (1..=12).contains(&n) {
                        return Some((0x6F + n, format!("F{n}")));
                    }
                }
            }
            None
        }
    }
}

fn vk_to_key_name(vk: u32) -> Option<String> {
    if (0x41..=0x5A).contains(&vk) || (0x30..=0x39).contains(&vk) {
        return Some((vk as u8 as char).to_string());
    }
    if (0x70..=0x7B).contains(&vk) {
        return Some(format!("F{}", vk - 0x6F));
    }
    match vk {
        0x20 => Some("Space".to_string()),
        0x09 => Some("Tab".to_string()),
        0xC0 => Some("`".to_string()),
        0xBD => Some("-".to_string()),
        0xBB => Some("=".to_string()),
        0xDB => Some("[".to_string()),
        0xDD => Some("]".to_string()),
        0xBA => Some(";".to_string()),
        0xDE => Some("'".to_string()),
        0xBC => Some(",".to_string()),
        0xBE => Some(".".to_string()),
        0xBF => Some("/".to_string()),
        _ => None,
    }
}

/// 即时过滤并按匹配相关性排序应用：支持中文、英文、全拼、拼音首字母、多词分词与子序列模糊匹配。
#[allow(dead_code)]
pub fn filter_apps(all_apps: &[AppEntry], query: &str) -> Vec<AppEntry> {
    filter_apps_with_recency(all_apps, query, &RecentLaunches::default())
}

/// 即时过滤并结合本地最近启动哈希记录加权排序。
pub fn filter_apps_with_recency(
    all_apps: &[AppEntry],
    query: &str,
    recent: &RecentLaunches,
) -> Vec<AppEntry> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        let mut out = all_apps.to_vec();
        out.sort_by(|a, b| {
            let (a_ts, a_cnt) = recent.recency_key(&a.target);
            let (b_ts, b_cnt) = recent.recency_key(&b.target);
            b.is_favorite
                .cmp(&a.is_favorite)
                .then_with(|| b_ts.cmp(&a_ts))
                .then_with(|| b_cnt.cmp(&a_cnt))
        });
        return out;
    }

    let q_lower = trimmed.to_lowercase();
    let q_compact: String = q_lower.chars().filter(|c| !c.is_whitespace()).collect();
    let q_is_ascii = !q_compact.is_empty() && q_compact.is_ascii();
    let tokens: Vec<&str> = q_lower.split_whitespace().collect();

    let mut scored: Vec<(u8, u64, u32, u8, usize, String, &AppEntry)> = Vec::new();
    for app in all_apps {
        let tier = if tokens.len() >= 2 {
            match_multi_token_tier(app, &q_lower, &q_compact, &tokens)
        } else {
            match_tier(app, &q_lower, &q_compact, q_is_ascii)
        };
        if let Some(tier) = tier {
            let (last_used_ts, count) = recent.recency_key(&app.target);
            let fav_rank = if app.is_favorite { 0u8 } else { 1u8 };
            scored.push((
                tier,
                last_used_ts,
                count,
                fav_rank,
                app.name.chars().count(),
                app.name.to_lowercase(),
                app,
            ));
        }
    }

    scored.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| (a.1 == 0).cmp(&(b.1 == 0)))
            .then_with(|| Reverse(a.1).cmp(&Reverse(b.1)))
            .then_with(|| Reverse(a.2).cmp(&Reverse(b.2)))
            .then_with(|| a.3.cmp(&b.3))
            .then_with(|| a.4.cmp(&b.4))
            .then_with(|| a.5.cmp(&b.5))
    });

    scored
        .into_iter()
        .map(|(_, _, _, _, _, _, app)| app.clone())
        .collect()
}

fn match_multi_token_tier(
    app: &AppEntry,
    q_lower: &str,
    q_compact: &str,
    tokens: &[&str],
) -> Option<u8> {
    let name_lower = app.name.to_lowercase();
    let name_compact: String = name_lower.chars().filter(|c| !c.is_whitespace()).collect();

    if name_lower == q_lower || name_compact == q_compact {
        return Some(0);
    }
    if name_lower.starts_with(q_lower) || name_compact.starts_with(q_compact) {
        return Some(1);
    }

    let mut worst_tier = 2u8;
    for token in tokens {
        let tier = token_match_tier(app, &name_lower, &name_compact, token)?;
        worst_tier = worst_tier.max(tier);
    }
    Some(worst_tier)
}

fn token_match_tier(app: &AppEntry, name_lower: &str, name_compact: &str, token: &str) -> Option<u8> {
    let t_ascii = token.is_ascii();
    if name_lower.split_whitespace().any(|w| w.starts_with(token))
        || (t_ascii && app.pinyin_initials.starts_with(token))
    {
        return Some(2);
    }
    if t_ascii && app.pinyin_full.starts_with(token) {
        return Some(3);
    }
    if name_lower.contains(token) || name_compact.contains(token) {
        return Some(4);
    }
    if t_ascii && app.pinyin_initials.contains(token) {
        return Some(5);
    }
    if t_ascii && app.pinyin_full.contains(token) {
        return Some(6);
    }
    if t_ascii
        && token.len() >= 2
        && (is_subsequence(token, name_compact)
            || is_subsequence(token, &app.pinyin_initials)
            || is_subsequence(token, &app.pinyin_full))
    {
        return Some(6);
    }
    None
}

fn match_tier(app: &AppEntry, q_lower: &str, q_compact: &str, q_is_ascii: bool) -> Option<u8> {
    let name_lower = app.name.to_lowercase();
    let name_compact: String = name_lower.chars().filter(|c| !c.is_whitespace()).collect();

    if name_lower == q_lower || name_compact == q_compact {
        return Some(0);
    }
    if name_lower.starts_with(q_lower) || name_compact.starts_with(q_compact) {
        return Some(1);
    }
    if q_is_ascii && app.pinyin_initials.starts_with(q_compact) {
        return Some(2);
    }
    if q_is_ascii && app.pinyin_full.starts_with(q_compact) {
        return Some(3);
    }
    if name_lower.contains(q_lower) || name_compact.contains(q_compact) {
        return Some(4);
    }
    if q_is_ascii && app.pinyin_initials.contains(q_compact) {
        return Some(5);
    }
    if q_is_ascii && app.pinyin_full.contains(q_compact) {
        return Some(6);
    }
    if is_subsequence(q_compact, &name_compact)
        || (q_is_ascii && is_subsequence(q_compact, &app.pinyin_initials))
        || (q_is_ascii && is_subsequence(q_compact, &app.pinyin_full))
    {
        return Some(7);
    }
    None
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::AppKind;
    use crate::core::pinyin_index;

    fn mock_app(name: &str, fav: bool) -> AppEntry {
        let (letter, full, initials) = pinyin_index::build_index(name);
        AppEntry {
            id: name.to_string(),
            name: name.to_string(),
            kind: AppKind::Shortcut,
            target: format!("C:\\{name}.lnk"),
            letter,
            pinyin_full: full,
            pinyin_initials: initials,
            icon_path: None,
            is_favorite: fav,
            is_custom: false,
        }
    }

    #[test]
    fn hotkey_parse_and_format_normalizes_order() {
        let hk = HotkeySpec::parse("shift + ctrl + space").expect("valid hotkey");
        assert!(hk.ctrl && hk.shift && !hk.alt && !hk.win);
        assert_eq!(hk.vk, 0x20);
        assert_eq!(hk.display_label(), "Ctrl+Shift+Space");

        let alt_z = HotkeySpec::parse("Alt+z").expect("valid Alt+Z");
        assert_eq!(alt_z.vk, 0x5A);
        assert_eq!(alt_z.display_label(), "Alt+Z");

        assert!(HotkeySpec::parse("").is_none());
        assert!(HotkeySpec::parse("Z").is_none()); // 无修饰键不允许
        assert!(HotkeySpec::parse("Alt+InvalidKey").is_none());
    }

    #[test]
    fn hotkey_from_key_press_ignores_lone_modifiers_and_escape() {
        assert!(HotkeySpec::from_key_press(false, true, false, false, 0x12).is_none()); // Alt 自身
        assert!(HotkeySpec::from_key_press(false, true, false, false, 0x1B).is_none()); // Esc
        assert!(HotkeySpec::from_key_press(false, false, false, false, 0x5A).is_none()); // 无修饰键

        let hk = HotkeySpec::from_key_press(true, true, false, false, 0x4B).expect("Ctrl+Alt+K");
        assert_eq!(hk.display_label(), "Ctrl+Alt+K");
    }

    #[test]
    fn pinyin_and_chinese_search_ranks_accurately() {
        let apps = vec![
            mock_app("微信", true),
            mock_app("网易云音乐", false),
            mock_app("Visual Studio Code", false),
            mock_app("Google Chrome", true),
        ];

        // 拼音首字母匹配：wx -> 微信
        let r1 = filter_apps(&apps, "wx");
        assert_eq!(r1.first().map(|a| a.name.as_str()), Some("微信"));

        // 全拼前缀匹配：wangyi -> 网易云音乐
        let r2 = filter_apps(&apps, "wangyi");
        assert_eq!(r2.first().map(|a| a.name.as_str()), Some("网易云音乐"));

        // 英文首字母缩写：vsc -> Visual Studio Code
        let r3 = filter_apps(&apps, "vsc");
        assert_eq!(r3.first().map(|a| a.name.as_str()), Some("Visual Studio Code"));

        // 中文直接匹配
        let r4 = filter_apps(&apps, "云音");
        assert_eq!(r4.first().map(|a| a.name.as_str()), Some("网易云音乐"));

        // 空查询返回全部
        assert_eq!(filter_apps(&apps, "  ").len(), 4);
    }

    #[test]
    fn multi_token_search_matches_out_of_order_and_mixed_pinyin() {
        let apps = vec![
            mock_app("Visual Studio Code", false),
            mock_app("Google Chrome", false),
            mock_app("微信", false),
            mock_app("网易云音乐", false),
            mock_app("Alpha", false),
        ];

        // 跨词序命中英文应用
        let r1 = filter_apps(&apps, "code visual");
        assert_eq!(
            r1.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            vec!["Visual Studio Code"]
        );

        // 拼音分词命中中文应用
        let r2 = filter_apps(&apps, "wei xin");
        assert_eq!(
            r2.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            vec!["微信"]
        );

        // 中英混拼/跨字段不误命中
        assert!(filter_apps(&apps, "code chrome").is_empty());

        // 中英混合词项匹配
        let r3 = filter_apps(&apps, "微 xin");
        assert_eq!(
            r3.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            vec!["微信"]
        );

        // 单字母 ASCII 不走子序列回退噪点，多字符未出现也不命中
        assert!(filter_apps(&apps, "alpha z").is_empty());
        assert!(filter_apps(&apps, "a z").is_empty());
        // 完整整串前缀仍优先返回
        let r4 = filter_apps(&apps, "visual studio");
        assert_eq!(r4.first().map(|a| a.name.as_str()), Some("Visual Studio Code"));
    }

    #[test]
    fn recent_launches_boost_empty_and_same_tier_queries() {
        let apps = vec![
            mock_app("Code Alpha", true),
            mock_app("Code Beta", false),
            mock_app("Code Gamma", false),
            mock_app("Note One", true),
        ];
        let mut recent = RecentLaunches::default();
        recent.record_launch(&apps[2].target, 200);
        recent.record_launch(&apps[1].target, 500);
        recent.record_launch(&apps[1].target, 550);
        recent.record_launch(&apps[3].target, 400);

        // 空查询：收藏优先，同组内最近启动排前
        let empty = filter_apps_with_recency(&apps, "", &recent);
        assert_eq!(
            empty.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            vec!["Note One", "Code Alpha", "Code Beta", "Code Gamma"]
        );

        // 非空查询：同 tier=1（前缀命中）下最近启动优先，未启动者回退收藏优先与名称长度
        let code = filter_apps_with_recency(&apps, "code", &recent);
        assert_eq!(
            code.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            vec!["Code Beta", "Code Gamma", "Code Alpha"]
        );
    }
}
