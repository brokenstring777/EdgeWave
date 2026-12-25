//! 原生快捷键速查浮层纯逻辑文案与几何布局（零 `unsafe` / 零 `windows::`）。

use crate::core::i18n::UiLang;
use crate::core::layout::{PanelSide, LIST_WIDTH_DIP, RAIL_WIDTH_DIP};
use crate::core::model::RectF;

const CARD_MAX_W_DIP: f32 = 292.0;
const CARD_MIN_W_DIP: f32 = 220.0;
const CARD_PAD_X_DIP: f32 = 14.0;
const CARD_PAD_TOP_DIP: f32 = 16.0;
const CARD_PAD_BOT_DIP: f32 = 14.0;
const TITLE_H_DIP: f32 = 26.0;
const DIVIDER_GAP_TOP_DIP: f32 = 8.0;
const DIVIDER_GAP_BOT_DIP: f32 = 10.0;
const ROW_H_DIP: f32 = 24.0;
const ROW_GAP_DIP: f32 = 4.0;
const KEY_COL_W_DIP: f32 = 116.0;
const COL_GAP_DIP: f32 = 8.0;
const FOOTER_GAP_DIP: f32 = 12.0;
const FOOTER_H_DIP: f32 = 20.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortcutHelpItem {
    pub keys: &'static str,
    pub desc: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShortcutHelpRowLayout {
    pub key_rect: RectF,
    pub desc_rect: RectF,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShortcutHelpLayout {
    pub card_rect: RectF,
    pub title_rect: RectF,
    pub divider_y: f32,
    pub rows: Vec<ShortcutHelpRowLayout>,
    pub footer_rect: RectF,
}

const ZH_ITEMS: [ShortcutHelpItem; 11] = [
    ShortcutHelpItem { keys: "F1 / ?", desc: "打开或关闭此速查" },
    ShortcutHelpItem { keys: "Ctrl+1..9", desc: "搜索结果瞬开前 9 项" },
    ShortcutHelpItem { keys: "Shift+点击 · 中键", desc: "强制新开实例 / 外部开目录" },
    ShortcutHelpItem { keys: "Ctrl+F · /", desc: "弹出层内原地快筛" },
    ShortcutHelpItem { keys: "Backspace · Alt+←", desc: "子目录返回上一级" },
    ShortcutHelpItem { keys: "Alt+↑ / ↓ · 拖拽", desc: "调整常用与分组顺序" },
    ShortcutHelpItem { keys: "Ctrl+Shift+Enter", desc: "以管理员身份运行" },
    ShortcutHelpItem { keys: "Ctrl+Enter", desc: "打开文件所在位置" },
    ShortcutHelpItem { keys: "Ctrl+C", desc: "弹出目录：复制文件" },
    ShortcutHelpItem { keys: "Ctrl+Shift+C", desc: "复制完整路径" },
    ShortcutHelpItem { keys: "Esc", desc: "逐层关闭或取消钉住" },
];

const EN_ITEMS: [ShortcutHelpItem; 11] = [
    ShortcutHelpItem { keys: "F1 / ?", desc: "Toggle this cheatsheet" },
    ShortcutHelpItem { keys: "Ctrl+1..9", desc: "Launch top 9 search results" },
    ShortcutHelpItem { keys: "Shift+Click · Middle", desc: "Force new instance / open dir" },
    ShortcutHelpItem { keys: "Ctrl+F · /", desc: "Quick filter inside popover" },
    ShortcutHelpItem { keys: "Backspace · Alt+←", desc: "Parent folder in popover" },
    ShortcutHelpItem { keys: "Alt+↑ / ↓ · Drag", desc: "Reorder favorites & groups" },
    ShortcutHelpItem { keys: "Ctrl+Shift+Enter", desc: "Run as administrator" },
    ShortcutHelpItem { keys: "Ctrl+Enter", desc: "Reveal in file explorer" },
    ShortcutHelpItem { keys: "Ctrl+C", desc: "Popover: Copy file" },
    ShortcutHelpItem { keys: "Ctrl+Shift+C", desc: "Copy full path" },
    ShortcutHelpItem { keys: "Esc", desc: "Dismiss layer or unpin" },
];

pub fn shortcut_help_title(lang: UiLang) -> &'static str {
    match lang {
        UiLang::ZhCn => "快捷键速查",
        UiLang::EnUs => "Keyboard Shortcuts",
    }
}

pub fn shortcut_help_footer(lang: UiLang) -> &'static str {
    match lang {
        UiLang::ZhCn => "按任意键或点击任意位置关闭",
        UiLang::EnUs => "Press any key or click anywhere to close",
    }
}

