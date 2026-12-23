use crate::app::AppState;
use crate::core::layout::PanelSide;
use crate::core::model::RectF;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{copy_nonoverlapping, null_mut};
use windows::core::w;
use windows::Win32::Foundation::{
    GetLastError, COLORREF, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, SIZE,
    WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateCompatibleDC, CreateDIBSection, CreateRectRgn, DeleteDC, DeleteObject,
    SelectObject, SetWindowRgn, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, HRGN, RGN_OR,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, IsWindow, RegisterClassExW, SetWindowPos,
    ShowWindow, UpdateLayeredWindow, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SW_HIDE, ULW_ALPHA, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

unsafe extern "system" fn scrim_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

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

/// 底层纯视觉羽化幕窗口：仅通过 UpdateLayeredWindow 绘制水平渐变暗幕，始终完全鼠标穿透。
pub(super) struct ScrimOverlay {
    hwnd: HWND,
    mem_dc: HDC,
    dib: HBITMAP,
    dib_bits: *mut u8,
    old_obj: HGDIOBJ,
    dib_size: (u32, u32),
    last_side: PanelSide,
    last_rgb: (u8, u8, u8),
    last_max_opacity_bits: u32,
    last_pos: (i32, i32),
    last_const_alpha: u8,
    uploaded: bool,
    visible: bool,
}

impl ScrimOverlay {
    pub(super) fn new() -> Result<Self, String> {
        // SAFETY: 在主 UI 线程注册轻量独立窗口类（DefWindowProcW），不与主窗口共用 wnd_proc。
        unsafe {
            let hinstance =
                GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW 失败: {e}"))?;
            let class_name = w!("EdgeWaveScrimOverlay");
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(scrim_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            if RegisterClassExW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err("RegisterClassExW(EdgeWaveScrimOverlay) 失败".to_string());
            }

            // 严禁添加 WS_EX_NOREDIRECTIONBITMAP，确保 UpdateLayeredWindow 正常合成。
            let ex_style = WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOOLWINDOW
                | WS_EX_TOPMOST
                | WS_EX_NOACTIVATE;
            let hwnd = CreateWindowExW(
                ex_style,
                class_name,
                w!("EdgeWaveScrim"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                hinstance,
                None,
            )
            .map_err(|e| format!("CreateWindowExW(EdgeWaveScrimOverlay) 失败: {e}"))?;

            let mem_dc = CreateCompatibleDC(HDC::default());
            if mem_dc.is_invalid() {
                let _ = DestroyWindow(hwnd);
                return Err("CreateCompatibleDC 失败".to_string());
            }

            Ok(Self {
                hwnd,
                mem_dc,
                dib: HBITMAP::default(),
                dib_bits: null_mut(),
                old_obj: HGDIOBJ::default(),
                dib_size: (0, 0),
                last_side: PanelSide::Left,
                last_rgb: (0, 0, 0),
                last_max_opacity_bits: 0,
                last_pos: (0, 0),
                last_const_alpha: 0,
                uploaded: false,
                visible: false,
            })
        }
    }

    pub(super) fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub(super) fn is_visible(&self) -> bool {
        self.visible
    }

    pub(super) fn hide(&mut self) {
        if self.visible {
            // SAFETY: 隐藏羽化幕窗口，不改变焦点与主窗口状态。
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
    }

    /// 彻底收起并释放羽化幕 DIB 后备位图（保留 `hide()` 给临时隐藏抓屏回退路径，避免无谓重建）。
    pub(super) fn hide_and_release(&mut self) {
        self.hide();
        self.release_dib();
    }

    fn release_dib(&mut self) {
        // SAFETY: 选回旧 GDI 对象后再释放当前 DIB 位图，避免句柄泄漏。
        unsafe {
            if !self.dib.is_invalid() {
                if !self.old_obj.is_invalid() {
                    let _ = SelectObject(self.mem_dc, self.old_obj);
                    self.old_obj = HGDIOBJ::default();
                }
                let _ = DeleteObject(self.dib);
                self.dib = HBITMAP::default();
            }
        }
        self.dib_bits = null_mut();
        self.dib_size = (0, 0);
        self.uploaded = false;
    }

    fn ensure_dib(&mut self, w: u32, h: u32) -> Result<bool, String> {
        if !self.dib.is_invalid() && self.dib_size == (w, h) {
            return Ok(false);
        }
        self.release_dib();

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = null_mut();
        // SAFETY: CreateDIBSection 创建 top-down 32-bit BGRA 位图，像素缓冲生命周期随 HBITMAP 保持有效。
        unsafe {
            let bmp = CreateDIBSection(self.mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(|e| format!("CreateDIBSection 失败: {e}"))?;
            if bmp.is_invalid() || bits.is_null() {
                if !bmp.is_invalid() {
                    let _ = DeleteObject(bmp);
                }
                return Err("CreateDIBSection 返回空位图".to_string());
            }
            let old = SelectObject(self.mem_dc, bmp);
            self.dib = bmp;
            self.dib_bits = bits.cast::<u8>();
            self.old_obj = old;
            self.dib_size = (w, h);
        }
        Ok(true)
    }

    fn fill_gradient(&mut self, w: u32, h: u32, side: PanelSide, rgb: (u8, u8, u8), max_op: f32) {
        if self.dib_bits.is_null() || w == 0 || h == 0 {
            return;
        }
        let row_bytes = (w as usize) * 4;
        // SAFETY: dib_bits 由 CreateDIBSection 按 w * h * 4 字节分配且当前仍然有效。
        unsafe {
            let first_row = std::slice::from_raw_parts_mut(self.dib_bits, row_bytes);
            fill_scrim_row_bgra(first_row, w, side, rgb, max_op);
            for y in 1..(h as usize) {
                let dst = self.dib_bits.add(y * row_bytes);
                copy_nonoverlapping(self.dib_bits, dst, row_bytes);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn sync(
        &mut self,
        anchor_hwnd: HWND,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
        side: PanelSide,
        scrim_rgb: (u8, u8, u8),
        max_opacity: f32,
        panel_alpha: f32,
    ) {
        if w == 0 || h == 0 || panel_alpha <= 0.002 {
            self.hide();
            return;
        }
        let recreated = match self.ensure_dib(w, h) {
            Ok(flag) => flag,
            Err(_) => {
                self.hide();
                return;
            }
        };
        let max_bits = max_opacity.to_bits();
        let style_changed = self.last_side != side
            || self.last_rgb != scrim_rgb
            || self.last_max_opacity_bits != max_bits;
        if recreated || style_changed {
            self.fill_gradient(w, h, side, scrim_rgb, max_opacity);
            self.last_side = side;
            self.last_rgb = scrim_rgb;
            self.last_max_opacity_bits = max_bits;
        }

        let const_alpha = (panel_alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: const_alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let need_full = recreated || style_changed || !self.uploaded || self.last_pos != (x, y);

        // SAFETY: 所有指针与句柄在 UpdateLayeredWindow/SetWindowPos 调用期间有效；
        // hWndInsertAfter = anchor_hwnd 保证羽化幕严格贴在主窗口正下方且不抢焦点。
        unsafe {
            let ok = if need_full {
                let pt_dst = POINT { x, y };
                let size = SIZE {
                    cx: w as i32,
                    cy: h as i32,
                };
                let pt_src = POINT { x: 0, y: 0 };
                UpdateLayeredWindow(
                    self.hwnd,
                    HDC::default(),
                    Some(&pt_dst),
                    Some(&size),
                    self.mem_dc,
                    Some(&pt_src),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                )
                .is_ok()
            } else if self.last_const_alpha != const_alpha {
                UpdateLayeredWindow(
                    self.hwnd,
                    HDC::default(),
                    None,
                    None,
                    HDC::default(),
                    None,
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                )
                .is_ok()
            } else {
                true
            };
            if !ok {
                return;
            }
            if !self.visible || need_full {
                let _ = SetWindowPos(
                    self.hwnd,
                    anchor_hwnd,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
        self.last_pos = (x, y);
        self.last_const_alpha = const_alpha;
        self.uploaded = true;
        self.visible = true;
    }
}

impl Drop for ScrimOverlay {
    fn drop(&mut self) {
        self.release_dib();
        // SAFETY: 释放自建内存 DC 与独立羽化幕窗口。
        unsafe {
            if !self.mem_dc.is_invalid() {
                let _ = DeleteDC(self.mem_dc);
                self.mem_dc = HDC::default();
            }
            if !self.hwnd.0.is_null() && IsWindow(self.hwnd).as_bool() {
                let _ = DestroyWindow(self.hwnd);
                self.hwnd = HWND::default();
            }
        }
    }
}

/// 与 `Palette::scrim_stops` 完全一致的水平渐变不透明度曲线（右侧模式镜像）。
pub(super) fn scrim_alpha_at(t: f32, side: PanelSide, max_opacity: f32) -> f32 {
    let base = max_opacity.clamp(0.20, 0.85);
    let u = match side {
        PanelSide::Left => t.clamp(0.0, 1.0),
        PanelSide::Right => 1.0 - t.clamp(0.0, 1.0),
    };
    let s1 = 0.34_f32 / 0.56_f32;
    let s2 = 0.10_f32 / 0.56_f32;
    let rel = if u <= 0.55 {
        1.0 + (s1 - 1.0) * (u / 0.55)
    } else if u <= 0.82 {
        s1 + (s2 - s1) * ((u - 0.55) / (0.82 - 0.55))
    } else {
        s2 * (1.0 - (u - 0.82) / (1.0 - 0.82))
    };
    (base * rel).clamp(0.0, 1.0)
}

pub(super) fn fill_scrim_row_bgra(
    row: &mut [u8],
    w: u32,
    side: PanelSide,
    scrim_rgb: (u8, u8, u8),
    max_opacity: f32,
) {
    let (r, g, b) = scrim_rgb;
    let denom = if w <= 1 { 1.0 } else { (w - 1) as f32 };
    for x in 0..(w as usize) {
        let t = (x as f32) / denom;
        let a_u8 = (scrim_alpha_at(t, side, max_opacity) * 255.0)
            .round()
            .clamp(0.0, 255.0) as u8;
        let scale = f32::from(a_u8) / 255.0;
        let base = x * 4;
        row[base] = (f32::from(b) * scale).round().clamp(0.0, f32::from(a_u8)) as u8;
        row[base + 1] = (f32::from(g) * scale).round().clamp(0.0, f32::from(a_u8)) as u8;
        row[base + 2] = (f32::from(r) * scale).round().clamp(0.0, f32::from(a_u8)) as u8;
        row[base + 3] = a_u8;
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
pub(super) fn compute_interactive_rects_px(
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
    } else if let Some(icon) = app.layout.search_icon_rect {
        push(&mut out, icon, 10.0, 10.0, global_clip);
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
    if let Some(menu) = &app.context_menu {
        push(&mut out, menu.panel_rect, 14.0, 14.0, global_clip);
    }
    out
}

/// 在交互区域基础上，仅在 Toast 可见期间补充其可见渲染区域给 `SetWindowRgn`，
/// 避免 Toast 被窗口裁剪，同时保持 `compute_interactive_rects_px` 与 `edge_watcher` 穿透语义不变。
pub(super) fn compute_window_region_rects_px(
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
    }
    out
}

/// 将交互矩形列表设为窗口区域；严格遵循 `SetWindowRgn` 所有权规则（成功归系统，失败自行释放）。
pub(super) fn apply_window_region(hwnd: HWND, rects: &[(i32, i32, i32, i32)]) {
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

#[cfg(test)]
mod micro_ui_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::i18n::UiLang;
    use crate::core::config::AppConfig;
    use crate::core::context_menu::ContextMenuTarget;
    use crate::core::layout::{LayoutFrame, PopoverInput};

    fn point_in_any(rects: &[(i32, i32, i32, i32)], x: i32, y: i32) -> bool {
        rects.iter().any(|&(l, t, r, b)| x >= l && x < r && y >= t && y < b)
    }

    #[test]
    fn scrim_gradient_matches_stops_and_mirrors_on_right() {
        let max_op = 0.56;
        assert!((scrim_alpha_at(0.0, PanelSide::Left, max_op) - 0.56).abs() < 1e-4);
        assert!((scrim_alpha_at(0.55, PanelSide::Left, max_op) - 0.34).abs() < 1e-4);
        assert!((scrim_alpha_at(0.82, PanelSide::Left, max_op) - 0.10).abs() < 1e-4);
        assert!(scrim_alpha_at(1.0, PanelSide::Left, max_op).abs() < 1e-4);

        for t in [0.0, 0.25, 0.55, 0.82, 1.0] {
            let l = scrim_alpha_at(t, PanelSide::Left, 0.62);
            let r = scrim_alpha_at(1.0 - t, PanelSide::Right, 0.62);
            assert!((l - r).abs() < 1e-5);
        }

        let mut row = [0u8; 4 * 5];
        fill_scrim_row_bgra(&mut row, 5, PanelSide::Right, (20, 40, 80), 0.56);
        assert_eq!(row[3], 0);
        assert!(row[19] > 0);
        assert!(row[16] <= row[19] && row[17] <= row[19] && row[18] <= row[19]);
    }

    #[test]
    fn interactive_rects_pass_through_blank_titlebar_and_taskbar() {
        let mut app = AppState::new(AppConfig::default(), 360.0, 1080.0, UiLang::ZhCn);
        app.side = PanelSide::Right;
        app.layout = LayoutFrame::compute(
            360.0,
            1080.0,
            PanelSide::Right,
            0,
            false,
            0.0,
            &[],
            &[],
            0.0,
            None,
            false,
            false,
        );
        let rects = compute_interactive_rects_px(&app, 96.0, 360, 1080, (0, 0, 360, 1032));
        // 右上角标题栏 — □ × (0..48 DIP) 必须穿透
        assert!(!point_in_any(&rects, 340, 16));
        assert!(!point_in_any(&rects, 280, 24));
        // 空列表空白区必须穿透
        assert!(!point_in_any(&rects, 160, 540));
        // 底部任务栏/托盘 (1032px 以下) 必须穿透
        assert!(!point_in_any(&rects, 340, 1050));
        // 字母轨仍可命中
        let rail = app.layout.rail_rect;
        assert!(point_in_any(&rects, (rail.x + 20.0) as i32, (rail.y + 40.0) as i32));
    }

    #[test]
    fn interactive_rects_include_rows_popover_and_clipped_context_menu() {
        let mut app = AppState::new(AppConfig::default(), 620.0, 1080.0, UiLang::ZhCn);
        let apps = vec!["a1".to_string()];
        let folders = vec!["f1".to_string()];
        let pop = PopoverInput {
            folder_id: "f1",
            item_count: 2,
            has_open_dir: true,
            has_manage_group: false,
            scroll_offset: 0.0,
        };
        app.layout = LayoutFrame::compute(
            620.0,
            1080.0,
            PanelSide::Left,
            0,
            false,
            0.0,
            &apps,
            &folders,
            0.0,
            Some(pop),
            false,
            false,
        );
        app.context_menu = Some(crate::core::context_menu::ContextMenuState::open(
            ContextMenuTarget::Blank { is_desktop_only: true },
            500.0,
            1000.0,
            620.0,
            1080.0,
            UiLang::ZhCn,
        ));
        let rects = compute_interactive_rects_px(&app, 96.0, 620, 1080, (0, 0, 620, 1032));
        let row = &app.layout.rows[0].rect;
        assert!(point_in_any(&rects, (row.x - 6.0) as i32, (row.y + 10.0) as i32));
        let pr = app.layout.popover.as_ref().unwrap().panel_rect;
        assert!(point_in_any(&rects, (pr.x - 8.0) as i32, (pr.y + 10.0) as i32));
        let mr = app.context_menu.as_ref().unwrap().panel_rect;
        assert!(point_in_any(&rects, (mr.x + 20.0) as i32, (mr.y + 20.0) as i32));
        assert!(rects.iter().all(|&(_, _, _, b)| b <= 1032));
    }

    #[test]
    fn interactive_rects_include_empty_state_and_switch_apps_button() {
        let mut app = AppState::new(AppConfig::default(), 360.0, 1080.0, UiLang::ZhCn);
        app.layout = LayoutFrame::compute(
            360.0,
            1080.0,
            PanelSide::Left,
            0,
            false,
            0.0,
            &[],
            &[],
            0.0,
            None,
            false,
            false,
        );
        app.layout.apply_empty_state(true);
        let rects = compute_interactive_rects_px(&app, 96.0, 360, 1080, (0, 0, 360, 1032));
        let empty = app.layout.empty_state_rect.expect("empty state rect");
        let btn = app.layout.empty_switch_apps_btn.expect("switch apps button");
        assert!(point_in_any(&rects, (empty.x + 12.0) as i32, (empty.y + 12.0) as i32));
        assert!(point_in_any(&rects, (btn.x + 20.0) as i32, (btn.y + 15.0) as i32));
    }

    #[test]
    fn release_dib_resets_state_and_allows_clean_recreation() {
        let mut scrim = ScrimOverlay::new().expect("ScrimOverlay 创建应成功");
        assert!(scrim.ensure_dib(32, 64).expect("首次创建 DIB 应成功"));
        scrim.uploaded = true;
        assert_eq!(scrim.dib_size, (32, 64));

        scrim.hide_and_release();
        assert!(!scrim.visible);
        assert!(scrim.dib.is_invalid());
        assert_eq!(scrim.dib_size, (0, 0));
        assert!(!scrim.uploaded);

        assert!(scrim.ensure_dib(32, 64).expect("释放后重建 DIB 应成功"));
        assert_eq!(scrim.dib_size, (32, 64));
        assert!(!scrim.uploaded);
        scrim.fill_gradient(32, 64, PanelSide::Left, (12, 24, 48), 0.56);
    }

    #[test]
    fn toast_stays_out_of_interactive_rects_but_in_window_region_until_dismissed() {
        let mut app = AppState::new(AppConfig::default(), 360.0, 1080.0, UiLang::ZhCn);
        app.glass_style.reduce_motion = true;
        app.on_show();
        assert!(app.show_toast("已复制路径", 72.0));

        let tr = app.toast_rect().expect("toast rect");
        let cx = (tr.x + tr.w * 0.5) as i32;
        let cy = (tr.y + tr.h * 0.5) as i32;

        let interactive = compute_interactive_rects_px(&app, 96.0, 360, 1080, (0, 0, 360, 1032));
        let region =
            compute_window_region_rects_px(&app, &interactive, 96.0, 360, 1080, (0, 0, 360, 1032));

        // Toast 不得污染 edge_watcher 的交互命中区，同时在显示期间纳入窗口可见区域不被裁切
        assert!(!point_in_any(&interactive, cx, cy));
        assert!(point_in_any(&region, cx, cy));

        // 淡出销毁后窗口区域立即回收
        assert!(!app.begin_toast_fade_out());
        let region_after =
            compute_window_region_rects_px(&app, &interactive, 96.0, 360, 1080, (0, 0, 360, 1032));
        assert!(!point_in_any(&region_after, cx, cy));
        assert_eq!(region_after, interactive);
    }

    #[test]
    fn mixed_dpi_taskbars_align_popover_and_toast_inside_work_clip() {
        use crate::core::model::{FolderItem, FolderKind, FolderSort, FolderSpec};

        let cases = [
            (96.0_f32, 1080_i32, 0_i32, 48_i32),
            (120.0, 1080, 60, 0),
            (144.0, 1080, 72, 0),
            (168.0, 1080, 105, 105),
            (192.0, 1600, 120, 0),
        ];
        for (dpi, win_h_px, top_px, bot_px) in cases {
            let scale = dpi / 96.0;
            let win_w_px = (620.0 * scale).round() as i32;
            let h_dip = win_h_px as f32 / scale;
            let top_dip = top_px as f32 / scale;
            let bot_dip = bot_px as f32 / scale;
            let work_clip = (0, top_px, win_w_px, win_h_px - bot_px);

            for side in [PanelSide::Left, PanelSide::Right] {
                let mut app = AppState::new(AppConfig::default(), 620.0, h_dip, UiLang::EnUs);
                app.side = side;
                app.glass_style.reduce_motion = true;
                app.set_work_insets_dip(top_dip, bot_dip);
                app.on_show();
                app.snapshot.folders = vec![FolderSpec {
                    id: "f1".to_string(),
                    name: "Downloads".to_string(),
                    kind: FolderKind::Directory,
                    path: Some(r"C:\Test".to_string()),
                    app_names: Vec::new(),
                    max_items: 30,
                    sort_by: FolderSort::Modified,
                }];
                app.open_folder_id = Some("f1".to_string());
                app.popover_items = (0..30)
                    .map(|i| FolderItem {
                        name: format!("File {i}"),
                        path: format!(r"C:\Test\file_{i}.txt"),
                        is_dir: false,
                        modified_ts: 0,
                        icon_path: None,
                    })
                    .collect();
                app.popover_scroll_offset = 9999.0;
                app.rebuild_layout();
                assert!(app.show_toast("Path copied", 90.0));

                let pop = app.layout.popover.as_ref().expect("popover layout");
                assert!((app.popover_scroll_offset - pop.max_scroll).abs() < 0.01);
                let pop_top_px = (pop.panel_rect.y * scale).floor() as i32;
                let pop_bot_px = ((pop.panel_rect.y + pop.panel_rect.h) * scale).ceil() as i32;
                assert!(
                    pop_top_px >= work_clip.1,
                    "dpi={dpi} side={side:?} pop_top_px={pop_top_px} < {}",
                    work_clip.1
                );
                assert!(
                    pop_bot_px <= work_clip.3,
                    "dpi={dpi} side={side:?} pop_bot_px={pop_bot_px} > {}",
                    work_clip.3
                );

                let tr = app.toast_rect().expect("toast rect");
                let tr_top_px = (tr.y * scale).floor() as i32;
                let tr_bot_px = ((tr.y + tr.h) * scale).ceil() as i32;
                assert!(tr_top_px >= work_clip.1);
                assert!(tr_bot_px <= work_clip.3);

                let interactive =
                    compute_interactive_rects_px(&app, dpi, win_w_px, win_h_px, work_clip);
                let region = compute_window_region_rects_px(
                    &app,
                    &interactive,
                    dpi,
                    win_w_px,
                    win_h_px,
                    work_clip,
                );
                let cx = ((tr.x + tr.w * 0.5) * scale) as i32;
                let cy = ((tr.y + tr.h * 0.5) * scale) as i32;
                assert!(!point_in_any(&interactive, cx, cy));
                assert!(point_in_any(&region, cx, cy));
                assert!(region
                    .iter()
                    .all(|&(l, t, r, b)| l >= work_clip.0 && t >= work_clip.1 && r <= work_clip.2 && b <= work_clip.3));
            }
        }
    }
}
