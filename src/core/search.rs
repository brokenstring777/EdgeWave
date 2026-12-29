use crate::core::model::{AppEntry, CustomLaunchOptions};
use crate::core::recent_launches::RecentLaunches;
use crate::core::search_match::collect_candidates;
use std::cmp::Reverse;
use std::collections::HashMap;

pub use crate::core::folder_search::filter_folders;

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
    let empty = HashMap::new();
    filter_apps_with_recency_and_options(all_apps, query, recent, &empty)
}

/// 即时过滤并结合最近启动哈希记录（含自定义启动参数）加权排序。
pub fn filter_apps_with_recency_and_options(
    all_apps: &[AppEntry],
    query: &str,
    recent: &RecentLaunches,
    custom_launch_options: &HashMap<String, CustomLaunchOptions>,
) -> Vec<AppEntry> {
    let recency_for = |app: &AppEntry| {
        let args = custom_launch_options
            .get(&app.id)
            .and_then(|o| o.args.as_deref());
        recent.recency_key_with_args(&app.target, args)
    };
    let trimmed = query.trim();
    if trimmed.is_empty() {
        let mut out = all_apps.to_vec();
        out.sort_by(|a, b| {
            let (a_ts, a_cnt) = recency_for(a);
            let (b_ts, b_cnt) = recency_for(b);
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
            let (last_used_ts, count) = recency_for(app);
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
    let candidates = collect_candidates(app);
    if let Some(tier) = candidates
        .iter()
        .filter_map(|candidate| candidate.whole_query_tier(q_lower, q_compact))
        .min()
    {
        return Some(tier);
    }
    let mut worst_tier = 2u8;
    for token in tokens {
        let tier = candidates
            .iter()
            .filter_map(|candidate| candidate.token_tier(token))
            .min()?;
        worst_tier = worst_tier.max(tier);
    }
    Some(worst_tier)
}

fn match_tier(app: &AppEntry, q_lower: &str, q_compact: &str, q_is_ascii: bool) -> Option<u8> {
    collect_candidates(app)
        .iter()
        .filter_map(|candidate| candidate.single_tier(q_lower, q_compact, q_is_ascii))
        .min()
}

#[cfg(test)]
mod tests;
