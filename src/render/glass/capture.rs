/*
 * Qyin Liquid Glass 2.0.0 — Native Direct3D 11 Real-Refraction Renderer
 * Ported from Qyin24/qyin-liquid-glass (GlassShader.java / optics.js)
 * Copyright (c) 2026 Qyin24 | SPDX-License-Identifier: MIT
 */

use super::d3d_helpers::{create_tex2d, downsample_bgra_64x36};
use super::pipeline::{BlurCB, QyinGlassRenderer, CROSSFADE_DONE_EPS};
use crate::core::logger;
use crate::core::theme_transition::DEFAULT_THEME_TRANSITION_SEC;
use crate::render::dcomp_device::DCompDevice;
use std::ffi::c_void;
use std::mem::{replace, size_of};
use std::ptr::null_mut;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11RenderTargetView, ID3D11ShaderResourceView, ID3D11Texture2D, D3D11_VIEWPORT,
};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC,
    HGDIOBJ, SRCCOPY,
};

pub const MAX_BACKDROP_CAPTURE_W_PX: u32 = 2048;
pub const MAX_BACKDROP_CAPTURE_H_PX: u32 = 4320;
pub fn clamp_capture_size_px(w: u32, h: u32) -> (u32, u32) { (w.clamp(1, MAX_BACKDROP_CAPTURE_W_PX), h.clamp(1, MAX_BACKDROP_CAPTURE_H_PX)) }

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct BackdropGeometry {
    pub(super) screen_x_px: i32,
    pub(super) screen_y_px: i32,
    pub(super) width_px: u32,
    pub(super) height_px: u32,
    pub(super) backdrop_w_dip: f32,
    pub(super) backdrop_h_dip: f32,
    pub(super) anchor_right: bool,
}

pub(super) struct BackdropTextures {
    pub(super) screen_x_px: i32,
    pub(super) screen_y_px: i32,
    pub(super) width_px: u32,
    pub(super) height_px: u32,
    pub(super) backdrop_w_dip: f32,
    pub(super) backdrop_h_dip: f32,
    pub(super) anchor_right: bool,
    pub(super) _scene_tex: ID3D11Texture2D,
    pub(super) scene_srv: ID3D11ShaderResourceView,
    pub(super) _tmp_tex: ID3D11Texture2D,
    pub(super) tmp_srv: ID3D11ShaderResourceView,
    pub(super) tmp_rtv: ID3D11RenderTargetView,
    pub(super) _frosted_tex: ID3D11Texture2D,
    pub(super) frosted_srv: ID3D11ShaderResourceView,
    pub(super) frosted_rtv: ID3D11RenderTargetView,
    pub(super) prev_scene_srv: Option<ID3D11ShaderResourceView>,
    pub(super) prev_frosted_srv: Option<ID3D11ShaderResourceView>,
    pub(super) prev_backdrop_w_dip: f32,
    pub(super) prev_backdrop_h_dip: f32,
    pub(super) prev_anchor_right: bool,
    pub(super) blur_w: u32,
    pub(super) blur_h: u32,
}

impl BackdropTextures {
    pub(super) fn geometry(&self) -> BackdropGeometry {
        BackdropGeometry {
            screen_x_px: self.screen_x_px,
            screen_y_px: self.screen_y_px,
            width_px: self.width_px,
            height_px: self.height_px,
            backdrop_w_dip: self.backdrop_w_dip,
            backdrop_h_dip: self.backdrop_h_dip,
            anchor_right: self.anchor_right,
        }
    }

    pub(super) fn clear_prev(&mut self) {
        self.prev_scene_srv = None;
        self.prev_frosted_srv = None;
    }

    pub(super) fn has_valid_prev(&self) -> bool {
        self.prev_scene_srv.is_some()
            && self.prev_frosted_srv.is_some()
            && self.prev_anchor_right == self.anchor_right
            && (self.prev_backdrop_w_dip - self.backdrop_w_dip).abs() < 0.5
            && (self.prev_backdrop_h_dip - self.backdrop_h_dip).abs() < 0.5
    }
}

/// 仅当同屏、同像素/DIP 尺寸且同 `anchor_right` 时才允许启用双纹理 Crossfade，防止切屏/尺寸变化 UV 错位。
pub(super) fn can_crossfade_backdrop(
    want_crossfade: bool,
    prev: Option<BackdropGeometry>,
    next: BackdropGeometry,
) -> bool {
    if !want_crossfade {
        return false;
    }
    let Some(p) = prev else {
        return false;
    };
    p.screen_x_px == next.screen_x_px
        && p.screen_y_px == next.screen_y_px
        && p.width_px == next.width_px
        && p.height_px == next.height_px
        && p.anchor_right == next.anchor_right
        && (p.backdrop_w_dip - next.backdrop_w_dip).abs() < 0.5
        && (p.backdrop_h_dip - next.backdrop_h_dip).abs() < 0.5
}

