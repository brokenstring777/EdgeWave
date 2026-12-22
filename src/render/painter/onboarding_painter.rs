use super::helpers::{
    draw_pill, draw_text_plain, draw_text_with_shadow, to_d2d_rect, SharedBrush,
};
use super::surfaces::{draw_liquid_glass_surface, draw_minimal_surface};
use crate::app::AppState;
use crate::core::i18n;
use crate::core::layout::{OnboardingLayout, PanelSide};
use crate::core::qyin_glass::GlassDensity;
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

/// 首次运行轻量无焦点欢迎引导卡片（中英双语、复用 Direct2D、不修改系统桌面图标）。
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_onboarding_card(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    ob: &OnboardingLayout,
    palette: Palette,
    text: &TextCache,
    panel_alpha: f32,
) {
    let t = i18n::texts(app.ui_lang);
    let card = to_d2d_rect(ob.card_rect);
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
        t.onboarding_title,
        &text.card_title,
        to_d2d_rect(ob.title_rect),
        with_alpha(palette.text_primary, panel_alpha),
        with_alpha(palette.text_shadow, panel_alpha),
    );

    let (wake_tip, click_tip) = match app.side {
        PanelSide::Left => (
            t.onboarding_tip_wake_left,
            t.onboarding_tip_click_right,
        ),
        PanelSide::Right => (
            t.onboarding_tip_wake_right,
            t.onboarding_tip_click_left,
        ),
    };
    let tips = [wake_tip, t.onboarding_tip_pinyin, click_tip];
    for (tip, rect) in tips.iter().zip(ob.tip_rects.iter()) {
        draw_text_with_shadow(
            ctx,
            sb,
            tip,
            &text.subtitle,
            to_d2d_rect(*rect),
            with_alpha(palette.text_primary, panel_alpha * 0.92),
            with_alpha(palette.text_shadow, panel_alpha),
        );
    }

    draw_text_with_shadow(
        ctx,
        sb,
        t.onboarding_tray_hint,
        &text.subtitle,
        to_d2d_rect(ob.tray_hint_rect),
        with_alpha(palette.text_secondary, panel_alpha),
        with_alpha(palette.text_shadow, panel_alpha),
    );

    let btn_rect = to_d2d_rect(ob.button_rect);
    let btn_fill = if app.onboarding_btn_hovered {
        with_alpha(palette.accent, 0.34 * panel_alpha)
    } else {
        with_alpha(palette.accent, 0.22 * panel_alpha)
    };
    draw_pill(
        ctx,
        sb,
        btn_rect,
        10.0,
        btn_fill,
        Some(with_alpha(palette.accent, 0.85 * panel_alpha)),
    );
    draw_text_plain(
        ctx,
        sb,
        t.onboarding_button,
        &text.badge,
        btn_rect,
        with_alpha(palette.text_primary, panel_alpha),
    );
}
