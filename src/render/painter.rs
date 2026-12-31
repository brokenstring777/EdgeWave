mod ambient_painter;
mod context_menu_painter;
mod editor_field_painter;
mod glass_lenses;
mod helpers;
mod icons;
mod list_painter;
mod micro_ui_painter;
mod music_painter;
mod onboarding_painter;
mod popover_filter_painter;
mod popover_header;
mod popover_painter;
mod rail_painter;
mod search_highlight_painter;
mod shortcut_help_painter;
mod surfaces;
mod toast_painter;
mod top_bar_painter;

use self::ambient_painter::draw_ambient_view;
use self::context_menu_painter::draw_context_menu;
use self::glass_lenses::{
    collect_base_glass_lenses, collect_context_menu_lenses, draw_glass_shadow,
};
use self::helpers::{to_d2d_rect, SharedBrush};
use self::list_painter::draw_list_area;
use self::micro_ui_painter::draw_micro_ui_overlays;
use self::music_painter::draw_music_strip;
use self::onboarding_painter::draw_onboarding_card;
use self::popover_painter::draw_popover;
use self::rail_painter::draw_rail;
use self::shortcut_help_painter::draw_shortcut_help_card;
use self::surfaces::draw_edge_scrim;
use self::toast_painter::draw_toast;
use self::top_bar_painter::{draw_pin_icon_button, draw_search_icon_button, draw_top_bar};
pub(super) use self::editor_field_painter::{compute_editor_scroll_x, top_bar_input_bounds};
pub(super) use self::popover_filter_painter::popover_filter_input_bounds;
use crate::app::AppState;
use crate::core::layout::BASE_PANEL_WIDTH_DIP;
use crate::core::qyin_glass::GlassDensity;
use crate::core::spectrum::SpectrumRenderState;
use crate::render::bitmap_cache::BitmapCache;
use crate::render::dcomp_device::DCompDevice;
use crate::render::glass_renderer::QyinGlassRenderer;
use crate::render::palette::Palette;
use crate::render::text_cache::TextCache;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
};

/// 完整多通道渲染入口：D2D 柔和投影 + D3D11 青音 2.0 真实折射透镜 + D2D 前景文字/图标/焦点环（自动兼容无背景降级）。
#[allow(clippy::too_many_arguments)]
pub fn render_launcher_frame(
    dev: &DCompDevice,
    glass: Option<&QyinGlassRenderer>,
    app: &AppState,
    palette: Palette,
    text: &TextCache,
    bitmaps: &mut BitmapCache,
    draw_scrim: bool,
    spectrum: Option<&SpectrumRenderState>,
) -> windows::core::Result<usize> {
    if !dev.has_bound_targets() {
        return Err(windows::core::Error::from(
            windows::Win32::Foundation::D2DERR_RECREATE_TARGET,
        ));
    }
    let ctx = dev.context();
    let panel_alpha = app.entrance.panel_alpha();
    let density = app.glass_style.density;
    let use_d3d_glass =
        density.allows_backdrop_capture() && glass.is_some_and(QyinGlassRenderer::has_backdrop);
    let scrim_w = BASE_PANEL_WIDTH_DIP.min(app.width_dip);
    let (solid, as_brush) = bitmaps.solid_brush(ctx)?;
    let sb = SharedBrush { solid, as_brush };

    if !use_d3d_glass {
        return draw_launcher_single_pass(
            ctx,
            &sb,
            app,
            palette,
            text,
            bitmaps,
            panel_alpha,
            scrim_w,
            draw_scrim,
            spectrum,
        );
    }

    let glass = glass.unwrap();
    let base_lenses = collect_base_glass_lenses(app);
    let mut drawn_bitmaps = 0usize;

    // SAFETY: Pass 1 (D2D 底层羽化幕 + 接触投影) -> Pass 2 (D3D11 青音真实折射) -> Pass 3 (D2D 前景)
    // 若有右键菜单，额外执行 Pass 4 (D3D11 顶层菜单折射) -> Pass 5 (D2D 菜单文字)。
    unsafe {
        // --- Pass 1: Clear + Scrim + Glass Drop Shadows ---
        ctx.BeginDraw();
        ctx.Clear(Some(&D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }));
        if draw_scrim && app.layout.ambient.is_none() {
            draw_edge_scrim(ctx, app, palette, panel_alpha, scrim_w)?;
        }
        for lens in &base_lenses {
            draw_glass_shadow(ctx, &sb, lens, palette, panel_alpha);
        }
        ctx.EndDraw(None, None)?;

        // --- Pass 2: D3D11 Qyin Liquid Glass 2.0 Real Refraction Lenses ---
        glass.draw_lenses(dev, &base_lenses, app.glass_style, palette.light_factor(), panel_alpha);

        // --- Pass 3: D2D Foreground Content (Icons, Text, Focus Rings) ---
        ctx.BeginDraw();
        if let Some(amb) = &app.layout.ambient {
            drawn_bitmaps += draw_ambient_view(ctx, &sb, app, amb, palette, text, bitmaps, panel_alpha, true);
        } else {
            draw_rail(ctx, &sb, app, palette, text, panel_alpha, true);
            if let Some(bar_rect) = app.layout.top_bar_rect {
                draw_top_bar(ctx, &sb, app, to_d2d_rect(bar_rect), palette, text, panel_alpha, true);
            } else {
                if let Some(btn_rect) = app.layout.search_icon_rect {
                    draw_search_icon_button(ctx, &sb, app, to_d2d_rect(btn_rect), palette, panel_alpha, true);
                }
                if let Some(pin_rect) = app.layout.pin_icon_rect {
                    draw_pin_icon_button(ctx, &sb, app, to_d2d_rect(pin_rect), palette, panel_alpha, true);
                }
            }
            drawn_bitmaps += draw_music_strip(ctx, &sb, app, palette, text, bitmaps, panel_alpha, true, spectrum);
            let clip = to_d2d_rect(app.layout.list_clip_rect);
            ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            drawn_bitmaps += draw_list_area(ctx, &sb, app, palette, text, bitmaps, panel_alpha, true);
            ctx.PopAxisAlignedClip();

            if let Some(pop) = &app.layout.popover {
                drawn_bitmaps += draw_popover(ctx, &sb, app, pop, palette, text, bitmaps, panel_alpha, true);
            }
            draw_micro_ui_overlays(ctx, &sb, app, palette, text, panel_alpha, true);
            if let Some(ob) = &app.onboarding_layout {
                draw_onboarding_card(ctx, &sb, app, ob, palette, text, panel_alpha);
            }
            if let Some(help) = &app.shortcut_help_layout {
                draw_shortcut_help_card(ctx, &sb, app, help, palette, text, panel_alpha);
            }
            draw_toast(ctx, &sb, app, palette, text, panel_alpha, true);
        }

        if let Some(menu) = &app.context_menu {
            let menu_lenses = collect_context_menu_lenses(app, menu);
            if let Some(card_lens) = menu_lenses.first() {
                draw_glass_shadow(ctx, &sb, card_lens, palette, panel_alpha);
            }
            ctx.EndDraw(None, None)?;

            // --- Pass 4: D3D11 Topmost Context Menu Refraction ---
            glass.draw_lenses(dev, &menu_lenses, app.glass_style, palette.light_factor(), panel_alpha);

            // --- Pass 5: D2D Context Menu Dividers & Labels ---
            ctx.BeginDraw();
            draw_context_menu(ctx, &sb, menu, app.cursor_dip, density, palette, text, panel_alpha, true);
            ctx.EndDraw(None, None)?;
        } else {
            ctx.EndDraw(None, None)?;
        }
    }

    Ok(drawn_bitmaps)
}

