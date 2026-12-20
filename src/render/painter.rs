use crate::app::{AppState, TopBarMode};
use crate::core::context_menu::ContextMenuState;
use crate::core::layout::{
    clamp_rail_wave_offset, AmbientLayout, HitTarget, OnboardingLayout, PanelSide, PopoverLayout,
    BASE_PANEL_WIDTH_DIP,
};
use crate::core::model::RectF;
use crate::core::qyin_glass::GlassDensity;
use crate::core::wave_physics::{RAIL_COUNT, RAIL_LABELS};
use crate::render::bitmap_cache::BitmapCache;
use crate::render::dcomp_device::DCompDevice;
use crate::render::glass_renderer::{GlassLensDraw, QyinGlassRenderer};
use crate::render::palette::{with_alpha, Palette};
use crate::render::text_cache::TextCache;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Brush, ID2D1DeviceContext, ID2D1RenderTarget, ID2D1SolidColorBrush,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{IDWriteTextFormat, DWRITE_MEASURING_MODE_NATURAL};

struct SharedBrush {
    solid: ID2D1SolidColorBrush,
    as_brush: ID2D1Brush,
}

impl SharedBrush {
    #[inline]
    unsafe fn set(&self, color: D2D1_COLOR_F) {
        self.solid.SetColor(&color);
    }
}

fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.x + r.w,
        bottom: r.y + r.h,
    }
}

fn identity_matrix() -> Matrix3x2 {
    Matrix3x2 {
        M11: 1.0,
        M12: 0.0,
        M21: 0.0,
        M22: 1.0,
        M31: 0.0,
        M32: 0.0,
    }
}

fn scale_around(cx: f32, cy: f32, scale: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: scale,
        M12: 0.0,
        M21: 0.0,
        M22: scale,
        M31: cx * (1.0 - scale),
        M32: cy * (1.0 - scale),
    }
}

fn rect_center(r: D2D_RECT_F) -> (f32, f32) {
    ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5)
}

fn cursor_near_rect(cursor: Option<(f32, f32)>, r: D2D_RECT_F, pad: f32) -> Option<(f32, f32)> {
    let (cx, cy) = cursor?;
    if cx >= r.left - pad && cx <= r.right + pad && cy >= r.top - pad && cy <= r.bottom + pad {
        Some((cx, cy))
    } else {
        None
    }
}

fn inset_rect_f(r: RectF, dx: f32, dy: f32) -> RectF {
    RectF {
        x: r.x + dx,
        y: r.y + dy,
        w: (r.w - dx * 2.0).max(1.0),
        h: (r.h - dy * 2.0).max(1.0),
    }
}

fn shift_rect_xy(r: RectF, dx: f32, dy: f32) -> RectF {
    RectF {
        x: r.x + dx,
        y: r.y + dy,
        w: r.w,
        h: r.h,
    }
}

struct RowKinematics {
    tx: f32,
    ty: f32,
    stretch: (f32, f32),
    glyph: f32,
    power: f32,
    pulse: f32,
    light: (f32, f32),
}

fn row_spring_kinematics(app: &AppState, id: &str, hovered_or_selected: bool) -> RowKinematics {
    let reduced = app.glass_style.reduce_motion;
    if let Some(m) = app.row_motion_ref(id) {
        RowKinematics {
            tx: if reduced { 0.0 } else { m.dx * 24.0 },
            ty: if reduced { 0.0 } else { m.dy * 12.0 },
            stretch: (m.sx, m.sy),
            glyph: m.glyph,
            power: m.pressure.max(if hovered_or_selected { 0.16 } else { 0.0 }),
            pulse: m.pulse,
            light: if reduced { (0.0, 0.0) } else { m.light },
        }
    } else {
        RowKinematics {
            tx: 0.0,
            ty: 0.0,
            stretch: (1.0, 1.0),
            glyph: 1.0,
            power: if hovered_or_selected { 0.16 } else { 0.0 },
            pulse: 0.0,
            light: (0.0, 0.0),
        }
    }
}

fn popover_row_kinematics(app: &AppState, idx: usize, hovered_or_focused: bool) -> RowKinematics {
    let reduced = app.glass_style.reduce_motion;
    if let Some(m) = app.popover_row_motion_ref(idx) {
        RowKinematics {
            tx: if reduced { 0.0 } else { m.dx * 18.0 },
            ty: if reduced { 0.0 } else { m.dy * 10.0 },
            stretch: (m.sx, m.sy),
            glyph: m.glyph,
            power: m.pressure.max(if hovered_or_focused { 0.16 } else { 0.0 }),
            pulse: m.pulse,
            light: if reduced { (0.0, 0.0) } else { m.light },
        }
    } else {
        RowKinematics {
            tx: 0.0,
            ty: 0.0,
            stretch: (1.0, 1.0),
            glyph: 1.0,
            power: if hovered_or_focused { 0.16 } else { 0.0 },
            pulse: 0.0,
            light: (0.0, 0.0),
        }
    }
}

fn collect_base_glass_lenses(app: &AppState) -> Vec<GlassLensDraw> {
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
            let pill_rect = shift_rect_xy(inset_rect_f(row.rect, 0.0, 2.5), slide + k.tx, k.ty);
            let mut lens = GlassLensDraw::button(pill_rect, 13.0);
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
    } else if let Some(btn_rect) = app.layout.search_icon_rect {
        let hovered = app.hover == HitTarget::SearchButton;
        if !only_active_rows || hovered {
            let mut icon_lens = GlassLensDraw::button(btn_rect, 0.0);
            icon_lens.power = if hovered { 0.28 } else { 0.06 };
            icon_lens.opacity = if hovered { 0.96 } else { 0.68 };
            lenses.push(icon_lens);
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
        let is_kb_selected = (app.is_search_active() && !row.is_folder && idx == app.search_selected)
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
        let pill_rect = shift_rect_xy(inset_rect_f(row.rect, 0.0, 2.5), slide + k.tx, k.ty);
        let mut lens = GlassLensDraw::button(pill_rect, 13.0);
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
        let mut card = GlassLensDraw::base(pop.panel_rect, 14.0);
        if let Some((cx, cy)) = app.cursor_dip.filter(|_| !reduced) {
            card.light = (
                ((cx - (pop.panel_rect.x + pop.panel_rect.w * 0.5)) / (pop.panel_rect.w * 0.5).max(1.0)).clamp(-1.0, 1.0),
                ((cy - (pop.panel_rect.y + pop.panel_rect.h * 0.5)) / (pop.panel_rect.h * 0.5).max(1.0)).clamp(-1.0, 1.0),
            );
        }
        lenses.push(card);

        if let Some(btn) = pop.open_dir_btn {
            let hovered = app.hover == HitTarget::PopoverOpenDirButton
                || app.keyboard_focus == Some(HitTarget::PopoverOpenDirButton);
            let m = &app.popover_btn_motion;
            if !only_active_rows || hovered || m.pressure > 0.02 {
                let tx = if reduced { 0.0 } else { m.dx * 12.0 };
                let ty = if reduced { 0.0 } else { m.dy * 8.0 };
                let mut btn_lens = GlassLensDraw::button(shift_rect_xy(btn, tx, ty), 10.0);
                btn_lens.stretch = (m.sx, m.sy);
                btn_lens.power = m.pressure.max(if hovered { 0.22 } else { 0.04 });
                btn_lens.pulse = m.pulse;
                btn_lens.light = if reduced { (0.0, 0.0) } else { m.light };
                lenses.push(btn_lens);
            }
        }

        for row in &pop.rows {
            let hovered = app.hover == HitTarget::PopoverFileRow(row.index)
                || app.keyboard_focus == Some(HitTarget::PopoverFileRow(row.index));
            let k = popover_row_kinematics(app, row.index, hovered);
            if only_active_rows && !(hovered || k.power > 0.02) {
                continue;
            }
            let mut rl = GlassLensDraw::button(shift_rect_xy(inset_rect_f(row.rect, 0.0, 2.0), k.tx, k.ty), 10.0);
            rl.stretch = k.stretch;
            rl.power = k.power;
            rl.pulse = k.pulse;
            rl.light = k.light;
            lenses.push(rl);
        }
    }

    lenses
}

