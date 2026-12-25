//! 原生快捷键速查悬浮卡绘制（液态玻璃 / 极简纯色自适应，严格遵守 Grayscale 文字抗锯齿）。

use super::helpers::{
    draw_pill, draw_text_plain, draw_text_with_shadow, to_d2d_rect, SharedBrush,
};
use super::surfaces::{draw_liquid_glass_surface, draw_minimal_surface};
use crate::app::AppState;
use crate::core::qyin_glass::GlassDensity;
use crate::core::shortcut_help::{
    shortcut_help_footer, shortcut_help_items, shortcut_help_title, ShortcutHelpLayout,
};
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_shortcut_help_card(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    help: &ShortcutHelpLayout,
    palette: Palette,
    text: &TextCache,
    panel_alpha: f32,
) {
    ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);

    let card = to_d2d_rect(help.card_rect);
    let card_alpha = (panel_alpha * 0.96).clamp(0.0, 1.0);
    if app.glass_style.density == GlassDensity::Minimal {
        draw_minimal_surface(ctx, sb, card, 16.0, palette.menu_top, palette, card_alpha);
    } else {
        draw_liquid_glass_surface(
            ctx,
            sb,
            card,
            16.0,
            palette.menu_top,
            palette.menu_bottom,
            palette,
            card_alpha,
            true,
            app.cursor_dip,
        );
    }

    draw_text_with_shadow(
        ctx,
        sb,
        shortcut_help_title(app.ui_lang),
        &text.card_title,
        to_d2d_rect(help.title_rect),
        with_alpha(palette.text_primary, panel_alpha),
        with_alpha(palette.text_shadow, panel_alpha),
    );

    sb.set(with_alpha(palette.divider, panel_alpha));
    ctx.FillRectangle(
        &D2D_RECT_F {
            left: card.left + 14.0,
            top: help.divider_y,
            right: card.right - 14.0,
            bottom: help.divider_y + 1.0,
        },
        &sb.as_brush,
    );

    let key_fill = with_alpha(palette.accent, 0.16 * panel_alpha);
    let key_border = Some(with_alpha(palette.accent, 0.36 * panel_alpha));
    let key_fg = with_alpha(palette.text_primary, panel_alpha);
    let desc_fg = with_alpha(palette.text_primary, panel_alpha * 0.92);
    let shadow = with_alpha(palette.text_shadow, panel_alpha);

    let items = shortcut_help_items(app.ui_lang);
    for (item, row) in items.iter().zip(help.rows.iter()) {
        let key_rect = to_d2d_rect(row.key_rect);
        draw_pill(ctx, sb, key_rect, 5.0, key_fill, key_border);
        draw_text_plain(ctx, sb, item.keys, &text.badge, key_rect, key_fg);
        draw_text_with_shadow(
            ctx,
            sb,
            item.desc,
            &text.subtitle,
            to_d2d_rect(row.desc_rect),
            desc_fg,
            shadow,
        );
    }

    draw_text_with_shadow(
        ctx,
        sb,
        shortcut_help_footer(app.ui_lang),
        &text.subtitle,
        to_d2d_rect(help.footer_rect),
        with_alpha(palette.text_secondary, panel_alpha),
        shadow,
    );
}
