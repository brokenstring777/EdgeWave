use super::editor_field_painter::{draw_editor_field, top_bar_input_bounds};
use super::helpers::{
    draw_pill, draw_text_plain, draw_text_with_shadow, SharedBrush,
};
use super::surfaces::{draw_liquid_glass_surface, draw_minimal_surface};
use crate::app::{AppState, TopBarMode};
use crate::core::i18n;
use crate::core::layout::HitTarget;
use crate::core::model::FolderKind;
use crate::core::qyin_glass::GlassDensity;
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::Win32::Graphics::Direct2D::Common::{D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, D2D1_ELLIPSE, D2D1_ROUNDED_RECT,
};

/// 绘制与整体液态玻璃风格高度统一的顶部胶囊（支持拼音实时搜索态与快捷键录制态）。
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_top_bar(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    rect: D2D_RECT_F,
    palette: Palette,
    text: &TextCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) {
    let t = i18n::texts(app.ui_lang);
    if !use_d3d_glass {
        if app.glass_style.density == GlassDensity::Minimal {
            draw_minimal_surface(ctx, sb, rect, 13.0, palette.menu_top, palette, panel_alpha);
        } else {
            draw_liquid_glass_surface(
                ctx,
                sb,
                rect,
                13.0,
                palette.glass_top,
                palette.glass_bottom,
                palette,
                panel_alpha,
                true,
                app.cursor_dip,
            );
        }
    }

    let cy = (rect.top + rect.bottom) * 0.5;
    let icon_cx = rect.left + 19.0;
    let action_hovered = app.hover == HitTarget::TopBarAction;
    let action_pill = D2D_RECT_F {
        left: rect.right - 42.0,
        top: rect.top + 6.0,
        right: rect.right - 6.0,
        bottom: rect.bottom - 6.0,
    };

    match &app.top_bar {
        TopBarMode::Search | TopBarMode::EditAppGroup { .. } => {
            let group_info = app.active_group_picker_info();
            sb.set(with_alpha(palette.accent, panel_alpha));
            if group_info.is_some() {
                // 左侧极简矢量对勾图标（快速勾选模式）
                ctx.DrawLine(
                    D2D_POINT_2F { x: icon_cx - 4.8, y: cy + 0.2 },
                    D2D_POINT_2F { x: icon_cx - 1.2, y: cy + 3.8 },
                    &sb.as_brush,
                    1.7,
                    None,
                );
                ctx.DrawLine(
                    D2D_POINT_2F { x: icon_cx - 1.2, y: cy + 3.8 },
                    D2D_POINT_2F { x: icon_cx + 5.2, y: cy - 3.6 },
                    &sb.as_brush,
                    1.7,
                    None,
                );
            } else {
                // 左侧极简矢量放大镜
                ctx.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x: icon_cx - 1.5, y: cy - 1.5 },
                        radiusX: 5.0,
                        radiusY: 5.0,
                    },
                    &sb.as_brush,
                    1.5,
                    None,
                );
                ctx.DrawLine(
                    D2D_POINT_2F { x: icon_cx + 2.2, y: cy + 2.2 },
                    D2D_POINT_2F { x: icon_cx + 5.8, y: cy + 5.8 },
                    &sb.as_brush,
                    1.6,
                    None,
                );
            }

            let (in_left, in_w) = top_bar_input_bounds(rect.left, rect.right - rect.left);
            let input_rect = D2D_RECT_F {
                left: in_left,
                top: rect.top,
                right: in_left + in_w,
                bottom: rect.bottom,
            };
            let placeholder = group_info
                .map(|(_, name, count)| app.ui_lang.group_picker_placeholder(name, count));
            draw_editor_field(
                ctx,
                sb,
                &app.search_editor,
                placeholder.as_deref().unwrap_or(t.search_placeholder),
                input_rect,
                palette,
                text,
                panel_alpha,
            );

            let hint_rect = D2D_RECT_F {
                left: rect.right - 44.0,
                top: rect.top,
                right: rect.right - 6.0,
                bottom: rect.bottom,
            };
            if action_hovered {
                draw_pill(
                    ctx,
                    sb,
                    action_pill,
                    8.0,
                    with_alpha(palette.pill_fill_hover, panel_alpha * 0.72),
                    Some(with_alpha(palette.pill_border, panel_alpha * 0.45)),
                );
            }
            let (hint_text, hint_color) = if group_info.is_some() {
                (
                    t.group_picker_done.to_string(),
                    if action_hovered { palette.accent } else { palette.text_primary },
                )
            } else if app.search_editor.is_empty_visual() {
                (
                    "Esc".to_string(),
                    if action_hovered { palette.accent } else { palette.text_secondary },
                )
            } else if action_hovered {
                ("×".to_string(), palette.accent)
            } else {
                (app.ui_lang.search_count(app.visible_apps().len()), palette.text_secondary)
            };
            draw_text_plain(
                ctx,
                sb,
                &hint_text,
                &text.badge,
                hint_rect,
                with_alpha(hint_color, panel_alpha),
            );
        }
        TopBarMode::RecordingHotkey {
            status_msg,
            is_error,
        } => {
            // 左侧极简矢量键帽图标
            let keycap = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: icon_cx - 6.5,
                    top: cy - 5.5,
                    right: icon_cx + 6.5,
                    bottom: cy + 5.5,
                },
                radiusX: 3.0,
                radiusY: 3.0,
            };
            let accent_col = if *is_error {
                palette.text_danger
            } else {
                palette.accent
            };
            sb.set(with_alpha(accent_col, panel_alpha));
            ctx.DrawRoundedRectangle(&keycap, &sb.as_brush, 1.4, None);
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: icon_cx - 2.8,
                    y: cy + 1.5,
                },
                D2D_POINT_2F {
                    x: icon_cx + 2.8,
                    y: cy + 1.5,
                },
                &sb.as_brush,
                1.3,
                None,
            );

            let msg_rect = D2D_RECT_F {
                left: rect.left + 34.0,
                top: rect.top,
                right: rect.right - 38.0,
                bottom: rect.bottom,
            };
            let (msg, fg) = match status_msg {
                Some(s) => (
                    s.as_str(),
                    if *is_error {
                        palette.text_danger
                    } else {
                        palette.accent
                    },
                ),
                None => (t.hotkey_record_prompt, palette.text_primary),
            };
            draw_text_with_shadow(
                ctx,
                sb,
                msg,
                &text.subtitle,
                msg_rect,
                with_alpha(fg, panel_alpha),
                with_alpha(palette.text_shadow, panel_alpha),
            );

            let esc_rect = D2D_RECT_F {
                left: rect.right - 44.0,
                top: rect.top,
                right: rect.right - 6.0,
                bottom: rect.bottom,
            };
            if action_hovered {
                draw_pill(
                    ctx,
                    sb,
                    action_pill,
                    8.0,
                    with_alpha(palette.pill_fill_hover, panel_alpha * 0.72),
                    Some(with_alpha(palette.pill_border, panel_alpha * 0.45)),
                );
            }
            draw_text_plain(
                ctx,
                sb,
                "Esc",
                &text.badge,
                esc_rect,
                with_alpha(
                    if action_hovered {
                        palette.accent
                    } else {
                        palette.text_secondary
                    },
                    panel_alpha,
                ),
            );
        }
        TopBarMode::RenameFolder { editor, .. }
        | TopBarMode::CreateAppGroup { editor, .. }
        | TopBarMode::EditAppAliases { editor, .. } => {
            let is_create = matches!(app.top_bar, TopBarMode::CreateAppGroup { .. });
            sb.set(with_alpha(palette.accent, panel_alpha));
            if is_create {
                // 左侧极简矢量加号图标
                ctx.DrawLine(
                    D2D_POINT_2F {
                        x: icon_cx - 5.2,
                        y: cy,
                    },
                    D2D_POINT_2F {
                        x: icon_cx + 5.2,
                        y: cy,
                    },
                    &sb.as_brush,
                    1.7,
                    None,
                );
                ctx.DrawLine(
                    D2D_POINT_2F {
                        x: icon_cx,
                        y: cy - 5.2,
                    },
                    D2D_POINT_2F {
                        x: icon_cx,
                        y: cy + 5.2,
                    },
                    &sb.as_brush,
                    1.7,
                    None,
                );
            } else {
                // 左侧极简矢量铅笔图标
                ctx.DrawLine(
                    D2D_POINT_2F {
                        x: icon_cx - 5.0,
                        y: cy + 4.8,
                    },
                    D2D_POINT_2F {
                        x: icon_cx + 3.8,
                        y: cy - 4.0,
                    },
                    &sb.as_brush,
                    1.6,
                    None,
                );
                ctx.DrawLine(
                    D2D_POINT_2F {
                        x: icon_cx + 2.4,
                        y: cy - 5.4,
                    },
                    D2D_POINT_2F {
                        x: icon_cx + 5.2,
                        y: cy - 2.6,
                    },
                    &sb.as_brush,
                    1.4,
                    None,
                );
                ctx.DrawLine(
                    D2D_POINT_2F {
                        x: icon_cx - 5.6,
                        y: cy + 5.6,
                    },
                    D2D_POINT_2F {
                        x: icon_cx - 2.6,
                        y: cy + 5.6,
                    },
                    &sb.as_brush,
                    1.2,
                    None,
                );
            }

            let (in_left, in_w) = top_bar_input_bounds(rect.left, rect.right - rect.left);
            let input_rect = D2D_RECT_F {
                left: in_left,
                top: rect.top,
                right: in_left + in_w,
                bottom: rect.bottom,
            };
            let placeholder = match &app.top_bar {
                TopBarMode::CreateAppGroup { .. } => t.create_group_placeholder,
                TopBarMode::EditAppAliases { .. } => t.alias_editor_placeholder,
                TopBarMode::RenameFolder { folder_id, .. }
                    if app.snapshot.folders.iter().any(|f| f.id == *folder_id && f.kind == FolderKind::AppGroup) =>
                {
                    t.rename_group_placeholder
                }
                _ => t.rename_folder_placeholder,
            };
            draw_editor_field(
                ctx,
                sb,
                editor,
                placeholder,
                input_rect,
                palette,
                text,
                panel_alpha,
            );

            let hint_rect = D2D_RECT_F {
                left: rect.right - 44.0,
                top: rect.top,
                right: rect.right - 6.0,
                bottom: rect.bottom,
            };
            if action_hovered {
                draw_pill(
                    ctx,
                    sb,
                    action_pill,
                    8.0,
                    with_alpha(palette.pill_fill_hover, panel_alpha * 0.72),
                    Some(with_alpha(palette.pill_border, panel_alpha * 0.45)),
                );
            }
            draw_text_plain(
                ctx,
                sb,
                "Enter",
                &text.badge,
                hint_rect,
                with_alpha(
                    if action_hovered {
                        palette.accent
                    } else {
                        palette.text_secondary
                    },
                    panel_alpha,
                ),
            );
        }
        TopBarMode::Hidden => {}
    }
}

