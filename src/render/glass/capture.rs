/*
 * Qyin Liquid Glass 2.0.0 — Native Direct3D 11 Real-Refraction Renderer
 * Ported from Qyin24/qyin-liquid-glass (GlassShader.java / optics.js)
 * Copyright (c) 2026 Qyin24 | SPDX-License-Identifier: MIT
 */

use super::pipeline::{create_tex2d, BlurCB, QyinGlassRenderer};
use crate::core::logger;
use crate::render::dcomp_device::DCompDevice;
use std::ffi::c_void;
use std::mem::size_of;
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

pub(super) struct BackdropTextures {
    width_px: u32,
    height_px: u32,
    pub(super) backdrop_w_dip: f32,
    pub(super) backdrop_h_dip: f32,
    pub(super) anchor_right: bool,
    _scene_tex: ID3D11Texture2D,
    pub(super) scene_srv: ID3D11ShaderResourceView,
    _tmp_tex: ID3D11Texture2D,
    tmp_srv: ID3D11ShaderResourceView,
    tmp_rtv: ID3D11RenderTargetView,
    _frosted_tex: ID3D11Texture2D,
    pub(super) frosted_srv: ID3D11ShaderResourceView,
    frosted_rtv: ID3D11RenderTargetView,
    blur_w: u32,
    blur_h: u32,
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
    ) -> (bool, Option<Vec<u8>>) {
        let w = width_px.clamp(1, 2048);
        let h = height_px.clamp(1, 2560);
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
            if let Err(err) = self.upload_and_blur_backdrop(dev, w, h, dpi, anchor_right, pixels) {
                logger::warn(&format!("更新青音折射背景纹理失败: {err}"));
                return (false, None);
            }
            let thumb = if want_thumb_64x36 {
                downsample_bgra_64x36(w, h, pixels)
            } else {
                None
            };
            (true, thumb)
        }
    }

    fn upload_and_blur_backdrop(
        &mut self,
        dev: &DCompDevice,
        w: u32,
        h: u32,
        dpi: f32,
        anchor_right: bool,
        bgra: &[u8],
    ) -> Result<(), String> {
        let d3d = dev.d3d_device();
        let ctx = dev.d3d_context();
        let scale = (dpi / 96.0).max(1.0);
        let blur_w = (w / 2).max(1);
        let blur_h = (h / 2).max(1);

        // SAFETY: 创建或复用 scene/tmp/frosted 纹理并在 GPU 执行两轮双通道高斯模糊。
        unsafe {
            let need_realloc = match &self.backdrop {
                Some(b) => b.width_px != w || b.height_px != h,
                None => true,
            };
            if need_realloc {
                let (scene_tex, scene_srv, _) = create_tex2d(d3d, w, h, Some(bgra), false)?;
                let (tmp_tex, tmp_srv, tmp_rtv) = create_tex2d(d3d, blur_w, blur_h, None, true)?;
                let (frosted_tex, frosted_srv, frosted_rtv) =
                    create_tex2d(d3d, blur_w, blur_h, None, true)?;
                self.backdrop = Some(BackdropTextures {
                    width_px: w,
                    height_px: h,
                    backdrop_w_dip: w as f32 / scale,
                    backdrop_h_dip: h as f32 / scale,
                    anchor_right,
                    _scene_tex: scene_tex,
                    scene_srv,
                    _tmp_tex: tmp_tex,
                    tmp_srv,
                    tmp_rtv: tmp_rtv.ok_or("tmp RTV 为空")?,
                    _frosted_tex: frosted_tex,
                    frosted_srv,
                    frosted_rtv: frosted_rtv.ok_or("frosted RTV 为空")?,
                    blur_w,
                    blur_h,
                });
            } else if let Some(b) = &mut self.backdrop {
                b.backdrop_w_dip = w as f32 / scale;
                b.backdrop_h_dip = h as f32 / scale;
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

            let Some(b) = &self.backdrop else {
                return Ok(());
            };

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

            ctx.PSSetShaderResources(0, Some(&[None]));
            ctx.OMSetRenderTargets(None, None);
            Ok(())
        }
    }
}

/// 将 32-bit BGRA 图像最近邻步进采样为 `64×36` 缩略图，供壁纸取色与明暗判断复用。
pub fn downsample_bgra_64x36(w: u32, h: u32, bgra: &[u8]) -> Option<Vec<u8>> {
    const DST_W: usize = 64;
    const DST_H: usize = 36;
    if w == 0 || h == 0 {
        return None;
    }
    let expected = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    if bgra.len() < expected {
        return None;
    }
    let sw = w as usize;
    let sh = h as usize;
    let mut out = vec![0u8; DST_W * DST_H * 4];
    for dy in 0..DST_H {
        let sy = (dy * sh + sh / 2) / DST_H;
        let sy = sy.min(sh - 1);
        for dx in 0..DST_W {
            let sx = (dx * sw + sw / 2) / DST_W;
            let sx = sx.min(sw - 1);
            let src_idx = (sy * sw + sx) * 4;
            let dst_idx = (dy * DST_W + dx) * 4;
            out[dst_idx..dst_idx + 4].copy_from_slice(&bgra[src_idx..src_idx + 4]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downsample_bgra_64x36_samples_quadrants_and_rejects_invalid_input() {
        assert!(downsample_bgra_64x36(0, 10, &[]).is_none());
        assert!(downsample_bgra_64x36(10, 0, &[]).is_none());
        assert!(downsample_bgra_64x36(4, 4, &[0u8; 63]).is_none());

        let (w, h) = (128u32, 72u32);
        let mut src = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                let px = if x < w / 2 && y < h / 2 {
                    [10, 20, 30, 255]
                } else if x >= w / 2 && y < h / 2 {
                    [40, 50, 60, 255]
                } else if x < w / 2 {
                    [70, 80, 90, 255]
                } else {
                    [100, 110, 120, 255]
                };
                src[idx..idx + 4].copy_from_slice(&px);
            }
        }
        let thumb = downsample_bgra_64x36(w, h, &src).expect("有效缓冲应返回 64x36 缩略图");
        assert_eq!(thumb.len(), 64 * 36 * 4);
        assert_eq!(&thumb[0..4], &[10, 20, 30, 255]);
        let tr = (63) * 4;
        assert_eq!(&thumb[tr..tr + 4], &[40, 50, 60, 255]);
        let bl = (35 * 64) * 4;
        assert_eq!(&thumb[bl..bl + 4], &[70, 80, 90, 255]);
        let br = (35 * 64 + 63) * 4;
        assert_eq!(&thumb[br..br + 4], &[100, 110, 120, 255]);
    }
}