/// 过渡到达终点（`blend >= 0.999`）时立即释放 `prev_*` 槽位，确保稳态零额外显存。
pub(super) fn release_prev_if_settled<S>(
    blend: f32,
    prev_scene_srv: &mut Option<S>,
    prev_frosted_srv: &mut Option<S>,
) -> bool {
    if blend >= CROSSFADE_DONE_EPS {
        *prev_scene_srv = None;
        *prev_frosted_srv = None;
        true
    } else {
        false
    }
}

struct ScreenDcGuard(HDC);
impl Drop for ScreenDcGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 成对释放 GetDC(None)。
            unsafe {
                ReleaseDC(None, self.0);
            }
        }
    }
}

struct MemDcGuard(HDC);
impl Drop for MemDcGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 成对销毁 CreateCompatibleDC。
            unsafe {
                let _ = DeleteDC(self.0);
            }
        }
    }
}

struct DibSectionGuard {
    mem_dc: HDC,
    dib: HBITMAP,
    old_obj: HGDIOBJ,
}
impl Drop for DibSectionGuard {
    fn drop(&mut self) {
        // SAFETY: 必须先选回旧 GDI 对象，再销毁 CreateDIBSection 返回的位图句柄。
        unsafe {
            if !self.old_obj.is_invalid() && !self.mem_dc.is_invalid() {
                let _ = SelectObject(self.mem_dc, self.old_obj);
            }
            if !self.dib.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(self.dib.0));
            }
        }
    }
}

impl QyinGlassRenderer {
    /// 单缓冲 `CreateDIBSection` 抓屏并直接上传 GPU 柔化图；按需仅返回 9 KiB 的 `64×36` 缩略图。
    /// 返回 `(capture_ok, optional_thumb_64x36)`，彻底消除 7.94 MiB `Vec<u8>` 冗余拷贝。
    #[allow(clippy::too_many_arguments)]
    pub fn capture_screen_backdrop_with_thumb(
        &mut self,
        dev: &DCompDevice,
        screen_x_px: i32,
        screen_y_px: i32,
        width_px: u32,
        height_px: u32,
        dpi: f32,
        anchor_right: bool,
        want_thumb_64x36: bool,
        crossfade: bool,
    ) -> (bool, Option<Vec<u8>>) {
        let (w, h) = clamp_capture_size_px(width_px, height_px);
        let byte_len = (w as usize) * (h as usize) * 4;

        // SAFETY: 声明顺序保证先析构 DibSectionGuard（恢复旧对象+删 DIB），再删 MemDcGuard，最后 ReleaseDC。
        unsafe {
            let screen_dc = ScreenDcGuard(GetDC(None));
            if screen_dc.0.is_invalid() {
                return (false, None);
            }
            let mem_dc = MemDcGuard(CreateCompatibleDC(screen_dc.0));
            if mem_dc.0.is_invalid() {
                return (false, None);
            }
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
            let Ok(dib) = CreateDIBSection(mem_dc.0, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                return (false, None);
            };
            if dib.is_invalid() || bits.is_null() {
                if !dib.is_invalid() {
                    let _ = DeleteObject(HGDIOBJ(dib.0));
                }
                return (false, None);
            }
            let old_obj = SelectObject(mem_dc.0, HGDIOBJ(dib.0));
            if old_obj.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(dib.0));
                return (false, None);
            }
            let _dib_guard = DibSectionGuard {
                mem_dc: mem_dc.0,
                dib,
                old_obj,
            };
            if BitBlt(
                mem_dc.0,
                0,
                0,
                w as i32,
                h as i32,
                screen_dc.0,
                screen_x_px,
                screen_y_px,
                SRCCOPY,
            )
            .is_err()
            {
                return (false, None);
            }
            let _ = GdiFlush();

