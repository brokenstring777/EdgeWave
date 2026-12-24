//! 设置面板纯逻辑控件清单、排版几何、滚动夹紧、命中测试与键盘导航。
//!
//! 仅输出确定性 DIP 矩形与控件描述，供 F2 Direct2D/DirectWrite 渲染层直接绘制。

use super::geometry::{
    build_scrollbar, collect_focus_order, find_control_rect, hit_control_kind, rect_intersect,
    shift_sections,
};
use super::pages::{
    build_footer, build_nav_items, build_page_appearance, build_page_content, build_page_trigger,
    estimate_lines,
};
use super::state::{
    clamp_scroll_value, FooterStatus, SettingsAction, SettingsEffect, SettingsHitId,
    SettingsPage, SettingsSession,
};
use super::texts::settings_texts;
use super::theme::{
    FOOTER_H_DIP, SCROLL_BAR_MARGIN_DIP, SCROLL_BAR_W_DIP, SIDEBAR_BREAKPOINT_W_DIP,
    SIDEBAR_W_COMPACT_DIP, SIDEBAR_W_WIDE_DIP,
};
use crate::core::i18n::UiLang;
use crate::core::model::RectF;

/// 按钮视觉语气（供渲染层选色）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonTone {
    Secondary,
    Primary,
    Danger,
}

/// 命中所属区域（优先级：Footer > Sidebar > Content）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitRegion {
    Sidebar,
    Content,
    Footer,
}

/// 命中测试结果。
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsHit {
    pub id: SettingsHitId,
    pub rect: RectF,
    pub region: HitRegion,
}

/// 键盘导航按键抽象（与 Win32 VK 解耦）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsKey {
    Tab,
    ShiftTab,
    Up,
    Down,
    Space,
    Enter,
    Escape,
}

/// 分段单选按钮单个选项。
#[derive(Debug, Clone)]
pub struct SegmentOption {
    pub id: SettingsHitId,
    pub label: &'static str,
    pub rect: RectF,
    pub enabled: bool,
}

/// 行内或分组头操作按钮。
#[derive(Debug, Clone)]
pub struct InlineAction {
    pub id: SettingsHitId,
    pub label: &'static str,
    pub rect: RectF,
    pub tone: ButtonTone,
    pub enabled: bool,
}

/// 有限克制的设置控件模型（不包含富文本或自由滑块）。
#[derive(Debug, Clone)]
pub enum SettingsControlKind {
    ToggleSwitch {
        id: SettingsHitId,
        checked: bool,
        switch_rect: RectF,
    },
    SegmentedChoice {
        options: Vec<SegmentOption>,
        selected_index: Option<usize>,
    },
    NumericStepper {
        value_text: String,
        dec_id: SettingsHitId,
        dec_rect: RectF,
        dec_enabled: bool,
        value_rect: RectF,
        inc_id: SettingsHitId,
        inc_rect: RectF,
        inc_enabled: bool,
    },
    ActionButton {
        id: SettingsHitId,
        label: &'static str,
        button_rect: RectF,
        tone: ButtonTone,
        enabled: bool,
    },
    ActionGroup {
        buttons: Vec<InlineAction>,
    },
    ListEntryRow {
        title: String,
        subtitle: String,
        badge: Option<String>,
        badge_warning: bool,
        actions: Vec<InlineAction>,
    },
    EmptyHint {
        text: &'static str,
    },
}

/// 单行设置项布局。
#[derive(Debug, Clone)]
pub struct SettingsRow {
    pub rect: RectF,
    pub label: &'static str,
    pub description: Option<&'static str>,
    pub note: Option<String>,
    pub note_warning: bool,
    pub enabled: bool,
    pub kind: SettingsControlKind,
}

/// 卡片分组布局。
#[derive(Debug, Clone)]
pub struct SettingsSection {
    pub title: &'static str,
    pub header_rect: RectF,
    pub header_action: Option<InlineAction>,
    pub card_rect: RectF,
    pub rows: Vec<SettingsRow>,
}