fn collect_context_menu_lenses(app: &AppState, menu: &ContextMenuState) -> Vec<GlassLensDraw> {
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
        if let Some(&r) = menu.item_rects.get(idx) {
            let mut item_lens = GlassLensDraw::tab(r, 8.0);
            item_lens.power = 0.28;
            lenses.push(item_lens);
        }
    }
    lenses
}

unsafe fn draw_glass_shadow(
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

/// 键盘焦点可视化外环（对齐青音 `:focus-visible`，2px 主题色描边 + 2px 外偏）。
unsafe fn draw_focus_ring(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    rect: D2D_RECT_F,
    radius: f32,
    palette: Palette,
    alpha: f32,
) {
    let ring = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: rect.left - 2.0,
            top: rect.top - 2.0,
            right: rect.right + 2.0,
            bottom: rect.bottom + 2.0,
        },
        radiusX: radius + 2.0,
        radiusY: radius + 2.0,
    };
    sb.set(with_alpha(palette.accent, 0.95 * alpha));
    ctx.DrawRoundedRectangle(&ring, &sb.as_brush, 2.0, None);
}

/// 完整多通道渲染入口：D2D 柔和投影 + D3D11 青音 2.0 真实折射透镜 + D2D 前景文字/图标/焦点环（自动兼容无背景降级）。
pub fn render_launcher_frame(
    dev: &DCompDevice,
    glass: Option<&QyinGlassRenderer>,
    app: &AppState,
    palette: Palette,
    text: &TextCache,
    bitmaps: &mut BitmapCache,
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
        return draw_launcher_single_pass(ctx, &sb, app, palette, text, bitmaps, panel_alpha, scrim_w);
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
        if app.layout.ambient.is_none() {
            draw_edge_scrim(ctx, app, palette, panel_alpha, scrim_w)?;
        }
        for lens in &base_lenses {
            draw_glass_shadow(ctx, &sb, lens, palette, panel_alpha);
        }
        ctx.EndDraw(None, None)?;

        // --- Pass 2: D3D11 Qyin Liquid Glass 2.0 Real Refraction Lenses ---
        glass.draw_lenses(dev, &base_lenses, app.glass_style, palette.is_light(), panel_alpha);

        // --- Pass 3: D2D Foreground Content (Icons, Text, Focus Rings) ---
        ctx.BeginDraw();
        if let Some(amb) = &app.layout.ambient {
            drawn_bitmaps += draw_ambient_view(ctx, &sb, app, amb, palette, text, bitmaps, panel_alpha, true);
        } else {
            draw_rail(ctx, &sb, app, palette, text, panel_alpha, true);
            if let Some(bar_rect) = app.layout.top_bar_rect {
                draw_top_bar(ctx, &sb, app, to_d2d_rect(bar_rect), palette, text, panel_alpha, true);
            } else if let Some(btn_rect) = app.layout.search_icon_rect {
                draw_search_icon_button(ctx, &sb, app, to_d2d_rect(btn_rect), palette, panel_alpha, true);
            }
            let clip = to_d2d_rect(app.layout.list_clip_rect);
            ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            drawn_bitmaps += draw_list_area(ctx, &sb, app, palette, text, bitmaps, panel_alpha, true);
            ctx.PopAxisAlignedClip();

            if let Some(pop) = &app.layout.popover {
                drawn_bitmaps += draw_popover(ctx, &sb, app, pop, palette, text, bitmaps, panel_alpha, true);
            }
            if let Some(ob) = &app.onboarding_layout {
                draw_onboarding_card(ctx, &sb, app, ob, palette, text, panel_alpha);
            }
        }

        if let Some(menu) = &app.context_menu {
            let menu_lenses = collect_context_menu_lenses(app, menu);
            if let Some(card_lens) = menu_lenses.first() {
                draw_glass_shadow(ctx, &sb, card_lens, palette, panel_alpha);
            }
            ctx.EndDraw(None, None)?;

            // --- Pass 4: D3D11 Topmost Context Menu Refraction ---
            glass.draw_lenses(dev, &menu_lenses, app.glass_style, palette.is_light(), panel_alpha);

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

unsafe fn draw_edge_scrim(
    ctx: &ID2D1DeviceContext,
    app: &AppState,
    palette: Palette,
    panel_alpha: f32,
    scrim_w: f32,
) -> windows::core::Result<()> {
    let stops = palette.scrim_stops(app.config.appearance.scrim_max_opacity, panel_alpha);
    let stop_collection = ID2D1RenderTarget::CreateGradientStopCollection(
        ctx,
        &stops,
        D2D1_GAMMA_2_2,
        D2D1_EXTEND_MODE_CLAMP,
    )?;
    let (grad_start, grad_end) = match app.side {
        PanelSide::Left => (
            D2D_POINT_2F { x: 0.0, y: 0.0 },
            D2D_POINT_2F { x: scrim_w, y: 0.0 },
        ),
        PanelSide::Right => (
            D2D_POINT_2F {
                x: app.width_dip,
                y: 0.0,
            },
            D2D_POINT_2F {
                x: (app.width_dip - scrim_w).max(0.0),
                y: 0.0,
            },
        ),
    };
    let scrim_brush = ctx.CreateLinearGradientBrush(
        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: grad_start,
            endPoint: grad_end,
        },
        None,
        &stop_collection,
    )?;
    ctx.FillRectangle(
        &D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: app.width_dip,
            bottom: app.height_dip,
        },
        &scrim_brush,
    );
    Ok(())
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

        draw_edge_scrim(ctx, app, palette, panel_alpha, scrim_w)?;
        draw_rail(ctx, sb, app, palette, text, eff_alpha, false);

        if let Some(bar_rect) = app.layout.top_bar_rect {
            draw_top_bar(ctx, sb, app, to_d2d_rect(bar_rect), palette, text, eff_alpha, false);
        } else if let Some(btn_rect) = app.layout.search_icon_rect {
            draw_search_icon_button(ctx, sb, app, to_d2d_rect(btn_rect), palette, eff_alpha, false);
        }

        let clip = to_d2d_rect(app.layout.list_clip_rect);
        ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        drawn_bitmaps += draw_list_area(ctx, sb, app, palette, text, bitmaps, eff_alpha, false);
        ctx.PopAxisAlignedClip();

        if let Some(pop) = &app.layout.popover {
            drawn_bitmaps += draw_popover(ctx, sb, app, pop, palette, text, bitmaps, eff_alpha, false);
        }

        if let Some(ob) = &app.onboarding_layout {
            draw_onboarding_card(ctx, sb, app, ob, palette, text, eff_alpha);
        }

        if let Some(menu) = &app.context_menu {
            draw_context_menu(ctx, sb, menu, app.cursor_dip, density, palette, text, eff_alpha, false);
        }

        ctx.EndDraw(None, None)?;
    }

    Ok(drawn_bitmaps)
}

