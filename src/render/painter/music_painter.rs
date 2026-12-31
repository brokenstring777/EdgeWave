mod ribbon;

use self::ribbon::draw_spectrum_ribbon;
use super::helpers::{draw_pill, draw_text_plain, to_d2d_rect, SharedBrush};
use crate::app::AppState;
use crate::core::layout::HitTarget;
use crate::core::model::RectF;
use crate::core::music::{now_unix_ms, PlaybackStatus};
use crate::core::spectrum::SpectrumRenderState;
use crate::render::bitmap_cache::BitmapCache;
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, ID2D1DeviceContext, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_INTERPOLATION_MODE_LINEAR, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_music_strip(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    palette: Palette,
    text: &TextCache,
    bitmaps: &mut BitmapCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
    spectrum: Option<&SpectrumRenderState>,
) -> usize {
    let Some(strip) = app.layout.music_strip.as_ref() else {
        return 0;
    };
    let Some(snapshot) = app.music.visible_snapshot() else {
        return 0;
    };
    ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    let raw_t = app.music.expand_progress();
    let t = app.music.expand_clamped();
    let anim_rect = strip.animated_rect(raw_t);
    let rest_text_alpha = (1.0 - t * 2.0).clamp(0.0, 1.0);
    let detail_alpha = ((t - 0.25) / 0.75).clamp(0.0, 1.0);
    if t > 0.02 && !use_d3d_glass {
        draw_pill(
            ctx,
            sb,
            to_d2d_rect(anim_rect),
            12.0,
            with_alpha(palette.pill_fill, panel_alpha * 0.30 * t),
            Some(with_alpha(palette.pill_border, panel_alpha * 0.22 * t)),
        );
    }

    ctx.PushAxisAlignedClip(&to_d2d_rect(anim_rect), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

    let cover_rect = RectF {
        x: anim_rect.x + 6.0 + 2.0 * t,
        y: anim_rect.y + 6.0,
        w: 22.0 + 12.0 * t,
        h: 22.0 + 12.0 * t,
    };
    let cover_radius = 6.0 + 2.0 * t;
    let cover_opacity = match snapshot.status {
        PlaybackStatus::Paused => 0.65,
        PlaybackStatus::Stopped => 0.85,
        _ => 1.0,
    };
    let cover_bitmap = bitmaps
        .get_or_upload_music_cover(ctx, app.music_cover.as_ref())
        .cloned();
    if let Some(bitmap) = cover_bitmap.as_ref() {
        draw_rounded_cover(
            ctx,
            bitmap,
            cover_rect,
            cover_radius,
            (panel_alpha * cover_opacity).clamp(0.0, 1.0),
        );
    } else {
        draw_placeholder_cover(ctx, sb, cover_rect, palette, text, panel_alpha * cover_opacity);
    }

    if rest_text_alpha > 0.01 {
        let rest_title_x = cover_rect.x + cover_rect.w + 6.0;
        let rest_title_rect = RectF {
            x: rest_title_x,
            y: anim_rect.y + 3.0,
            w: (anim_rect.x + anim_rect.w - 8.0 - rest_title_x).max(1.0),
            h: 28.0,
        };
        draw_text_plain(
            ctx,
            sb,
            &snapshot.title,
            &text.row_name,
            to_d2d_rect(rest_title_rect),
            with_alpha(palette.text_primary, panel_alpha * rest_text_alpha),
        );
    }

    if detail_alpha > 0.01 {
        let detail_pa = panel_alpha * detail_alpha;
        let artist = if snapshot.artist.trim().is_empty() {
            snapshot.app_id.as_str()
        } else {
            snapshot.artist.as_str()
        };
        if strip.expanded {
            draw_text_plain(
                ctx,
                sb,
                &snapshot.title,
                &text.row_name,
                to_d2d_rect(strip.title_rect),
                with_alpha(palette.text_primary, detail_pa),
            );
            draw_text_plain(
                ctx,
                sb,
                artist,
                &text.subtitle,
                to_d2d_rect(strip.artist_rect),
                with_alpha(palette.text_secondary, detail_pa),
            );
            draw_control_button(
                ctx,
                sb,
                app,
                strip.prev_btn,
                HitTarget::MusicPrev,
                palette,
                detail_pa,
                ControlIcon::Previous,
                snapshot.can_previous,
            );
            draw_control_button(
                ctx,
                sb,
                app,
                strip.play_pause_btn,
                HitTarget::MusicPlayPause,
                palette,
                detail_pa,
                if snapshot.status.is_playing() {
                    ControlIcon::Pause
                } else {
                    ControlIcon::Play
                },
                snapshot.can_play_pause,
            );
            draw_control_button(
                ctx,
                sb,
                app,
                strip.next_btn,
                HitTarget::MusicNext,
                palette,
                detail_pa,
                ControlIcon::Next,
                snapshot.can_next,
            );
            if let Some(progress) = strip.progress_rect {
                draw_progress_bar(ctx, sb, app, progress, palette, detail_pa);
            }
        } else {
            let text_x = cover_rect.x + cover_rect.w + 8.0;
            let text_w = (anim_rect.x + anim_rect.w - 104.0 - text_x).max(1.0);
            let title_r = RectF {
                x: text_x,
                y: anim_rect.y + 4.0,
                w: text_w,
                h: 20.0,
            };
            let artist_r = RectF {
                x: text_x,
                y: anim_rect.y + 25.0,
                w: text_w,
                h: 20.0,
            };
            draw_text_plain(
                ctx,
                sb,
                &snapshot.title,
                &text.row_name,
                to_d2d_rect(title_r),
                with_alpha(palette.text_primary, detail_pa),
            );
            draw_text_plain(
                ctx,
                sb,
                artist,
                &text.subtitle,
                to_d2d_rect(artist_r),
                with_alpha(palette.text_secondary, detail_pa),
            );
        }
    }

    let line_alpha = if snapshot.status.is_paused() { 0.55 } else { 0.90 };
    let drew_ribbon = spectrum.is_some_and(|spec| {
        draw_spectrum_ribbon(
            ctx,
            sb,
            anim_rect,
            t > 0.5,
            strip.progress_rect.is_some(),
            palette,
            panel_alpha * line_alpha,
            spec,
        )
    });
    if !drew_ribbon && (!strip.expanded || rest_text_alpha > 0.01) {
        let line = RectF {
            x: anim_rect.x + 8.0,
            y: anim_rect.y + anim_rect.h - 2.0,
            w: (anim_rect.w - 16.0).max(0.0),
            h: 1.2,
        };
        sb.set(with_alpha(palette.accent, panel_alpha * line_alpha * (if strip.expanded { rest_text_alpha } else { 1.0 })));
        let rounded = D2D1_ROUNDED_RECT {
            rect: to_d2d_rect(line),
            radiusX: 0.6,
            radiusY: 0.6,
        };
        ctx.FillRoundedRectangle(&rounded, &sb.as_brush);
    }

    ctx.PopAxisAlignedClip();

    if cover_bitmap.is_some() {
        1
    } else {
        0
    }
}

unsafe fn draw_rounded_cover(
    ctx: &ID2D1DeviceContext,
    bitmap: &ID2D1Bitmap1,
    rect: RectF,
    radius: f32,
    opacity: f32,
) {
    let rounded = D2D1_ROUNDED_RECT {
        rect: to_d2d_rect(rect),
        radiusX: radius,
        radiusY: radius,
    };
    let base_bitmap: &windows::Win32::Graphics::Direct2D::ID2D1Bitmap = bitmap;
    let Ok(brush) = ctx.CreateBitmapBrush(Some(base_bitmap), None, None) else {
        let dest = to_d2d_rect(rect);
        ctx.DrawBitmap(
            bitmap,
            Some(&dest),
            opacity,
            D2D1_INTERPOLATION_MODE_LINEAR,
            None,
            None,
        );
        return;
    };
    let size = bitmap.GetSize();
    let sx = if size.width > 0.0 {
        rect.w / size.width
    } else {
        1.0
    };
    let sy = if size.height > 0.0 {
        rect.h / size.height
    } else {
        1.0
    };
    let transform = Matrix3x2 {
        M11: sx,
        M12: 0.0,
        M21: 0.0,
        M22: sy,
        M31: rect.x,
        M32: rect.y,
    };
    brush.SetTransform(&transform);
    brush.SetOpacity(opacity);
    ctx.FillRoundedRectangle(&rounded, &brush);
}

unsafe fn draw_placeholder_cover(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    rect: RectF,
    palette: Palette,
    text: &TextCache,
    opacity: f32,
) {
    let radius = rect.w * 0.22;
    draw_pill(
        ctx,
        sb,
        to_d2d_rect(rect),
        radius,
        with_alpha(palette.pill_fill, opacity * 0.72),
        Some(with_alpha(palette.accent, opacity * 0.55)),
    );
    draw_text_plain(
        ctx,
        sb,
        "♪",
        &text.badge,
        to_d2d_rect(rect),
        with_alpha(palette.accent, opacity),
    );
}

#[derive(Clone, Copy)]
enum ControlIcon {
    Previous,
    Play,
    Pause,
    Next,
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_control_button(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    rect: RectF,
    target: HitTarget,
    palette: Palette,
    panel_alpha: f32,
    icon: ControlIcon,
    enabled: bool,
) {
    let hovered = enabled && (app.hover == target || app.keyboard_focus.as_ref() == Some(&target));
    if hovered {
        draw_pill(
            ctx,
            sb,
            to_d2d_rect(rect),
            9.0,
            with_alpha(palette.pill_fill_hover, panel_alpha * 0.70),
            Some(with_alpha(palette.pill_border, panel_alpha * 0.42)),
        );
    }
    let alpha_mul = if !enabled {
        0.38
    } else if hovered {
        1.0
    } else {
        0.86
    };
    let color = with_alpha(
        if hovered { palette.accent } else { palette.text_primary },
        panel_alpha * alpha_mul,
    );
    let cx = rect.x + rect.w * 0.5;
    let cy = rect.y + rect.h * 0.5;
    sb.set(color);
    match icon {
        ControlIcon::Previous => {
            draw_bar(ctx, sb, cx - 6.0, cy, 9.0, 1.9);
            draw_triangle_outline(ctx, sb, cx + 0.5, cy, -1.0, 5.0, 1.8);
        }
        ControlIcon::Next => {
            draw_bar(ctx, sb, cx + 6.0, cy, 9.0, 1.9);
            draw_triangle_outline(ctx, sb, cx - 0.5, cy, 1.0, 5.0, 1.8);
        }
        ControlIcon::Play => {
            draw_triangle_outline(ctx, sb, cx + 0.5, cy, 1.0, 5.5, 1.8);
        }
        ControlIcon::Pause => {
            draw_bar(ctx, sb, cx - 3.2, cy, 9.0, 2.8);
            draw_bar(ctx, sb, cx + 3.2, cy, 9.0, 2.8);
        }
    }
}

unsafe fn draw_bar(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    cx: f32,
    cy: f32,
    height: f32,
    width: f32,
) {
    let rect = D2D_RECT_F {
        left: cx - width * 0.5,
        top: cy - height * 0.5,
        right: cx + width * 0.5,
        bottom: cy + height * 0.5,
    };
    let rounded = D2D1_ROUNDED_RECT {
        rect,
        radiusX: width * 0.5,
        radiusY: width * 0.5,
    };
    ctx.FillRoundedRectangle(&rounded, &sb.as_brush);
}

unsafe fn draw_triangle_outline(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    cx: f32,
    cy: f32,
    dir: f32,
    half: f32,
    stroke: f32,
) {
    let tip = D2D_POINT_2F {
        x: cx + dir * half,
        y: cy,
    };
    let top = D2D_POINT_2F {
        x: cx - dir * half * 0.75,
        y: cy - half * 0.9,
    };
    let bottom = D2D_POINT_2F {
        x: cx - dir * half * 0.75,
        y: cy + half * 0.9,
    };
    ctx.DrawLine(tip, top, &sb.as_brush, stroke, None);
    ctx.DrawLine(top, bottom, &sb.as_brush, stroke, None);
    ctx.DrawLine(bottom, tip, &sb.as_brush, stroke, None);
}

unsafe fn draw_progress_bar(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    rect: RectF,
    palette: Palette,
    panel_alpha: f32,
) {
    let now = now_unix_ms();
    let Some(fraction) = app.music.visible_snapshot().and_then(|s| s.progress_fraction(now)) else {
        return;
    };
    sb.set(with_alpha(palette.divider, panel_alpha * 0.55));
    let background = D2D1_ROUNDED_RECT {
        rect: to_d2d_rect(rect),
        radiusX: rect.h * 0.5,
        radiusY: rect.h * 0.5,
    };
    ctx.FillRoundedRectangle(&background, &sb.as_brush);
    let filled_w = rect.w * fraction;
    if filled_w > 0.2 {
        let filled = RectF {
            x: rect.x,
            y: rect.y,
            w: filled_w,
            h: rect.h,
        };
        sb.set(with_alpha(palette.accent, panel_alpha));
        let foreground = D2D1_ROUNDED_RECT {
            rect: to_d2d_rect(filled),
            radiusX: rect.h * 0.5,
            radiusY: rect.h * 0.5,
        };
        ctx.FillRoundedRectangle(&foreground, &sb.as_brush);
    }
}
