use super::helpers::{
    inset_rect_f, list_row_pill_metrics, popover_row_kinematics, popover_row_pill_metrics,
    row_spring_kinematics, shift_rect_xy, to_d2d_rect, SharedBrush,
};
use crate::app::AppState;
use crate::core::context_menu::ContextMenuState;
use crate::core::layout::HitTarget;
use crate::core::micro_ui::RAIL_BUBBLE_MIN_ALPHA;
use crate::core::qyin_glass::GlassDensity;
use crate::core::smooth_motion::transform_rect_around;
use crate::render::glass_renderer::GlassLensDraw;
use crate::render::palette::{with_alpha, Palette};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ROUNDED_RECT,
};

pub(super) fn collect_base_glass_lenses(app: &AppState) -> Vec<GlassLensDraw> {
    let density = app.glass_style.density;
    if density == GlassDensity::Minimal {
        return Vec::new();
    }
    let only_active_rows = density == GlassDensity::Balanced;
    let mut lenses = Vec::with_capacity(28);
    let dir = app.side.dir();
    let reduced = app.glass_style.reduce_motion;

    // 壁纸欣赏模式：晶莹模式常驻置顶行玻璃胶囊；轻盈模式仅悬停/焦点或按压回弹期间显完整胶囊
    if let Some(amb) = &app.layout.ambient {
        for (idx, row) in amb.rows.iter().enumerate() {
            let (row_a, slide) = app.entrance.row_motion(idx, dir);
            if row_a <= 0.01 {
                continue;
            }
            let hovered = matches!(&app.hover, HitTarget::AppRow(id) if id == &row.id)
                || matches!(&app.keyboard_focus, Some(HitTarget::AppRow(id)) if id == &row.id);
            let k = row_spring_kinematics(app, &row.id, hovered);
            if only_active_rows && !(hovered || k.power > 0.02) {
                continue;
            }
            let (pill_inset_y, pill_radius, _) = list_row_pill_metrics(row.rect.h);
            let pill_rect =
                shift_rect_xy(inset_rect_f(row.rect, 0.0, pill_inset_y), slide + k.tx, k.ty);
            let mut lens = GlassLensDraw::button(pill_rect, pill_radius);
            lens.stretch = k.stretch;
            lens.power = k.power;
            lens.pulse = k.pulse;
            lens.light = k.light;
            lens.opacity = row_a;
            lenses.push(lens);
        }
        return lenses;
    }

    // 1. 连续字母切换轨底座（常驻晶莹玻璃）
    let rail_base_rect = inset_rect_f(app.layout.rail_rect, 4.0, 2.0);
    let tab_cy = app.rail_tab_center_y();
    let mut rail_base = GlassLensDraw::base(rail_base_rect, 18.0);
    rail_base.focus_y = tab_cy;
    rail_base.power = app.rail_tab_motion.pressure;
    lenses.push(rail_base);

    // 2. 连续字母切换轨选中指示滑块（青音 Tabs 弹簧物理 + 常驻晶莹玻璃，水平中心与激活字母严格同步）
    let tab_cy = app.rail_tab_center_y();
    let tab_rect = app.rail_tab_rect();
    let mut rail_tab = GlassLensDraw::tab(tab_rect, 0.0);
    rail_tab.stretch = (app.rail_tab_motion.sx, app.rail_tab_motion.sy);
    rail_tab.power = app.rail_tab_motion.pressure.max(if app.wave.is_scrubbing { 0.35 } else { 0.08 });
    rail_tab.pulse = app.rail_tab_motion.pulse;
    rail_tab.focus_y = tab_cy;
    lenses.push(rail_tab);

    // 3. 顶部搜索 / 热键录制胶囊，或常规展开态极简放大镜图标按钮
    if let Some(bar_rect) = app.layout.top_bar_rect {
        let mut bar_lens = GlassLensDraw::base(bar_rect, 13.0);
        bar_lens.power = 0.14;
        if let Some((cx, cy)) = app.cursor_dip.filter(|_| !reduced) {
            bar_lens.light = (
                ((cx - (bar_rect.x + bar_rect.w * 0.5)) / (bar_rect.w * 0.5).max(1.0)).clamp(-1.0, 1.0),
                ((cy - (bar_rect.y + bar_rect.h * 0.5)) / (bar_rect.h * 0.5).max(1.0)).clamp(-1.0, 1.0),
            );
        }
        lenses.push(bar_lens);
    } else {
        if let Some(btn_rect) = app.layout.search_icon_rect {
            let hovered = app.hover == HitTarget::SearchButton;
            if !only_active_rows || hovered {
                let mut icon_lens = GlassLensDraw::button(btn_rect, 0.0);
                icon_lens.power = if hovered { 0.28 } else { 0.06 };
                icon_lens.opacity = if hovered { 0.96 } else { 0.68 };
                lenses.push(icon_lens);
            }
        }
        if let Some(pin_rect) = app.layout.pin_icon_rect {
            let hovered = app.hover == HitTarget::PinButton;
            let pinned = app.panel_pinned;
            if !only_active_rows || hovered || pinned {
                let mut pin_lens = GlassLensDraw::button(pin_rect, 0.0);
                pin_lens.power = if hovered {
                    0.30
                } else if pinned {
                    0.22
                } else {
                    0.06
                };
                pin_lens.opacity = if hovered || pinned { 0.96 } else { 0.68 };
                lenses.push(pin_lens);
            }
        }
    }

    // 顶部音乐脉动带：crystal 常驻单枚玻璃底座；balanced 随弹簧展开度淡入淡出折射透镜；minimal 已提前返回。
    if let Some(strip) = app.layout.music_strip.as_ref() {
        let expand_t = app.music.expand_clamped();
        if density == GlassDensity::Crystal
            || (density == GlassDensity::Balanced && expand_t > 0.02)
        {
            let music_rect = strip.animated_rect(app.music.expand_progress());
            let mut lens = GlassLensDraw::base(music_rect, 12.0);
            lens.power = 0.06 + 0.12 * expand_t;
            if density == GlassDensity::Balanced {
                lens.opacity = expand_t;
            }
            if let Some((cx, cy)) = app.cursor_dip.filter(|_| !reduced) {
                lens.light = (
                    ((cx - (music_rect.x + music_rect.w * 0.5)) / (music_rect.w * 0.5).max(1.0))
                        .clamp(-1.0, 1.0),
                    ((cy - (music_rect.y + music_rect.h * 0.5)) / (music_rect.h * 0.5).max(1.0))
                        .clamp(-1.0, 1.0),
                );
            }
            lenses.push(lens);
        }
    }

    // 4. 主列表应用与文件夹行（常驻晶莹液态玻璃胶囊，裁剪在安全视口内）
    let clip = app.layout.list_clip_rect;
    for (idx, row) in app.layout.rows.iter().enumerate() {
        let (row_a, slide) = app.entrance.row_motion(idx, dir);
        if row_a <= 0.01 {
            continue;
        }
        if row.rect.y + row.rect.h < clip.y || row.rect.y > clip.y + clip.h {
            continue;
        }
        let is_active_folder =
            row.is_folder && app.open_folder_id.as_deref() == Some(row.id.as_str());
        let is_kb_selected = ((app.is_search_active() || app.is_editing_app_group())
            && idx == app.search_selected)
            || match &app.keyboard_focus {
                Some(HitTarget::AppRow(id)) => !row.is_folder && id == &row.id,
                Some(HitTarget::FolderRow(id)) => row.is_folder && id == &row.id,
                _ => false,
            };
        let is_hovered = is_active_folder
            || is_kb_selected
            || match &app.hover {
                HitTarget::AppRow(id) => !row.is_folder && id == &row.id,
                HitTarget::FolderRow(id) => row.is_folder && id == &row.id,
                _ => false,
            };
        let k = row_spring_kinematics(app, &row.id, is_hovered);
        if only_active_rows && !(is_hovered || k.power > 0.02) {
            continue;
        }
        let (pill_inset_y, pill_radius, _) = list_row_pill_metrics(row.rect.h);
        let pill_rect =
            shift_rect_xy(inset_rect_f(row.rect, 0.0, pill_inset_y), slide + k.tx, k.ty);
        let mut lens = GlassLensDraw::button(pill_rect, pill_radius);
        lens.stretch = k.stretch;
        lens.power = k.power;
        lens.pulse = k.pulse;
        lens.light = k.light;
        lens.opacity = row_a;
        lens.clip_rect = Some(clip);
        lenses.push(lens);
    }

    // 5. 弹出文件夹浮层卡片 + “打开文件夹”主操作按钮 + 文件夹内文件行
    if let Some(pop) = &app.layout.popover {
        let pop_alpha = app.popover_anim.alpha();
        if app.popover_anim.is_visible() && pop_alpha > 0.01 {
            let pop_scale = app.popover_anim.scale();
            let pop_slide_x = app.popover_anim.slide_x_dip(app.side);
            let pcx = pop.panel_rect.x + pop.panel_rect.w * 0.5;
            let pcy = pop.panel_rect.y + pop.panel_rect.h * 0.5;
            let card_rect =
                transform_rect_around(pop.panel_rect, pcx, pcy, pop_scale, pop_slide_x);
            let mut card = GlassLensDraw::base(card_rect, 14.0 * pop_scale);
            card.opacity = pop_alpha;
            if let Some((cx, cy)) = app.cursor_dip.filter(|_| !reduced) {
                card.light = (
                    ((cx - (card_rect.x + card_rect.w * 0.5)) / (card_rect.w * 0.5).max(1.0))
                        .clamp(-1.0, 1.0),
                    ((cy - (card_rect.y + card_rect.h * 0.5)) / (card_rect.h * 0.5).max(1.0))
                        .clamp(-1.0, 1.0),
                );
            }
            lenses.push(card);

            if let Some(back_btn) = pop.back_btn {
                let hovered = app.hover == HitTarget::PopoverBackButton
                    || app.keyboard_focus == Some(HitTarget::PopoverBackButton);
                if !only_active_rows || hovered {
                    let btn_rect = transform_rect_around(
                        back_btn,
                        pcx,
                        pcy,
                        pop_scale,
                        pop_slide_x,
                    );
                    let mut btn_lens = GlassLensDraw::button(btn_rect, 8.0 * pop_scale);
                    btn_lens.power = if hovered { 0.22 } else { 0.04 };
                    btn_lens.opacity = pop_alpha * if hovered { 1.0 } else { 0.78 };
                    lenses.push(btn_lens);
                }
            }

            if let Some(filter_btn) = pop.filter_btn {
                let active = app.is_popover_filter_active();
                let hovered = app.hover == HitTarget::PopoverFilterButton
                    || app.keyboard_focus == Some(HitTarget::PopoverFilterButton);
                if !only_active_rows || hovered || active {
                    let btn_rect = transform_rect_around(
                        filter_btn,
                        pcx,
                        pcy,
                        pop_scale,
                        pop_slide_x,
                    );
                    let mut btn_lens = GlassLensDraw::button(btn_rect, 8.0 * pop_scale);
                    btn_lens.power = if hovered {
                        0.24
                    } else if active {
                        0.16
                    } else {
                        0.04
                    };
                    btn_lens.opacity = pop_alpha * if hovered || active { 1.0 } else { 0.76 };
                    lenses.push(btn_lens);
                }
            }

            let left_header_btn = pop
                .sort_toggle_btn
                .map(|b| (b, HitTarget::PopoverSortToggleButton, false))
                .or_else(|| {
                    pop.launch_group_btn
                        .map(|b| (b, HitTarget::PopoverLaunchGroupButton, true))
                });
            if let Some((btn, target, is_accent)) = left_header_btn {
                let hovered = app.hover == target || app.keyboard_focus == Some(target);
                let m = &app.popover_launch_btn_motion;
                if !only_active_rows || hovered || m.pressure > 0.02 {
                    let tx = if reduced { 0.0 } else { m.dx * 12.0 };
                    let ty = if reduced { 0.0 } else { m.dy * 8.0 };
                    let btn_rect = transform_rect_around(
                        shift_rect_xy(btn, tx, ty),
                        pcx,
                        pcy,
                        pop_scale,
                        pop_slide_x,
                    );
                    let mut btn_lens = GlassLensDraw::button(btn_rect, 10.0 * pop_scale);
                    btn_lens.stretch = (m.sx, m.sy);
                    btn_lens.power = m.pressure.max(if hovered {
                        if is_accent { 0.26 } else { 0.22 }
                    } else if is_accent {
                        0.08
                    } else {
                        0.04
                    });
                    btn_lens.pulse = m.pulse;
                    btn_lens.light = if reduced { (0.0, 0.0) } else { m.light };
                    btn_lens.opacity = pop_alpha;
                    lenses.push(btn_lens);
                }
            }

            let header_btn = pop
                .open_dir_btn
                .map(|b| (b, HitTarget::PopoverOpenDirButton))
                .or_else(|| {
                    pop.manage_group_btn
                        .map(|b| (b, HitTarget::PopoverManageGroupButton))
                });
            if let Some((btn, target)) = header_btn {
                let hovered = app.hover == target || app.keyboard_focus == Some(target);
                let m = &app.popover_btn_motion;
                if !only_active_rows || hovered || m.pressure > 0.02 {
                    let tx = if reduced { 0.0 } else { m.dx * 12.0 };
                    let ty = if reduced { 0.0 } else { m.dy * 8.0 };
                    let btn_rect = transform_rect_around(
                        shift_rect_xy(btn, tx, ty),
                        pcx,
                        pcy,
                        pop_scale,
                        pop_slide_x,
                    );
                    let mut btn_lens = GlassLensDraw::button(btn_rect, 10.0 * pop_scale);
                    btn_lens.stretch = (m.sx, m.sy);
                    btn_lens.power = m.pressure.max(if hovered { 0.22 } else { 0.04 });
                    btn_lens.pulse = m.pulse;
                    btn_lens.light = if reduced { (0.0, 0.0) } else { m.light };
                    btn_lens.opacity = pop_alpha;
                    lenses.push(btn_lens);
                }
            }

            if let Some(filter_bar) = pop.filter_bar_rect {
                let bar_rect =
                    transform_rect_around(filter_bar, pcx, pcy, pop_scale, pop_slide_x);
                let mut bar_lens = GlassLensDraw::base(bar_rect, 8.0 * pop_scale);
                bar_lens.power = 0.14;
                bar_lens.opacity = pop_alpha;
                lenses.push(bar_lens);
            }

            let pop_clip = pop.list_clip_rect;
            let pop_clip_xform =
                transform_rect_around(pop_clip, pcx, pcy, pop_scale, pop_slide_x);
            for row in &pop.rows {
                if row.rect.y + row.rect.h < pop_clip.y || row.rect.y > pop_clip.y + pop_clip.h {
                    continue;
                }
                let hovered = app.hover == HitTarget::PopoverFileRow(row.index)
                    || app.keyboard_focus == Some(HitTarget::PopoverFileRow(row.index));
                let k = popover_row_kinematics(app, row.index, hovered);
                if only_active_rows && !(hovered || k.power > 0.02) {
                    continue;
                }
                let (pill_inset_y, pill_radius) = popover_row_pill_metrics(row.rect.h);
                let row_rect = transform_rect_around(
                    shift_rect_xy(inset_rect_f(row.rect, 0.0, pill_inset_y), k.tx, k.ty),
                    pcx,
                    pcy,
                    pop_scale,
                    pop_slide_x,
                );
                let mut rl = GlassLensDraw::button(row_rect, pill_radius * pop_scale);
                rl.stretch = k.stretch;
                rl.power = k.power;
                rl.pulse = k.pulse;
                rl.light = k.light;
                rl.opacity = pop_alpha;
                rl.clip_rect = Some(pop_clip_xform);
                lenses.push(rl);
            }
        }
    }

    // 6. 轻量操作 Toast 玻璃胶囊（淡入/保持/淡出期间复用真实折射管线）
    if let (Some(toast), Some(rect)) = (&app.toast, app.toast_rect()) {
        let ta = toast.alpha(reduced);
        if ta > 0.01 {
            let mut tl = GlassLensDraw::button(rect, rect.h * 0.5);
            tl.power = 0.14;
            tl.opacity = ta;
            lenses.push(tl);
        }
    }

    // 7. 字母轨滑选悬浮气泡：同源液态玻璃水珠（缩放矩形与 D2D 文字 scale_around 锁步）
    let bubble_alpha = app.rail_bubble_alpha();
    if bubble_alpha > RAIL_BUBBLE_MIN_ALPHA {
        if let Some(rect) = app.rail_bubble_rect() {
            let bubble_scale = app.rail_bubble.scale(reduced);
            let cx = rect.x + rect.w * 0.5;
            let cy = rect.y + rect.h * 0.5;
            let scaled_rect = transform_rect_around(rect, cx, cy, bubble_scale, 0.0);
            let mut bl = GlassLensDraw::button(scaled_rect, scaled_rect.h * 0.5);
            bl.power = 0.22;
            bl.opacity = bubble_alpha;
            if let Some((mx, my)) = app.cursor_dip.filter(|_| !reduced) {
                bl.light = (
                    ((mx - (scaled_rect.x + scaled_rect.w * 0.5)) / (scaled_rect.w * 0.5).max(1.0))
                        .clamp(-1.0, 1.0),
                    ((my - (scaled_rect.y + scaled_rect.h * 0.5)) / (scaled_rect.h * 0.5).max(1.0))
                        .clamp(-1.0, 1.0),
                );
            }
            lenses.push(bl);
        }
    }

    lenses
}

