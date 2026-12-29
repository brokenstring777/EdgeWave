use super::{
    PanelSide, RectF, LIST_WIDTH_DIP, POPOVER_GAP_DIP, POPOVER_HEADER_H_DIP, POPOVER_WIDTH_DIP,
};
use crate::core::config::ListDensity;

const POPOVER_FOOTER_RESERVE_DIP: f32 = 22.0;
const POPOVER_FILTER_BAR_H_DIP: f32 = 28.0;
const POPOVER_FILTER_RESERVE_DIP: f32 = 34.0;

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
    pub back_btn: Option<RectF>,
    pub title_rect: RectF,
    pub filter_btn: Option<RectF>,
    pub sort_toggle_btn: Option<RectF>,
    pub open_dir_btn: Option<RectF>,
    pub launch_group_btn: Option<RectF>,
    pub manage_group_btn: Option<RectF>,
    pub divider_y: f32,
    pub filter_bar_rect: Option<RectF>,
    pub filter_clear_rect: Option<RectF>,
    pub list_clip_rect: RectF,
    pub footer_rect: Option<RectF>,
    pub scroll_offset: f32,
    pub max_scroll: f32,
    pub row_height_dip: f32,
    pub icon_size_dip: f32,
    pub rows: Vec<PopoverRowLayout>,
}


#[derive(Debug, Clone, Copy)]
pub struct PopoverInput<'a> {
    pub folder_id: &'a str,
    pub item_count: usize,
    pub has_back_btn: bool,
    pub has_open_dir: bool,
    pub has_sort_toggle: bool,
    pub has_footer: bool,
    pub has_manage_group: bool,
    pub has_launch_group: bool,
    pub has_filter_btn: bool,
    pub has_filter_bar: bool,
    pub row_indices: Option<&'a [usize]>,
    pub scroll_offset: f32,
}