/// 左侧导航项布局。
#[derive(Debug, Clone)]
pub struct NavItemLayout {
    pub page: SettingsPage,
    pub id: SettingsHitId,
    pub label: &'static str,
    pub rect: RectF,
    pub active: bool,
}

/// 底部固定栏按钮布局。
#[derive(Debug, Clone)]
pub struct FooterButtonLayout {
    pub id: SettingsHitId,
    pub label: &'static str,
    pub rect: RectF,
    pub tone: ButtonTone,
    pub enabled: bool,
}

/// 单帧确定性布局结果。
#[derive(Debug, Clone)]
pub struct SettingsLayoutFrame {
    pub window_rect: RectF,
    pub sidebar_rect: RectF,
    pub nav_items: Vec<NavItemLayout>,
    pub content_clip_rect: RectF,
    pub page_title_rect: RectF,
    pub page_title: &'static str,
    pub page_subtitle: &'static str,
    pub sections: Vec<SettingsSection>,
    pub scrollbar_track_rect: Option<RectF>,
    pub scrollbar_thumb_rect: Option<RectF>,
    pub content_height: f32,
    pub max_scroll: f32,
    pub scroll_y: f32,
    pub footer_rect: RectF,
    pub footer_status_rect: RectF,
    pub footer_status: FooterStatus,
    pub footer_status_text: &'static str,
    pub footer_buttons: Vec<FooterButtonLayout>,
    pub focus_order: Vec<SettingsHitId>,
}

/// 根据当前窗口尺寸、页面、滚动偏移、会话与语言确定性构建设置面板布局。
pub fn build_layout(
    width_dip: f32,
    height_dip: f32,
    page: SettingsPage,
    scroll_y: f32,
    session: &SettingsSession,
    ui_lang: UiLang,
) -> SettingsLayoutFrame {
    let t = settings_texts(ui_lang);
    let w = if width_dip.is_finite() { width_dip.max(0.0) } else { 0.0 };
    let h = if height_dip.is_finite() { height_dip.max(0.0) } else { 0.0 };
    let footer_h = FOOTER_H_DIP.min(h);
    let body_h = (h - footer_h).max(0.0);
    let sidebar_w = if w >= SIDEBAR_BREAKPOINT_W_DIP {
        SIDEBAR_W_WIDE_DIP
    } else {
        SIDEBAR_W_COMPACT_DIP
    }
    .min(w);

    let window_rect = RectF { x: 0.0, y: 0.0, w, h };
    let sidebar_rect = RectF { x: 0.0, y: 0.0, w: sidebar_w, h: body_h };
    let content_clip_rect = RectF {
        x: sidebar_w,
        y: 0.0,
        w: (w - sidebar_w).max(0.0),
        h: body_h,
    };
    let footer_rect = RectF { x: 0.0, y: body_h, w, h: footer_h };

    let nav_items = build_nav_items(sidebar_rect, page, t);
    let (page_title, page_subtitle) = match page {
        SettingsPage::TriggerQuiet => (t.nav_trigger_quiet, t.page1_subtitle),
        SettingsPage::ContentShortcuts => (t.nav_content_shortcuts, t.page2_subtitle),
        SettingsPage::AppearanceBackup => (t.nav_appearance_backup, t.page3_subtitle),
    };

    let outer_pad = if w >= SIDEBAR_BREAKPOINT_W_DIP { 20.0 } else { 14.0 };
    let scroll_reserve = SCROLL_BAR_W_DIP + SCROLL_BAR_MARGIN_DIP * 2.0;
    let card_x = content_clip_rect.x + outer_pad;
    let card_w = (content_clip_rect.w - outer_pad * 2.0 - scroll_reserve).max(0.0);

    // 先以 y = 0 排布量出真实内容高度，再夹紧 scroll_y 并整体平移一次，确保零漂移。
    let mut cursor_y = 20.0_f32;
    let page_title_h = 28.0 + 18.0 * (estimate_lines(page_subtitle, card_w, 12.0) as f32);
    let title_y_unscrolled = cursor_y;
    cursor_y += page_title_h + 14.0;

    let mut sections = match page {
        SettingsPage::TriggerQuiet => {
            build_page_trigger(card_x, card_w, &mut cursor_y, session, ui_lang)
        }
        SettingsPage::ContentShortcuts => {
            build_page_content(card_x, card_w, &mut cursor_y, session, ui_lang)
        }
        SettingsPage::AppearanceBackup => {
            build_page_appearance(card_x, card_w, &mut cursor_y, session, ui_lang)
        }
    };
    let content_height = (cursor_y + 20.0).max(0.0);
    let max_scroll = (content_height - content_clip_rect.h).max(0.0);
    let clamped_scroll = clamp_scroll_value(scroll_y, max_scroll);

    let page_title_rect = RectF {
        x: card_x,
        y: title_y_unscrolled - clamped_scroll,
        w: card_w,
        h: page_title_h,
    };
    shift_sections(&mut sections, -clamped_scroll);

    let (scrollbar_track_rect, scrollbar_thumb_rect) =
        build_scrollbar(content_clip_rect, content_height, max_scroll, clamped_scroll);

    let footer_status = session.footer_status();
    let footer_status_text = match footer_status {
        FooterStatus::Synced => t.footer_synced,
        FooterStatus::Dirty => t.footer_dirty,
        FooterStatus::Previewing => t.footer_previewing,
        FooterStatus::PreviewStale => t.footer_preview_stale,
    };
    let (footer_status_rect, footer_buttons) = build_footer(footer_rect, session, t);
    let focus_order = collect_focus_order(&nav_items, &sections, &footer_buttons);

    SettingsLayoutFrame {
        window_rect,
        sidebar_rect,
        nav_items,
        content_clip_rect,
        page_title_rect,
        page_title,
        page_subtitle,
        sections,
        scrollbar_track_rect,
        scrollbar_thumb_rect,
        content_height,
        max_scroll,
        scroll_y: clamped_scroll,
        footer_rect,
        footer_status_rect,
        footer_status,
        footer_status_text,
        footer_buttons,
        focus_order,
    }
}