pub fn shortcut_help_items(lang: UiLang) -> &'static [ShortcutHelpItem] {
    match lang {
        UiLang::ZhCn => &ZH_ITEMS,
        UiLang::EnUs => &EN_ITEMS,
    }
}

/// 参照 `OnboardingLayout` 避让字母轨并垂直居中于安全区，计算快捷键速查卡片几何。
pub fn compute_shortcut_help_layout(
    width_dip: f32,
    height_dip: f32,
    side: PanelSide,
    rail_list_gap_dip: f32,
    item_count: usize,
) -> ShortcutHelpLayout {
    let card_w = CARD_MAX_W_DIP.min((width_dip - RAIL_WIDTH_DIP - 16.0).max(CARD_MIN_W_DIP));
    let rows_h = if item_count == 0 {
        0.0
    } else {
        (item_count as f32) * ROW_H_DIP + ((item_count - 1) as f32) * ROW_GAP_DIP
    };
    let card_h = CARD_PAD_TOP_DIP
        + TITLE_H_DIP
        + DIVIDER_GAP_TOP_DIP
        + DIVIDER_GAP_BOT_DIP
        + rows_h
        + FOOTER_GAP_DIP
        + FOOTER_H_DIP
        + CARD_PAD_BOT_DIP;

    let list_x = match side {
        PanelSide::Left => RAIL_WIDTH_DIP + rail_list_gap_dip,
        PanelSide::Right => {
            (width_dip - RAIL_WIDTH_DIP - rail_list_gap_dip - LIST_WIDTH_DIP).max(8.0)
        }
    };
    let raw_x = list_x - 6.0;
    let min_x = match side {
        PanelSide::Left => RAIL_WIDTH_DIP + 6.0,
        PanelSide::Right => 8.0,
    };
    let max_x = match side {
        PanelSide::Left => (width_dip - card_w - 8.0).max(min_x),
        PanelSide::Right => (width_dip - RAIL_WIDTH_DIP - 6.0 - card_w).max(min_x),
    };
    let x = raw_x.clamp(min_x, max_x);
    let y = (height_dip * 0.5 - card_h * 0.5).clamp(24.0, (height_dip - card_h - 24.0).max(24.0));

    let card_rect = RectF {
        x,
        y,
        w: card_w,
        h: card_h,
    };
    let inner_x = x + CARD_PAD_X_DIP;
    let inner_w = (card_w - CARD_PAD_X_DIP * 2.0).max(120.0);
    let title_rect = RectF {
        x: inner_x,
        y: y + CARD_PAD_TOP_DIP,
        w: inner_w,
        h: TITLE_H_DIP,
    };
    let divider_y = title_rect.y + title_rect.h + DIVIDER_GAP_TOP_DIP;

    let key_w = KEY_COL_W_DIP.min((inner_w - COL_GAP_DIP) * 0.52).max(60.0);
    let desc_x = inner_x + key_w + COL_GAP_DIP;
    let desc_w = (inner_w - key_w - COL_GAP_DIP).max(40.0);

    let rows_top = divider_y + DIVIDER_GAP_BOT_DIP;
    let mut rows = Vec::with_capacity(item_count);
    for i in 0..item_count {
        let ry = rows_top + (i as f32) * (ROW_H_DIP + ROW_GAP_DIP);
        rows.push(ShortcutHelpRowLayout {
            key_rect: RectF {
                x: inner_x,
                y: ry + 1.0,
                w: key_w,
                h: ROW_H_DIP - 2.0,
            },
            desc_rect: RectF {
                x: desc_x,
                y: ry,
                w: desc_w,
                h: ROW_H_DIP,
            },
        });
    }

    let footer_rect = RectF {
        x: inner_x,
        y: rows_top + rows_h + FOOTER_GAP_DIP,
        w: inner_w,
        h: FOOTER_H_DIP,
    };

    ShortcutHelpLayout {
        card_rect,
        title_rect,
        divider_y,
        rows,
        footer_rect,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contains_cjk_or_fullwidth(s: &str) -> bool {
        s.chars().any(|c| {
            matches!(
                c,
                '\u{3000}'..='\u{303F}'
                    | '\u{3400}'..='\u{4DBF}'
                    | '\u{4E00}'..='\u{9FFF}'
                    | '\u{F900}'..='\u{FAFF}'
                    | '\u{FF00}'..='\u{FFEF}'
            )
        })
    }

    #[test]
    fn bilingual_items_have_eleven_entries_and_english_has_no_cjk() {
        for lang in [UiLang::ZhCn, UiLang::EnUs] {
            let title = shortcut_help_title(lang);
            let footer = shortcut_help_footer(lang);
            let items = shortcut_help_items(lang);
            assert!(!title.trim().is_empty());
            assert!(!footer.trim().is_empty());
            assert_eq!(items.len(), 11);
            for item in items {
                assert!(!item.keys.trim().is_empty());
                assert!(!item.desc.trim().is_empty());
                if lang == UiLang::EnUs {
                    assert!(!contains_cjk_or_fullwidth(item.keys), "CJK in keys: {}", item.keys);
                    assert!(!contains_cjk_or_fullwidth(item.desc), "CJK in desc: {}", item.desc);
                }
            }
            if lang == UiLang::EnUs {
                assert!(!contains_cjk_or_fullwidth(title));
                assert!(!contains_cjk_or_fullwidth(footer));
            }
        }
    }

    #[test]
    fn copy_file_shortcut_precedes_copy_path_in_both_languages() {
        for (lang, expected_desc) in [
            (UiLang::ZhCn, "弹出目录：复制文件"),
            (UiLang::EnUs, "Popover: Copy file"),
        ] {
            let items = shortcut_help_items(lang);
            let copy_file = items
                .iter()
                .position(|i| i.keys == "Ctrl+C" && i.desc == expected_desc)
                .unwrap_or_else(|| panic!("missing Ctrl+C entry for {lang:?}"));
            let copy_path = items
                .iter()
                .position(|i| i.keys == "Ctrl+Shift+C")
                .expect("missing Ctrl+Shift+C entry");
            assert_eq!(copy_file + 1, copy_path);
        }
    }

    #[test]
    fn layout_avoids_rail_stays_in_bounds_and_has_no_overlaps() {
        for side in [PanelSide::Left, PanelSide::Right] {
            for (w, h, gap) in [(360.0, 900.0, 14.0), (360.0, 900.0, 34.0), (620.0, 720.0, 16.0)] {
                let count = shortcut_help_items(UiLang::ZhCn).len();
                let layout = compute_shortcut_help_layout(w, h, side, gap, count);
                let c = layout.card_rect;
                assert!(c.x >= 0.0 && c.x + c.w <= w + 0.01, "side={side:?} c={c:?}");
                assert!(c.y >= 0.0 && c.y + c.h <= h + 0.01, "side={side:?} c={c:?}");
                match side {
                    PanelSide::Left => assert!(c.x >= RAIL_WIDTH_DIP),
                    PanelSide::Right => assert!(c.x + c.w <= w - RAIL_WIDTH_DIP + 0.01),
                }

                assert!(layout.title_rect.y >= c.y);
                assert!(layout.title_rect.y + layout.title_rect.h < layout.divider_y);
                assert_eq!(layout.rows.len(), count);

                let mut prev_bottom = layout.divider_y;
                for row in &layout.rows {
                    assert!(row.key_rect.x >= c.x && row.desc_rect.x + row.desc_rect.w <= c.x + c.w);
                    assert!(row.key_rect.x + row.key_rect.w < row.desc_rect.x);
                    assert!(row.desc_rect.y >= prev_bottom);
                    assert!(row.key_rect.y >= prev_bottom);
                    prev_bottom = row.desc_rect.y + row.desc_rect.h;
                }
                assert!(layout.footer_rect.y > prev_bottom);
                assert!(layout.footer_rect.y + layout.footer_rect.h <= c.y + c.h);
            }
        }
    }
}