pub(super) fn build_popover(
    width_dip: f32,
    height_dip: f32,
    side: PanelSide,
    list_x: f32,
    anchor_y: f32,
    input: PopoverInput<'_>,
    density: ListDensity,
) -> PopoverLayout {
    let row_h = density.popover_row_height_dip();
    let icon_sz = density.popover_icon_size_dip();
    let pop_x = match side {
        PanelSide::Left => (list_x + LIST_WIDTH_DIP + POPOVER_GAP_DIP)
            .min((width_dip - POPOVER_WIDTH_DIP - 12.0).max(0.0)),
        PanelSide::Right => (list_x - POPOVER_GAP_DIP - POPOVER_WIDTH_DIP).max(12.0),
    };

    let top_min = height_dip * 0.10;
    let bot_max = height_dip * 0.90;
    let footer_extra = if input.has_footer {
        POPOVER_FOOTER_RESERVE_DIP
    } else {
        0.0
    };
    let filter_extra = if input.has_filter_bar {
        POPOVER_FILTER_RESERVE_DIP
    } else {
        0.0
    };
    let visual_count = input.row_indices.map_or(input.item_count, |ids| ids.len());
    let max_h = (bot_max - top_min)
        .max(POPOVER_HEADER_H_DIP + filter_extra + row_h * 2.0 + footer_extra);
    let max_visible_rows =
        (((max_h - POPOVER_HEADER_H_DIP - filter_extra - 18.0 - footer_extra) / row_h).floor()
            as usize)
            .max(1);
    let visible_rows = visual_count.min(max_visible_rows);
    let body_h = if visible_rows == 0 {
        48.0
    } else {
        visible_rows as f32 * row_h
    };
    let panel_h = (POPOVER_HEADER_H_DIP + filter_extra + body_h + 16.0 + footer_extra).min(max_h);
    let panel_y = (anchor_y - panel_h * 0.5).clamp(top_min, (bot_max - panel_h).max(top_min));

    let panel_rect = RectF {
        x: pop_x,
        y: panel_y,
        w: POPOVER_WIDTH_DIP,
        h: panel_h,
    };

    let back_btn = input.has_back_btn.then_some(RectF {
        x: pop_x + 10.0,
        y: panel_y + 8.0,
        w: 24.0,
        h: 24.0,
    });
    let header_btn_rect = RectF {
        x: pop_x + POPOVER_WIDTH_DIP - 98.0,
        y: panel_y + 8.0,
        w: 88.0,
        h: 24.0,
    };
    let has_dual_dir_btns = input.has_open_dir && input.has_sort_toggle;
    let has_dual_group_btns =
        !input.has_open_dir && input.has_manage_group && input.has_launch_group;
    let has_dual = has_dual_dir_btns || has_dual_group_btns;
    let (dual_left_rect, dual_right_rect) = if input.has_filter_btn {
        (
            RectF {
                x: pop_x + POPOVER_WIDTH_DIP - 110.0,
                y: panel_y + 8.0,
                w: 50.0,
                h: 24.0,
            },
            RectF {
                x: pop_x + POPOVER_WIDTH_DIP - 56.0,
                y: panel_y + 8.0,
                w: 48.0,
                h: 24.0,
            },
        )
    } else {
        (
            RectF {
                x: pop_x + POPOVER_WIDTH_DIP - 124.0,
                y: panel_y + 8.0,
                w: 56.0,
                h: 24.0,
            },
            RectF {
                x: pop_x + POPOVER_WIDTH_DIP - 62.0,
                y: panel_y + 8.0,
                w: 52.0,
                h: 24.0,
            },
        )
    };
    let (sort_toggle_btn, open_dir_btn) = if has_dual_dir_btns {
        (Some(dual_left_rect), Some(dual_right_rect))
    } else {
        (None, input.has_open_dir.then_some(header_btn_rect))
    };
    let (launch_group_btn, manage_group_btn) = if has_dual_group_btns {
        (Some(dual_left_rect), Some(dual_right_rect))
    } else {
        (
            None,
            (!input.has_open_dir && input.has_manage_group).then_some(header_btn_rect),
        )
    };
    let filter_btn = input.has_filter_btn.then_some(if has_dual {
        RectF {
            x: pop_x + POPOVER_WIDTH_DIP - 138.0,
            y: panel_y + 8.0,
            w: 24.0,
            h: 24.0,
        }
    } else if input.has_open_dir || input.has_manage_group {
        RectF {
            x: header_btn_rect.x - 28.0,
            y: panel_y + 8.0,
            w: 24.0,
            h: 24.0,
        }
    } else {
        RectF {
            x: pop_x + POPOVER_WIDTH_DIP - 34.0,
            y: panel_y + 8.0,
            w: 24.0,
            h: 24.0,
        }
    });
    let title_left_extra = if input.has_back_btn { 24.0 } else { 0.0 };
    let title_x = pop_x + 14.0 + title_left_extra;
    let title_w = if let Some(fb) = filter_btn {
        fb.x - 6.0 - title_x
    } else if has_dual {
        POPOVER_WIDTH_DIP - 148.0 - title_left_extra
    } else if input.has_open_dir || input.has_manage_group {
        POPOVER_WIDTH_DIP - 122.0 - title_left_extra
    } else {
        POPOVER_WIDTH_DIP - 24.0 - title_left_extra
    };
    let title_rect = RectF {
        x: title_x,
        y: panel_y + 6.0,
        w: title_w.max(44.0),
        h: 28.0,
    };
    let divider_y = panel_y + POPOVER_HEADER_H_DIP;
    let filter_bar_rect = input.has_filter_bar.then_some(RectF {
        x: pop_x + 8.0,
        y: divider_y + 5.0,
        w: POPOVER_WIDTH_DIP - 16.0,
        h: POPOVER_FILTER_BAR_H_DIP,
    });
    let filter_clear_rect = filter_bar_rect.map(|bar| RectF {
        x: bar.x + bar.w - 24.0,
        y: bar.y,
        w: 24.0,
        h: POPOVER_FILTER_BAR_H_DIP,
    });
    let list_top = divider_y + 6.0 + filter_extra;
    let list_bottom = (panel_y + panel_h - 8.0 - footer_extra).max(list_top + row_h);
    let viewport_h = (list_bottom - list_top).max(row_h);
    let content_h = visual_count as f32 * row_h;
    let max_scroll = (content_h - viewport_h).max(0.0);
    let scroll_offset = input.scroll_offset.clamp(0.0, max_scroll);
    let clip_top = divider_y + 4.0 + filter_extra;
    let list_clip_rect = RectF {
        x: pop_x + 4.0,
        y: clip_top,
        w: POPOVER_WIDTH_DIP - 8.0,
        h: (panel_y + panel_h - 6.0 - footer_extra - clip_top).max(row_h),
    };
    let footer_rect = input.has_footer.then_some(RectF {
        x: pop_x + 12.0,
        y: panel_y + panel_h - 24.0,
        w: POPOVER_WIDTH_DIP - 24.0,
        h: 18.0,
    });

    let mut rows = Vec::with_capacity(visual_count);
    for vis_i in 0..visual_count {
        let item_idx = input.row_indices.map_or(vis_i, |ids| ids[vis_i]);
        let ry = list_top + (vis_i as f32) * row_h - scroll_offset;
        let rect = RectF {
            x: pop_x + 8.0,
            y: ry,
            w: POPOVER_WIDTH_DIP - 16.0,
            h: row_h,
        };
        let icon_y = ry + (row_h - icon_sz) * 0.5;
        let icon_rect = RectF {
            x: rect.x + 8.0,
            y: icon_y,
            w: icon_sz,
            h: icon_sz,
        };
        let text_rect = RectF {
            x: icon_rect.x + icon_rect.w + 10.0,
            y: ry,
            w: rect.w - (8.0 + icon_sz + 10.0 + 8.0),
            h: row_h,
        };
        rows.push(PopoverRowLayout {
            index: item_idx,
            rect,
            icon_rect,
            text_rect,
        });
    }

    PopoverLayout {
        panel_rect,
        back_btn,
        title_rect,
        filter_btn,
        sort_toggle_btn,
        open_dir_btn,
        launch_group_btn,
        manage_group_btn,
        divider_y,
        filter_bar_rect,
        filter_clear_rect,
        list_clip_rect,
        footer_rect,
        scroll_offset,
        max_scroll,
        row_height_dip: row_h,
        icon_size_dip: icon_sz,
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
    if let Some(ref mut btn) = pop.back_btn {
        btn.y = new_y + 8.0;
    }
    if let Some(ref mut btn) = pop.filter_btn {
        btn.y = new_y + 8.0;
    }
    if let Some(ref mut btn) = pop.sort_toggle_btn {
        btn.y = new_y + 8.0;
    }
    if let Some(ref mut btn) = pop.open_dir_btn {
        btn.y = new_y + 8.0;
    }
    if let Some(ref mut btn) = pop.launch_group_btn {
        btn.y = new_y + 8.0;
    }
    if let Some(ref mut btn) = pop.manage_group_btn {
        btn.y = new_y + 8.0;
    }
    let divider_y = new_y + POPOVER_HEADER_H_DIP;
    pop.divider_y = divider_y;

    let filter_extra = if let Some(ref mut bar) = pop.filter_bar_rect {
        bar.y = divider_y + 5.0;
        if let Some(ref mut clear) = pop.filter_clear_rect {
            clear.y = bar.y;
        }
        POPOVER_FILTER_RESERVE_DIP
    } else {
        0.0
    };
    let row_h = pop.row_height_dip.max(1.0);
    let icon_sz = pop.icon_size_dip.max(1.0);
    let mut footer_extra = if pop.footer_rect.is_some() {
        POPOVER_FOOTER_RESERVE_DIP
    } else {
        0.0
    };
    if new_h < POPOVER_HEADER_H_DIP + filter_extra + row_h + 12.0 + footer_extra {
        pop.footer_rect = None;
        footer_extra = 0.0;
    }
    if let Some(ref mut footer) = pop.footer_rect {
        footer.y = new_y + new_h - 24.0;
    }
    let was_at_bottom = pop.max_scroll > 0.0 && pop.scroll_offset >= pop.max_scroll - 0.5;
    let list_top = divider_y + 6.0 + filter_extra;
    let list_bottom = (new_y + new_h - 8.0 - footer_extra).max(list_top);
    let viewport_h = (list_bottom - list_top).max(1.0);
    let content_h = pop.rows.len() as f32 * row_h;
    pop.max_scroll = (content_h - viewport_h).max(0.0);
    // 若调整前已处于底部，视口收紧时同步跟随新的 max_scroll，避免末尾项被提前截停。
    pop.scroll_offset = if was_at_bottom {
        pop.max_scroll
    } else {
        pop.scroll_offset.clamp(0.0, pop.max_scroll)
    };
    let clip_top = divider_y + 4.0 + filter_extra;
    pop.list_clip_rect.y = clip_top;
    pop.list_clip_rect.h = (new_y + new_h - 6.0 - footer_extra - clip_top).max(0.0);

    for (vis_i, row) in pop.rows.iter_mut().enumerate() {
        let ry = list_top + (vis_i as f32) * row_h - pop.scroll_offset;
        row.rect.y = ry;
        row.icon_rect.y = ry + (row_h - icon_sz) * 0.5;
        row.text_rect.y = ry;
    }
}