impl SettingsLayoutFrame {
    /// 命中测试：底部固定栏优先级最高，内容区严格裁剪至 `content_clip_rect`。
    pub fn hit_test(&self, x_dip: f32, y_dip: f32) -> Option<SettingsHit> {
        if !x_dip.is_finite() || !y_dip.is_finite() {
            return None;
        }
        // 1. 底部固定栏优先（禁用按钮亦阻断穿透到下方滚动内容）
        if self.footer_rect.contains(x_dip, y_dip) {
            for btn in &self.footer_buttons {
                if btn.enabled && btn.rect.contains(x_dip, y_dip) {
                    return Some(SettingsHit {
                        id: btn.id.clone(),
                        rect: btn.rect,
                        region: HitRegion::Footer,
                    });
                }
            }
            return None;
        }
        // 2. 左侧导航栏
        if self.sidebar_rect.contains(x_dip, y_dip) {
            for nav in &self.nav_items {
                if nav.rect.contains(x_dip, y_dip) {
                    return Some(SettingsHit {
                        id: nav.id.clone(),
                        rect: nav.rect,
                        region: HitRegion::Sidebar,
                    });
                }
            }
            return None;
        }
        // 3. 内容滚动区（严格裁剪）
        if !self.content_clip_rect.contains(x_dip, y_dip) {
            return None;
        }
        for section in &self.sections {
            if let Some(act) = &section.header_action {
                if act.enabled {
                    if let Some(vis) = rect_intersect(act.rect, self.content_clip_rect) {
                        if vis.contains(x_dip, y_dip) {
                            return Some(SettingsHit {
                                id: act.id.clone(),
                                rect: vis,
                                region: HitRegion::Content,
                            });
                        }
                    }
                }
            }
            for row in &section.rows {
                if !row.enabled {
                    continue;
                }
                if let Some((id, rect)) =
                    hit_control_kind(&row.kind, x_dip, y_dip, self.content_clip_rect)
                {
                    return Some(SettingsHit {
                        id,
                        rect,
                        region: HitRegion::Content,
                    });
                }
            }
        }
        None
    }

