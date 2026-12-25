//! 弹出层顶栏绘制（返回按钮 `‹`、当前目录标题、打开/管理按钮与顶栏分割线）。

use super::helpers::{
    draw_focus_ring, draw_pill, draw_text_with_shadow, shift_rect_xy, to_d2d_rect, SharedBrush,
};
use super::surfaces::draw_liquid_glass_pill;
use crate::app::AppState;
use crate::core::i18n;
use crate::core::layout::{HitTarget, PopoverLayout};
use crate::core::model::FolderSort;
use crate::core::qyin_glass::GlassDensity;
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_popover_header(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    pop: &PopoverLayout,
    card_rect: D2D_RECT_F,
    palette: Palette,
    text: &TextCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) {
    let t = i18n::texts(app.ui_lang);
    let reduced = app.glass_style.reduce_motion;

    if let Some(back_btn) = pop.back_btn {
        draw_back_button(ctx, sb, app, back_btn, palette, text, panel_alpha, use_d3d_glass);
    }

    let title = app
        .current_popover_title()
        .unwrap_or(t.popover_fallback_title);
    draw_text_with_shadow(
        ctx,
        sb,
        title,
        &text.group_header,
        to_d2d_rect(pop.title_rect),
        with_alpha(palette.text_primary, panel_alpha),
        with_alpha(palette.text_shadow, panel_alpha),
    );

    if let Some(filter_btn) = pop.filter_btn {
        super::popover_filter_painter::draw_popover_filter_button(ctx, sb, app, filter_btn, palette, panel_alpha, use_d3d_glass);
    }

    if let Some(sort_btn) = pop.sort_toggle_btn {
        draw_sort_toggle_button(
            ctx,
            sb,
            app,
            sort_btn,
            palette,
            text,
            panel_alpha,
            use_d3d_glass,
        );
    }

    if let Some(launch_btn) = pop.launch_group_btn {
        draw_launch_group_button(
            ctx,
            sb,
            app,
            launch_btn,
            palette,
            text,
            panel_alpha,
            use_d3d_glass,
        );
    }

    let open_dir_label = if pop.sort_toggle_btn.is_some() {
        t.popover_open_short
    } else {
        t.open_folder
    };
    let manage_label = if pop.launch_group_btn.is_some() {
        t.popover_manage_group_short
    } else {
        t.popover_manage_group
    };
    let header_btn = pop
        .open_dir_btn
        .map(|btn| (btn, HitTarget::PopoverOpenDirButton, open_dir_label))
        .or_else(|| {
            pop.manage_group_btn
                .map(|btn| (btn, HitTarget::PopoverManageGroupButton, manage_label))
        });
    if let Some((btn, target, label)) = header_btn {
        let m = &app.popover_btn_motion;
        let tx = if reduced { 0.0 } else { m.dx * 12.0 };
        let ty = if reduced { 0.0 } else { m.dy * 8.0 };
        let btn_rect = to_d2d_rect(shift_rect_xy(btn, tx, ty));
        let kb_focused = app.keyboard_focus == Some(target.clone());
        let hovered = kb_focused || app.hover == target;
        let show_full = hovered || m.pressure > 0.02;
        match app.glass_style.density {
            GlassDensity::Minimal => {
                let fill = if hovered {
                    palette.pill_fill_hover
                } else {
                    palette.pill_fill
                };
                draw_pill(
                    ctx,
                    sb,
                    btn_rect,
                    10.0,
                    with_alpha(fill, panel_alpha * if hovered { 0.90 } else { 0.55 }),
                    Some(with_alpha(
                        palette.pill_border,
                        panel_alpha * if hovered { 0.55 } else { 0.35 },
                    )),
                );
            }
            GlassDensity::Balanced => {
                if !show_full {
                    draw_pill(
                        ctx,
                        sb,
                        btn_rect,
                        10.0,
                        with_alpha(palette.pill_fill, panel_alpha * 0.55),
                        Some(with_alpha(palette.pill_border, panel_alpha * 0.35)),
                    );
                } else if !use_d3d_glass {
                    draw_liquid_glass_pill(ctx, sb, btn_rect, 10.0, palette, panel_alpha, app.cursor_dip);
                }
            }
            GlassDensity::Crystal => {
                if !use_d3d_glass {
                    if hovered {
                        draw_liquid_glass_pill(ctx, sb, btn_rect, 10.0, palette, panel_alpha, app.cursor_dip);
                    } else {
                        draw_pill(
                            ctx,
                            sb,
                            btn_rect,
                            10.0,
                            with_alpha(palette.pill_fill, panel_alpha),
                            Some(with_alpha(palette.pill_border, panel_alpha)),
                        );
                    }
                }
            }
        }
        if kb_focused {
            draw_focus_ring(ctx, sb, btn_rect, 10.0, palette, panel_alpha);
        }
        draw_text_with_shadow(
            ctx,
            sb,
            label,
            &text.badge,
            btn_rect,
            with_alpha(palette.text_primary, panel_alpha),
            with_alpha(palette.text_shadow, panel_alpha),
        );
    }

    sb.set(with_alpha(palette.divider, panel_alpha));
    ctx.FillRectangle(
        &D2D_RECT_F {
            left: card_rect.left + 12.0,
            top: pop.divider_y,
            right: card_rect.right - 12.0,
            bottom: pop.divider_y + 1.0,
        },
        &sb.as_brush,
    );
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_back_button(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    back_btn: crate::core::model::RectF,
    palette: Palette,
    text: &TextCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) {
    let back_rect = to_d2d_rect(back_btn);
    let kb_focused = app.keyboard_focus == Some(HitTarget::PopoverBackButton);
    let hovered = kb_focused || app.hover == HitTarget::PopoverBackButton;
    match app.glass_style.density {
        GlassDensity::Minimal => {
            let fill = if hovered {
                palette.pill_fill_hover
            } else {
                palette.pill_fill
            };
            draw_pill(
                ctx,
                sb,
                back_rect,
                8.0,
                with_alpha(fill, panel_alpha * if hovered { 0.88 } else { 0.30 }),
                Some(with_alpha(
                    palette.pill_border,
                    panel_alpha * if hovered { 0.55 } else { 0.22 },
                )),
            );
        }
        GlassDensity::Balanced => {
            if !hovered {
                draw_pill(
                    ctx,
                    sb,
                    back_rect,
                    8.0,
                    with_alpha(palette.pill_fill, panel_alpha * 0.26),
                    Some(with_alpha(palette.pill_border, panel_alpha * 0.20)),
                );
            } else if !use_d3d_glass {
                draw_liquid_glass_pill(ctx, sb, back_rect, 8.0, palette, panel_alpha, app.cursor_dip);
            } else {
                draw_pill(
                    ctx,
                    sb,
                    back_rect,
                    8.0,
                    with_alpha(palette.pill_fill_hover, panel_alpha * 0.14),
                    Some(with_alpha(palette.pill_border, panel_alpha * 0.48)),
                );
            }
        }
        GlassDensity::Crystal => {
            if !use_d3d_glass {
                if hovered {
                    draw_liquid_glass_pill(ctx, sb, back_rect, 8.0, palette, panel_alpha, app.cursor_dip);
                } else {
                    draw_pill(
                        ctx,
                        sb,
                        back_rect,
                        8.0,
                        with_alpha(palette.pill_fill, panel_alpha * 0.42),
                        Some(with_alpha(palette.pill_border, panel_alpha * 0.28)),
                    );
                }
            } else if hovered {
                draw_pill(
                    ctx,
                    sb,
                    back_rect,
                    8.0,
                    with_alpha(palette.pill_fill_hover, panel_alpha * 0.14),
                    Some(with_alpha(palette.pill_border, panel_alpha * 0.48)),
                );
            }
        }
    }
    if kb_focused {
        draw_focus_ring(ctx, sb, back_rect, 8.0, palette, panel_alpha);
    }
    let glyph_rect = D2D_RECT_F {
        top: back_rect.top - 0.5,
        bottom: back_rect.bottom - 0.5,
        ..back_rect
    };
    draw_text_with_shadow(
        ctx,
        sb,
        "\u{2039}",
        &text.badge,
        glyph_rect,
        with_alpha(palette.text_primary, panel_alpha),
        with_alpha(palette.text_shadow, panel_alpha),
    );
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_launch_group_button(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    btn: crate::core::model::RectF,
    palette: Palette,
    text: &TextCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) {
    let t = i18n::texts(app.ui_lang);
    let reduced = app.glass_style.reduce_motion;
    let m = &app.popover_launch_btn_motion;
    let tx = if reduced { 0.0 } else { m.dx * 12.0 };
    let ty = if reduced { 0.0 } else { m.dy * 8.0 };
    let btn_rect = to_d2d_rect(shift_rect_xy(btn, tx, ty));
    let kb_focused = app.keyboard_focus == Some(HitTarget::PopoverLaunchGroupButton);
    let hovered = kb_focused || app.hover == HitTarget::PopoverLaunchGroupButton;
    let show_full = hovered || m.pressure > 0.02;

    match app.glass_style.density {
        GlassDensity::Minimal => {
            draw_pill(
                ctx,
                sb,
                btn_rect,
                10.0,
                with_alpha(palette.accent, panel_alpha * if hovered { 0.34 } else { 0.18 }),
                Some(with_alpha(
                    palette.accent,
                    panel_alpha * if hovered { 0.78 } else { 0.45 },
                )),
            );
        }
        GlassDensity::Balanced => {
            if !show_full {
                draw_pill(
                    ctx,
                    sb,
                    btn_rect,
                    10.0,
                    with_alpha(palette.accent, panel_alpha * 0.16),
                    Some(with_alpha(palette.accent, panel_alpha * 0.42)),
                );
            } else {
                if !use_d3d_glass {
                    draw_liquid_glass_pill(ctx, sb, btn_rect, 10.0, palette, panel_alpha, app.cursor_dip);
                }
                draw_pill(
                    ctx,
                    sb,
                    btn_rect,
                    10.0,
                    with_alpha(palette.accent, panel_alpha * 0.28),
                    Some(with_alpha(palette.accent, panel_alpha * 0.75)),
                );
            }
        }
        GlassDensity::Crystal => {
            if !use_d3d_glass {
                if hovered {
                    draw_liquid_glass_pill(ctx, sb, btn_rect, 10.0, palette, panel_alpha, app.cursor_dip);
                } else {
                    draw_pill(
                        ctx,
                        sb,
                        btn_rect,
                        10.0,
                        with_alpha(palette.pill_fill, panel_alpha * 0.72),
                        Some(with_alpha(palette.pill_border, panel_alpha * 0.55)),
                    );
                }
            }
            draw_pill(
                ctx,
                sb,
                btn_rect,
                10.0,
                with_alpha(palette.accent, panel_alpha * if hovered { 0.28 } else { 0.14 }),
                Some(with_alpha(
                    palette.accent,
                    panel_alpha * if hovered { 0.76 } else { 0.40 },
                )),
            );
        }
    }
    if kb_focused {
        draw_focus_ring(ctx, sb, btn_rect, 10.0, palette, panel_alpha);
    }
    draw_text_with_shadow(
        ctx,
        sb,
        t.popover_launch_group,
        &text.badge,
        btn_rect,
        with_alpha(palette.text_primary, panel_alpha),
        with_alpha(palette.text_shadow, panel_alpha),
    );
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_sort_toggle_button(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    btn: crate::core::model::RectF,
    palette: Palette,
    text: &TextCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) {
    let t = i18n::texts(app.ui_lang);
    let sort_label = match app
        .open_folder_spec()
        .map(|f| f.sort_by)
        .unwrap_or_default()
    {
        FolderSort::Modified => t.popover_sort_modified_short,
        FolderSort::Name => t.popover_sort_name_short,
    };
    let reduced = app.glass_style.reduce_motion;
    let m = &app.popover_launch_btn_motion;
    let tx = if reduced { 0.0 } else { m.dx * 12.0 };
    let ty = if reduced { 0.0 } else { m.dy * 8.0 };
    let btn_rect = to_d2d_rect(shift_rect_xy(btn, tx, ty));
    let kb_focused = app.keyboard_focus == Some(HitTarget::PopoverSortToggleButton);
    let hovered = kb_focused || app.hover == HitTarget::PopoverSortToggleButton;
    let show_full = hovered || m.pressure > 0.02;

    match app.glass_style.density {
        GlassDensity::Minimal => {
            let fill = if hovered {
                palette.pill_fill_hover
            } else {
                palette.pill_fill
            };
            draw_pill(
                ctx,
                sb,
                btn_rect,
                10.0,
                with_alpha(fill, panel_alpha * if hovered { 0.88 } else { 0.42 }),
                Some(with_alpha(
                    palette.pill_border,
                    panel_alpha * if hovered { 0.58 } else { 0.30 },
                )),
            );
        }
        GlassDensity::Balanced => {
            if !show_full {
                draw_pill(
                    ctx,
                    sb,
                    btn_rect,
                    10.0,
                    with_alpha(palette.pill_fill, panel_alpha * 0.42),
                    Some(with_alpha(palette.pill_border, panel_alpha * 0.30)),
                );
            } else if !use_d3d_glass {
                draw_liquid_glass_pill(ctx, sb, btn_rect, 10.0, palette, panel_alpha, app.cursor_dip);
            } else {
                draw_pill(
                    ctx,
                    sb,
                    btn_rect,
                    10.0,
                    with_alpha(palette.pill_fill_hover, panel_alpha * 0.14),
                    Some(with_alpha(palette.pill_border, panel_alpha * 0.52)),
                );
            }
        }
        GlassDensity::Crystal => {
            if !use_d3d_glass {
                if hovered {
                    draw_liquid_glass_pill(ctx, sb, btn_rect, 10.0, palette, panel_alpha, app.cursor_dip);
                } else {
                    draw_pill(
                        ctx,
                        sb,
                        btn_rect,
                        10.0,
                        with_alpha(palette.pill_fill, panel_alpha * 0.72),
                        Some(with_alpha(palette.pill_border, panel_alpha * 0.55)),
                    );
                }
            } else if hovered {
                draw_pill(
                    ctx,
                    sb,
                    btn_rect,
                    10.0,
                    with_alpha(palette.pill_fill_hover, panel_alpha * 0.14),
                    Some(with_alpha(palette.pill_border, panel_alpha * 0.52)),
                );
            }
        }
    }
    if kb_focused {
        draw_focus_ring(ctx, sb, btn_rect, 10.0, palette, panel_alpha);
    }
    draw_text_with_shadow(
        ctx,
        sb,
        sort_label,
        &text.badge,
        btn_rect,
        with_alpha(palette.text_primary, panel_alpha),
        with_alpha(palette.text_shadow, panel_alpha),
    );
}
