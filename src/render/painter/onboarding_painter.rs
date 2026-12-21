use super::helpers::{
    draw_pill, draw_text_plain, draw_text_with_shadow, to_d2d_rect, SharedBrush,
};
use super::surfaces::{draw_liquid_glass_surface, draw_minimal_surface};
use crate::app::AppState;
use crate::core::layout::{OnboardingLayout, PanelSide};
use crate::core::qyin_glass::GlassDensity;
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

/// 首次运行轻量无焦点欢迎引导卡片（纯简体中文、复用 Direct2D、不修改系统桌面图标）。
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
        "欢迎使用 EdgeWave",
        &text.card_title,
        to_d2d_rect(ob.title_rect),
        with_alpha(palette.text_primary, panel_alpha),
        with_alpha(palette.text_shadow, panel_alpha),
    );

    let (edge_word, move_word) = match app.side {
        PanelSide::Left => ("左侧", "右移"),
        PanelSide::Right => ("右侧", "左移"),
    };
    let tips = [
        format!("① 鼠标贴靠屏幕{edge_word}边缘唤出"),
        "② 上下滑动字母轨按拼音快速定位".to_string(),
        format!("③ {move_word}点击打开应用或弹出文件夹"),
    ];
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
        "右键系统托盘图标可调整设置",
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
        "开始使用",
        &text.badge,
        btn_rect,
        with_alpha(palette.text_primary, panel_alpha),
    );
}