/// 绘制壁纸欣赏模式：极简细体时钟、日期与置顶 ★ 常用软件（零背景遮罩，悬浮呈现轻盈液态玻璃胶囊）。
#[allow(clippy::too_many_arguments)]
unsafe fn draw_ambient_view(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    amb: &AmbientLayout,
    palette: Palette,
    text: &TextCache,
    bitmaps: &mut BitmapCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) -> usize {
    let mut drawn = 0usize;

    draw_text_with_shadow(
        ctx,
        sb,
        &app.ambient_time,
        &text.ambient_clock,
        to_d2d_rect(amb.clock_rect),
        with_alpha(palette.text_primary, panel_alpha),
        with_alpha(palette.text_shadow, panel_alpha),
    );

    draw_text_with_shadow(
        ctx,
        sb,
        &app.ambient_date,
        &text.ambient_date,
        to_d2d_rect(amb.date_rect),
        with_alpha(palette.text_secondary, panel_alpha),
        with_alpha(palette.text_shadow, panel_alpha),
    );

    if amb.rows.is_empty() {
        return 0;
    }

    sb.set(with_alpha(palette.accent, 0.55 * panel_alpha));
    ctx.FillRectangle(
        &D2D_RECT_F {
            left: amb.date_rect.x,
            top: amb.divider_y,
            right: amb.date_rect.x + 42.0,
            bottom: amb.divider_y + 1.5,
        },
        &sb.as_brush,
    );

    let apps = app.visible_apps();
    let dir = app.side.dir();
    let reduced = app.glass_style.reduce_motion;
    for (idx, row) in amb.rows.iter().enumerate() {
        let (row_a, slide) = app.entrance.row_motion(idx, dir);
        let alpha = (row_a * panel_alpha).clamp(0.0, 1.0);
        if alpha <= 0.01 {
            continue;
        }
        let Some(entry) = apps.iter().find(|a| a.id == row.id) else {
            continue;
        };

        let is_kb_focused = matches!(&app.keyboard_focus, Some(HitTarget::AppRow(id)) if id == &row.id);
        let is_hovered = is_kb_focused || matches!(&app.hover, HitTarget::AppRow(id) if id == &row.id);
        let k = row_spring_kinematics(app, &row.id, is_hovered);

        let pill_rect = to_d2d_rect(shift_rect_xy(inset_rect_f(row.rect, 0.0, 2.5), slide + k.tx, k.ty));
        let icon_rect = to_d2d_rect(shift_rect_xy(row.icon_rect, slide + k.tx, k.ty));
        let text_rect = to_d2d_rect(shift_rect_xy(row.text_rect, slide + k.tx, k.ty));

        let show_full = is_hovered || k.power > 0.02;
        draw_row_glass_by_density(
            ctx,
            sb,
            app.glass_style.density,
            use_d3d_glass,
            pill_rect,
            13.0,
            show_full,
            palette,
            alpha,
            app.cursor_dip,
        );
        if is_kb_focused {
            draw_focus_ring(ctx, sb, pill_rect, 13.0, palette, alpha);
        }

        let icon_scale = if reduced {
            1.0
        } else {
            k.glyph * if is_hovered { 1.04 } else { 1.0 }
        };
        if (icon_scale - 1.0).abs() > 0.002 {
            let (icx, icy) = rect_center(icon_rect);
            let xform = scale_around(icx, icy, icon_scale);
            ctx.SetTransform(&xform);
        }
        if draw_icon_or_badge(
            ctx,
            sb,
            bitmaps,
            entry.icon_path.as_deref(),
            &entry.letter,
            icon_rect,
            alpha,
            palette,
            text,
        ) {
            drawn += 1;
        }
        if (icon_scale - 1.0).abs() > 0.002 {
            let id = identity_matrix();
            ctx.SetTransform(&id);
        }
        draw_text_with_shadow(
            ctx,
            sb,
            &entry.name,
            &text.row_name,
            text_rect,
            with_alpha(palette.text_primary, alpha),
            with_alpha(palette.text_shadow, alpha),
        );
    }

    drawn
}

/// 绘制与整体液态玻璃风格高度统一的顶部胶囊（支持拼音实时搜索态与快捷键录制态）。
#[allow(clippy::too_many_arguments)]
unsafe fn draw_top_bar(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    rect: D2D_RECT_F,
    palette: Palette,
    text: &TextCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) {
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

    match &app.top_bar {
        TopBarMode::Search => {
            // 左侧极简矢量放大镜
            sb.set(with_alpha(palette.accent, panel_alpha));
            ctx.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: icon_cx - 1.5,
                        y: cy - 1.5,
                    },
                    radiusX: 5.0,
                    radiusY: 5.0,
                },
                &sb.as_brush,
                1.5,
                None,
            );
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: icon_cx + 2.2,
                    y: cy + 2.2,
                },
                D2D_POINT_2F {
                    x: icon_cx + 5.8,
                    y: cy + 5.8,
                },
                &sb.as_brush,
                1.6,
                None,
            );

            let input_rect = D2D_RECT_F {
                left: rect.left + 34.0,
                top: rect.top,
                right: rect.right - 46.0,
                bottom: rect.bottom,
            };
            if app.search_query.is_empty() {
                draw_text_with_shadow(
                    ctx,
                    sb,
                    "搜索应用 / 拼音首字母...",
                    &text.subtitle,
                    input_rect,
                    with_alpha(palette.text_secondary, panel_alpha),
                    with_alpha(palette.text_shadow, panel_alpha),
                );
            } else {
                let display = format!("{}|", app.search_query);
                draw_text_with_shadow(
                    ctx,
                    sb,
                    &display,
                    &text.row_name,
                    input_rect,
                    with_alpha(palette.text_primary, panel_alpha),
                    with_alpha(palette.text_shadow, panel_alpha),
                );
            }

            let hint_rect = D2D_RECT_F {
                left: rect.right - 44.0,
                top: rect.top,
                right: rect.right - 8.0,
                bottom: rect.bottom,
            };
            let hint_text = if app.search_query.is_empty() {
                "Esc".to_string()
            } else {
                format!("{} 项", app.visible_apps().len())
            };
            draw_text_plain(
                ctx,
                sb,
                &hint_text,
                &text.badge,
                hint_rect,
                with_alpha(palette.text_secondary, panel_alpha),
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
                None => ("按下新组合键 (如 Alt+Z)...", palette.text_primary),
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
                left: rect.right - 36.0,
                top: rect.top,
                right: rect.right - 6.0,
                bottom: rect.bottom,
            };
            draw_text_plain(
                ctx,
                sb,
                "Esc",
                &text.badge,
                esc_rect,
                with_alpha(palette.text_secondary, panel_alpha),
            );
        }
        TopBarMode::Hidden => {}
    }
}

