use super::{HitTarget, LayoutFrame, PanelSide, LIST_WIDTH_DIP};
use crate::core::model::RectF;

pub const MUSIC_REST_WIDTH_DIP: f32 = 178.0;
pub const MUSIC_REST_HEIGHT_DIP: f32 = 34.0;
pub const MUSIC_EXPANDED_WIDTH_DIP: f32 = 256.0;
pub const MUSIC_EXPANDED_HEIGHT_DIP: f32 = 52.0;

#[derive(Debug, Clone, PartialEq)]
pub struct MusicStripLayout {
    pub rect: RectF,
    pub rest_rect: RectF,
    pub expanded_rect: RectF,
    pub min_top_y: f32,
    pub expanded: bool,
    pub cover_rect: RectF,
    pub title_rect: RectF,
    pub artist_rect: RectF,
    pub prev_btn: RectF,
    pub play_pause_btn: RectF,
    pub next_btn: RectF,
    pub progress_rect: Option<RectF>,
}

impl MusicStripLayout {
    /// 按弹簧展开进度 `expand_t`（可含柔和过冲）在 `rest_rect` 与 `expanded_rect` 间插值，
    /// 并对顶部纵坐标钳制至 `min_top_y`、宽高钳制至 `>= 1.0`，防止过冲侵入顶部任务栏。
    pub fn animated_rect(&self, expand_t: f32) -> RectF {
        let t = if expand_t.is_finite() { expand_t } else { 0.0 };
        let lerp = |a: f32, b: f32| a + (b - a) * t;
        RectF {
            x: lerp(self.rest_rect.x, self.expanded_rect.x),
            y: lerp(self.rest_rect.y, self.expanded_rect.y).max(self.min_top_y),
            w: lerp(self.rest_rect.w, self.expanded_rect.w).max(1.0),
            h: lerp(self.rest_rect.h, self.expanded_rect.h).max(1.0),
        }
    }
}

fn zero_rect() -> RectF {
    RectF {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
    }
}

pub(crate) fn build_music_strip_layout(
    side: PanelSide,
    list_x: f32,
    rest_y: f32,
    expanded: bool,
    has_progress: bool,
    min_top_y: f32,
) -> MusicStripLayout {
    let rest_x = match side {
        PanelSide::Left => list_x,
        PanelSide::Right => list_x + LIST_WIDTH_DIP - MUSIC_REST_WIDTH_DIP,
    };
    let rest_rect = RectF {
        x: rest_x,
        y: rest_y,
        w: MUSIC_REST_WIDTH_DIP,
        h: MUSIC_REST_HEIGHT_DIP,
    };
    let expanded_rect = RectF {
        x: list_x,
        y: (rest_rect.y + MUSIC_REST_HEIGHT_DIP - MUSIC_EXPANDED_HEIGHT_DIP).max(min_top_y),
        w: MUSIC_EXPANDED_WIDTH_DIP,
        h: MUSIC_EXPANDED_HEIGHT_DIP,
    };
    if !expanded {
        let cover_rect = RectF {
            x: rest_x + 6.0,
            y: rest_y + 6.0,
            w: 22.0,
            h: 22.0,
        };
        let text_x = cover_rect.x + cover_rect.w + 6.0;
        return MusicStripLayout {
            rect: rest_rect,
            rest_rect,
            expanded_rect,
            min_top_y,
            expanded: false,
            cover_rect,
            title_rect: RectF {
                x: text_x,
                y: rest_y + 3.0,
                w: (rest_x + MUSIC_REST_WIDTH_DIP - 8.0 - text_x).max(1.0),
                h: 28.0,
            },
            artist_rect: zero_rect(),
            prev_btn: zero_rect(),
            play_pause_btn: zero_rect(),
            next_btn: zero_rect(),
            progress_rect: None,
        };
    }

    let rect = expanded_rect;
    let cover_rect = RectF {
        x: rect.x + 8.0,
        y: rect.y + 6.0,
        w: 34.0,
        h: 34.0,
    };
    let next_btn = RectF {
        x: rect.x + rect.w - 8.0 - 26.0,
        y: rect.y + 13.0,
        w: 26.0,
        h: 26.0,
    };
    let play_pause_btn = RectF {
        x: next_btn.x - 30.0,
        y: next_btn.y,
        w: 26.0,
        h: 26.0,
    };
    let prev_btn = RectF {
        x: play_pause_btn.x - 30.0,
        y: next_btn.y,
        w: 26.0,
        h: 26.0,
    };
    let text_x = cover_rect.x + cover_rect.w + 8.0;
    let text_viewport = RectF {
        x: text_x,
        y: rect.y + 4.0,
        w: (prev_btn.x - 6.0 - text_x).max(1.0),
        h: 20.0,
    };
    MusicStripLayout {
        rect,
        rest_rect,
        expanded_rect,
        min_top_y,
        expanded: true,
        cover_rect,
        title_rect: text_viewport,
        artist_rect: RectF {
            x: text_viewport.x,
            y: rect.y + 25.0,
            w: text_viewport.w,
            h: 20.0,
        },
        prev_btn,
        play_pause_btn,
        next_btn,
        progress_rect: has_progress.then_some(RectF {
            x: rect.x + 8.0,
            y: rect.y + rect.h - 4.0,
            w: rect.w - 16.0,
            h: 2.0,
        }),
    }
}