/// 常规展开态顶部极简放大镜搜索按钮（低存在感，点击后进入可输入搜索态）。
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_search_icon_button(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    rect: D2D_RECT_F,
    palette: Palette,
    panel_alpha: f32,
    use_d3d_glass: bool,
) {
    let hovered = app.hover == HitTarget::SearchButton;
    let btn_alpha = panel_alpha * if hovered { 0.96 } else { 0.68 };
    let r = (rect.right - rect.left) * 0.5;
    match app.glass_style.density {
        GlassDensity::Minimal => {
            if hovered {
                draw_pill(
                    ctx,
                    sb,
                    rect,
                    r,
                    with_alpha(palette.pill_fill_hover, btn_alpha * 0.85),
                    Some(with_alpha(palette.pill_border, btn_alpha * 0.42)),
                );
            }
        }
        GlassDensity::Balanced => {
            if !hovered {
                draw_pill(
                    ctx,
                    sb,
                    rect,
                    r,
                    with_alpha(palette.pill_fill, btn_alpha * 0.28),
                    Some(with_alpha(palette.pill_border, btn_alpha * 0.18)),
                );
            } else if !use_d3d_glass {
                draw_pill(
                    ctx,
                    sb,
                    rect,
                    r,
                    with_alpha(palette.pill_fill_hover, btn_alpha),
                    Some(with_alpha(palette.pill_border, btn_alpha * 0.85)),
                );
            }
        }
        GlassDensity::Crystal => {
            if !use_d3d_glass {
                draw_pill(
                    ctx,
                    sb,
                    rect,
                    r,
                    with_alpha(
                        if hovered {
                            palette.pill_fill_hover
                        } else {
                            palette.pill_fill
                        },
                        btn_alpha,
                    ),
                    Some(with_alpha(palette.pill_border, btn_alpha * 0.85)),
                );
            }
        }
    }

    let cx = (rect.left + rect.right) * 0.5;
    let cy = (rect.top + rect.bottom) * 0.5;
    sb.set(with_alpha(
        if hovered {
            palette.accent
        } else {
            palette.text_primary
        },
        btn_alpha,
    ));
    ctx.DrawEllipse(
        &D2D1_ELLIPSE {
            point: D2D_POINT_2F {
                x: cx - 1.3,
                y: cy - 1.3,
            },
            radiusX: 4.8,
            radiusY: 4.8,
        },
        &sb.as_brush,
        1.5,
        None,
    );
    ctx.DrawLine(
        D2D_POINT_2F {
            x: cx + 2.2,
            y: cy + 2.2,
        },
        D2D_POINT_2F {
            x: cx + 5.6,
            y: cy + 5.6,
        },
        &sb.as_brush,
        1.6,
        None,
    );
}