pub(super) fn collect_context_menu_lenses(app: &AppState, menu: &ContextMenuState) -> Vec<GlassLensDraw> {
    let mut lenses = Vec::with_capacity(2);
    let reduced = app.glass_style.reduce_motion;
    let mut card = GlassLensDraw::base(menu.panel_rect, 13.0);
    if let Some((cx, cy)) = app.cursor_dip.filter(|_| !reduced) {
        card.light = (
            ((cx - (menu.panel_rect.x + menu.panel_rect.w * 0.5)) / (menu.panel_rect.w * 0.5).max(1.0)).clamp(-1.0, 1.0),
            ((cy - (menu.panel_rect.y + menu.panel_rect.h * 0.5)) / (menu.panel_rect.h * 0.5).max(1.0)).clamp(-1.0, 1.0),
        );
    }
    lenses.push(card);

    if let Some(idx) = menu.hovered_index {
        if let Some(r) = menu.item_visual_rect(idx) {
            let vp = menu.viewport_rect;
            let overlaps = r.x < vp.x + vp.w
                && r.x + r.w > vp.x
                && r.y < vp.y + vp.h
                && r.y + r.h > vp.y;
            if overlaps {
                let mut item_lens = GlassLensDraw::tab(r, 8.0);
                item_lens.power = 0.28;
                item_lens.clip_rect = Some(vp);
                lenses.push(item_lens);
            }
        }
    }
    lenses
}