    /// 按确定性焦点序列前进或后退一项（首尾环绕）。
    pub fn focus_next(
        &self,
        current: Option<&SettingsHitId>,
        backwards: bool,
    ) -> Option<SettingsHitId> {
        if self.focus_order.is_empty() {
            return None;
        }
        let Some(cur) = current else {
            return if backwards {
                self.focus_order.last()
            } else {
                self.focus_order.first()
            }
            .cloned();
        };
        let Some(pos) = self.focus_order.iter().position(|id| id == cur) else {
            return self.focus_order.first().cloned();
        };
        let len = self.focus_order.len();
        let next = if backwards {
            (pos + len - 1) % len
        } else {
            (pos + 1) % len
        };
        self.focus_order.get(next).cloned()
    }

    /// 查找指定控件的未裁剪矩形及是否位于可滚动内容区。
    pub fn control_rect(&self, id: &SettingsHitId) -> Option<(RectF, bool)> {
        if let Some(nav) = self.nav_items.iter().find(|n| &n.id == id) {
            return Some((nav.rect, false));
        }
        if let Some(btn) = self.footer_buttons.iter().find(|b| &b.id == id) {
            return Some((btn.rect, false));
        }
        for section in &self.sections {
            if let Some(act) = &section.header_action {
                if &act.id == id {
                    return Some((act.rect, true));
                }
            }
            for row in &section.rows {
                if let Some(r) = find_control_rect(&row.kind, id) {
                    return Some((r, true));
                }
            }
        }
        None
    }

    /// 计算将焦点控件完整纳入可视区所需的 `scroll_y`（防止被底部固定栏遮挡）。
    pub fn scroll_to_keep_visible(&self, id: &SettingsHitId, current_scroll_y: f32) -> f32 {
        let Some((rect, true)) = self.control_rect(id) else {
            return clamp_scroll_value(current_scroll_y, self.max_scroll);
        };
        let pad = 12.0;
        let top = self.content_clip_rect.y + pad;
        let bottom = self.content_clip_rect.y + self.content_clip_rect.h - pad;
        let next = if rect.y < top {
            current_scroll_y - (top - rect.y)
        } else if rect.y + rect.h > bottom {
            current_scroll_y + (rect.y + rect.h - bottom)
        } else {
            current_scroll_y
        };
        clamp_scroll_value(next, self.max_scroll)
    }
}

/// 纯逻辑键盘交互分发（Tab/Shift+Tab/Up/Down/Space/Enter/Esc）。
#[must_use]
pub fn handle_key(
    session: &mut SettingsSession,
    frame: &SettingsLayoutFrame,
    key: SettingsKey,
) -> Vec<SettingsEffect> {
    match key {
        SettingsKey::Tab | SettingsKey::Down => {
            if let Some(next) = frame.focus_next(session.focused_id.as_ref(), false) {
                session.scroll_y = frame.scroll_to_keep_visible(&next, session.scroll_y);
                session.focused_id = Some(next);
            }
            Vec::new()
        }
        SettingsKey::ShiftTab | SettingsKey::Up => {
            if let Some(prev) = frame.focus_next(session.focused_id.as_ref(), true) {
                session.scroll_y = frame.scroll_to_keep_visible(&prev, session.scroll_y);
                session.focused_id = Some(prev);
            }
            Vec::new()
        }
        SettingsKey::Space | SettingsKey::Enter => {
            let Some(id) = session.focused_id.clone() else {
                return Vec::new();
            };
            if frame.focus_order.contains(&id) {
                session.dispatch(SettingsAction::ClickControl(id))
            } else {
                Vec::new()
            }
        }
        SettingsKey::Escape => session.dispatch(SettingsAction::RequestClose),
    }
}