/// 光学液态玻璃表面绘制原语：多层柔和投影 + 垂直透光玻璃主体 + 顶部镜面曲面高光 + 对角线菲涅尔亮边 + 光标追踪流光。
#[allow(clippy::too_many_arguments)]
unsafe fn draw_liquid_glass_surface(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    rect: D2D_RECT_F,
    radius: f32,
    top_color: D2D1_COLOR_F,
    bottom_color: D2D1_COLOR_F,
    palette: Palette,
    alpha: f32,
    elevated_shadow: bool,
    cursor_dip: Option<(f32, f32)>,
) {
    let w = (rect.right - rect.left).max(1.0);
    let h = (rect.bottom - rect.top).max(1.0);
    let rounded = D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    };

    // 1. 分层柔和外投影
    if elevated_shadow {
        let shadow_outer = D2D_RECT_F {
            left: rect.left - 3.5,
            top: rect.top + 3.5,
            right: rect.right + 3.5,
            bottom: rect.bottom + 10.0,
        };
        draw_pill(
            ctx,
            sb,
            shadow_outer,
            radius + 2.5,
            with_alpha(palette.menu_shadow, 0.50 * alpha),
            None,
        );
        let shadow_inner = D2D_RECT_F {
            left: rect.left - 1.0,
            top: rect.top + 1.5,
            right: rect.right + 1.0,
            bottom: rect.bottom + 4.5,
        };
        draw_pill(
            ctx,
            sb,
            shadow_inner,
            radius + 0.8,
            with_alpha(palette.menu_shadow, 0.78 * alpha),
            None,
        );
    } else {
        let soft_shadow = D2D_RECT_F {
            left: rect.left,
            top: rect.top + 1.5,
            right: rect.right,
            bottom: rect.bottom + 2.8,
        };
        draw_pill(
            ctx,
            sb,
            soft_shadow,
            radius,
            with_alpha(palette.menu_shadow, 0.34 * alpha),
            None,
        );
    }

    // 2. 光学垂直玻璃主体渐变
    let body_stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: with_alpha(top_color, alpha),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: with_alpha(bottom_color, alpha),
        },
    ];
    if let Ok(sc) = ID2D1RenderTarget::CreateGradientStopCollection(
        ctx,
        &body_stops,
        D2D1_GAMMA_2_2,
        D2D1_EXTEND_MODE_CLAMP,
    ) {
        if let Ok(brush) = ctx.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F {
                    x: rect.left,
                    y: rect.top,
                },
                endPoint: D2D_POINT_2F {
                    x: rect.left,
                    y: rect.bottom,
                },
            },
            None,
            &sc,
        ) {
            ctx.FillRoundedRectangle(&rounded, &brush);
        }
    }

    // 3. 顶部曲面液态镜面高光带（上半部平滑衰减）
    let sheen_stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: with_alpha(palette.glass_sheen, alpha),
        },
        D2D1_GRADIENT_STOP {
            position: 0.42,
            color: with_alpha(palette.glass_sheen, 0.22 * alpha),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: with_alpha(palette.glass_sheen, 0.0),
        },
    ];
    if let Ok(sc) = ID2D1RenderTarget::CreateGradientStopCollection(
        ctx,
        &sheen_stops,
        D2D1_GAMMA_2_2,
        D2D1_EXTEND_MODE_CLAMP,
    ) {
        if let Ok(brush) = ctx.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F {
                    x: rect.left,
                    y: rect.top,
                },
                endPoint: D2D_POINT_2F {
                    x: rect.left,
                    y: rect.top + h * 0.58,
                },
            },
            None,
            &sc,
        ) {
            ctx.FillRoundedRectangle(&rounded, &brush);
        }
    }

    // 4. 光标追踪局部表面反光（RadialGradientBrush 随光标流动）
    let near_cursor = cursor_near_rect(cursor_dip, rect, 48.0);
    if let Some((cx, cy)) = near_cursor {
        let glow_r = w.max(h).clamp(72.0, 175.0) * 0.65;
        let glow_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: with_alpha(palette.glass_cursor_glow, alpha),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: with_alpha(palette.glass_cursor_glow, 0.0),
            },
        ];
        if let Ok(sc) = ID2D1RenderTarget::CreateGradientStopCollection(
            ctx,
            &glow_stops,
            D2D1_GAMMA_2_2,
            D2D1_EXTEND_MODE_CLAMP,
        ) {
            if let Ok(rbrush) = ctx.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: D2D_POINT_2F { x: cx, y: cy },
                    gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                    radiusX: glow_r,
                    radiusY: glow_r,
                },
                None,
                &sc,
            ) {
                ctx.FillRoundedRectangle(&rounded, &rbrush);
            }
        }
    }

    // 5. 对角线菲涅尔折射亮边（左上亮白 -> 中段柔和 -> 右下微色光）
    let rim_stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: with_alpha(palette.glass_rim_bright, alpha),
        },
        D2D1_GRADIENT_STOP {
            position: 0.48,
            color: with_alpha(palette.pill_border, 0.72 * alpha),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: with_alpha(palette.glass_rim_soft, alpha),
        },
    ];
    if let Ok(sc) = ID2D1RenderTarget::CreateGradientStopCollection(
        ctx,
        &rim_stops,
        D2D1_GAMMA_2_2,
        D2D1_EXTEND_MODE_CLAMP,
    ) {
        if let Ok(brush) = ctx.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F {
                    x: rect.left,
                    y: rect.top,
                },
                endPoint: D2D_POINT_2F {
                    x: rect.right,
                    y: rect.bottom,
                },
            },
            None,
            &sc,
        ) {
            ctx.DrawRoundedRectangle(&rounded, &brush, 1.0, None);
        }
    }

    // 6. 光标追踪流动亮边（光标靠近边框时，该段玻璃边缘折射出流动镜面亮斑）
    if let Some((cx, cy)) = near_cursor {
        let rim_r = w.min(h).clamp(76.0, 140.0);
        let rim_glow_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: with_alpha(palette.glass_cursor_rim, alpha),
            },
            D2D1_GRADIENT_STOP {
                position: 0.45,
                color: with_alpha(palette.glass_cursor_rim, 0.30 * alpha),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: with_alpha(palette.glass_cursor_rim, 0.0),
            },
        ];
        if let Ok(sc) = ID2D1RenderTarget::CreateGradientStopCollection(
            ctx,
            &rim_glow_stops,
            D2D1_GAMMA_2_2,
            D2D1_EXTEND_MODE_CLAMP,
        ) {
            if let Ok(rbrush) = ctx.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: D2D_POINT_2F { x: cx, y: cy },
                    gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                    radiusX: rim_r,
                    radiusY: rim_r,
                },
                None,
                &sc,
            ) {
                ctx.DrawRoundedRectangle(&rounded, &rbrush, 1.35, None);
            }
        }
    }
}

/// 绘制液态玻璃悬停胶囊（用于应用行、文件夹行、浮层文件行及按钮）。
#[allow(clippy::too_many_arguments)]
unsafe fn draw_liquid_glass_pill(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    rect: D2D_RECT_F,
    radius: f32,
    palette: Palette,
    alpha: f32,
    cursor_dip: Option<(f32, f32)>,
) {
    draw_liquid_glass_surface(
        ctx,
        sb,
        rect,
        radius,
        palette.pill_fill_hover,
        palette.pill_fill,
        palette,
        alpha,
        false,
        cursor_dip,
    );
}