            let pixels = std::slice::from_raw_parts_mut(bits.cast::<u8>(), byte_len);
            for px in pixels.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
            if let Err(err) = self.upload_and_blur_backdrop(
                dev,
                screen_x_px,
                screen_y_px,
                w,
                h,
                dpi,
                anchor_right,
                pixels,
                crossfade,
            ) {
                logger::warn(&format!("更新青音折射背景纹理失败: {err}"));
                return (false, None);
            }
            self.last_capture_sig = Some((
                screen_x_px,
                screen_y_px,
                w,
                h,
                dpi.max(96.0).round() as u32,
                anchor_right,
            ));
            let thumb = if want_thumb_64x36 {
                downsample_bgra_64x36(w, h, pixels)
            } else {
                None
            };
            (true, thumb)
        }
    }

    /// 原地上传后台直采的 BGRA 折射底图并重跑 4-pass 高斯模糊（零 BitBlt、零 crossfade 瞬跳）。
    #[allow(clippy::too_many_arguments)]
    pub fn upload_backdrop_bgra(
        &mut self, dev: &DCompDevice, screen_x_px: i32, screen_y_px: i32,
        width_px: u32, height_px: u32, dpi: f32, anchor_right: bool, bgra: &[u8],
    ) -> Result<(), String> {
        let (w, h) = clamp_capture_size_px(width_px, height_px);
        let expected = (w as usize).checked_mul(h as usize).and_then(|n| n.checked_mul(4))
            .ok_or_else(|| "折射背景尺寸溢出".to_string())?;
        if bgra.len() < expected {
            return Err(format!("折射背景像素长度不足: {} < {expected}", bgra.len()));
        }
        self.upload_and_blur_backdrop(
            dev, screen_x_px, screen_y_px, w, h, dpi, anchor_right, &bgra[..expected], false,
        )?;
        self.last_capture_sig = Some((
            screen_x_px, screen_y_px, w, h, dpi.max(96.0).round() as u32, anchor_right,
        ));
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn upload_and_blur_backdrop(
        &mut self,
        dev: &DCompDevice,
        screen_x_px: i32,
        screen_y_px: i32,
        w: u32,
        h: u32,
        dpi: f32,
        anchor_right: bool,
        bgra: &[u8],
        crossfade: bool,
    ) -> Result<(), String> {
        let d3d = dev.d3d_device();
        let ctx = dev.d3d_context();
        let scale = (dpi / 96.0).max(1.0);
        let blur_w = (w / 2).max(1);
        let blur_h = (h / 2).max(1);
        let next_geom = BackdropGeometry {
            screen_x_px,
            screen_y_px,
            width_px: w,
            height_px: h,
            backdrop_w_dip: w as f32 / scale,
            backdrop_h_dip: h as f32 / scale,
            anchor_right,
        };
        let do_crossfade = can_crossfade_backdrop(
            crossfade,
            self.backdrop.as_ref().map(BackdropTextures::geometry),
            next_geom,
        );

        // SAFETY: 创建或复用 scene/tmp/frosted 纹理并在 GPU 执行两轮双通道高斯模糊；
        // 仅同屏壁纸更新且几何一致时暂存旧 SRV 于 prev_* 并在 420 ms 结束后立刻释放。
        unsafe {
            if do_crossfade {
                let (scene_tex, scene_srv, _) = create_tex2d(d3d, w, h, Some(bgra), false)?;
                let (frosted_tex, frosted_srv, frosted_rtv) =
                    create_tex2d(d3d, blur_w, blur_h, None, true)?;
                let frosted_rtv = frosted_rtv.ok_or("frosted RTV 为空")?;
                if let Some(b) = &mut self.backdrop {
                    let old_scene_srv = replace(&mut b.scene_srv, scene_srv);
                    let old_frosted_srv = replace(&mut b.frosted_srv, frosted_srv);
                    b._scene_tex = scene_tex;
                    b._frosted_tex = frosted_tex;
                    b.frosted_rtv = frosted_rtv;
                    b.prev_backdrop_w_dip = b.backdrop_w_dip;
                    b.prev_backdrop_h_dip = b.backdrop_h_dip;
                    b.prev_anchor_right = b.anchor_right;
                    b.prev_scene_srv = Some(old_scene_srv);
                    b.prev_frosted_srv = Some(old_frosted_srv);
                    b.screen_x_px = screen_x_px;
                    b.screen_y_px = screen_y_px;
                    b.backdrop_w_dip = next_geom.backdrop_w_dip;
                    b.backdrop_h_dip = next_geom.backdrop_h_dip;
                    b.anchor_right = anchor_right;
                }
                self.backdrop_crossfade.start(DEFAULT_THEME_TRANSITION_SEC);
            } else {
                self.backdrop_crossfade.snap();
                let need_realloc = match &self.backdrop {
                    Some(b) => b.width_px != w || b.height_px != h,
                    None => true,
                };
                if need_realloc {
                    let (scene_tex, scene_srv, _) = create_tex2d(d3d, w, h, Some(bgra), false)?;
                    let (tmp_tex, tmp_srv, tmp_rtv) =
                        create_tex2d(d3d, blur_w, blur_h, None, true)?;
                    let (frosted_tex, frosted_srv, frosted_rtv) =
                        create_tex2d(d3d, blur_w, blur_h, None, true)?;
                    self.backdrop = Some(BackdropTextures {
                        screen_x_px,
                        screen_y_px,
                        width_px: w,
                        height_px: h,
                        backdrop_w_dip: next_geom.backdrop_w_dip,
                        backdrop_h_dip: next_geom.backdrop_h_dip,
                        anchor_right,
                        _scene_tex: scene_tex,
                        scene_srv,
                        _tmp_tex: tmp_tex,
                        tmp_srv,
                        tmp_rtv: tmp_rtv.ok_or("tmp RTV 为空")?,
                        _frosted_tex: frosted_tex,
                        frosted_srv,
                        frosted_rtv: frosted_rtv.ok_or("frosted RTV 为空")?,
                        prev_scene_srv: None,
                        prev_frosted_srv: None,
                        prev_backdrop_w_dip: 0.0,
                        prev_backdrop_h_dip: 0.0,
                        prev_anchor_right: false,
                        blur_w,
                        blur_h,
                    });
                } else if let Some(b) = &mut self.backdrop {
                    b.clear_prev();
                    b.screen_x_px = screen_x_px;
                    b.screen_y_px = screen_y_px;
                    b.backdrop_w_dip = next_geom.backdrop_w_dip;
                    b.backdrop_h_dip = next_geom.backdrop_h_dip;
                    b.anchor_right = anchor_right;
                    ctx.UpdateSubresource(
                        &b._scene_tex,
                        0,
                        None,
                        bgra.as_ptr().cast(),
                        w * 4,
                        0,
                    );
                }
            }

            let Some(b) = &self.backdrop else {
                return Ok(());
            };
            ctx.PSSetShaderResources(0, Some(&[None, None, None, None]));

            let vp = D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: b.blur_w as f32,
                Height: b.blur_h as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            };
            let full_scissor = RECT {
                left: 0,
                top: 0,
                right: b.blur_w as i32,
                bottom: b.blur_h as i32,
            };
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.IASetInputLayout(None);
            ctx.RSSetState(&self.rasterizer);
            ctx.RSSetViewports(Some(&[vp]));
            ctx.RSSetScissorRects(Some(&[full_scissor]));
            ctx.OMSetBlendState(None, None, 0xFFFF_FFFF);
            ctx.VSSetShader(&self.vs, None);
            ctx.PSSetShader(&self.blur_ps, None);
            ctx.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));

            // Pass 1: scene -> tmp (水平模糊)
            let cb_h = BlurCB {
                dir: [1.0, 0.0],
                inv_size: [1.0 / (b.blur_w as f32), 1.0 / (b.blur_h as f32)],
            };
            ctx.UpdateSubresource(&self.blur_cb, 0, None, (&cb_h as *const BlurCB).cast(), 0, 0);
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.blur_cb.clone())]));
            ctx.OMSetRenderTargets(Some(&[Some(b.tmp_rtv.clone())]), None);
            ctx.PSSetShaderResources(0, Some(&[Some(b.scene_srv.clone())]));
            ctx.Draw(3, 0);

            // Pass 2: tmp -> frosted (垂直模糊)
            ctx.PSSetShaderResources(0, Some(&[None]));
            let cb_v = BlurCB {
                dir: [0.0, 1.0],
                inv_size: [1.0 / (b.blur_w as f32), 1.0 / (b.blur_h as f32)],
            };
            ctx.UpdateSubresource(&self.blur_cb, 0, None, (&cb_v as *const BlurCB).cast(), 0, 0);
            ctx.OMSetRenderTargets(Some(&[Some(b.frosted_rtv.clone())]), None);
            ctx.PSSetShaderResources(0, Some(&[Some(b.tmp_srv.clone())]));
            ctx.Draw(3, 0);

            // Pass 3 & 4: 二次柔化，贴合青音 2.0 约 8-10 DIP 磨砂半径
            ctx.PSSetShaderResources(0, Some(&[None]));
            ctx.UpdateSubresource(&self.blur_cb, 0, None, (&cb_h as *const BlurCB).cast(), 0, 0);
            ctx.OMSetRenderTargets(Some(&[Some(b.tmp_rtv.clone())]), None);
            ctx.PSSetShaderResources(0, Some(&[Some(b.frosted_srv.clone())]));
            ctx.Draw(3, 0);

            ctx.PSSetShaderResources(0, Some(&[None]));
            ctx.UpdateSubresource(&self.blur_cb, 0, None, (&cb_v as *const BlurCB).cast(), 0, 0);
            ctx.OMSetRenderTargets(Some(&[Some(b.frosted_rtv.clone())]), None);
            ctx.PSSetShaderResources(0, Some(&[Some(b.tmp_srv.clone())]));
            ctx.Draw(3, 0);

            ctx.PSSetShaderResources(0, Some(&[None, None, None, None]));
            ctx.OMSetRenderTargets(None, None);
            Ok(())
        }
    }
}