impl LayoutFrame {
    pub fn apply_music_strip(&mut self, show: bool, expanded: bool, has_progress: bool) {
        self.music_strip_rect = None;
        self.music_strip = None;
        if !show {
            return;
        }
        let search_y = self
            .search_icon_rect
            .or(self.pin_icon_rect)
            .map(|r| r.y)
            .unwrap_or_else(|| (self.height_dip * 0.12 - super::SEARCH_ICON_SIZE_DIP - 10.0).max(16.0));
        let rest_y = (search_y - 2.0).max(14.0);
        let layout = build_music_strip_layout(
            self.side,
            self.list_x,
            rest_y,
            expanded,
            has_progress,
            12.0,
        );
        if expanded {
            self.search_icon_rect = None;
            self.pin_icon_rect = None;
        }
        self.music_strip_rect = Some(layout.rect);
        self.music_strip = Some(layout);
    }

    pub(super) fn clamp_music_strip_top(&mut self, top_inset_dip: f32) {
        if top_inset_dip <= 0.0 {
            return;
        }
        let Some(cur) = self.music_strip.as_ref() else {
            return;
        };
        let rest_y = match self.search_icon_rect {
            Some(icon) => (icon.y - 2.0).max(14.0),
            None => cur
                .rest_rect
                .y
                .max((top_inset_dip + 8.0 - 2.0).max(14.0)),
        };
        let has_progress = cur.progress_rect.is_some();
        let expanded = cur.expanded;
        let min_top_y = (top_inset_dip + 8.0).max(12.0);
        let next = build_music_strip_layout(
            self.side,
            self.list_x,
            rest_y,
            expanded,
            has_progress,
            min_top_y,
        );
        self.music_strip_rect = Some(next.rect);
        self.music_strip = Some(next);
    }

    pub(super) fn hit_music_strip(&self, x: f32, y: f32) -> Option<HitTarget> {
        let strip = self.music_strip.as_ref()?;
        if !strip.rect.contains(x, y) {
            return None;
        }
        if strip.expanded {
            if strip.prev_btn.contains(x, y) {
                return Some(HitTarget::MusicPrev);
            }
            if strip.play_pause_btn.contains(x, y) {
                return Some(HitTarget::MusicPlayPause);
            }
            if strip.next_btn.contains(x, y) {
                return Some(HitTarget::MusicNext);
            }
        }
        Some(HitTarget::MusicStrip)
    }

    pub(super) fn music_strip_bottom_with_gap(&self) -> f32 {
        self.music_strip
            .as_ref()
            .map_or(0.0, |m| m.rect.y + m.rect.h + 8.0)
    }
}
