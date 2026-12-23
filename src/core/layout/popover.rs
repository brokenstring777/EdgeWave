use super::{
    PanelSide, RectF, LIST_WIDTH_DIP, POPOVER_GAP_DIP, POPOVER_HEADER_H_DIP,
    POPOVER_ICON_SIZE_DIP, POPOVER_ROW_H_DIP, POPOVER_WIDTH_DIP,
};

#[derive(Debug, Clone)]
pub struct PopoverRowLayout {
    pub index: usize,
    pub rect: RectF,
    pub icon_rect: RectF,
    pub text_rect: RectF,
}

#[derive(Debug, Clone)]
pub struct PopoverLayout {
    pub panel_rect: RectF,
    pub title_rect: RectF,
    pub open_dir_btn: Option<RectF>,
    pub manage_group_btn: Option<RectF>,
    pub divider_y: f32,
    pub list_clip_rect: RectF,
    pub scroll_offset: f32,
    pub max_scroll: f32,
    pub rows: Vec<PopoverRowLayout>,
}


#[derive(Debug, Clone, Copy)]
pub struct PopoverInput<'a> {
    pub folder_id: &'a str,
    pub item_count: usize,
    pub has_open_dir: bool,
    pub has_manage_group: bool,
    pub scroll_offset: f32,
}

pub(super) fn build_popover(
    width_dip: f32,
    height_dip: f32,
    side: PanelSide,
    list_x: f32,
    anchor_y: f32,
    input: PopoverInput<'_>,
) -> PopoverLayout {
    let pop_x = match side {
        PanelSide::Left => (list_x + LIST_WIDTH_DIP + POPOVER_GAP_DIP)
            .min((width_dip - POPOVER_WIDTH_DIP - 12.0).max(0.0)),
        PanelSide::Right => (list_x - POPOVER_GAP_DIP - POPOVER_WIDTH_DIP).max(12.0),
    };

    let top_min = height_dip * 0.10;
    let bot_max = height_dip * 0.90;
    let max_h = (bot_max - top_min).max(POPOVER_HEADER_H_DIP + POPOVER_ROW_H_DIP * 2.0);
    let max_visible_rows = (((max_h - POPOVER_HEADER_H_DIP - 18.0) / POPOVER_ROW_H_DIP).floor() as usize).max(1);
    let visible_rows = input.item_count.min(max_visible_rows);
    let body_h = if visible_rows == 0 {
        48.0
    } else {
        visible_rows as f32 * POPOVER_ROW_H_DIP
    };
    let panel_h = (POPOVER_HEADER_H_DIP + body_h + 16.0).min(max_h);
    let panel_y = (anchor_y - panel_h * 0.5).clamp(top_min, (bot_max - panel_h).max(top_min));

    let panel_rect = RectF {
        x: pop_x,
        y: panel_y,
        w: POPOVER_WIDTH_DIP,
        h: panel_h,
    };

    let header_btn_rect = RectF {
        x: pop_x + POPOVER_WIDTH_DIP - 98.0,
        y: panel_y + 8.0,
        w: 88.0,
        h: 24.0,
    };
    let open_dir_btn = input.has_open_dir.then_some(header_btn_rect);
    let manage_group_btn = (!input.has_open_dir && input.has_manage_group).then_some(header_btn_rect);
    let title_w = if input.has_open_dir || input.has_manage_group {
        POPOVER_WIDTH_DIP - 122.0
    } else {
        POPOVER_WIDTH_DIP - 24.0
    };
    let title_rect = RectF {
        x: pop_x + 14.0,
        y: panel_y + 6.0,
        w: title_w.max(60.0),
        h: 28.0,
    };
    let divider_y = panel_y + POPOVER_HEADER_H_DIP;
    let list_top = divider_y + 6.0;
    let list_bottom = (panel_y + panel_h - 8.0).max(list_top + POPOVER_ROW_H_DIP);
    let viewport_h = (list_bottom - list_top).max(POPOVER_ROW_H_DIP);
    let content_h = input.item_count as f32 * POPOVER_ROW_H_DIP;
    let max_scroll = (content_h - viewport_h).max(0.0);
    let scroll_offset = input.scroll_offset.clamp(0.0, max_scroll);
    let list_clip_rect = RectF {
        x: pop_x + 4.0,
        y: divider_y + 4.0,
        w: POPOVER_WIDTH_DIP - 8.0,
        h: (panel_y + panel_h - 6.0 - (divider_y + 4.0)).max(POPOVER_ROW_H_DIP),
    };

    let mut rows = Vec::with_capacity(input.item_count);
    for i in 0..input.item_count {
        let ry = list_top + (i as f32) * POPOVER_ROW_H_DIP - scroll_offset;
        let rect = RectF {
            x: pop_x + 8.0,
            y: ry,
            w: POPOVER_WIDTH_DIP - 16.0,
            h: POPOVER_ROW_H_DIP,
        };
        let icon_y = ry + (POPOVER_ROW_H_DIP - POPOVER_ICON_SIZE_DIP) * 0.5;
        let icon_rect = RectF {
            x: rect.x + 8.0,
            y: icon_y,
            w: POPOVER_ICON_SIZE_DIP,
            h: POPOVER_ICON_SIZE_DIP,
        };
        let text_rect = RectF {
            x: icon_rect.x + icon_rect.w + 10.0,
            y: ry,
            w: rect.w - (8.0 + POPOVER_ICON_SIZE_DIP + 10.0 + 8.0),
            h: POPOVER_ROW_H_DIP,
        };
        rows.push(PopoverRowLayout {
            index: i,
            rect,
            icon_rect,
            text_rect,
        });
    }

    PopoverLayout {
        panel_rect,
        title_rect,
        open_dir_btn,
        manage_group_btn,
        divider_y,
        list_clip_rect,
        scroll_offset,
        max_scroll,
        rows,
    }
}