/// 分层玻璃降级路径（当底层背景快照不可用或着色器降级时自动启用）。
#[allow(clippy::too_many_arguments)]
fn draw_launcher_single_pass(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    palette: Palette,
    text: &TextCache,
    bitmaps: &mut BitmapCache,
    panel_alpha: f32,
    scrim_w: f32,
    draw_scrim: bool,
    spectrum: Option<&SpectrumRenderState>,
) -> windows::core::Result<usize> {
    let mut drawn_bitmaps = 0usize;
    let density = app.glass_style.density;
    let shine = app.glass_style.reflection.layered_shine();
    let eff_alpha = if density == GlassDensity::Minimal {
        panel_alpha
    } else {
        (panel_alpha * (0.65 + 0.35 * shine)).clamp(0.0, 1.0)
    };

    // SAFETY: 所有 D2D 绘制位于 BeginDraw/EndDraw 内，复用的纯色画刷与字体在主 UI 线程有效。
    unsafe {
        ctx.BeginDraw();
        ctx.Clear(Some(&D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }));

        if let Some(amb) = &app.layout.ambient {
            drawn_bitmaps += draw_ambient_view(ctx, sb, app, amb, palette, text, bitmaps, eff_alpha, false);
            ctx.EndDraw(None, None)?;
            return Ok(drawn_bitmaps);
        }

        if draw_scrim {
            draw_edge_scrim(ctx, app, palette, panel_alpha, scrim_w)?;
        }
        draw_rail(ctx, sb, app, palette, text, eff_alpha, false);

        if let Some(bar_rect) = app.layout.top_bar_rect {
            draw_top_bar(ctx, sb, app, to_d2d_rect(bar_rect), palette, text, eff_alpha, false);
        } else {
            if let Some(btn_rect) = app.layout.search_icon_rect {
                draw_search_icon_button(ctx, sb, app, to_d2d_rect(btn_rect), palette, eff_alpha, false);
            }
            if let Some(pin_rect) = app.layout.pin_icon_rect {
                draw_pin_icon_button(ctx, sb, app, to_d2d_rect(pin_rect), palette, eff_alpha, false);
            }
        }
        drawn_bitmaps += draw_music_strip(ctx, sb, app, palette, text, bitmaps, eff_alpha, false, spectrum);

        let clip = to_d2d_rect(app.layout.list_clip_rect);
        ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        drawn_bitmaps += draw_list_area(ctx, sb, app, palette, text, bitmaps, eff_alpha, false);
        ctx.PopAxisAlignedClip();

        if let Some(pop) = &app.layout.popover {
            drawn_bitmaps += draw_popover(ctx, sb, app, pop, palette, text, bitmaps, eff_alpha, false);
        }

        draw_micro_ui_overlays(ctx, sb, app, palette, text, eff_alpha, false);

        if let Some(ob) = &app.onboarding_layout {
            draw_onboarding_card(ctx, sb, app, ob, palette, text, eff_alpha);
        }

        if let Some(help) = &app.shortcut_help_layout {
            draw_shortcut_help_card(ctx, sb, app, help, palette, text, eff_alpha);
        }

        draw_toast(ctx, sb, app, palette, text, eff_alpha, false);

        if let Some(menu) = &app.context_menu {
            draw_context_menu(ctx, sb, menu, app.cursor_dip, density, palette, text, eff_alpha, false);
        }

        ctx.EndDraw(None, None)?;
    }

    Ok(drawn_bitmaps)
}
