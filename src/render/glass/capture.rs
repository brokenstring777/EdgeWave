/*
 * Qyin Liquid Glass 2.0.0 — Native Direct3D 11 Real-Refraction Renderer
 * Ported from Qyin24/qyin-liquid-glass (GlassShader.java / optics.js)
 * Copyright (c) 2026 Qyin24 | SPDX-License-Identifier: MIT
 */

use super::pipeline::{create_tex2d, BlurCB, QyinGlassRenderer};
use crate::core::logger;
use crate::render::dcomp_device::DCompDevice;
use std::mem::size_of;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11RenderTargetView, ID3D11ShaderResourceView, ID3D11Texture2D, D3D11_VIEWPORT,
};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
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

struct BitmapGuard(HBITMAP);
impl Drop for BitmapGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: 成对销毁 CreateCompatibleBitmap。
            unsafe {
                let _ = DeleteObject(HGDIOBJ(self.0.0));
            }
        }
    }
}

impl QyinGlassRenderer {
    /// 窗口即将显示前抓取屏幕底层真实画面并生成 GPU 柔化图（排除 EdgeWave 自身、零递归）。
    #[allow(clippy::too_many_arguments)]
    pub fn capture_screen_backdrop(
        &mut self,
        dev: &DCompDevice,
        screen_x_px: i32,
        screen_y_px: i32,
        width_px: u32,
        height_px: u32,
        dpi: f32,
        anchor_right: bool,
    ) {
        let w = width_px.clamp(1, 2048);
        let h = height_px.clamp(1, 2560);
        let Some(bgra) = grab_screen_strip_bgra(screen_x_px, screen_y_px, w, h) else {
            return;
        };
        if let Err(err) = self.upload_and_blur_backdrop(dev, w, h, dpi, anchor_right, &bgra) {
            logger::warn(&format!("更新青音折射背景纹理失败: {err}"));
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

fn grab_screen_strip_bgra(x: i32, y: i32, w: u32, h: u32) -> Option<Vec<u8>> {
    // SAFETY: 全部 GDI 句柄由 RAII Guard 托管并在 SelectObject 恢复后成对释放。
    unsafe {
        let screen_dc = ScreenDcGuard(GetDC(None));
        if screen_dc.0.is_invalid() {
            return None;
        }
        let mem_dc = MemDcGuard(CreateCompatibleDC(screen_dc.0));
        if mem_dc.0.is_invalid() {
            return None;
        }
        let bmp = BitmapGuard(CreateCompatibleBitmap(screen_dc.0, w as i32, h as i32));
        if bmp.0.is_invalid() {
            return None;
        }
        let old = SelectObject(mem_dc.0, HGDIOBJ(bmp.0.0));
        let ok = BitBlt(mem_dc.0, 0, 0, w as i32, h as i32, screen_dc.0, x, y, SRCCOPY).is_ok();
        let _ = SelectObject(mem_dc.0, old);
        if !ok {
            return None;
        }

        let mut bmi = BITMAPINFO {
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
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let lines = GetDIBits(
            screen_dc.0,
            bmp.0,
            0,
            h,
            Some(buf.as_mut_ptr().cast()),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        if lines == 0 {
            return None;
        }
        // 确保不透明背景 alpha=255
        for px in buf.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        Some(buf)
    }
}