pub(super) unsafe fn draw_glass_shadow(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    lens: &GlassLensDraw,
    palette: Palette,
    panel_alpha: f32,
) {
    let a = (panel_alpha * lens.opacity).clamp(0.0, 1.0);
    if a <= 0.01 {
        return;
    }
    if let Some(clip) = lens.clip_rect {
        ctx.PushAxisAlignedClip(&to_d2d_rect(clip), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    }
    let radius = if lens.corner_override > 0.5 {
        lens.corner_override.min(lens.rect.w.min(lens.rect.h) * 0.5)
    } else {
        lens.rect.w.min(lens.rect.h) * 0.5
    };
    let r = to_d2d_rect(lens.rect);
    let soft_shadow = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: r.left - 1.5,
            top: r.top + 2.5,
            right: r.right + 1.5,
            bottom: r.bottom + 5.5,
        },
        radiusX: radius + 1.5,
        radiusY: radius + 1.5,
    };
    sb.set(with_alpha(palette.menu_shadow, 0.30 * a));
    ctx.FillRoundedRectangle(&soft_shadow, &sb.as_brush);

    let tight_shadow = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: r.left,
            top: r.top + 1.0,
            right: r.right,
            bottom: r.bottom + 2.0,
        },
        radiusX: radius,
        radiusY: radius,
    };
    sb.set(with_alpha(palette.menu_shadow, 0.36 * a));
    ctx.FillRoundedRectangle(&tight_shadow, &sb.as_brush);

    if lens.clip_rect.is_some() {
        ctx.PopAxisAlignedClip();
    }
}

#[cfg(test)]
#[path = "glass_lenses_tests.rs"]
mod tests;
