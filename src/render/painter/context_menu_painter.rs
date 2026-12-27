use super::helpers::{draw_pill, draw_text_plain, to_d2d_rect, SharedBrush};
use super::surfaces::{draw_liquid_glass_surface, draw_minimal_surface};
use crate::core::context_menu::ContextMenuState;
use crate::core::qyin_glass::GlassDensity;
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
};

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_context_menu(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    menu: &ContextMenuState,
    cursor_dip: Option<(f32, f32)>,
    density: GlassDensity,
    palette: Palette,
    text: &TextCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) {
    let card = to_d2d_rect(menu.panel_rect);

    if !use_d3d_glass {
        if density == GlassDensity::Minimal {
            draw_minimal_surface(ctx, sb, card, 13.0, palette.menu_top, palette, panel_alpha);
        } else {
            draw_liquid_glass_surface(
                ctx,
                sb,
                card,
                13.0,
                palette.menu_top,
                palette.menu_bottom,
                palette,
                panel_alpha,
                true,
                cursor_dip,
            );
        }
    }

    let viewport = menu.viewport_rect;
    let vp_top = viewport.y;
    let vp_bottom = viewport.y + viewport.h;
    let clip = to_d2d_rect(viewport);

    ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

    // 组间细分隔线
    sb.set(with_alpha(palette.divider, panel_alpha));
    for &sep_y in &menu.separator_ys {
        let vy = menu.separator_visual_y(sep_y);
        if vy < vp_top || vy > vp_bottom {
            continue;
        }
        ctx.FillRectangle(
            &D2D_RECT_F {
                left: card.left + 12.0,
                top: vy,
                right: card.right - 12.0,
                bottom: vy + 1.0,
            },
            &sb.as_brush,
        );
    }

    // 菜单项列表
    for (idx, item) in menu.items.iter().enumerate() {
        let Some(visual) = menu.item_visual_rect(idx) else {
            continue;
        };
        if visual.y + visual.h <= vp_top || visual.y >= vp_bottom {
            continue;
        }
        let r = to_d2d_rect(visual);
        let hovered = menu.hovered_index == Some(idx);
        if hovered && !use_d3d_glass {
            draw_pill(
                ctx,
                sb,
                r,
                8.0,
                with_alpha(palette.menu_hover, panel_alpha),
                Some(with_alpha(palette.glass_rim_bright, 0.36 * panel_alpha)),
            );
        }

        let fg = if item.destructive {
            with_alpha(palette.text_danger, panel_alpha)
        } else {
            with_alpha(palette.text_primary, panel_alpha)
        };
        let label_rect = D2D_RECT_F {
            left: r.left + 10.0,
            top: r.top,
            right: r.right - if item.has_chevron { 24.0 } else { 10.0 },
            bottom: r.bottom,
        };
        draw_text_plain(ctx, sb, &item.label, &text.menu_item, label_rect, fg);

        if item.has_chevron {
            let chev_rect = D2D_RECT_F {
                left: r.right - 22.0,
                top: r.top,
                right: r.right - 6.0,
                bottom: r.bottom,
            };
            draw_text_plain(
                ctx,
                sb,
                "▸",
                &text.badge,
                chev_rect,
                with_alpha(palette.text_secondary, panel_alpha),
            );
        }
    }

    ctx.PopAxisAlignedClip();

    if let Some(thumb) = menu.scrollbar_thumb_rect() {
        draw_pill(
            ctx,
            sb,
            to_d2d_rect(thumb),
            thumb.w * 0.5,
            with_alpha(palette.scroll_thumb, panel_alpha),
            None,
        );
    }
}