/// 矢量绘制双层液态玻璃文件夹图标，并按常见文件夹名自动匹配精致极简符号（彻底告别 `"目"` 占位字）。
unsafe fn draw_liquid_glass_folder_icon(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    rect: D2D_RECT_F,
    folder_name: &str,
    palette: Palette,
    alpha: f32,
) {
    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    let pad_x = w * 0.07;
    let pad_y = h * 0.11;
    let left = rect.left + pad_x;
    let right = rect.right - pad_x;
    let top = rect.top + pad_y;
    let bottom = rect.bottom - pad_y * 0.7;
    let fw = right - left;
    let fh = bottom - top;

    // 1. 柔和底投影
    let shadow_r = D2D_RECT_F {
        left: left + 0.5,
        top: top + fh * 0.28,
        right: right - 0.5,
        bottom: bottom + 1.8,
    };
    draw_pill(
        ctx,
        sb,
        shadow_r,
        fw * 0.22,
        with_alpha(palette.menu_shadow, 0.52 * alpha),
        None,
    );

    // 2. 背面文件夹页签 + 背板
    let tab_rect = D2D_RECT_F {
        left,
        top,
        right: left + fw * 0.48,
        bottom: top + fh * 0.34,
    };
    draw_pill(
        ctx,
        sb,
        tab_rect,
        fw * 0.14,
        with_alpha(palette.folder_back, alpha),
        None,
    );

    let back_rect = D2D_RECT_F {
        left,
        top: top + fh * 0.14,
        right,
        bottom: bottom - fh * 0.10,
    };
    draw_pill(
        ctx,
        sb,
        back_rect,
        fw * 0.18,
        with_alpha(palette.folder_back, alpha),
        None,
    );

    // 3. 夹层微白文件纸片（增加层次纵深）
    let sheet_rect = D2D_RECT_F {
        left: left + fw * 0.10,
        top: top + fh * 0.20,
        right: right - fw * 0.10,
        bottom: top + fh * 0.44,
    };
    draw_pill(
        ctx,
        sb,
        sheet_rect,
        fw * 0.08,
        with_alpha(palette.glass_rim_bright, 0.55 * alpha),
        None,
    );

    // 4. 半透明液态玻璃前盖（垂直渐变 + 顶部折痕亮线 + 菲涅尔描边）
    let front_rect = D2D_RECT_F {
        left,
        top: top + fh * 0.26,
        right,
        bottom,
    };
    let front_rounded = D2D1_ROUNDED_RECT {
        rect: front_rect,
        radiusX: fw * 0.20,
        radiusY: fw * 0.20,
    };
    let front_stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: with_alpha(palette.folder_front_top, alpha),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: with_alpha(palette.folder_front_bottom, alpha),
        },
    ];
    if let Ok(sc) = ID2D1RenderTarget::CreateGradientStopCollection(
        ctx,
        &front_stops,
        D2D1_GAMMA_2_2,
        D2D1_EXTEND_MODE_CLAMP,
    ) {
        if let Ok(brush) = ctx.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F {
                    x: front_rect.left,
                    y: front_rect.top,
                },
                endPoint: D2D_POINT_2F {
                    x: front_rect.left,
                    y: front_rect.bottom,
                },
            },
            None,
            &sc,
        ) {
            ctx.FillRoundedRectangle(&front_rounded, &brush);
        }
    }

    // 前盖玻璃描边
    sb.set(with_alpha(palette.glass_rim_bright, 0.72 * alpha));
    ctx.DrawRoundedRectangle(&front_rounded, &sb.as_brush, 0.9, None);

    // 前盖顶部高光折痕
    sb.set(with_alpha(palette.glass_rim_bright, 0.80 * alpha));
    ctx.DrawLine(
        D2D_POINT_2F {
            x: front_rect.left + fw * 0.16,
            y: front_rect.top + 1.2,
        },
        D2D_POINT_2F {
            x: front_rect.right - fw * 0.16,
            y: front_rect.top + 1.2,
        },
        &sb.as_brush,
        0.9,
        None,
    );

    // 5. 按常见目录名绘制精致极简矢量符号
    let cx = (front_rect.left + front_rect.right) * 0.5;
    let cy = (front_rect.top + front_rect.bottom) * 0.5 + 0.5;
    let lower = folder_name.to_lowercase();
    sb.set(with_alpha(palette.folder_glyph, alpha));

    if lower.contains("下载") || lower.contains("download") {
        // 向下箭头 + 底部托盘线
        ctx.DrawLine(
            D2D_POINT_2F { x: cx, y: cy - 4.2 },
            D2D_POINT_2F { x: cx, y: cy + 2.2 },
            &sb.as_brush,
            1.4,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 3.0,
                y: cy - 0.5,
            },
            D2D_POINT_2F { x: cx, y: cy + 2.5 },
            &sb.as_brush,
            1.4,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx + 3.0,
                y: cy - 0.5,
            },
            D2D_POINT_2F { x: cx, y: cy + 2.5 },
            &sb.as_brush,
            1.4,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 3.8,
                y: cy + 4.4,
            },
            D2D_POINT_2F {
                x: cx + 3.8,
                y: cy + 4.4,
            },
            &sb.as_brush,
            1.3,
            None,
        );
    } else if lower.contains("文档") || lower.contains("document") {
        // 三条错落文档线
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 4.2,
                y: cy - 2.6,
            },
            D2D_POINT_2F {
                x: cx + 4.2,
                y: cy - 2.6,
            },
            &sb.as_brush,
            1.3,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 4.2,
                y: cy + 0.2,
            },
            D2D_POINT_2F {
                x: cx + 4.2,
                y: cy + 0.2,
            },
            &sb.as_brush,
            1.3,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 4.2,
                y: cy + 3.0,
            },
            D2D_POINT_2F {
                x: cx + 1.4,
                y: cy + 3.0,
            },
            &sb.as_brush,
            1.3,
            None,
        );
    } else if lower.contains("图片") || lower.contains("picture") || lower.contains("photo") {
        // 极简山峰折线 + 太阳小圆
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 4.5,
                y: cy + 3.2,
            },
            D2D_POINT_2F {
                x: cx - 1.2,
                y: cy - 1.5,
            },
            &sb.as_brush,
            1.3,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 1.2,
                y: cy - 1.5,
            },
            D2D_POINT_2F {
                x: cx + 1.4,
                y: cy + 1.8,
            },
            &sb.as_brush,
            1.3,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx + 1.0,
                y: cy + 1.4,
            },
            D2D_POINT_2F {
                x: cx + 2.8,
                y: cy - 0.6,
            },
            &sb.as_brush,
            1.3,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx + 2.8,
                y: cy - 0.6,
            },
            D2D_POINT_2F {
                x: cx + 4.8,
                y: cy + 3.2,
            },
            &sb.as_brush,
            1.3,
            None,
        );
        ctx.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F {
                    x: cx + 3.2,
                    y: cy - 2.8,
                },
                radiusX: 1.2,
                radiusY: 1.2,
            },
            &sb.as_brush,
        );
    } else if lower.contains("视频") || lower.contains("video") {
        // 播放三角形轮廓
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 2.2,
                y: cy - 3.4,
            },
            D2D_POINT_2F {
                x: cx - 2.2,
                y: cy + 3.4,
            },
            &sb.as_brush,
            1.35,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 2.2,
                y: cy - 3.4,
            },
            D2D_POINT_2F { x: cx + 3.8, y: cy },
            &sb.as_brush,
            1.35,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: cx + 3.8, y: cy },
            D2D_POINT_2F {
                x: cx - 2.2,
                y: cy + 3.4,
            },
            &sb.as_brush,
            1.35,
            None,
        );
    } else if lower.contains("音乐") || lower.contains("music") {
        // 极简音符
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx + 1.2,
                y: cy - 3.4,
            },
            D2D_POINT_2F {
                x: cx + 1.2,
                y: cy + 2.4,
            },
            &sb.as_brush,
            1.35,
            None,
        );
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx + 1.2,
                y: cy - 3.4,
            },
            D2D_POINT_2F {
                x: cx + 4.2,
                y: cy - 2.2,
            },
            &sb.as_brush,
            1.35,
            None,
        );
        ctx.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F {
                    x: cx - 0.8,
                    y: cy + 2.5,
                },
                radiusX: 1.9,
                radiusY: 1.5,
            },
            &sb.as_brush,
        );
    } else {
        // 默认文件夹：极简玻璃光折条
        sb.set(with_alpha(palette.folder_glyph, 0.58 * alpha));
        ctx.DrawLine(
            D2D_POINT_2F {
                x: cx - 4.0,
                y: cy + 0.5,
            },
            D2D_POINT_2F {
                x: cx + 4.0,
                y: cy + 0.5,
            },
            &sb.as_brush,
            1.35,
            None,
        );
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_context_menu(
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

    // 组间细分隔线
    sb.set(with_alpha(palette.divider, panel_alpha));
    for &sep_y in &menu.separator_ys {
        ctx.FillRectangle(
            &D2D_RECT_F {
                left: card.left + 12.0,
                top: sep_y,
                right: card.right - 12.0,
                bottom: sep_y + 1.0,
            },
            &sb.as_brush,
        );
    }

    // 菜单项列表
    for (idx, (item, &rect)) in menu.items.iter().zip(menu.item_rects.iter()).enumerate() {
        let r = to_d2d_rect(rect);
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
}

unsafe fn draw_rail(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    palette: Palette,
    text: &TextCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) {
    let rail_cx_base = app.layout.rail_rect.x + app.layout.rail_rect.w * 0.5;
    let slot_h = app.layout.rail_slot_height.max(16.0);
    let tab_rect = to_d2d_rect(app.rail_tab_rect());

    if !use_d3d_glass {
        let base_rect = to_d2d_rect(inset_rect_f(app.layout.rail_rect, 4.0, 2.0));
        if app.glass_style.density == GlassDensity::Minimal {
            draw_pill(
                ctx,
                sb,
                base_rect,
                18.0,
                with_alpha(palette.pill_fill, panel_alpha * 0.42),
                Some(with_alpha(palette.pill_border, panel_alpha * 0.22)),
            );
            draw_pill(
                ctx,
                sb,
                tab_rect,
                12.0,
                with_alpha(palette.pill_fill_hover, panel_alpha * 0.90),
                Some(with_alpha(palette.accent, panel_alpha * 0.45)),
            );
        } else {
            draw_liquid_glass_surface(
                ctx,
                sb,
                base_rect,
                18.0,
                palette.glass_top,
                palette.glass_bottom,
                palette,
                panel_alpha * 0.85,
                true,
                app.cursor_dip,
            );
            draw_liquid_glass_pill(ctx, sb, tab_rect, 12.0, palette, panel_alpha, app.cursor_dip);
        }
    }

    if matches!(app.keyboard_focus, Some(HitTarget::RailSlot(_))) {
        draw_focus_ring(ctx, sb, tab_rect, 12.0, palette, panel_alpha);
    }

    for i in 0..RAIL_COUNT {
        let cx = rail_cx_base + clamp_rail_wave_offset(app.wave.offsets[i]);
        let cy = app.layout.rail_slot_centers[i];
        let raw_scale = 1.0 + (app.wave.scales[i] - 1.0) * 0.42;
        let is_active = i == app.active_slot;
        let scale = if is_active {
            raw_scale
                .max(if app.wave.is_scrubbing { 1.24 } else { 1.06 })
                .min(1.28)
        } else {
            raw_scale.clamp(1.0, 1.18)
        };
        let alpha = (app.wave.opacities[i] * panel_alpha).clamp(0.0, 1.0);

        let base_color = if is_active {
            palette.accent
        } else {
            palette.text_primary
        };
        let fg = with_alpha(base_color, if is_active { panel_alpha } else { alpha });
        let shadow = with_alpha(palette.text_shadow, alpha);

        let rect = D2D_RECT_F {
            left: cx - 16.0,
            top: cy - slot_h * 0.5 - 2.0,
            right: cx + 16.0,
            bottom: cy + slot_h * 0.5 + 2.0,
        };

        let xform = scale_around(cx, cy, scale);
        ctx.SetTransform(&xform);
        draw_text_with_shadow(ctx, sb, RAIL_LABELS[i], &text.rail_letter, rect, fg, shadow);
    }

    let id = identity_matrix();
    ctx.SetTransform(&id);
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_list_area(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    palette: Palette,
    text: &TextCache,
    bitmaps: &mut BitmapCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) -> usize {
    let mut drawn_bitmaps = 0usize;
    let apps = app.visible_apps();
    let folders = app.visible_folders();
    let dir = app.side.dir();

    if app.scanning && apps.is_empty() {
        let msg_rect = D2D_RECT_F {
            left: app.layout.list_clip_rect.x + 20.0,
            top: app.height_dip * 0.46,
            right: app.layout.list_clip_rect.x + 240.0,
            bottom: app.height_dip * 0.46 + 28.0,
        };
        draw_text_with_shadow(
            ctx,
            sb,
            "正在加载桌面图标...",
            &text.subtitle,
            msg_rect,
            with_alpha(palette.text_secondary, panel_alpha),
            with_alpha(palette.text_shadow, panel_alpha),
        );
        return 0;
    }

    if let Some(hdr) = app.layout.header_rect {
        let (row_a, slide) = app.entrance.row_motion(0, dir);
        let a = (row_a * panel_alpha).clamp(0.0, 1.0);
        let r = shift_rect(to_d2d_rect(hdr), slide);
        let is_preview = app.active_slot == 0 && !app.is_search_active() && app.snapshot.favorites.is_empty();
        let hdr_color = if is_preview {
            palette.text_secondary
        } else {
            palette.accent
        };
        draw_text_with_shadow(
            ctx,
            sb,
            app.home_header_label(),
            &text.group_header,
            r,
            with_alpha(hdr_color, a),
            with_alpha(palette.text_shadow, a),
        );
    }

    if let Some(div_y) = app.layout.divider_y {
        sb.set(with_alpha(palette.divider, panel_alpha));
        let line_x = app.layout.list_clip_rect.x + 24.0;
        ctx.FillRectangle(
            &D2D_RECT_F {
                left: line_x,
                top: div_y,
                right: line_x + 180.0,
                bottom: div_y + 1.0,
            },
            &sb.as_brush,
        );
    }

    if app.is_search_active() && apps.is_empty() && !app.search_query.is_empty() {
        let msg_rect = D2D_RECT_F {
            left: app.layout.list_clip_rect.x + 24.0,
            top: app.layout.list_clip_rect.y + 18.0,
            right: app.layout.list_clip_rect.x + 250.0,
            bottom: app.layout.list_clip_rect.y + 46.0,
        };
        draw_text_with_shadow(
            ctx,
            sb,
            "未找到匹配的应用",
            &text.subtitle,
            msg_rect,
            with_alpha(palette.text_secondary, panel_alpha),
            with_alpha(palette.text_shadow, panel_alpha),
        );
        return 0;
    }

    if !app.scanning && !app.is_search_active() && apps.is_empty() {
        let msg_x = app.layout.list_clip_rect.x + 24.0;
        let msg_r = msg_x + 240.0;
        let base_y = if let Some(first_row) = app.layout.rows.first() {
            (first_row.rect.y - 68.0).max(app.layout.list_clip_rect.y + 10.0)
        } else {
            app.height_dip * 0.44
        };
        draw_text_with_shadow(
            ctx,
            sb,
            "暂无可显示的应用",
            &text.row_name,
            D2D_RECT_F {
                left: msg_x,
                top: base_y,
                right: msg_r,
                bottom: base_y + 24.0,
            },
            with_alpha(palette.text_primary, panel_alpha * 0.90),
            with_alpha(palette.text_shadow, panel_alpha),
        );
        draw_text_with_shadow(
            ctx,
            sb,
            "右键托盘可切换为「应用模式」",
            &text.subtitle,
            D2D_RECT_F {
                left: msg_x,
                top: base_y + 26.0,
                right: msg_r,
                bottom: base_y + 46.0,
            },
            with_alpha(palette.text_secondary, panel_alpha),
            with_alpha(palette.text_shadow, panel_alpha),
        );
        draw_text_with_shadow(
            ctx,
            sb,
            "或右键此处手动添加快捷方式",
            &text.subtitle,
            D2D_RECT_F {
                left: msg_x,
                top: base_y + 46.0,
                right: msg_r,
                bottom: base_y + 66.0,
            },
            with_alpha(palette.text_secondary, panel_alpha),
            with_alpha(palette.text_shadow, panel_alpha),
        );
        if app.layout.rows.is_empty() {
            return 0;
        }
    }

    let reduced = app.glass_style.reduce_motion;
    for (idx, row) in app.layout.rows.iter().enumerate() {
        let (row_a, slide) = app.entrance.row_motion(idx, dir);
        let alpha = (row_a * panel_alpha).clamp(0.0, 1.0);
        if alpha <= 0.01 {
            continue;
        }

        let is_active_folder =
            row.is_folder && app.open_folder_id.as_deref() == Some(row.id.as_str());
        let is_search_sel = app.is_search_active() && !row.is_folder && idx == app.search_selected;
        let is_kb_focused = match &app.keyboard_focus {
            Some(HitTarget::AppRow(id)) => !row.is_folder && id == &row.id,
            Some(HitTarget::FolderRow(id)) => row.is_folder && id == &row.id,
            _ => false,
        };
        let is_hovered = is_active_folder
            || is_search_sel
            || is_kb_focused
            || match &app.hover {
                HitTarget::AppRow(id) => !row.is_folder && id == &row.id,
                HitTarget::FolderRow(id) => row.is_folder && id == &row.id,
                _ => false,
            };

        let k = row_spring_kinematics(app, &row.id, is_hovered);
        let pill_rect = to_d2d_rect(shift_rect_xy(inset_rect_f(row.rect, 0.0, 2.5), slide + k.tx, k.ty));
        let row_rect = to_d2d_rect(shift_rect_xy(row.rect, slide + k.tx, k.ty));
        let icon_rect = to_d2d_rect(shift_rect_xy(row.icon_rect, slide + k.tx, k.ty));
        let text_rect = to_d2d_rect(shift_rect_xy(row.text_rect, slide + k.tx, k.ty));

        let show_full = is_hovered || k.power > 0.02;
        draw_row_glass_by_density(
            ctx,
            sb,
            app.glass_style.density,
            use_d3d_glass,
            pill_rect,
            13.0,
            show_full,
            palette,
            alpha,
            app.cursor_dip,
        );
        if is_search_sel {
            let bar = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: pill_rect.left + 3.0,
                    top: pill_rect.top + 8.0,
                    right: pill_rect.left + 6.0,
                    bottom: pill_rect.bottom - 8.0,
                },
                radiusX: 1.5,
                radiusY: 1.5,
            };
            sb.set(with_alpha(palette.accent, alpha));
            ctx.FillRoundedRectangle(&bar, &sb.as_brush);
        }
        if is_kb_focused {
            draw_focus_ring(ctx, sb, pill_rect, 13.0, palette, alpha);
        }

        let icon_scale = if reduced {
            1.0
        } else {
            k.glyph * if is_hovered { 1.04 } else { 1.0 }
        };

        if row.is_folder {
            if let Some(folder) = folders.iter().find(|f| f.id == row.id) {
                if (icon_scale - 1.0).abs() > 0.002 {
                    let (icx, icy) = rect_center(icon_rect);
                    let xform = scale_around(icx, icy, icon_scale);
                    ctx.SetTransform(&xform);
                }
                draw_liquid_glass_folder_icon(ctx, sb, icon_rect, &folder.name, palette, alpha);
                if (icon_scale - 1.0).abs() > 0.002 {
                    let id = identity_matrix();
                    ctx.SetTransform(&id);
                }
                draw_text_with_shadow(
                    ctx,
                    sb,
                    &folder.name,
                    &text.row_name,
                    text_rect,
                    with_alpha(palette.text_primary, alpha),
                    with_alpha(palette.text_shadow, alpha),
                );
                let chevron_rect = D2D_RECT_F {
                    left: row_rect.right - 22.0,
                    top: row_rect.top,
                    right: row_rect.right - 6.0,
                    bottom: row_rect.bottom,
                };
                draw_text_with_shadow(
                    ctx,
                    sb,
                    if app.side == PanelSide::Right { "◂" } else { "▸" },
                    &text.badge,
                    chevron_rect,
                    with_alpha(palette.text_secondary, alpha),
                    with_alpha(palette.text_shadow, alpha),
                );
            }
        } else if let Some(entry) = apps.iter().find(|a| a.id == row.id) {
            if (icon_scale - 1.0).abs() > 0.002 {
                let (icx, icy) = rect_center(icon_rect);
                let xform = scale_around(icx, icy, icon_scale);
                ctx.SetTransform(&xform);
            }
            if draw_icon_or_badge(
                ctx,
                sb,
                bitmaps,
                entry.icon_path.as_deref(),
                &entry.letter,
                icon_rect,
                alpha,
                palette,
                text,
            ) {
                drawn_bitmaps += 1;
            }
            if (icon_scale - 1.0).abs() > 0.002 {
                let id = identity_matrix();
                ctx.SetTransform(&id);
            }
            draw_text_with_shadow(
                ctx,
                sb,
                &entry.name,
                &text.row_name,
                text_rect,
                with_alpha(palette.text_primary, alpha),
                with_alpha(palette.text_shadow, alpha),
            );
        }
    }

    drawn_bitmaps
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_popover(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    app: &AppState,
    pop: &PopoverLayout,
    palette: Palette,
    text: &TextCache,
    bitmaps: &mut BitmapCache,
    panel_alpha: f32,
    use_d3d_glass: bool,
) -> usize {
    let mut drawn = 0usize;
    let card_rect = to_d2d_rect(pop.panel_rect);
    let reduced = app.glass_style.reduce_motion;

    if !use_d3d_glass {
        if app.glass_style.density == GlassDensity::Minimal {
            draw_minimal_surface(ctx, sb, card_rect, 14.0, palette.menu_top, palette, panel_alpha);
        } else {
            draw_liquid_glass_surface(
                ctx,
                sb,
                card_rect,
                14.0,
                palette.glass_top,
                palette.glass_bottom,
                palette,
                panel_alpha,
                true,
                app.cursor_dip,
            );
        }
    }

    let title = app
        .open_folder_spec()
        .map(|f| f.name.as_str())
        .unwrap_or("文件夹");
    draw_text_with_shadow(
        ctx,
        sb,
        title,
        &text.group_header,
        to_d2d_rect(pop.title_rect),
        with_alpha(palette.text_primary, panel_alpha),
        with_alpha(palette.text_shadow, panel_alpha),
    );

    if let Some(btn) = pop.open_dir_btn {
        let m = &app.popover_btn_motion;
        let tx = if reduced { 0.0 } else { m.dx * 12.0 };
        let ty = if reduced { 0.0 } else { m.dy * 8.0 };
        let btn_rect = to_d2d_rect(shift_rect_xy(btn, tx, ty));
        let kb_focused = app.keyboard_focus == Some(HitTarget::PopoverOpenDirButton);
        let hovered = kb_focused || app.hover == HitTarget::PopoverOpenDirButton;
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
            "打开文件夹",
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

    if app.popover_loading {
        draw_text_with_shadow(
            ctx,
            sb,
            "正在读取目录内容...",
            &text.subtitle,
            D2D_RECT_F {
                left: card_rect.left + 16.0,
                top: pop.divider_y + 12.0,
                right: card_rect.right - 16.0,
                bottom: pop.divider_y + 40.0,
            },
            with_alpha(palette.text_secondary, panel_alpha),
            with_alpha(palette.text_shadow, panel_alpha),
        );
        return 0;
    }

    if pop.rows.is_empty() {
        draw_text_with_shadow(
            ctx,
            sb,
            "此文件夹暂无可展示项目",
            &text.subtitle,
            D2D_RECT_F {
                left: card_rect.left + 16.0,
                top: pop.divider_y + 12.0,
                right: card_rect.right - 16.0,
                bottom: pop.divider_y + 40.0,
            },
            with_alpha(palette.text_secondary, panel_alpha),
            with_alpha(palette.text_shadow, panel_alpha),
        );
        return 0;
    }

    for row in &pop.rows {
        let Some(item) = app.popover_items.get(row.index) else {
            continue;
        };
        let kb_focused = app.keyboard_focus == Some(HitTarget::PopoverFileRow(row.index));
        let hovered = kb_focused || app.hover == HitTarget::PopoverFileRow(row.index);
        let k = popover_row_kinematics(app, row.index, hovered);
        let pill_rect = to_d2d_rect(shift_rect_xy(inset_rect_f(row.rect, 0.0, 2.0), k.tx, k.ty));
        let icon_rect = to_d2d_rect(shift_rect_xy(row.icon_rect, k.tx, k.ty));
        let text_rect = to_d2d_rect(shift_rect_xy(row.text_rect, k.tx, k.ty));

        let show_full = hovered || k.power > 0.02;
        draw_row_glass_by_density(
            ctx,
            sb,
            app.glass_style.density,
            use_d3d_glass,
            pill_rect,
            10.0,
            show_full,
            palette,
            panel_alpha,
            app.cursor_dip,
        );
        if kb_focused {
            draw_focus_ring(ctx, sb, pill_rect, 10.0, palette, panel_alpha);
        }

        let icon_scale = if reduced {
            1.0
        } else {
            k.glyph * if hovered { 1.04 } else { 1.0 }
        };
        if (icon_scale - 1.0).abs() > 0.002 {
            let (icx, icy) = rect_center(icon_rect);
            let xform = scale_around(icx, icy, icon_scale);
            ctx.SetTransform(&xform);
        }
        if item.is_dir && item.icon_path.is_none() {
            draw_liquid_glass_folder_icon(ctx, sb, icon_rect, &item.name, palette, panel_alpha);
        } else if draw_icon_or_badge(
            ctx,
            sb,
            bitmaps,
            item.icon_path.as_deref(),
            if item.is_dir { "目" } else { "文" },
            icon_rect,
            panel_alpha,
            palette,
            text,
        ) {
            drawn += 1;
        }
        if (icon_scale - 1.0).abs() > 0.002 {
            let id = identity_matrix();
            ctx.SetTransform(&id);
        }

        draw_text_with_shadow(
            ctx,
            sb,
            &item.name,
            &text.row_name,
            text_rect,
            with_alpha(palette.text_primary, panel_alpha),
            with_alpha(palette.text_shadow, panel_alpha),
        );
    }

    drawn
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_icon_or_badge(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    bitmaps: &mut BitmapCache,
    icon_path: Option<&str>,
    fallback: &str,
    icon_rect: D2D_RECT_F,
    alpha: f32,
    palette: Palette,
    text: &TextCache,
) -> bool {
    if let Some(path) = icon_path {
        if let Some(bmp) = bitmaps.get_or_load(ctx, path) {
            ctx.DrawBitmap(
                bmp,
                Some(&icon_rect),
                alpha,
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                None,
                None,
            );
            return true;
        }
    }
    draw_pill(
        ctx,
        sb,
        icon_rect,
        7.0,
        with_alpha(palette.pill_fill, alpha),
        Some(with_alpha(palette.pill_border, alpha)),
    );
    draw_text_with_shadow(
        ctx,
        sb,
        fallback,
        &text.badge,
        icon_rect,
        with_alpha(palette.text_secondary, alpha),
        with_alpha(palette.text_shadow, alpha),
    );
    false
}

/// 常规展开态顶部极简放大镜搜索按钮（低存在感，点击后进入可输入搜索态）。
#[allow(clippy::too_many_arguments)]
unsafe fn draw_search_icon_button(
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

/// 首次运行轻量无焦点欢迎引导卡片（纯简体中文、复用 Direct2D、不修改系统桌面图标）。
#[allow(clippy::too_many_arguments)]
unsafe fn draw_onboarding_card(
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

unsafe fn draw_minimal_surface(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    rect: D2D_RECT_F,
    radius: f32,
    fill: D2D1_COLOR_F,
    palette: Palette,
    alpha: f32,
) {
    draw_pill(
        ctx,
        sb,
        rect,
        radius,
        with_alpha(fill, alpha * 0.86),
        Some(with_alpha(palette.pill_border, alpha * 0.34)),
    );
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_row_glass_by_density(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    density: GlassDensity,
    use_d3d_glass: bool,
    pill_rect: D2D_RECT_F,
    radius: f32,
    show_full: bool,
    palette: Palette,
    alpha: f32,
    cursor_dip: Option<(f32, f32)>,
) {
    match density {
        GlassDensity::Minimal => {
            if show_full {
                draw_pill(
                    ctx,
                    sb,
                    pill_rect,
                    radius,
                    with_alpha(palette.pill_fill_hover, alpha * 0.85),
                    Some(with_alpha(palette.pill_border, alpha * 0.42)),
                );
            }
        }
        GlassDensity::Balanced => {
            if !show_full {
                draw_pill(
                    ctx,
                    sb,
                    pill_rect,
                    radius,
                    with_alpha(palette.pill_fill, alpha * 0.28),
                    Some(with_alpha(palette.pill_border, alpha * 0.16)),
                );
            } else if !use_d3d_glass {
                draw_liquid_glass_pill(ctx, sb, pill_rect, radius, palette, alpha, cursor_dip);
            }
        }
        GlassDensity::Crystal => {
            if !use_d3d_glass {
                draw_liquid_glass_pill(ctx, sb, pill_rect, radius, palette, alpha, cursor_dip);
            }
        }
    }
}

unsafe fn draw_pill(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    rect: D2D_RECT_F,
    radius: f32,
    fill: D2D1_COLOR_F,
    border: Option<D2D1_COLOR_F>,
) {
    let rounded = D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    };
    sb.set(fill);
    ctx.FillRoundedRectangle(&rounded, &sb.as_brush);
    if let Some(b) = border {
        sb.set(b);
        ctx.DrawRoundedRectangle(&rounded, &sb.as_brush, 1.0, None);
    }
}

unsafe fn draw_text_plain(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    content: &str,
    format: &IDWriteTextFormat,
    rect: D2D_RECT_F,
    fg: D2D1_COLOR_F,
) {
    let wide: Vec<u16> = content.encode_utf16().collect();
    sb.set(fg);
    ctx.DrawText(
        &wide,
        format,
        &rect,
        &sb.as_brush,
        D2D1_DRAW_TEXT_OPTIONS_NONE,
        DWRITE_MEASURING_MODE_NATURAL,
    );
}

unsafe fn draw_text_with_shadow(
    ctx: &ID2D1DeviceContext,
    sb: &SharedBrush,
    content: &str,
    format: &IDWriteTextFormat,
    rect: D2D_RECT_F,
    fg: D2D1_COLOR_F,
    shadow: D2D1_COLOR_F,
) {
    let wide: Vec<u16> = content.encode_utf16().collect();
    let shadow_rect = D2D_RECT_F {
        left: rect.left,
        top: rect.top + 1.0,
        right: rect.right,
        bottom: rect.bottom + 1.0,
    };
    sb.set(shadow);
    ctx.DrawText(
        &wide,
        format,
        &shadow_rect,
        &sb.as_brush,
        D2D1_DRAW_TEXT_OPTIONS_NONE,
        DWRITE_MEASURING_MODE_NATURAL,
    );
    sb.set(fg);
    ctx.DrawText(
        &wide,
        format,
        &rect,
        &sb.as_brush,
        D2D1_DRAW_TEXT_OPTIONS_NONE,
        DWRITE_MEASURING_MODE_NATURAL,
    );
}

fn shift_rect(r: D2D_RECT_F, dx: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.left + dx,
        top: r.top,
        right: r.right + dx,
        bottom: r.bottom,
    }
}
