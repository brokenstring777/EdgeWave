use super::{
    build_row, LayoutFrame, PanelSide, RectF, RowLayout, LIST_WIDTH_DIP, RAIL_LIST_GAP_DIP,
    RAIL_WIDTH_DIP,
};
use crate::core::ambient_clock::AmbientPosition;
use crate::core::config::ListDensity;

#[derive(Debug, Clone)]
pub struct OnboardingLayout {
    pub card_rect: RectF,
    pub title_rect: RectF,
    pub tip_rects: [RectF; 3],
    pub tray_hint_rect: RectF,
    pub button_rect: RectF,
}

impl OnboardingLayout {
    #[cfg(test)]
    pub fn compute(width_dip: f32, height_dip: f32, side: PanelSide) -> Self {
        Self::compute_with_gap(width_dip, height_dip, side, super::RAIL_LIST_GAP_DIP)
    }

    pub fn compute_with_gap(
        width_dip: f32,
        height_dip: f32,
        side: PanelSide,
        rail_list_gap_dip: f32,
    ) -> Self {
        let card_w = 276.0_f32.min((width_dip - RAIL_WIDTH_DIP - 18.0).max(200.0));
        let card_h = 224.0;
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
        let inner_x = x + 18.0;
        let inner_w = (card_w - 36.0).max(120.0);
        let title_rect = RectF {
            x: inner_x,
            y: y + 18.0,
            w: inner_w,
            h: 28.0,
        };
        let tip_rects = [
            RectF {
                x: inner_x,
                y: y + 58.0,
                w: inner_w,
                h: 24.0,
            },
            RectF {
                x: inner_x,
                y: y + 84.0,
                w: inner_w,
                h: 24.0,
            },
            RectF {
                x: inner_x,
                y: y + 110.0,
                w: inner_w,
                h: 24.0,
            },
        ];
        let tray_hint_rect = RectF {
            x: inner_x,
            y: y + 142.0,
            w: inner_w,
            h: 20.0,
        };
        let btn_w = 112.0;
        let btn_h = 34.0;
        let button_rect = RectF {
            x: x + (card_w - btn_w) * 0.5,
            y: y + card_h - btn_h - 18.0,
            w: btn_w,
            h: btn_h,
        };
        Self {
            card_rect,
            title_rect,
            tip_rects,
            tray_hint_rect,
            button_rect,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AmbientLayout {
    pub clock_rect: RectF,
    pub date_rect: RectF,
    pub divider_y: f32,
    pub centered: bool,
    pub rows: Vec<RowLayout>,
}

impl LayoutFrame {
    /// 壁纸欣赏模式专用极简布局：无字母轨、无暗幕，仅在触发侧安全居中排布细体时钟、日期与置顶常用应用。
    #[allow(dead_code)]
    pub fn compute_ambient(
        width_dip: f32,
        height_dip: f32,
        side: PanelSide,
        app_ids: &[String],
    ) -> Self {
        Self::compute_ambient_with_density(width_dip, height_dip, side, app_ids, ListDensity::Cozy)
    }

    /// 按列表视觉密度计算壁纸欣赏模式布局（默认同侧 `AmbientPosition::Edge`）。
    #[allow(dead_code)]
    pub fn compute_ambient_with_density(
        width_dip: f32,
        height_dip: f32,
        side: PanelSide,
        app_ids: &[String],
        density: ListDensity,
    ) -> Self {
        Self::compute_ambient_with_options(
            width_dip,
            height_dip,
            side,
            app_ids,
            density,
            AmbientPosition::Edge,
        )
    }

    /// 按列表视觉密度与欣赏态水平锚点计算壁纸欣赏模式布局。
    pub fn compute_ambient_with_options(
        width_dip: f32,
        height_dip: f32,
        side: PanelSide,
        app_ids: &[String],
        density: ListDensity,
        position: AmbientPosition,
    ) -> Self {
        let mut frame = Self::compute_with_density(
            width_dip,
            height_dip,
            side,
            0,
            false,
            0.0,
            &[],
            &[],
            0.0,
            None,
            false,
            false,
            RAIL_LIST_GAP_DIP,
            density,
        );

        let row_h = density.row_height_dip();
        let icon_size = density.icon_size_dip();
        let content_x = match position {
            AmbientPosition::Edge => match side {
                PanelSide::Left => 32.0,
                PanelSide::Right => (width_dip - LIST_WIDTH_DIP - 32.0).max(16.0),
            },
            AmbientPosition::Opposite => match side.opposite() {
                PanelSide::Left => 32.0,
                PanelSide::Right => (width_dip - LIST_WIDTH_DIP - 32.0).max(16.0),
            },
            AmbientPosition::Center => ((width_dip - LIST_WIDTH_DIP) * 0.5).max(16.0),
        };
        let centered = matches!(position, AmbientPosition::Center);
        let visible_count = app_ids.len().min(6);
        let clock_h = 58.0;
        let date_h = 24.0;
        let gap_after_date = 18.0;
        let rows_h = visible_count as f32 * row_h;
        let total_h = clock_h + date_h + if visible_count > 0 { gap_after_date + rows_h } else { 0.0 };

        let top_safe = height_dip * 0.14;
        let bot_safe = height_dip * 0.86;
        let start_y = (height_dip * 0.46 - total_h * 0.5)
            .clamp(top_safe, (bot_safe - total_h).max(top_safe));

        let clock_rect = RectF {
            x: content_x + 6.0,
            y: start_y,
            w: LIST_WIDTH_DIP - 12.0,
            h: clock_h,
        };
        let date_rect = RectF {
            x: content_x + 8.0,
            y: start_y + clock_h,
            w: LIST_WIDTH_DIP - 16.0,
            h: date_h,
        };
        let divider_y = start_y + clock_h + date_h + 8.0;
        let mut rows = Vec::with_capacity(visible_count);
        let mut ry = start_y + clock_h + date_h + gap_after_date;
        for id in app_ids.iter().take(visible_count) {
            rows.push(build_row(id.clone(), content_x, ry, row_h, icon_size, false));
            ry += row_h;
        }

        frame.ambient = Some(AmbientLayout {
            clock_rect,
            date_rect,
            divider_y,
            centered,
            rows,
        });
        frame
    }
}