/// 按显示器上下工作区缩进夹紧弹出层位置与高度，并同步重算标题栏、裁剪区、行坐标与滚动范围。
pub(super) fn clamp_popover_vertical(
    pop: &mut PopoverLayout,
    height_dip: f32,
    top_inset_dip: f32,
    bottom_inset_dip: f32,
) {
    const SAFE_MARGIN_DIP: f32 = 8.0;
    let top_limit = if top_inset_dip > 0.0 {
        top_inset_dip + SAFE_MARGIN_DIP
    } else {
        0.0
    };
    let bot_limit = if bottom_inset_dip > 0.0 {
        (height_dip - bottom_inset_dip - SAFE_MARGIN_DIP).max(top_limit)
    } else {
        height_dip
    };
    if pop.panel_rect.y >= top_limit && pop.panel_rect.y + pop.panel_rect.h <= bot_limit {
        return;
    }

    let avail_h = (bot_limit - top_limit).max(0.0);
    let new_h = pop.panel_rect.h.min(avail_h);
    let new_y = pop
        .panel_rect
        .y
        .clamp(top_limit, (bot_limit - new_h).max(top_limit));
    pop.panel_rect.y = new_y;
    pop.panel_rect.h = new_h;
    pop.title_rect.y = new_y + 6.0;
    if let Some(ref mut btn) = pop.open_dir_btn {
        btn.y = new_y + 8.0;
    }
    if let Some(ref mut btn) = pop.manage_group_btn {
        btn.y = new_y + 8.0;
    }
    let divider_y = new_y + POPOVER_HEADER_H_DIP;
    pop.divider_y = divider_y;

    let was_at_bottom = pop.max_scroll > 0.0 && pop.scroll_offset >= pop.max_scroll - 0.5;
    let list_top = divider_y + 6.0;
    let list_bottom = (new_y + new_h - 8.0).max(list_top + POPOVER_ROW_H_DIP);
    let viewport_h = (list_bottom - list_top).max(POPOVER_ROW_H_DIP);
    let content_h = pop.rows.len() as f32 * POPOVER_ROW_H_DIP;
    pop.max_scroll = (content_h - viewport_h).max(0.0);
    // 若调整前已处于底部，视口收紧时同步跟随新的 max_scroll，避免末尾项被提前截停。
    pop.scroll_offset = if was_at_bottom {
        pop.max_scroll
    } else {
        pop.scroll_offset.clamp(0.0, pop.max_scroll)
    };
    pop.list_clip_rect.y = divider_y + 4.0;
    pop.list_clip_rect.h = (new_y + new_h - 6.0 - (divider_y + 4.0)).max(POPOVER_ROW_H_DIP);

    for row in &mut pop.rows {
        let ry = list_top + (row.index as f32) * POPOVER_ROW_H_DIP - pop.scroll_offset;
        row.rect.y = ry;
        row.icon_rect.y = ry + (POPOVER_ROW_H_DIP - POPOVER_ICON_SIZE_DIP) * 0.5;
        row.text_rect.y = ry;
    }
}
