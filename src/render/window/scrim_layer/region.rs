use crate::app::AppState;
use crate::core::model::RectF;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, DeleteObject, SetWindowRgn, HRGN, RGN_OR,
};

struct RegionGuard(HRGN);

impl Drop for RegionGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 临时子 HRGN 仅在合并完成前由当前栈帧独占，未移交给系统。
            unsafe {
                let _ = DeleteObject(self.0);
            }
        }
    }
}

fn clip_rect(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> Option<(i32, i32, i32, i32)> {
    let l = a.0.max(b.0);
    let t = a.1.max(b.1);
    let r = a.2.min(b.2);
    let bt = a.3.min(b.3);
    (r > l && bt > t).then_some((l, t, r, bt))
}

fn expand_and_clip(
    rect: RectF,
    pad_x_dip: f32,
    pad_y_dip: f32,
    scale: f32,
    clip: (i32, i32, i32, i32),
) -> Option<(i32, i32, i32, i32)> {
    let raw = (
        ((rect.x - pad_x_dip) * scale).floor() as i32,
        ((rect.y - pad_y_dip) * scale).floor() as i32,
        ((rect.x + rect.w + pad_x_dip) * scale).ceil() as i32,
        ((rect.y + rect.h + pad_y_dip) * scale).ceil() as i32,
    );
    clip_rect(raw, clip)
}

/// 仅收集当前实际绘制的控件区域（含波浪/投影留白），并裁剪到窗口与工作区内以穿透标题栏、空白区与任务栏托盘。
pub(in crate::render::window) fn compute_interactive_rects_px(
    app: &AppState,
    dpi: f32,
    win_w_px: i32,
    win_h_px: i32,
    work_clip_local: (i32, i32, i32, i32),
) -> Vec<(i32, i32, i32, i32)> {
    let Some(global_clip) = clip_rect((0, 0, win_w_px, win_h_px), work_clip_local) else {
        return Vec::new();
    };
    let scale = dpi.max(96.0) / 96.0;
    let mut out = Vec::new();
    let push = |out: &mut Vec<(i32, i32, i32, i32)>, r: RectF, px: f32, py: f32, clip| {
        if let Some(rc) = expand_and_clip(r, px, py, scale, clip) {
            out.push(rc);
        }
    };

    if let Some(amb) = &app.layout.ambient {
        push(&mut out, amb.clock_rect, 12.0, 12.0, global_clip);
        push(&mut out, amb.date_rect, 12.0, 12.0, global_clip);
        for row in &amb.rows {
            push(&mut out, row.rect, 12.0, 12.0, global_clip);
        }
        return out;
    }

    push(&mut out, app.layout.rail_rect, 12.0, 10.0, global_clip);
    if let Some(bar) = app.layout.top_bar_rect {
        push(&mut out, bar, 10.0, 10.0, global_clip);
    } else {
        if let Some(icon) = app.layout.search_icon_rect {
            push(&mut out, icon, 10.0, 10.0, global_clip);
        }
        if let Some(pin) = app.layout.pin_icon_rect {
            push(&mut out, pin, 10.0, 10.0, global_clip);
        }
    }
    if let Some(music) = app.layout.music_strip_rect {
        push(&mut out, music, 6.0, 6.0, global_clip);
    }

    if let Some(list_clip) = expand_and_clip(app.layout.list_clip_rect, 10.0, 10.0, scale, global_clip)
    {
        if let Some(header) = app.layout.header_rect {
            push(&mut out, header, 8.0, 8.0, list_clip);
        }
        for row in &app.layout.rows {
            push(&mut out, row.rect, 12.0, 8.0, list_clip);
        }
    }
    if let Some(empty) = app.layout.empty_state_rect {
        push(&mut out, empty, 10.0, 10.0, global_clip);
    }

    if let Some(pop) = &app.layout.popover {
        push(&mut out, pop.panel_rect, 14.0, 14.0, global_clip);
    }
    if let Some(ob) = &app.onboarding_layout {
        push(&mut out, ob.card_rect, 14.0, 14.0, global_clip);
    }
    if let Some(help) = &app.shortcut_help_layout {
        push(&mut out, help.card_rect, 14.0, 14.0, global_clip);
    }
    if let Some(menu) = &app.context_menu {
        push(&mut out, menu.panel_rect, 14.0, 14.0, global_clip);
    }
    out
}

/// 在交互区域基础上，仅在 Toast 可见期间补充其可见渲染区域给 `SetWindowRgn`，
/// 避免 Toast 被窗口裁剪，同时保持 `compute_interactive_rects_px` 与 `edge_watcher` 穿透语义不变。
pub(in crate::render::window) fn compute_window_region_rects_px(
    app: &AppState,
    interactive: &[(i32, i32, i32, i32)],
    dpi: f32,
    win_w_px: i32,
    win_h_px: i32,
    work_clip_local: (i32, i32, i32, i32),
) -> Vec<(i32, i32, i32, i32)> {
    let mut out = interactive.to_vec();
    if let (Some(toast), Some(tr)) = (&app.toast, app.toast_rect()) {
        if toast.alpha(app.glass_style.reduce_motion) > 0.01 {
            if let Some(global_clip) = clip_rect((0, 0, win_w_px, win_h_px), work_clip_local) {
                let scale = dpi.max(96.0) / 96.0;
                if let Some(rc) = expand_and_clip(tr, 10.0, 10.0, scale, global_clip) {
                    out.push(rc);
                }
            }
        }
    }
    if let Some(global_clip) = clip_rect((0, 0, win_w_px, win_h_px), work_clip_local) {
        let scale = dpi.max(96.0) / 96.0;
        if let Some(bubble) = app.rail_bubble_rect() {
            if let Some(rc) = expand_and_clip(bubble, 8.0, 10.0, scale, global_clip) {
                out.push(rc);
            }
        }
        if let Some(cue) = app.list_scroll_cue_rect() {
            if let Some(rc) = expand_and_clip(cue, 2.0, 2.0, scale, global_clip) {
                out.push(rc);
            }
        }
        if let Some(music) = app.layout.music_strip_rect {
            if let Some(rc) = expand_and_clip(music, 6.0, 6.0, scale, global_clip) {
                out.push(rc);
            }
        }
    }
    out
}

/// 将交互矩形列表设为窗口区域；严格遵循 `SetWindowRgn` 所有权规则（成功归系统，失败自行释放）。
pub(in crate::render::window) fn apply_window_region(hwnd: HWND, rects: &[(i32, i32, i32, i32)]) {
    // SAFETY: 临时子 HRGN 由 RegionGuard 在合并后立即释放；combined 仅在 SetWindowRgn 返回 0 时释放。
    unsafe {
        let Some(&(l0, t0, r0, b0)) = rects.first() else {
            let empty = CreateRectRgn(0, 0, 0, 0);
            if !empty.is_invalid() && SetWindowRgn(hwnd, empty, true) == 0 {
                let _ = DeleteObject(empty);
            }
            return;
        };
        let combined = CreateRectRgn(l0, t0, r0, b0);
        if combined.is_invalid() {
            return;
        }
        for &(l, t, r, b) in &rects[1..] {
            let part = RegionGuard(CreateRectRgn(l, t, r, b));
            if !part.0.is_invalid() {
                let _ = CombineRgn(combined, combined, part.0, RGN_OR);
            }
        }
        if SetWindowRgn(hwnd, combined, true) == 0 {
            let _ = DeleteObject(combined);
        }
    }
}
